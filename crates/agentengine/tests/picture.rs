//! Everything that draws, in one picture: many lamps with shadows, figures that walk, particles, glass, fog and a
//! sky, a flat world over it and an interface on top. What a renderer keeps from the pictures before must never be
//! seen, so each picture is compared with that of a renderer that has kept nothing.
use agentengine::animation::{Animator, Library, Poses, animate, mannequin};
use agentengine::canvas::{Canvas, Fonts, Tessellator};
use agentengine::core::{Basis, Color, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine::gpu::{Gpu, Graph, wgpu};
use agentengine::particles::{Emitter, Particles};
use agentengine::render::canvas::{CanvasPass, Layer};
use agentengine::render::library::{Glass, GradientSky, Standard, cuboid, plane, sphere};
use agentengine::render::*;
use agentengine::sprite::{self, Art, Camera2, Sheet, Shot, Sprite, SpriteRenderer, Text2};
use agentengine::testkit::Image;
use agentengine::ui::{Anchor, Faces, Screen, Ui};
use agentengine::world::{Entity, Transform, Transform2, World};
use std::sync::{Arc, OnceLock};

const SIZE: [u32; 2] = [480, 270];

/// One graphics card for all tests, as a game has it.
fn card() -> Arc<Gpu> {
    static CARD: OnceLock<Arc<Gpu>> = OnceLock::new();
    CARD.get_or_init(|| Arc::new(Gpu::headless().expect("a graphics card"))).clone()
}
fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D::new(Basis::IDENTITY, Vec3::new(x, y, z))
}
fn paint(r: f64, g: f64, b: f64) -> Material {
    Material::new(Standard { albedo: Color::rgb(r, g, b), roughness: 0.8, ..Default::default() })
}

const SMOKE: &str = "duration = 1\n[emitters.a]\nrate = 20\nlifetime = 2\nspeed = 0.6\nspread = 20\nsize = [0.8, 1.4]\n\
                     alpha = 0.6\nlit = true\ntexture = \"smoke\"\nshape = { sphere = { radius = 0.4 } }";
const SPARKS: &str = "[emitters.a]\nrate = 60\nlifetime = 1\nspeed = [2, 4]\nspread = 30\ngravity = 9.8\nsize = 0.08\n\
                      blend = \"Add\"\ncolor = \"orange\"\ntexture = \"spark\"";
const DEBRIS: &str = "[emitters.a]\nrate = 20\nlifetime = 2\nspeed = [1, 3]\nspread = 40\ngravity = 5\nsize = 0.25\n\
                      spin = 200\nblend = \"Solid\"\nlit = true\ndraw = { mesh = { name = \"cube\" } }\n\
                      collide = { planes = [{}] }";

/// A hall of 50 by 50 metres and what is in it.
struct Show {
    scene: Scene,
    view: View,
    world: World,
    library: Library,
    poses: Poses,
    figures: Vec<(Entity, NodeId, Figure)>,
    lamps: Vec<NodeId>,
    blocks: Vec<NodeId>,
    panes: Vec<NodeId>,
    pile: NodeId,
    tick: u64,
    /// Where everything is, for pictures far from the zero of the world.
    home: Vec3,
}

