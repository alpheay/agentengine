//! What a picture is made of: its surfaces, their light, the depth, how often each pixel was drawn. As pictures, as
//! numbers, and as a list of what is wrong with them.
//!
//! Nothing of it is there until somebody asks, and a build for players does not have it.
use super::findings::{Finding, Judge, LAYERS};
use super::measured::{Measured, Seen, vector};
use super::{Composed, Composer, Painter, Part, Pixels, Shot, caption, cut, seen};
use crate::closeup::Closeup;
use crate::game::Game;
use crate::host::{Host, known, size};
use crate::view::{Sight, circling, orbits};
use agentengine_canvas::{Align, Canvas};
use agentengine_core::sheet::Grid;
use agentengine_core::{Color, Fault, Result, Transform2D, Vec2, Vec3};
use agentengine_reflect::{Value, closest, json};
use agentengine_render::canvas::Layer;
use agentengine_render::{Asked, Passes, Target, Values, View, look};

/// One of the pictures that a picture is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pass {
    /// The picture itself.
    Beauty,
    /// The color of the surfaces without any light.
    Albedo,
    /// Where they face in the world: +X is red, +Y green and +Z blue. Bumps are in it.
    Normal,
    /// Black is a mirror, white is chalk.
    Roughness,
    /// White is metal.
    Metallic,
    /// All light that arrives, as on a white surface.
    Lighting,
    /// How much of the light from everywhere arrives.
    Occlusion,
    /// Near is white.
    Depth,
    /// How often each pixel was drawn.
    Overdraw,
    /// The triangles.
    Wireframe,
}

impl Pass {
    pub const ALL: [Self; 10] = [
        Self::Beauty,
        Self::Albedo,
        Self::Normal,
        Self::Roughness,
        Self::Metallic,
        Self::Lighting,
        Self::Occlusion,
        Self::Depth,
        Self::Overdraw,
        Self::Wireframe,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Beauty => "beauty",
            Self::Albedo => "albedo",
            Self::Normal => "normal",
            Self::Roughness => "roughness",
            Self::Metallic => "metallic",
            Self::Lighting => "lighting",
            Self::Occlusion => "occlusion",
            Self::Depth => "depth",
            Self::Overdraw => "overdraw",
            Self::Wireframe => "wireframe",
        }
    }
    pub fn parse(name: &str) -> Result<Self> {
        let names = || Self::ALL.into_iter().map(Self::name);
        Self::ALL
            .into_iter()
            .find(|pass| pass.name() == name)
            .ok_or_else(|| Fault::new(format!("there is no pass `{name}`")).fix(closest(name, names())))
    }
    /// Whether something can be wrong in it that is looked for.
    fn is_judged(self) -> bool {
        use Pass::*;
        matches!(self, Albedo | Normal | Roughness | Lighting | Depth | Overdraw)
    }
}

/// The passes of one picture.
pub struct Developed {
    /// One for each that was asked for. In a flat game only the first.
    pub pictures: Vec<Pixels>,
    /// What is wrong, the largest first.
    pub findings: Vec<Finding>,
    /// What the colors mean, and what is missing.
    pub notes: Vec<String>,
}

const FLAT: &str = "a flat game has no light, depth or normals, so there is only `beauty`";
/// Where nothing is.
const NOTHING: [f32; 3] = [0.05, 0.07, 0.14];
/// Lines, and where there are so many that no surface is left between them.
const WIRE: [[f32; 3]; 2] = [[0.85, 0.93, 1.], [0.95, 0.6, 0.25]];
/// What takes no light, in the passes that are about light.
const UNLIT: [f32; 3] = [0.2, 0.12, 0.3];
/// For 1 layer, 2 layers and so on.
const HEAT: [[f32; 3]; 8] = [
    [0.1, 0.2, 0.5],
    [0.1, 0.42, 0.75],
    [0.1, 0.62, 0.62],
    [0.2, 0.7, 0.3],
    [0.6, 0.78, 0.2],
    [0.95, 0.82, 0.18],
    [0.96, 0.55, 0.12],
    [0.9, 0.18, 0.15],
];

