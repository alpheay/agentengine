//! From a world to pixels.
mod atlas;
mod lamps;
mod maps;
mod pipes;
mod slot;

use crate::camera::View2;
use crate::gather::{Gathered, Item, Pool, WHITE, WHOLE, above, flag, gather};
use crate::overlay::overlay;
use crate::text::Lettering;
use crate::{Art, Image, Picture, PixelPerfect, Shot, Tilemap};
use agentengine_canvas::ATLAS_SIDE;
use agentengine_core::{Color, Fault, Result, jobs};
use agentengine_gpu::{Gpu, Graph};
use atlas::{Atlas, Cut, MISSING_CUT, WHITE_CUT};
use lamps::{Borders, Lit};
use pipes::Pipes;
use slot::{FrameData, Slot, Slots};
use std::collections::BTreeMap;
use std::sync::Arc;
use wgpu::*;

/// One quad, as the shader reads it.
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Instance {
    corner: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
    rect: [u16; 4],
    flags: u32,
    tint: [u8; 4],
    extra: u32,
}

/// What a picture took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Images, shapes, letters and layers of tiles.
    pub quads: usize,
    /// Draw calls for them.
    pub batches: usize,
    pub lamps: usize,
}

/// Somebody else who draws between the layers of a world, such as particles.
#[derive(Clone, Copy)]
pub struct Between<'a> {
    /// For each thing to draw the layer that it lies over, from back to front.
    pub layers: &'a [i32],
    /// Draw one of them. It may change the pipeline, all bind groups and the vertex buffers of the pass. With `true` the
    /// world has lamps, and the pass three targets of `Rgba8Unorm`: colours that get light, surfaces with their
    /// normals, and what glows by itself. Else it is the target of the renderer.
    pub draw: &'a dyn Fn(&mut RenderPass<'_>, usize, bool),
}
const NOBODY: Between<'static> = Between { layers: &[], draw: &|_, _, _| {} };

/// Quads that one pipeline draws in a row.
#[derive(Clone, Copy, PartialEq)]
struct Batch {
    blend: u32,
    plain: bool,
    count: u32,
}

/// The pages with letters.
struct Letters {
    texture: Texture,
    round: u32,
    done: usize,
    made: u32,
}

/// Draws flat worlds. Keep one for each format of a target. The first picture of a world loads its images,
/// so call [`load`](Self::load) while the player waits anyway. Nothing is compiled after [`new`](Self::new).
pub struct SpriteRenderer {
    format: TextureFormat,
    pipes: Pipes,
    atlas: Atlas,
    letters: Letters,
    maps: maps::Maps,
    borders: Borders,
    slots: Slots,
    pool: Pool,
    sampler: Sampler,
    no_normals: Texture,
    /// With the textures that it was made for.
    art: Option<(BindGroup, u32, u32)>,
}

const TARGET: TextureUsages = TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

fn extent([width, height]: [u32; 2]) -> Extent3d {
    Extent3d { width, height, depth_or_array_layers: 1 }
}
fn letter_pages(gpu: &Gpu, pages: u32) -> Texture {
    gpu.device.create_texture(&TextureDescriptor {
        label: Some("letters"),
        size: Extent3d { width: ATLAS_SIDE as u32, height: ATLAS_SIDE as u32, depth_or_array_layers: pages },
        format: TextureFormat::R8Unorm,
        sample_count: 1,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        mip_level_count: 1,
        dimension: TextureDimension::D2,
        view_formats: &[],
        texture_binding_view_dimension: Some(TextureViewDimension::D2Array),
    })
}
fn group(gpu: &Gpu, layout: &BindGroupLayout, entries: &[(u32, BindingResource<'_>)]) -> BindGroup {
    let entries: Vec<_> = entries
        .iter()
        .map(|(binding, resource)| BindGroupEntry { binding: *binding, resource: resource.clone() })
        .collect();
    gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("flat"), layout, entries: &entries })
}
fn onto(view: &TextureView, load: LoadOp<wgpu::Color>) -> Option<RenderPassColorAttachment<'_>> {
    let ops = Operations { load, store: StoreOp::Store };
    Some(RenderPassColorAttachment { view, resolve_target: None, depth_slice: None, ops })
}