impl Show {
    fn new(home: Vec3) -> Result<Self> {
        let mut scene = Scene::new();
        let place = |x: f32, y: f32, z: f32| at(home.x + x, home.y + y, home.z + z);
        scene.add(Node::from(plane(Vec2::new(60., 60.))?).material(paint(0.5, 0.5, 0.52)).at(place(0., 0., 0.)));
        let mut lamps = Vec::new();
        for i in 0..100u32 {
            let (x, z) = ((i % 10) as f32 * 5. - 22.5, (i / 10) as f32 * 5. - 22.5);
            let color = [[1., 0.8, 0.5], [0.5, 0.7, 1.], [1., 0.5, 0.5], [0.6, 1., 0.6]][(i % 4) as usize];
            let light =
                Light { color: Color::rgb(color[0], color[1], color[2]), energy: 2., range: 6., ..Default::default() };
            let node = if i % 3 == 0 && i < 90 {
                let node = if i % 2 == 0 {
                    Node::from(light)
                } else {
                    let spot = Some(Spot { shadow: true, angle: 50., attenuation: 1. });
                    Node::from(Light { spot, energy: 4., ..light })
                };
                node.casts(LampShadow::default())
            } else {
                Node::from(light)
            };
            let from = place(x, 3.2, z);
            lamps.push(scene.add(node.at(from.looking_at(from.origin + Vec3::new(0.1, -1., 0.), Vec3::UP))));
        }
        let mut blocks = Vec::new();
        for i in 0..40u32 {
            let (x, z) = ((i * 37 % 47) as f32 - 23., (i * 23 % 43) as f32 - 21.);
            let mesh = if i % 5 == 0 { sphere(0.6, 16)? } else { cuboid(Vec3::new(0.8, 1.2, 0.8))? };
            blocks.push(scene.add(Node::from(mesh).material(paint(0.7, 0.4, 0.3)).at(place(x, 0.6, z))));
        }
        let brick = cuboid(Vec3::new(0.4, 0.3, 0.2))?;
        let paint_brick = paint(0.8, 0.7, 0.4);
        let parts = (0..200u32).map(|i| Part {
            mesh: brick.clone(),
            instance: Instance {
                transform: at((i % 20) as f32 * 0.45 - 4.5, 0.15 + (i / 20) as f32 * 0.32, 0.),
                ..Default::default()
            },
        });
        let pile = scene.add(Node {
            content: Content::Assembly(Assembly::new(parts.collect())?),
            ..Node::default().material(paint_brick).at(place(2., 0., 6.))
        });
        let mut panes = Vec::new();
        for i in 0..5 {
            let glass = Glass { albedo: Color::new(0.4, 0.8, 0.9, 0.3), ..Default::default() };
            let pane = Node::from(cuboid(Vec3::new(1.5, 2., 0.05))?).material(Material::new(glass));
            panes.push(scene.add(pane.at(place(-6. + 3. * i as f32, 1., 10.))));
        }

        let model = mannequin();
        let materials = models::materials(model, |path| Err(Fault::new(format!("no image {path}"))))?;
        let skin = models::skin(model, &materials)?;
        let (mut world, mut figures) = (World::new(), Vec::new());
        for i in 0..50u32 {
            let entity = world.spawn("walker");
            let animator = Animator::playing("mannequin", if i % 2 == 0 { "walk" } else { "run" });
            world.insert(entity, Transform::default());
            world.insert(entity, animator);
            let figure = skin.figure();
            figures.push((entity, scene.add(figure.mesh()), figure));
        }
        for (i, name) in ["smoke", "sparks", "debris"].iter().cycle().take(12).enumerate() {
            let entity = world.spawn(name);
            let to = place((i % 4) as f32 * 4. - 6., 0.6, 8. - (i / 4) as f32 * 5.);
            world.insert(entity, Transform::at(to.origin));
            world.insert(entity, Emitter::new(&format!("show-{name}"), 0));
        }

        let mut view = View::default();
        let sun = Transform3D::IDENTITY.looking_at(Vec3::new(-0.4, -1., -0.7), Vec3::UP);
        view.environment = Environment {
            sky: Some(Material::new(GradientSky::default())),
            ambient_energy: 0.15,
            sun: Some(Directional { pose: sun.into(), energy: 0.25, ..Default::default() }),
            shadows: Some(Shadows { distance: 60., ..Default::default() }),
            fog: Some(Fog { density: 0.012, color: Color::rgb(0.4, 0.45, 0.55), ..Default::default() }),
            ..Default::default()
        };
        let mut show = Self {
            scene,
            view,
            world,
            library: Library::with_mannequin(),
            poses: Poses::new(),
            figures,
            lamps,
            blocks,
            panes,
            pile,
            tick: 0,
            home,
        };
        show.look(Vec3::new(0., 5., 17.), Vec3::new(0., 0.5, 0.));
        show.step(90)?;
        Ok(show)
    }
    fn look(&mut self, from: Vec3, to: Vec3) {
        let from = Transform3D::new(Basis::IDENTITY, self.home + from);
        self.view.camera = from.looking_at(self.home + to, Vec3::UP).into();
    }
    /// Time passes: the figures walk in circles, and some lamps swing.
    fn step(&mut self, ticks: u64) -> Result<()> {
        for _ in 0..ticks {
            animate(&mut self.world, &self.library, 1. / 60.);
        }
        self.tick += ticks;
        self.poses.update(&self.world, &self.library);
        let seconds = self.tick as f32 / 60.;
        for (i, (entity, node, figure)) in self.figures.iter().enumerate() {
            let shown = self.poses.figure(*entity, 1.).expect("it was updated");
            figure.pose(&shown.matrices, &shown.morphs)?;
            let turn = i as f32 * 0.7 + seconds * 0.3;
            let radius = 2. + i as f32 * 0.35;
            let mut place = at(turn.cos() * radius, 0., turn.sin() * radius);
            place.basis = Basis::from_axis_angle(Vec3::UP, f64::from(-turn));
            place.origin += self.home;
            self.scene[*node].transform = place;
        }
        for (i, lamp) in self.lamps.iter().enumerate().filter(|(i, _)| i % 9 == 0) {
            self.scene[*lamp].transform.origin.y = self.home.y + 3.2 + 0.3 * (seconds * 2. + i as f32).sin();
        }
        Ok(())
    }
}