/// Light as a screen wants it.
pub(super) fn encoded(linear: f32) -> f32 {
    let v = linear.clamp(0., 1.);
    if v < 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}
/// Everything from 0.6 on gets less and less brighter, so that strong light still has a shape.
fn exposed(light: [f32; 3]) -> [f32; 3] {
    let most = light[0].max(light[1]).max(light[2]);
    let shown = if most <= 0.6 { most } else { 1. - 0.4 * (-(most - 0.6) / 0.4).exp() };
    light.map(|part| encoded(part * shown / most.max(1e-6)))
}

/// The colors of a pass, from its numbers.
struct Colors<'a> {
    values: &'a Values,
    /// The nearest and the farthest distance.
    span: [f32; 2],
}
impl<'a> Colors<'a> {
    fn new(values: &'a Values) -> Self {
        let there = || values.distance.iter().copied().filter(|d| d.is_finite());
        let span = [there().fold(f32::INFINITY, f32::min), there().fold(0., f32::max)];
        Self { values, span }
    }
    fn is_nothing(&self, i: usize) -> bool {
        // Glass in front of the sky has no depth, but it has a normal.
        self.values.distance[i].is_infinite() && self.values.normal[i] == [0.; 3]
    }
    fn is_unlit(&self, i: usize) -> bool {
        self.values.is[i] & look::UNLIT != 0
    }
    fn at(&self, pass: Pass, i: usize) -> [f32; 3] {
        let v = self.values;
        match pass {
            Pass::Overdraw => match v.layers[i] {
                0 => NOTHING,
                16.. => [1.; 3],
                count => HEAT[usize::from(count.min(8)) - 1],
            },
            _ if self.is_nothing(i) => NOTHING,
            Pass::Depth => {
                let ([near, far], here) = (self.span, v.distance[i]);
                let part = if here.is_finite() { (here / near).ln() / (far / near).ln().max(1e-6) } else { 1. };
                [1. - 0.92 * part; 3]
            }
            Pass::Wireframe => self.wire(i),
            Pass::Albedo => v.albedo[i].map(encoded),
            Pass::Normal => v.normal[i].map(|part| part * 0.5 + 0.5),
            _ if self.is_unlit(i) => UNLIT,
            Pass::Roughness => [v.surface[i][0]; 3],
            Pass::Metallic => [v.surface[i][1]; 3],
            Pass::Occlusion => [v.surface[i][2]; 3],
            Pass::Lighting => exposed(v.light[i]),
            Pass::Beauty => NOTHING,
        }
    }
    fn wire(&self, i: usize) -> [f32; 3] {
        let v = self.values;
        if self.is_line(i) {
            let width = v.size[0] as usize;
            let around = [i.wrapping_sub(width + 1), i.wrapping_sub(width), i.wrapping_sub(1), i + 1, i + width];
            return WIRE[usize::from(around.into_iter().all(|j| j < v.distance.len() && self.is_line(j)))];
        }
        let shade = 0.16 + 0.1 * vector(v.normal[i]).normalized().dot(Vec3::new(0.3, 0.8, 0.5).normalized()) as f32;
        [shade * 0.8, shade * 0.95, shade * 1.25]
    }
    /// The next pixel, to the right or below, belongs to another triangle.
    fn is_line(&self, i: usize) -> bool {
        let v = self.values;
        let width = v.size[0] as usize;
        // Glass over the sky has only a part of a normal, and what takes no light may have none.
        let way = |i: usize| Some(vector(v.normal[i])).filter(|normal| normal.length() > 0.05).map(Vec3::normalized);
        let normal = way(i);
        let next = [(i % width + 1 < width).then_some(i + 1), (i + width < v.distance.len()).then_some(i + width)];
        let near = |i: usize| 1. / v.distance[i];
        // Two meshes count their triangles alike, and so the places decide too.
        let is_other = |j: usize| {
            let (by, step, much) = (j - i, near(j) - near(i), 0.03 * near(i).max(near(j)));
            // One over the distance grows evenly along a plane, so a floor that is seen from the side has no step.
            let goes_on = |h: usize| h + by < v.distance.len() && (near(h + by) - near(h) - step).abs() <= much;
            let far = step.abs() > much && !i.checked_sub(by).is_some_and(goes_on) && !goes_on(j);
            let is_bent = || normal.zip(way(j)).is_some_and(|(a, b)| a.dot(b) < 0.7);
            v.triangles[i] != v.triangles[j] || far || is_bent()
        };
        next.into_iter().flatten().any(is_other)
    }
    fn picture(&self, pass: Pass) -> Pixels {
        let [width, height] = self.values.size;
        let bytes = |i: usize| {
            let [r, g, b] = self.at(pass, i).map(|part| (part.clamp(0., 1.) * 255.).round() as u8);
            [r, g, b, 255]
        };
        Pixels { width, height, rgba: (0..self.values.distance.len()).flat_map(bytes).collect() }
    }
    /// What nobody can know from looking at it.
    fn legend(&self, pass: Pass) -> Option<String> {
        let v = self.values;
        match pass {
            Pass::Depth if self.span[1] > 0. => {
                Some(format!("depth: white is {} m away, black {} m", metres(self.span[0]), metres(self.span[1])))
            }
            Pass::Overdraw => {
                let mean = v.layers.iter().map(|count| f64::from(*count)).sum::<f64>() / v.layers.len().max(1) as f64;
                let most = v.layers.iter().max().copied().unwrap_or_default();
                Some(format!(
                    "overdraw: blue is 1 layer, green 4, yellow 6, red {LAYERS}, white 16; {mean:.1} on average, \
                     {most} at most, without sky and particles"
                ))
            }
            Pass::Wireframe if (0..v.triangles.len()).any(|i| v.triangles[i] > 0 && self.wire(i) == WIRE[1]) => {
                Some("wireframe: orange is where triangles are smaller than two pixels".into())
            }
            Pass::Lighting if (0..v.is.len()).any(|i| self.is_unlit(i)) => Some("violet takes no light".into()),
            _ => None,
        }
    }
}
fn metres(distance: f32) -> String {
    if distance < 10. { format!("{distance:.1}") } else { format!("{distance:.0}") }
}