impl SpriteRenderer {
    /// Makes all pipelines for targets of this format. One without sRGB gives the colours of the images; it is the
    /// right one for a window, unless the window only has another.
    pub fn new(gpu: &Gpu, format: TextureFormat) -> Result<Self> {
        gpu.poll()?;
        let sampler = gpu.device.create_sampler(&SamplerDescriptor {
            label: Some("sprites"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });
        let made = Self {
            format,
            pipes: Pipes::new(gpu, format)?,
            atlas: Atlas::new(gpu)?,
            letters: Letters { texture: letter_pages(gpu, 1), round: 0, done: 0, made: 0 },
            maps: maps::Maps::new(gpu),
            borders: Borders::default(),
            slots: Slots::default(),
            pool: Pool::default(),
            sampler,
            no_normals: gpu.device.create_texture(&TextureDescriptor {
                label: Some("no normals"),
                size: extent([1, 1]),
                format: TextureFormat::Rgba8Unorm,
                sample_count: 1,
                usage: TextureUsages::TEXTURE_BINDING,
                mip_level_count: 1,
                dimension: TextureDimension::D2,
                view_formats: &[],
                texture_binding_view_dimension: Some(TextureViewDimension::D2Array),
            }),
            art: None,
        };
        gpu.check()?;
        Ok(made)
    }

    /// Put all pictures that the art has on the graphics card, so that none has to wait later.
    pub fn load(&mut self, gpu: &Gpu, art: &Art) -> Result<()> {
        let wanted = art.all().into_iter().map(|picture| (picture.id, (picture, false))).collect();
        self.atlas.need(gpu, &wanted, &|picture| art.has(picture));
        gpu.check()
    }

    /// Draw a world to a target of the renderer's format, which has the size of the shot. The work is
    /// recorded in the graph, and `graph.submit` starts it.
    pub fn draw(&mut self, gpu: &Gpu, graph: &mut Graph, shot: &Shot<'_>, target: &TextureView) -> Result<Drawn> {
        self.draw_with(gpu, graph, shot, target, NOBODY)
    }

    /// The same with somebody who draws between the layers. In a picture that is `Retro` they are pixels of the art
    /// too: [`View2::drawn`] is what they have to be drawn for.
    pub fn draw_with(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        shot: &Shot<'_>,
        target: &TextureView,
        between: Between<'_>,
    ) -> Result<Drawn> {
        gpu.check()?;
        let view = shot.look();
        let empty = LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut drawn = if view.pixel_perfect == PixelPerfect::Retro {
            let (small, start) = view.small();
            let picture = graph.transient(gpu, extent(small.size), self.format, 1, TARGET)?;
            let drawn = self.scene(gpu, graph, shot, small, &picture, false, between)?;
            let load = if shot.over { LoadOp::Load } else { empty };
            let start = start.map(|n| n as f32);
            self.copy(gpu, graph, &picture, [start[0], start[1], view.enlarged(), 0.], view.size, target, load);
            drawn
        } else {
            self.scene(gpu, graph, shot, view, target, shot.over, between)?
        };
        if !shot.overlay.is_empty() {
            let lines = overlay(shot, view);
            let more = self.quads(gpu, graph, shot, view, lines, None, target, LoadOp::Load, NOBODY)?;
            drawn.quads += more.quads;
            drawn.batches += more.batches;
        }
        gpu.check()?;
        Ok(drawn)
    }

    /// Put another picture over a target of the renderer's format, pixel by pixel. Its colours have to be
    /// multiplied by alpha, as those of the 3D renderer are. For a 3D scene before a flat world.
    pub fn paste(&mut self, gpu: &Gpu, graph: &mut Graph, picture: &TextureView, size: [u32; 2], target: &TextureView) {
        self.copy(gpu, graph, picture, [0., 0., 1., 0.], size, target, LoadOp::Load);
    }

    /// Draw without a window and give the pixels.
    pub fn picture(&mut self, gpu: &Gpu, shot: &Shot<'_>) -> Result<Image> {
        let mut graph = Graph::new(gpu, 0)?;
        let [width, height] = shot.look().size;
        let most = gpu.device.limits().max_texture_dimension_2d;
        if width.max(height) > most {
            return Err(
                Fault::new(format!("a picture of {width} x {height} is too large")).fix(format!("use up to {most}"))
            );
        }
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let texture = agentengine_gpu::texture(&gpu.device, "picture", extent([width, height]), self.format, 1, usage);
        self.draw(gpu, &mut graph, shot, &texture.create_view(&Default::default()))?;
        let row = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("pixels"),
            size: u64::from(row) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        graph.encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            extent([width, height]),
        );
        let frame = graph.submit(gpu)?;
        let bytes = gpu.map_read(&buffer, frame.index)?;
        let mut image = Image::new(width, height);
        let rows = image.rgba.chunks_exact_mut(width as usize * 4);
        for (to, from) in rows.zip(bytes.chunks_exact(row as usize)) {
            to.copy_from_slice(&from[..to.len()]);
        }
        let blue_first = matches!(self.format, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb);
        for pixel in image.rgba.as_chunks_mut::<4>().0 {
            if blue_first {
                pixel.swap(0, 2);
            }
            // An image file has colours that are not multiplied.
            let a = u32::from(pixel[3]);
            if a > 0 && a < 255 {
                pixel[..3].iter_mut().for_each(|c| *c = (u32::from(*c) * 255 / a).min(255) as u8);
            }
        }
        Ok(image)
    }