struct Painter {
    gpu: Arc<Gpu>,
    particles: Particles,
    renderer: Renderer,
    graph: Graph,
    quality: Quality,
}
impl Painter {
    fn new(quality: Quality) -> Result<Self> {
        Self::on(card(), quality)
    }
    fn on(gpu: Arc<Gpu>, quality: Quality) -> Result<Self> {
        let renderer = renderer(&gpu, quality)?;
        let mut particles = Particles::new(&gpu, 60)?;
        for (name, text) in [("smoke", SMOKE), ("sparks", SPARKS), ("debris", DEBRIS)] {
            particles.read(&format!("show-{name}"), name, text).map_err(|mut faults| faults.remove(0))?;
        }
        for samples in [1, 2, 4] {
            particles.for_scene(&gpu, &renderer, samples)?;
        }
        Ok(Self { graph: Graph::new(&gpu, 0)?, particles, renderer, gpu, quality })
    }
    fn image(renderer: &Renderer, gpu: &Gpu, size: [u32; 2]) -> Result<Image> {
        Ok(Image { width: size[0], height: size[1], rgba: renderer.read_back(gpu)? })
    }
    fn draw(&mut self, show: &Show) -> Result<Image> {
        self.particles.follow(&show.world, show.tick);
        self.renderer.record_with(&self.gpu, &mut self.graph, &show.scene, &show.view, &mut self.particles)?;
        self.graph.submit(&self.gpu)?.wait(&self.gpu)?;
        Self::image(&self.renderer, &self.gpu, self.quality.size)
    }
    /// The same picture from a renderer that has never drawn anything.
    fn fresh(&mut self, show: &Show) -> Result<(Image, usize)> {
        self.particles.follow(&show.world, show.tick);
        let mut renderer = renderer(&self.gpu, self.quality)?;
        renderer.record_with(&self.gpu, &mut self.graph, &show.scene, &show.view, &mut self.particles)?;
        self.graph.submit(&self.gpu)?.wait(&self.gpu)?;
        let sizes = |renderer: &Renderer| -> Result<Vec<_>> {
            let size = |lamp: &LampState| match lamp.shadow {
                LampMap::Atlas { size, faces, opacity, .. } => Some((size, faces, opacity.to_bits())),
                _ => None,
            };
            Ok(renderer.lamps()?.lamps.iter().map(size).collect())
        };
        let other = sizes(&renderer)?.iter().zip(sizes(&self.renderer)?).filter(|(a, b)| **a != *b).count();
        Ok((Self::image(&renderer, &self.gpu, self.quality.size)?, other))
    }
}
fn renderer(gpu: &Gpu, quality: Quality) -> Result<Renderer> {
    let mut renderer = Renderer::new(gpu, "none: the engine has its own shaders", quality)?;
    renderer.set_lamp_quality(LampQuality { lamps: 128, ..Default::default() });
    Ok(renderer)
}