impl Painter {
    /// Draw a picture, and then what it is made of. Without `through` only the solid surfaces.
    fn measure(&mut self, kept: &Kept, asked: Asked) -> Result<Values> {
        let renderer = self.renderer.as_ref().ok_or_else(|| Fault::new("no picture was drawn"))?;
        let passes = self.passes.get_or_insert_with(Passes::default);
        let mut values = passes.take(&self.gpu, renderer, &kept.view, asked)?;
        if let Some((corner, size)) = kept.keep {
            values.cut(corner, size);
        }
        Ok(values)
    }

    /// The same picture with something drawn over it.
    fn over(&mut self, image: &Pixels, canvas: &Canvas, place: Transform2D, composer: &mut Composer) -> Result<Pixels> {
        let size = [image.width, image.height];
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let usage =
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let texture = agentengine_gpu::texture(&self.gpu.device, "pass", extent, super::OUTPUT, 1, usage);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None };
        self.gpu.queue.write_texture(texture.as_image_copy(), &image.rgba, layout, extent);
        let fonts = composer.fonts()?;
        let shown = self.tessellator.tessellate(canvas, place, Some(fonts))?;
        self.pass.prepare(&self.gpu, size, &[Layer::new(shown)], Some(fonts), |_| None)?;
        {
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let attachment = wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            };
            self.pass.draw_layer(&mut self.graph.render("canvas", &[Some(attachment)], None), 0);
        }
        self.graph.submit(&self.gpu)?;
        let rgba = self.gpu.arrived(self.gpu.bring(&texture)?)?;
        Ok(Pixels { width: size[0], height: size[1], rgba })
    }
}