    #[allow(clippy::too_many_arguments)]
    fn copy(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        picture: &TextureView,
        paste: [f32; 4],
        size: [u32; 2],
        target: &TextureView,
        load: LoadOp<wgpu::Color>,
    ) {
        let index = self.slots.take(gpu, graph);
        let slot = self.slots.get(index);
        slot.frame.write(gpu, &[FrameData { size: size.map(|n| n as f32), paste, ..FrameData::default() }]);
        let picture = BindingResource::TextureView(picture);
        let group = group(gpu, &self.pipes.layouts.paste, &[(0, slot.frame.0.as_entire_binding()), (1, picture)]);
        let mut pass = graph.render("paste", &[onto(target, load)], None);
        pass.set_pipeline(&self.pipes.paste);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    #[allow(clippy::too_many_arguments)]
    fn scene(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        shot: &Shot<'_>,
        view: View2,
        target: &TextureView,
        over: bool,
        between: Between<'_>,
    ) -> Result<Drawn> {
        let found = gather(shot, view, false, &self.pool);
        let lit = lamps::lamps(shot, view, &mut self.borders);
        let load = if over { LoadOp::Load } else { LoadOp::Clear(self.clear(view.background, lit.is_some())) };
        self.quads(gpu, graph, shot, view, found, lit, target, load, between)
    }

    /// A background as the target stores it.
    fn clear(&self, color: Color, lit: bool) -> wgpu::Color {
        let a = f64::from(color.a.clamp(0., 1.));
        let stored = |c: f32| {
            let c = f64::from(c.clamp(0., 1.));
            let linear = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            if pipes::is_srgb(self.format) && !lit { linear * a } else { c * a }
        };
        wgpu::Color { r: stored(color.r), g: stored(color.g), b: stored(color.b), a }
    }

    #[allow(clippy::too_many_arguments)]
    fn quads(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        shot: &Shot<'_>,
        view: View2,
        mut found: Gathered,
        lit: Option<Lit>,
        target: &TextureView,
        load: LoadOp<wgpu::Color>,
        between: Between<'_>,
    ) -> Result<Drawn> {
        // Which images are needed, also by tiles.
        let mut tiles: BTreeMap<u32, Arc<Picture>> = BTreeMap::new();
        for at in &found.layers {
            if let Some(map) = shot.world.get::<Tilemap>(at.entity) {
                tiles.extend(map.sets.iter().map(|path| shot.art.get(path)).map(|picture| (picture.id, picture)));
            }
        }
        let pictures = found.pictures.iter().chain(&tiles);
        let mut wanted: BTreeMap<_, _> = pictures.map(|(id, picture)| (*id, (picture.clone(), false))).collect();
        for id in found.parts.iter().flat_map(|part| &part.whole) {
            wanted.entry(*id).and_modify(|(_, whole)| *whole = true);
        }
        self.atlas.need(gpu, &wanted, &|picture| shot.art.has(picture));
        let from = (shot.world, shot.art);
        let shown = self.maps.update(gpu, &graph.recording(), from, &found.layers, &self.atlas)?;
        self.letters.update(gpu, &shot.art.letters());

        for part in
            found.parts.iter().filter(|part| part.items.first().is_some_and(|i| i.flags & flag::KIND == flag::TILES))
        {
            for item in &part.items {
                let extra = &mut found.extras[(part.first_extra + item.extra - 1) as usize];
                extra.colors[2] = shown.starts[item.frame as usize].to_le_bytes();
                if shown.smooth[item.frame as usize] {
                    let map = shot.world.get::<Tilemap>(item.entity);
                    let tile = map.and_then(|map| shot.art.get(map.sets.first()?).frames().first().map(|f| f.rect[2]));
                    extra.a[2] = 1. / tile.unwrap_or(16).max(1) as f32;
                }
            }
        }

        let index = self.slots.take(gpu, graph);
        let slot = self.slots.get(index);
        let batches = instances(gpu, slot, &found, &self.atlas);
        let drawn = Drawn {
            quads: found.order.len(),
            batches: batches.len(),
            lamps: lit.as_ref().map_or(0, |lit| lit.lamps.len()),
        };

        let rows = lit.as_ref().map_or(0, |lit| lit.rows).next_multiple_of(64);
        let frame = FrameData {
            size: view.size.map(|n| n as f32),
            side: self.atlas.side as f32,
            unused: 0.,
            ambient: lit.as_ref().map_or([0.; 4], |lit| lit.ambient),
            paste: [0., 0., 1., rows as f32],
        };
        let mut new = slot.frame.write(gpu, &[frame]);
        new |= slot.extras.write(gpu, &found.extras);
        new |= slot.points.write(gpu, &found.points);
        new |= slot.maps.write(gpu, &shown.maps);
        let (cuts, version) = maps::cuts(&self.atlas, &tiles, shot.time);
        if slot.cuts_version != Some(version) {
            new |= slot.cuts.write(gpu, &cuts);
            slot.cuts_version = Some(version);
        }
        let (tables, version) = self.maps.tables();
        if slot.chunks_version != Some(version) {
            new |= slot.chunks.write(gpu, tables);
            slot.chunks_version = Some(version);
        }
        if let Some(lit) = &lit {
            slot.lamps.write(gpu, &lit.lamps);
            slot.edges.write(gpu, &lit.edges);
        }
        let cells = &self.maps.cells.0;
        if new || slot.group.as_ref().is_none_or(|(_, buffer)| buffer != cells) {
            let buffers = [&slot.frame, &slot.extras, &slot.points, &slot.cuts, &slot.maps, &slot.chunks];
            let buffers = buffers.into_iter().map(|stream| &stream.0).chain([cells]);
            let entries: Vec<_> = (0..).zip(buffers.map(Buffer::as_entire_binding)).collect();
            slot.group = Some((group(gpu, &self.pipes.layouts.scene, &entries), cells.clone()));
        }
        let art_key = (self.atlas.made, self.letters.made);
        if self.art.as_ref().is_none_or(|(_, a, b)| (*a, *b) != art_key) {
            let views =
                [&self.atlas.color, self.atlas.normals.as_ref().unwrap_or(&self.no_normals), &self.letters.texture];
            let views = views.map(atlas::view);
            let mut entries: Vec<_> = (0..).zip(views.iter().map(BindingResource::TextureView)).collect();
            entries.push((3, BindingResource::Sampler(&self.sampler)));
            self.art = Some((group(gpu, &self.pipes.layouts.art, &entries), art_key.0, art_key.1));
        }
        // Before which quad the others come.
        let cuts = between.layers.iter().map(|layer| found.order.partition_point(|(key, _)| *key < above(*layer)));
        let cuts: Vec<u32> = cuts.map(|cut| cut as u32).collect();
        self.pool.give_back(found);

        let scene = &slot.group.as_ref().expect("it was just made").0;
        let art = &self.art.as_ref().expect("it was just made").0;
        let pipes = &self.pipes;
        let paint = |pass: &mut RenderPass<'_>, lit: bool| {
            let (mut first, mut other, mut bound) = (0, 0, false);
            for batch in &batches {
                let end = first + batch.count;
                while first < end {
                    while cuts.get(other).is_some_and(|cut| *cut <= first) {
                        (between.draw)(pass, other, lit);
                        (other, bound) = (other + 1, false);
                    }
                    if !bound {
                        pass.set_bind_group(0, scene, &[]);
                        pass.set_bind_group(1, art, &[]);
                        pass.set_vertex_buffer(0, slot.quads.0.slice(..));
                        bound = true;
                    }
                    let until = cuts.get(other).map_or(end, |cut| end.min(*cut));
                    pass.set_pipeline(pipes.quads(lit, batch.plain, batch.blend));
                    pass.draw(0..4, first..until);
                    first = until;
                }
            }
            (other..cuts.len()).for_each(|other| (between.draw)(pass, other, lit));
        };
        let Some(lit) = lit else {
            paint(&mut graph.render("sprites", &[onto(target, load)], None), false);
            return Ok(drawn);
        };

        let mut picture = |format, usage| graph.transient(gpu, extent(view.size), format, 1, usage);
        let (color, normal, glow) =
            (picture(pipes::COLOR, TARGET)?, picture(pipes::COLOR, TARGET)?, picture(pipes::COLOR, TARGET)?);
        let light = picture(pipes::LIGHT, TARGET)?;
        let empty = LoadOp::Clear(wgpu::Color::TRANSPARENT);
        // The background is lit too. Over another picture there is none.
        let (background, load) = match load {
            LoadOp::Clear(_) => (load, empty),
            _ => (empty, load),
        };
        let targets = [onto(&color, background), onto(&normal, empty), onto(&glow, empty)];
        paint(&mut graph.render("sprites", &targets, None), true);

        let size = Extent3d { width: 2048, height: rows.max(64), depth_or_array_layers: 1 };
        let shadows = graph.transient(gpu, size, pipes::SHADOW, 1, TARGET)?;
        let uniform = || slot.frame.0.as_entire_binding();
        {
            let far = Operations { load: LoadOp::Clear(1.), store: StoreOp::Store };
            let depth = RenderPassDepthStencilAttachment { view: &shadows, depth_ops: Some(far), stencil_ops: None };
            let group = group(gpu, &pipes.layouts.shadow, &[(0, uniform())]);
            let mut pass = graph.render("shadows", &[], Some(depth));
            if !lit.edges.is_empty() {
                pass.set_pipeline(&pipes.shadow);
                pass.set_bind_group(0, &group, &[]);
                pass.set_vertex_buffer(0, slot.edges.0.slice(..));
                pass.draw(0..12, 0..lit.edges.len() as u32);
            }
        }
        {
            let image = BindingResource::TextureView;
            let entries =
                [(0, uniform()), (1, slot.lamps.0.as_entire_binding()), (2, image(&normal)), (3, image(&shadows))];
            let group = group(gpu, &pipes.layouts.lamps, &entries);
            let mut pass = graph.render("lamps", &[onto(&light, empty)], None);
            if !lit.lamps.is_empty() {
                pass.set_pipeline(&pipes.lamp);
                pass.set_bind_group(0, &group, &[]);
                pass.draw(0..4, 0..lit.lamps.len() as u32);
            }
        }
        let image = BindingResource::TextureView;
        let entries = [(0, uniform()), (4, image(&color)), (5, image(&glow)), (6, image(&light))];
        let group = group(gpu, &pipes.layouts.finish, &entries);
        let mut pass = graph.render("light and colour", &[onto(target, load)], None);
        pass.set_pipeline(&pipes.finish);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        Ok(drawn)
    }
}