/// To look at them: `AGENTENGINE_PICTURES=folder cargo test`.
fn keep(name: &str, image: &Image) -> Result<()> {
    match std::env::var("AGENTENGINE_PICTURES") {
        Ok(folder) => image.write_png(format!("{folder}/{name}.png")),
        Err(_) => Ok(()),
    }
}
/// Two pictures and what is different.
fn compare(name: &str, a: &Image, b: &Image) -> Result<()> {
    let mut both = a.clone();
    for (p, (a, b)) in both.rgba.iter_mut().zip(a.rgba.iter().zip(&b.rgba)) {
        *p = a.abs_diff(*b).saturating_mul(8);
    }
    both.rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    keep(name, &Image::contact_sheet(&[a.clone(), b.clone(), both], 2)?)
}
/// How many pixels differ by more than this, and by how much at most.
fn apart(a: &Image, b: &Image, slack: u8) -> (usize, u8) {
    let one = |(a, b): (&[u8], &[u8])| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    let all: Vec<u8> = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).map(one).collect();
    (all.iter().filter(|d| **d > slack).count(), all.iter().copied().max().unwrap_or(0))
}

#[test]
fn what_is_kept_is_never_seen() -> Result<()> {
    let quality = Quality { size: SIZE, samples: 4, shadow_size: 1024, ..Default::default() };
    let mut painter = Painter::new(quality)?;
    let mut show = Show::new(Vec3::ZERO)?;
    let mut wrong = Vec::new();
    let mut check = |painter: &mut Painter, show: &Show, name: &str| -> Result<()> {
        // Maps of moving things can wait for their turn, so give them some pictures.
        let mut kept = painter.draw(show)?;
        for _ in 0..4 {
            kept = painter.draw(show)?;
        }
        let (new, other) = painter.fresh(show)?;
        compare(name, &kept, &new)?;
        // A map of a lamp keeps its size until that is clearly wrong, so the edge of its shadow can be another one.
        let (count, most) = apart(&kept, &new, 2);
        if count > if other > 0 { 2000 } else { 0 } || most > 80 {
            wrong.push(format!("{name}: {count} pixels by up to {most}, {other} maps of another size"));
        }
        Ok(())
    };
    check(&mut painter, &show, "first")?;
    show.step(1)?;
    check(&mut painter, &show, "step")?;
    show.step(30)?;
    check(&mut painter, &show, "half-a-second")?;
    show.look(Vec3::new(6., 3., 14.), Vec3::new(-2., 0.5, -4.));
    check(&mut painter, &show, "camera")?;
    for i in (0..40).step_by(3) {
        show.scene[show.blocks[i]].transform.origin.x += 1.;
    }
    check(&mut painter, &show, "blocks-moved")?;
    for id in show.blocks.iter().step_by(4).chain(show.figures.iter().step_by(5).map(|f| &f.1)).chain([&show.pile]) {
        let basis = &mut show.scene[*id].transform.basis;
        *basis = basis.scaled(Vec3::new(1.3, 1.4, 0.8));
    }
    check(&mut painter, &show, "stretched")?;
    for id in show.blocks.iter().step_by(4).chain([&show.pile]) {
        show.scene[*id].transform.origin.z += 0.5;
    }
    check(&mut painter, &show, "stretched-moved")?;
    for i in (0..40).step_by(4) {
        show.scene[show.blocks[i]].visible = false;
    }
    for i in (0..100).step_by(5) {
        show.scene[show.lamps[i]].visible = false;
    }
    check(&mut painter, &show, "hidden")?;
    for i in (0..40).step_by(4) {
        show.scene[show.blocks[i]].visible = true;
    }
    check(&mut painter, &show, "shown")?;
    for i in (0..100).step_by(5) {
        show.scene[show.lamps[i]].visible = true;
    }
    check(&mut painter, &show, "lamps-back")?;
    for i in 0..10 {
        let id = show.blocks.swap_remove(i);
        show.scene.remove(id);
        let lamp = show.lamps.swap_remove(i * 3);
        show.scene.remove(lamp);
    }
    check(&mut painter, &show, "removed")?;
    for i in 0..6 {
        let node = Node::from(cuboid(Vec3::new(1., 2., 1.))?).material(paint(0.2, 0.5, 0.9));
        show.blocks.push(show.scene.add(node.at(at(i as f32 * 2. - 5., 1., 3.))));
        let light = Light { color: Color::WHITE, energy: 3., range: 7., ..Default::default() };
        let lamp = Node::from(light).casts(LampShadow::default()).at(at(i as f32 * 3. - 7., 4., 5.));
        show.lamps.push(show.scene.add(lamp));
    }
    check(&mut painter, &show, "added")?;
    show.scene[show.blocks[3]].material_override.as_ref().expect("it has one").edit(|m: &mut Standard| {
        m.albedo = Color::rgb(0., 1., 0.);
        m.emission = Color::rgb(0.3, 0.1, 0.1);
    })?;
    show.scene[show.panes[1]].material_override.as_ref().expect("it has one").edit(|m: &mut Glass| {
        m.albedo = Color::new(1., 0.2, 0.2, 0.7);
    })?;
    check(&mut painter, &show, "materials")?;
    if let Content::Assembly(pile) = &mut show.scene[show.pile].content {
        for slot in (0..200).step_by(3) {
            pile.set(slot, None)?;
        }
        for slot in (1..200).step_by(3) {
            let mut part = pile.slots()[slot].clone().expect("it is there");
            part.instance.color = Color::rgb(1., 0., 0.);
            pile.set(slot, Some(part))?;
        }
        for slot in (2..200).step_by(6) {
            let mut part = pile.slots()[slot].clone().expect("it is there");
            part.instance.transform.origin.y += 2.;
            pile.set(slot, Some(part))?;
        }
    }
    check(&mut painter, &show, "assembly")?;
    let standard = show.view.environment.clone();
    show.view.environment.fog = None;
    show.view.environment.sky = None;
    check(&mut painter, &show, "no-sky")?;
    show.view.environment.background = Color::new(0., 0., 0., 0.);
    check(&mut painter, &show, "transparent")?;
    show.view.environment = standard;
    show.view.projection = Projection::Orthographic { height: 14. };
    check(&mut painter, &show, "parallel")?;
    show.view.projection = Projection::Perspective { fov_y: 75. };
    for samples in [1, 2, 4] {
        painter.quality.samples = samples;
        painter.renderer.set_quality(painter.quality);
        check(&mut painter, &show, &format!("samples-{samples}"))?;
    }
    for size in [[320, 200], [640, 360], SIZE] {
        painter.quality.size = size;
        painter.renderer.set_quality(painter.quality);
        check(&mut painter, &show, &format!("size-{}", size[0]))?;
    }
    painter.quality.shadow_size = 2048;
    painter.renderer.set_quality(painter.quality);
    check(&mut painter, &show, "shadow-size")?;
    for id in show.blocks.iter().chain(&show.lamps).chain(&show.panes).chain([&show.pile]) {
        show.scene[*id].visible = false;
    }
    for (_, node, _) in &show.figures {
        show.scene[*node].visible = false;
    }
    check(&mut painter, &show, "empty")?;
    for id in show.blocks.iter().chain(&show.lamps).chain(&show.panes).chain([&show.pile]) {
        show.scene[*id].visible = true;
    }
    for (_, node, _) in &show.figures {
        show.scene[*node].visible = true;
    }
    check(&mut painter, &show, "full-again")?;
    assert!(wrong.is_empty(), "{wrong:#?}");
    Ok(())
}