/// What has to be known of a picture after it was drawn.
struct Kept {
    view: View,
    seen: Seen,
    /// The marks over the scene, without the interface and what the game draws.
    marks: Canvas,
    place: Transform2D,
    /// Where the caption goes, and how large it is.
    caption: (Vec2, f32),
    size: [u32; 2],
    /// More was drawn, and this is where the picture begins in it.
    keep: Option<([u32; 2], [u32; 2])>,
}
impl Kept {
    fn of(picture: &Composed) -> Option<Self> {
        let (eye, lit) = (picture.eye?, picture.lit.as_ref()?);
        let view = View { projection: picture.projection(&eye), ..seen(&eye, lit, picture.time, Target::Window) };
        let marks = cut(&mut picture.canvas.clone(), picture.own);
        let seen = Seen::of(picture)?;
        let (corner, size) = (seen.whole.map_or([0; 2], |(_, corner)| corner), picture.kept());
        let unit = (f64::from(size[1]) / 720.).clamp(0.6, 3.) as f32;
        let at = Vec2::new(corner[0] as f32 + 10. * unit, (corner[1] + size[1]) as f32 - 10. * unit);
        let mut place = picture.place;
        if let Some(([x, y], _)) = picture.keep {
            place.origin -= Vec2::new(x as f32, y as f32);
        }
        Some(Self { view, seen, marks, place, caption: (at, 15. * unit.max(1.)), size, keep: picture.keep })
    }
}

impl<G: Game> Host<G> {
    /// The numbers behind the solid surfaces of a picture: what they are made of, the light on them, how far away they
    /// are, and which entity each pixel belongs to. For whoever measures instead of looking.
    ///
    /// ```ignore
    /// let seen = host.values(&Shot::new([640, 360]), Asked { light: true, surface: true, ..Asked::default() })?;
    /// let bright = seen.values.light.iter().map(|light| light[1]).fold(0., f32::max);
    /// ```
    pub fn values(&mut self, shot: &Shot, asked: Asked) -> Result<Measured> {
        let picture = self.compose(shot)?;
        let kept = Kept::of(&picture).ok_or_else(|| Fault::new(FLAT))?;
        self.paint(picture)?;
        let values = self.painter()?.measure(&kept, Asked { through: false, ..asked })?;
        Ok(Measured::new(values, &kept.seen, &self.composer.stage))
    }

    /// One picture as each of `passes`, and what is wrong in them. The caption of the shot stands before their names.
    pub fn passes(&mut self, shot: &Shot, passes: &[Pass]) -> Result<Developed> {
        if let Sight::Alone(what) = &shot.sight {
            return Err(super::only_drawn(what).fix("put it into a scene, and take `--pass` with `--around` it there"));
        }
        let mut picture = self.compose(&Shot { caption: String::new(), ..shot.clone() })?;
        self.tell(std::mem::take(&mut picture.faults));
        let named = |pass: Pass| match (shot.caption.as_str(), pass) {
            (name, Pass::Beauty) => name.to_owned(),
            ("", pass) => pass.name().to_owned(),
            (name, pass) => format!("{name} {}", pass.name()),
        };
        let Some(kept) = Kept::of(&picture) else {
            if !passes.contains(&Pass::Beauty) {
                return Err(Fault::new(FLAT).fix("take a plain `shot`"));
            }
            let pictures = vec![self.take(shot)?];
            let notes = if passes.len() > 1 { vec![FLAT.into()] } else { Vec::new() };
            return Ok(Developed { pictures, findings: Vec::new(), notes });
        };
        let beauty = self.develop(picture)?;
        let has = |pass| passes.contains(&pass);
        let mut values = Values::default();
        if passes.iter().any(|pass| *pass != Pass::Beauty) {
            let asked = Asked {
                surface: true,
                light: has(Pass::Lighting),
                layers: has(Pass::Overdraw),
                triangles: has(Pass::Wireframe),
                through: true,
            };
            values = self.painter()?.measure(&kept, asked)?;
        }
        let mut findings = Vec::new();
        if passes.iter().any(|pass| pass.is_judged()) {
            let asked = Asked { surface: true, light: has(Pass::Lighting), ..Asked::default() };
            let mut solid = self.painter()?.measure(&kept, asked)?;
            solid.layers.clone_from(&values.layers);
            let measured = Measured::new(solid, &kept.seen, &self.composer.stage);
            if let Some(world) = self.session.world() {
                let (stage, places, weight) = (&self.composer.stage, &self.session.places, shot.weight);
                findings = Judge { measured: &measured, stage, world, places, weight, shown: &beauty }.all(passes);
            }
        }
        let colors = Colors::new(&values);
        let mut notes: Vec<String> = passes.iter().filter_map(|pass| colors.legend(*pass)).collect();
        if !values.silent.is_empty() {
            let names: Vec<_> = values.silent.iter().map(|name| format!("{name}.wgsl")).collect();
            notes.push(format!(
                "{} does not end in `surface_exit` or changes its color, so it is only in depth, overdraw and wireframe",
                names.join(", ")
            ));
        }
        let mut pictures = Vec::new();
        for pass in passes {
            let is_wire = *pass == Pass::Wireframe && values.triangles.is_empty();
            if is_wire {
                notes.push("wireframe: this graphics card does not number its triangles".into());
            }
            let image = match pass {
                Pass::Beauty => beauty.clone(),
                _ if is_wire => colors.picture(Pass::Beauty),
                _ => colors.picture(*pass),
            };
            let mut canvas = kept.marks.clone();
            if *pass == Pass::Beauty {
                // It has them.
                let all = canvas.commands.len();
                canvas = cut(&mut canvas, all);
            }
            let (name, (at, size)) = (named(*pass), kept.caption);
            if !name.is_empty() && (passes.len() > 1 || !shot.caption.is_empty()) {
                caption(&mut canvas, self.composer.fonts()?, &name, at, size, Color::WHITE, Align::Left);
            }
            let (painter, composer) = self.studio()?;
            pictures.push(painter.over(&image, &canvas, kept.place, composer)?);
        }
        debug_assert!(pictures.iter().all(|one| [one.width, one.height] == kept.size));
        Ok(Developed { pictures, findings, notes })
    }