impl Letters {
    fn update(&mut self, gpu: &Gpu, letters: &Lettering) {
        let (round, log) = letters.written();
        let pages = letters.pages();
        let layers = (pages.len().max(1) as u32).next_power_of_two();
        if round != self.round || layers > self.texture.depth_or_array_layers() {
            // Letters of a round before can still be in work that is not submitted, so they keep their texture.
            self.texture = letter_pages(gpu, layers);
            (self.round, self.done) = (round, 0);
            self.made += 1;
        }
        let pages: Vec<&[u8]> = pages.collect();
        for (page, [x, y, width, height]) in &log[self.done.min(log.len())..] {
            gpu.queue.write_texture(
                TexelCopyTextureInfo {
                    origin: Origin3d { x: *x, y: *y, z: *page as u32 },
                    ..self.texture.as_image_copy()
                },
                &pages[*page][*y as usize * ATLAS_SIDE + *x as usize..],
                TexelCopyBufferLayout { bytes_per_row: Some(ATLAS_SIDE as u32), ..Default::default() },
                extent([*width, *height]),
            );
        }
        self.done = log.len();
    }
}

/// Write all quads in their order, and say which pipelines draw them.
fn instances(gpu: &Gpu, slot: &mut Slot, found: &Gathered, atlas: &Atlas) -> Vec<Batch> {
    let jobs: Vec<_> = found.order.chunks(8192).collect();
    let made = jobs::map(&jobs, |order| {
        let mut instances = Vec::with_capacity(order.len());
        let mut batches: Vec<Batch> = Vec::new();
        let mut last = (WHITE, None);
        for (_, place) in *order {
            let item = found.item(*place);
            if item.picture != last.0 {
                last = (item.picture, atlas.placed.get(&item.picture));
            }
            let part = &found.parts[found.part_of(*place)];
            let instance = instance(item, part.first_extra, found, last.1, atlas);
            let blend = (item.flags & flag::BLEND) >> 28;
            let plain = item.flags & flag::KIND == flag::SPRITE && item.extra == 0;
            match batches.last_mut() {
                Some(batch) if (batch.blend, batch.plain) == (blend, plain) => batch.count += 1,
                _ => batches.push(Batch { blend, plain, count: 1 }),
            }
            instances.push(instance);
        }
        (instances, batches)
    });
    let bytes = (found.order.len() * size_of::<Instance>()) as u64;
    slot.quads.reserve(gpu, bytes);
    if let Some(size) = BufferSize::new(bytes)
        && let Some(mut view) = gpu.queue.write_buffer_with(&slot.quads.0, 0, size)
    {
        let mut at = 0;
        for (instances, _) in &made {
            let bytes: &[u8] = bytemuck::cast_slice(instances);
            view.slice(at..at + bytes.len()).copy_from_slice(bytes);
            at += bytes.len();
        }
    }
    let mut batches: Vec<Batch> = Vec::new();
    for mut batch in made.into_iter().flat_map(|(_, batches)| batches) {
        // The pipeline for everything can draw plain images too, and a change costs more than it saves.
        batch.plain &= batch.count >= 64;
        match batches.last_mut() {
            Some(last) if (last.blend, last.plain) == (batch.blend, batch.plain) => last.count += batch.count,
            _ => batches.push(batch),
        }
    }
    batches
}