fn target(size: [u32; 2]) -> Result<agentengine::render::Texture> {
    agentengine::render::Texture::target(size[0], size[1])
}
/// The pixels of a target that a view was drawn into.
fn pixels(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Image> {
    let size = texture.size();
    let row = (size.width * 4).next_multiple_of(256);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * size.height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut graph = Graph::new(gpu, 0)?;
    let layout = wgpu::TexelCopyBufferLayout { bytes_per_row: Some(row), ..Default::default() };
    let to = wgpu::TexelCopyBufferInfo { buffer: &buffer, layout };
    graph.encoder.copy_texture_to_buffer(texture.as_image_copy(), to, size);
    let index = graph.submit(gpu)?.index;
    let bytes = gpu.map_read(&buffer, index)?;
    let rgba = bytes.chunks_exact(row as usize).flat_map(|r| r[..size.width as usize * 4].to_vec()).collect();
    Ok(Image { width: size.width, height: size.height, rgba })
}

#[test]
fn pictures_of_one_submission_do_not_touch_each_other() -> Result<()> {
    let quality = Quality { size: SIZE, samples: 4, shadow_size: 1024, ..Default::default() };
    let targets = [target(SIZE)?, target(SIZE)?, target(SIZE)?];
    let mut all = Vec::new();
    for joined in [false, true] {
        let mut painter = Painter::new(quality)?;
        let mut show = Show::new(Vec3::ZERO)?;
        let mut made = Vec::new();
        for round in 0..3 {
            for (i, target) in targets.iter().enumerate() {
                show.step(7)?;
                show.look(Vec3::new(i as f32 * 5. - 5., 4., 15.), Vec3::new(0., 0.5, 0.));
                let block = show.blocks[round * 3 + i];
                show.scene[block].transform.origin.y += 1.;
                show.scene[show.blocks[20]].material_override.as_ref().expect("it has one").edit(
                    |m: &mut Standard| {
                        m.albedo = Color::rgb(0.3 * i as f64, 0.5, 0.2 * round as f64);
                    },
                )?;
                if let Content::Assembly(pile) = &mut show.scene[show.pile].content {
                    pile.set(round * 30 + i * 7, None)?;
                }
                if i == 1 {
                    show.scene.remove(show.lamps.remove(round * 4));
                }
                show.view.target = Target::Texture(target.clone());
                painter.particles.follow(&show.world, show.tick);
                let Painter { gpu, particles, renderer, graph, .. } = &mut painter;
                renderer.record_with(gpu, graph, &show.scene, &show.view, particles)?;
                if !joined {
                    graph.submit(gpu)?.wait(gpu)?;
                    let texture = renderer.texture(gpu, target)?;
                    made.push(pixels(gpu, &texture)?);
                }
            }
            if joined {
                let Painter { gpu, renderer, graph, .. } = &mut painter;
                graph.submit(gpu)?.wait(gpu)?;
                for target in &targets {
                    let texture = renderer.texture(gpu, target)?;
                    made.push(pixels(gpu, &texture)?);
                }
            }
        }
        all.push(made);
    }
    for (i, (a, b)) in all[0].iter().zip(&all[1]).enumerate() {
        compare(&format!("joined-{i}"), a, b)?;
        assert_eq!(apart(a, b, 0), (0, 0), "picture {i}");
    }
    Ok(())
}

#[test]
fn it_looks_the_same_far_away() -> Result<()> {
    let quality = Quality { size: SIZE, samples: 4, shadow_size: 1024, ..Default::default() };
    let mut made = Vec::new();
    for home in [Vec3::ZERO, Vec3::new(51_200., 0., -51_200.)] {
        let mut painter = Painter::new(quality)?;
        let mut show = Show::new(home)?;
        show.view.shadow_anchor = [home.x, home.y, home.z].map(f64::from);
        painter.draw(&show)?;
        show.step(5)?;
        // Maps of moving things can wait for their turn.
        for _ in 0..4 {
            painter.draw(&show)?;
        }
        made.push(painter.draw(&show)?);
        for lamp in show.lamps.iter().step_by(2) {
            show.scene[*lamp].visible = false;
        }
        made.push(painter.draw(&show)?);
    }
    for i in 0..2 {
        compare(&format!("far-{i}"), &made[i], &made[i + 2])?;
        // A place has steps of 4 mm out there, which moves the edges of far figures.
        let (seen, clearly) = (apart(&made[i], &made[i + 2], 6).0, apart(&made[i], &made[i + 2], 40).0);
        assert!(seen < 1000 && clearly < 100, "{seen} pixels, {clearly} of them clearly");
    }
    Ok(())
}

/// A flat world and an interface, for a target of their own that the scene is put into first.
struct Front {
    sprites: SpriteRenderer,
    art: Art,
    flat: World,
    ui: Ui,
    fonts: Fonts,
    canvas: Canvas,
    pass: CanvasPass,
    tessellator: Tessellator,
    target: wgpu::Texture,
}
impl Front {
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    fn new(gpu: &Gpu, size: [u32; 2]) -> Result<Self> {
        let art = Art::default();
        let picture = sprite::Image::from_fn(32, 16, |x, y| {
            if (x / 4 + y / 4) % 2 == 0 { Color::html("#ffcc33") } else { Color::html("#cc3355") }
        });
        art.insert("hero.png", picture, Sheet::grid(16, 16).clip("run", 0..2, 8.))?;
        let mut flat = World::new();
        let camera = flat.spawn("camera");
        flat.with(camera, Transform2::default()).with(camera, Camera2::new(10.));
        for i in 0..6 {
            let hero = flat.spawn("hero");
            flat.with(hero, Transform2::at(Vec2::new(i as f32 * 2.4 - 6., 3.6)));
            flat.with(hero, Sprite::new("hero.png").layer(1));
        }
        let sign = flat.spawn("sign");
        flat.with(sign, Transform2::at(Vec2::new(0., 2.2))).with(sign, Text2::new("Lamps and letters", 0.8));
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let mut fonts = Fonts::new()?;
        Ok(Self {
            sprites: SpriteRenderer::new(gpu, Self::FORMAT)?,
            art,
            flat,
            ui: Ui::new(Faces::bundled(&mut fonts)?),
            fonts,
            canvas: Canvas::default(),
            pass: CanvasPass::new(gpu, Self::FORMAT, 1)?,
            tessellator: Tessellator::default(),
            target: agentengine::gpu::texture(&gpu.device, "window", extent, Self::FORMAT, 1, usage),
        })
    }
    fn record(&mut self, gpu: &Gpu, graph: &mut Graph, scene: &wgpu::TextureView, seconds: f64) -> Result<()> {
        let size = [self.target.width(), self.target.height()];
        let view = self.target.create_view(&Default::default());
        self.sprites.paste(gpu, graph, scene, size, &view);
        let shot = Shot::new(&self.flat, &self.art, size).time(seconds).over();
        self.sprites.draw(gpu, graph, &shot, &view)?;
        self.canvas.clear();
        let screen = Screen::new(size[0], size[1], seconds);
        self.ui.frame(&screen, &mut self.fonts, &mut self.canvas, |ui| {
            ui.anchor(Anchor::BottomLeft).width(420).id("menu").panel(|ui| {
                ui.heading("A hall");
                ui.label("100 lamps, 50 walkers");
                let _ = ui.primary().button("Resume");
            });
        })?;
        let geometry = self.tessellator.tessellate(&self.canvas, self.ui.view(), Some(&mut self.fonts))?;
        self.pass.prepare(gpu, size, &[Layer::new(geometry)], Some(&mut self.fonts), |_| None)?;
        let ops = wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store };
        let onto = wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, depth_slice: None, ops };
        self.pass.draw(&mut graph.render("ui", &[Some(onto)], None));
        Ok(())
    }
}