    /// Only the part of a picture that is wanted, in a picture of the size `cell`.
    fn in_cell(&mut self, shot: Shot, closeup: &Closeup, cell: [u32; 2]) -> Result<Shot> {
        if *closeup == Closeup::default() {
            return Ok(Shot { size: cell, ..shot });
        }
        let shot = self.close_up(Shot { size: self.size, ..shot }, closeup)?;
        let part = shot.part.map(|part| {
            let share = |of: f64, i: usize| f64::from(cell[i]) / of.max(1.);
            // All of the part, but never less than fills the cell: pictures of one sheet are equally large.
            let part_of = |i: usize| share(f64::from(part.size[i]), i);
            let whole_of = |i: usize| share(f64::from(shot.size[i]) * part.zoom, i);
            let by = part_of(0).min(part_of(1)).max(whole_of(0)).max(whole_of(1));
            let zoom = part.zoom * by;
            let whole = Part { zoom, ..part }.whole(shot.size);
            let corner = |i: usize| {
                let middle = (f64::from(part.corner[i]) + f64::from(part.size[i]) * 0.5) * by;
                ((middle - f64::from(cell[i]) * 0.5).max(0.) as u32).min(whole[i].saturating_sub(cell[i]))
            };
            Part { corner: [corner(0), corner(1)], size: cell, zoom }
        });
        Ok(Shot { part, ..shot })
    }