fn instance(
    item: &Item,
    first_extra: u32,
    found: &Gathered,
    placed: Option<&atlas::Placed>,
    atlas: &Atlas,
) -> Instance {
    let mut made = Instance {
        corner: [item.corner.x, item.corner.y],
        x: [item.x.x, item.x.y],
        y: [item.y.x, item.y.y],
        rect: [0; 4],
        flags: item.flags,
        tint: item.tint,
        extra: if item.extra > 0 { first_extra + item.extra } else { 0 },
    };
    let missing = || atlas.cut(MISSING_CUT);
    let cut = match item.flags & flag::KIND {
        flag::LETTER => {
            let two = |packed: u32| [packed as u16, (packed >> 16) as u16];
            let ([x, y], [w, h]) = (two(item.picture), two(item.extra));
            made.extra = 0;
            Cut { rect: [x, y, w, h], flags: item.frame }
        }
        flag::SHAPE | flag::TILES => return made,
        _ if item.picture == WHITE => atlas.cut(WHITE_CUT),
        _ if item.frame == WHOLE => {
            let whole = placed.and_then(|placed| Some((placed.whole?, placed.halved)));
            let extra = found.extras.get(made.extra.wrapping_sub(1) as usize);
            whole.zip(extra).map_or_else(missing, |((mut cut, halved), extra)| {
                let [x, y] = [extra.a[2], extra.a[3]].map(|v| (v as i32 >> halved).max(0) as u16);
                let [a, b, c, d] = extra.colors[3];
                let size = [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])].map(|n| n >> halved);
                // Never beyond the image.
                let [all_w, all_h] = [cut.rect[2], cut.rect[3]];
                let (x, y) = (x.min(all_w - 1), y.min(all_h - 1));
                cut.rect = [cut.rect[0] + x, cut.rect[1] + y, size[0].clamp(1, all_w - x), size[1].clamp(1, all_h - y)];
                cut
            })
        }
        _ => placed.map_or_else(missing, |placed| atlas.cut((placed.first + item.frame) as usize)),
    };
    made.rect = cut.rect;
    made.flags |= cut.flags;
    made
}