#[test]
fn nothing_compiles_after_loading() -> Result<()> {
    let quality = Quality { size: SIZE, samples: 4, shadow_size: 1024, ..Default::default() };
    // What a game knows while it loads: the shaders of its materials, but none of its scenes.
    let mut shaders = Shaders::default();
    let own = [Declaration::of::<Standard>(), Declaration::of::<Glass>(), Declaration::of::<GradientSky>()];
    shaders.load_many(std::path::Path::new("none"), &own)?;
    models::shaders(&mut shaders, "none")?;
    let mut clear = Show::new(Vec3::ZERO)?;
    clear.view.environment.background = Color::new(0., 0., 0., 0.);
    clear.view.environment.sky = None;
    for prepared in [false, true] {
        // Its own card, because the pipelines of all tests on one are counted together.
        let gpu = Arc::new(Gpu::headless()?);
        let mut painter = Painter::on(gpu.clone(), quality)?;
        let mut front = Front::new(&gpu, SIZE)?;
        painter.renderer.preload(&gpu, &shaders)?;
        if prepared {
            let scenes = vec![(&clear.scene, &clear.view)];
            painter.renderer.preload_with(&gpu, &[Preload { shaders: &shaders, quality, scenes }])?;
        }
        painter.renderer.finish_loading();
        painter.particles.finish_loading();
        let made = gpu.pipelines_made();
        let mut show = Show::new(Vec3::ZERO)?;
        for step in 0..5 {
            show.step(10)?;
            if step == 3 {
                show.view.environment = clear.view.environment.clone();
            }
            painter.particles.follow(&show.world, show.tick);
            let Painter { gpu, particles, renderer, graph, .. } = &mut painter;
            let drawn = renderer.record_with(gpu, graph, &show.scene, &show.view, particles);
            if step == 3 && !prepared {
                let fault = drawn.map(|_| ()).unwrap_err();
                assert!(fault.cause.contains("background alpha") && fault.fix.contains("preload_with"), "{fault}");
                break;
            }
            drawn?;
            front.record(gpu, graph, &renderer.output()?, show.tick as f64 / 60.)?;
            graph.submit(gpu)?.wait(gpu)?;
            assert_eq!(gpu.pipelines_made(), made, "step {step}");
            keep(&format!("all-{step}"), &pixels(gpu, &front.target)?)?;
        }
    }
    Ok(())
}