    /// Writes one picture with all passes of all views, and tells what is wrong in them.
    pub(crate) fn passes_verb(&mut self, args: &Value) -> Result<Value> {
        const NAMES: [&str; 9] = ["file", "views", "view", "passes", "overlays", "around", "crop", "zoom", "size"];
        if !args["fine"].is_null() {
            return Err(Fault::new("only a `shot` of the picture itself has `--fine`").fix("take that one alone"));
        }
        known(args, "passes", &NAMES)?;
        let file = args["file"].as_str().ok_or_else(|| Fault::new("`passes` needs a `file` to write"))?;
        let texts = |key: &str| -> Vec<String> {
            args[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
        };
        let named = texts("passes");
        let passes: Vec<Pass> = match named.is_empty() || named.iter().any(|name| name == "all") {
            true => Pass::ALL.to_vec(),
            false => named.iter().map(|name| Pass::parse(name)).collect::<Result<_>>()?,
        };
        let around = args["around"].as_str().map(str::to_owned);
        let crop = args["crop"].as_array().map(|sides| sides.iter().filter_map(Value::as_f64).collect::<Vec<_>>());
        let crop =
            crop.map(|sides| <[f64; 4]>::try_from(sides).map_err(|_| Fault::new("`crop` is a list of four numbers")));
        let closeup = Closeup { around, crop: crop.transpose()?, zoom: args["zoom"].as_f64() };
        let around = closeup.around.as_deref();
        let views: Vec<String> = texts("views").iter().flat_map(|name| orbits(&circling(name, around))).collect();
        let count = views.len().max(1) * passes.len();
        // Several of them are as large as that at most.
        let asked = size(args)?.unwrap_or(self.size);
        let shape = asked.map(f64::from);
        let Grid { columns, cell } = match views.len() > 1 && passes.len() > 1 {
            true => Grid::in_columns(passes.len(), count, shape, 1., 0, 0),
            false => Grid::new(count, shape, 1., 0, 0),
        };
        let overlays = texts("overlays");
        let take = |host: &mut Self, name: &str, sight: Sight| {
            let caption = if views.len() > 1 { name.to_owned() } else { String::new() };
            let shot = Shot { sight, caption, overlays: overlays.clone(), ..Shot::new(asked) };
            // The camera of an orbit goes around the entity already, so it is not cut out.
            let is_there = |who: &String| name.starts_with(&format!("orbit:{who}@"));
            let around = closeup.around.clone().filter(|who| !is_there(who));
            let closeup = Closeup { around, ..closeup.clone() };
            let shot = match count {
                1 => host.close_up(shot, &closeup)?,
                _ => host.in_cell(shot, &closeup, cell)?,
            };
            host.passes(&shot, &passes)
        };
        self.framed = None;
        let mut all = if views.is_empty() {
            let sight = Sight::parse_optional(&args["view"], self.session.world())?;
            vec![(0, take(self, "", sight)?)]
        } else {
            self.each_view(views.iter().enumerate(), take)?
        };
        all.sort_by_key(|(i, _)| *i);
        let several = views.len() > 1;
        let mut findings: Vec<(Finding, &str)> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut pictures = Vec::new();
        for (i, one) in all {
            let view = views.get(i).map_or("", String::as_str);
            pictures.extend(one.pictures);
            for finding in one.findings {
                match findings.iter_mut().find(|(old, _)| old.is_like(&finding)) {
                    Some(old) if old.0.share >= finding.share => {}
                    Some(old) => *old = (finding, view),
                    None => findings.push((finding, view)),
                }
            }
            for note in one.notes {
                // Each view has its own distances.
                let note = if several && note.starts_with("depth") { format!("{view} {note}") } else { note };
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
        // A flat game has only one of them.
        let columns = if pictures.len() < count { 1 } else { columns };
        crate::picture::encode_small(&Pixels::contact_sheet(&pictures, columns as u32)?, std::path::Path::new(file))?;
        let mut lines: Vec<String> = Vec::new();
        for (finding, view) in &findings {
            lines.push(if several { format!("{finding} (in `{view}`)") } else { finding.to_string() });
        }
        let is_flat = notes.iter().any(|note| note == FLAT);
        let good = passes.iter().filter(|pass| pass.is_judged() && findings.iter().all(|(one, _)| one.pass != **pass));
        let good: Vec<&str> = good.map(|pass| pass.name()).collect();
        if !good.is_empty() && !is_flat {
            lines.push(format!("nothing wrong was found in {}", good.join(", ")));
        }
        lines.extend(notes);
        let findings: Vec<Value> = findings
            .iter()
            .map(|(one, view)| {
                json!({"pass": one.pass.name(), "entity": one.entity, "others": one.others, "share": one.share,
                    "what": one.what, "fix": one.fix, "view": view})
            })
            .collect();
        let mut told = json!({"text": lines.join("\n"), "findings": findings});
        if let Some(framed) = self.framed.take() {
            told["frame"] = framed;
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests;
