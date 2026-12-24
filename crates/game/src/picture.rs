//! From a session to a picture. The first half needs no graphics card, the second is all of it.
use crate::effects::{Effects, Spray};
use crate::figures;
use crate::frame::{self, Frame, Marks, fonts};
use crate::game::{Game, Mouse};
use crate::library::Library;
use crate::look::{Camera, Hidden, Light, Sky};
use crate::menu::{Menu, append};
use crate::plane;
use crate::session::{Live, Session};
use crate::sky::{Lit, Weather};
use crate::sound::Ear;
use crate::stage::{Stage, around, has_scene};
use crate::view::{self, Eye, Sight};
use agentengine_canvas::{Align, Canvas, Draw, Fonts, Image, StyleBox, Tessellator};
use agentengine_core::{Aabb, Color, Fault, Rect2, Result, Transform2D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_particles::FlatEye;
use agentengine_render::canvas::{CanvasPass, Layer};
use agentengine_render::{Quality, Renderer, Scene, Target, Texture, View};
use agentengine_sprite::{self as sprite, SpriteRenderer, View2};
use agentengine_world::{Entity, Transform2, World};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

/// The format of every picture of the renderer.
const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// What to show, and how large.
#[derive(Clone, Debug)]
pub struct Shot {
    pub size: [u32; 2],
    pub sight: Sight,
    pub overlays: Vec<String>,
    /// Between the tick before, 0, and the last one, 1.
    pub weight: f64,
    /// See [`Frame::motion`].
    pub motion: Vec2,
    /// Equal states give equal pictures, whatever was drawn before.
    pub exact: bool,
    /// Written into a corner.
    pub caption: String,
    /// In the middle, over everything: why the game stands still.
    pub notice: String,
}

impl Shot {
    pub fn new(size: [u32; 2]) -> Self {
        Self {
            size,
            sight: Sight::Game,
            overlays: Vec::new(),
            weight: 1.,
            motion: Vec2::ZERO,
            exact: true,
            caption: String::new(),
            notice: String::new(),
        }
    }
}

/// The overlays of this crate. A game can have more, see [`Frame::overlay`].
pub const OVERLAYS: [&str; 8] = ["names", "bounds", "axes", "physics", "nav", "bones", "lights", "grid"];
/// What a person sees with F3, one after the other.
pub const STAGES: [&[&str]; 2] = [&["names", "bounds"], &["physics", "nav", "bones", "lights"]];

/// Everything that makes a picture, before the graphics card.
pub struct Composed {
    pub size: [u32; 2],
    /// Where the scene is seen from. `None` for a flat game.
    pub eye: Option<Eye>,
    pub lit: Option<Lit>,
    pub background: Color,
    pub time: f64,
    /// What the game has drawn, then the marks, the overlays and the caption.
    pub canvas: Canvas,
    /// How many commands of the canvas are the game's.
    pub own: usize,
    /// From the canvas to pixels.
    pub place: Transform2D,
    /// How a flat world lies on the canvas.
    pub flat: Option<crate::Flat>,
    /// From where the sprites are seen. `None` without any.
    pub look: Option<View2>,
    pub overlay: sprite::Overlay,
    pub weight: f64,
    /// How many commands of the canvas belong to a flat world, which particles are in front of.
    pub split: usize,
    pub images: BTreeSet<String>,
    pub faults: Vec<Fault>,
}

impl Composed {
    /// The flat world as the sprite renderer and its questions take it.
    pub fn plane<'a>(&self, live: Live<'a>, art: &'a sprite::Art) -> Option<sprite::Shot<'a>> {
        let (look, world) = (self.look?, live.world?);
        let shot = sprite::Shot::new(world, art, self.size).view(look).between(live.past, self.weight);
        let shot = shot.time(self.time).overlay(self.overlay);
        Some(if self.eye.is_some() { shot.over() } else { shot })
    }
    /// From where it is heard.
    pub fn ear(&self) -> Ear {
        match (&self.eye, self.flat_eye()) {
            (Some(eye), _) => Ear::Space(eye.place),
            (None, Some(eye)) => Ear::Flat { center: eye.center, height: eye.height },
            (None, None) => Ear::Nowhere,
        }
    }
    fn flat_eye(&self) -> Option<FlatEye> {
        match self.look.map(|look| look.drawn()) {
            Some(look) => Some(FlatEye {
                center: look.center,
                height: look.size[1] as f32 / look.scale,
                degrees: look.degrees,
                size: look.size,
            }),
            None if self.eye.is_some() => None,
            None => self.flat.map(|flat| plane::flat_eye(&flat, self.place, self.size)),
        }
    }
}

/// Does all of the work that needs no graphics card.
pub struct Composer {
    pub library: Library,
    pub stage: Stage,
    fonts: Option<Fonts>,
    weather: Weather,
}

fn on(mut look: View2, background: Color) -> View2 {
    look.background = background;
    look
}

/// The camera with the highest priority.
pub fn camera(world: &World, places: &crate::places::Places, weight: f64) -> Option<Eye> {
    let mut best: Option<(Entity, Camera)> = None;
    for (entity, camera) in world.all::<Camera>() {
        if best.is_none_or(|(_, b)| camera.priority > b.priority) && !world.has::<Hidden>(entity) {
            best = Some((entity, *camera));
        }
    }
    best.map(|(entity, lens)| Eye { place: places.global(world, entity, weight), lens })
}

impl Composer {
    pub fn new(library: Library) -> Self {
        Self { library, stage: Stage::default(), fonts: None, weather: Weather::default() }
    }

    /// Reading the fonts takes a few milliseconds, which a game without a picture does not spend.
    pub fn fonts(&mut self) -> Result<&mut Fonts> {
        if self.fonts.is_none() {
            let mut fonts = Fonts::new()?;
            for (bytes, wanted) in [
                (include_bytes!("../../canvas/fonts/inter.ttf").as_slice(), fonts::TEXT),
                (include_bytes!("../../canvas/fonts/space-grotesk.ttf").as_slice(), fonts::TITLE),
            ] {
                let font = fonts.add(Arc::from(bytes), 0)?;
                debug_assert_eq!(font, wanted);
            }
            self.fonts = Some(fonts);
        }
        self.fonts.as_mut().ok_or_else(|| Fault::new("no fonts"))
    }

    /// `menu` is the interface over the picture, if it belongs there, and the size that it was described for.
    pub fn compose<G: Game>(
        &mut self,
        session: &Session<G>,
        shot: &Shot,
        menu: Option<(&Menu, [u32; 2])>,
    ) -> Result<Composed> {
        let size = shot.size;
        let world = session.world();
        let scene = world.filter(|world| has_scene(world));
        let scale = frame::scale(size, session.settings.canvas.into());
        let extent = Vec2::new((f64::from(size[0]) / scale) as f32, (f64::from(size[1]) / scale) as f32);
        let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
        if let Some(world) = world {
            self.library.prepare(world);
        }
        if let Some(world) = scene {
            let shown = figures::shown(world, &self.library, &session.poses, shot.weight);
            self.stage.sync(world, &session.places, shot.weight, &shown, &self.library, shot.exact);
        }
        let art = self.library.art();
        let mut look = world.filter(|world| plane::has_plane(world)).map(|world| {
            let look = sprite::Shot::new(world, &art, size).between(&session.past, shot.weight).look();
            let own = world.all::<sprite::Camera2>().any(|(_, camera)| camera.active);
            if own { look } else { on(look, session.settings.background) }
        });
        let sky = scene.and_then(|world| world.first::<Sky>()).map_or_else(Sky::default, |(_, sky)| *sky);
        let tick = session.tick.seconds() - (1. - shot.weight) * agentengine_core::Tick::DT;
        self.fonts()?;
        let Some(fonts) = &mut self.fonts else { return Err(Fault::new("no fonts")) };
        let game = &session.state.game;
        let now = game.view().unwrap_or_default();
        let mut view = view::View::between(session.view.as_ref().unwrap_or(&now), &now, shot.weight);
        if game.mouse() == Mouse::Captured {
            view = view.followed(shot.motion);
        }
        let mut frame = Frame {
            canvas: Canvas::default(),
            size: extent,
            tick: session.tick,
            time: tick.max(0.),
            weight: shot.weight,
            view,
            motion: shot.motion,
            eye: scene.and_then(|world| camera(world, &session.places, shot.weight)),
            sky,
            background: session.settings.background,
            marks: session.marks.clone(),
            overlays: &shot.overlays,
            world,
            places: &session.places,
            before: session.previous.as_ref().map(|game| game as &dyn std::any::Any),
            images: Vec::new(),
            flat: look.map(|look| plane::on_canvas(&look, scale)),
            split: 0,
            fonts: std::cell::RefCell::new(fonts),
        };
        crate::crash::guard(|| session.state.game.draw(&mut frame))
            .map_err(|fault| Fault { cause: format!("{} while it drew", fault.cause), ..fault })?;
        let Frame { mut canvas, eye, mut sky, background, mut marks, images, mut flat, mut split, .. } = frame;
        let known = || session.settings.overlays.iter().map(String::as_str).chain(OVERLAYS).chain(plane::OVERLAYS);
        if let Some(name) = shot.overlays.iter().find(|name| !known().any(|own| own == *name)) {
            return Err(
                Fault::new(format!("there is no overlay `{name}`")).fix(agentengine_reflect::closest(name, known()))
            );
        }
        let mut faults = self.library.take_faults();
        faults.append(&mut self.stage.faults);

        let mut place =
            Transform2D { x: Vec2::new(scale as f32, 0.), y: Vec2::new(0., scale as f32), origin: Vec2::ZERO };
        let bounds = self.stage.bounds();
        // Another view of the flat world, or of the scene without it.
        let flat_sight = match (&shot.sight, world, look) {
            (_, _, None) | (_, None, _) | (Sight::Game, ..) => None,
            (Sight::Entity(name), Some(world), Some(old)) => {
                let entity = world.find(name).filter(|entity| scene.is_none() || plane::is_flat(world, *entity));
                entity.map(|entity| on(plane::near(world, &art, size, entity), old.background))
            }
            (Sight::All, Some(world), Some(old)) if scene.is_none() => {
                Some(on(plane::whole(world, &art, size), old.background))
            }
            (Sight::Flat { center, height }, _, Some(old)) => {
                Some(on(View2::new(*center, *height, size), old.background))
            }
            _ => None,
        };
        if shot.sight != Sight::Game && look.is_some() {
            canvas.clear();
            split = 0;
            look = flat_sight;
            flat = look.map(|look| plane::on_canvas(&look, scale));
        }
        let scene = scene.filter(|_| flat_sight.is_none());
        let eye = match (scene, &shot.sight) {
            (None, Sight::Game) => None,
            (None, _) if look.is_some() => None,
            (None, Sight::Entity(name)) => {
                // Nearer to the place of the entity on the canvas.
                let at = world.and_then(|w| w.get::<Transform2>(w.find(name)?)).map(|t| t.position);
                let (Some(at), Some(flat)) = (at, flat) else {
                    return Err(Fault::new(format!("`{name}` has no place in this flat picture"))
                        .fix("give it a `Transform2` and draw with `frame.flat`, or leave out the view"));
                };
                let nearer = 3.;
                let middle = Vec2::new(size[0] as f32, size[1] as f32) * 0.5;
                place = Transform2D { x: place.x * nearer, y: place.y * nearer, origin: Vec2::ZERO };
                place.origin = middle - place * flat.to_canvas(at);
                None
            }
            (None, _) => {
                return Err(Fault::new("this game is flat and has nothing to look at from there")
                    .fix("leave out the view, or name an entity"));
            }
            (Some(world), sight) => {
                let whole = bounds.unwrap_or(Aabb::new(Vec3::splat(-1.), Vec3::splat(2.)));
                if *sight != Sight::Game {
                    canvas.clear();
                }
                Some(match sight {
                    Sight::Game => eye.unwrap_or_else(|| view::fit(whole, view::SIDES[0].1, aspect)),
                    Sight::Side(direction) => view::fit(whole, *direction, aspect),
                    Sight::All => view::fit(whole, view::SIDES[0].1, aspect),
                    Sight::Flat { .. } => {
                        return Err(Fault::new("this game has no flat world")
                            .fix(r#"look from a place: {"eye": [0, 3, 8], "target": [0, 1, 0]}"#));
                    }
                    Sight::Alone(what) => return Err(only_drawn(what)),
                    Sight::Free { eye, target, fov } => Eye::looking(*eye, *target, Camera::fov(*fov)),
                    Sight::Entity(name) => self.near(session, world, name, aspect, shot.weight)?,
                })
            }
        };
        if let Some(world) = world {
            self.overlay(world, session, shot, eye.is_some(), look.is_none() && flat.is_some(), &mut marks);
        }
        let back = place.affine_inverse();
        if let Some((menu, laid_out)) = menu.filter(|(menu, _)| !menu.canvas.commands.is_empty()) {
            let pixels = menu.scale * (f64::from(size[1]) / f64::from(laid_out[1].max(1))) as f32;
            let view = Transform2D { x: Vec2::new(pixels, 0.), y: Vec2::new(0., pixels), origin: Vec2::ZERO };
            append(&mut canvas, &menu.canvas, back * view, pixels);
        }
        let own = canvas.commands.len();
        // From here on in pixels, so that it is as clear in a small picture.
        canvas.clip(None);
        canvas.draw_set_transform_matrix(back);
        canvas.text_options.oversampling = 1.;
        let pixels = Vec2::new(size[0] as f32, size[1] as f32);
        let unit = (f64::from(size[1]) / 720.).clamp(0.6, 3.) as f32;
        let project = |at: Vec3| match (&eye, flat) {
            (Some(eye), _) => eye.project(at, pixels),
            _ if look.is_some() => look.map(|look| look.to_screen(Vec2::new(at.x, at.y))),
            (None, Some(flat)) => Some(place * flat.to_canvas(Vec2::new(at.x, at.y))),
            _ => Some(place * Vec2::new(at.x, at.y)),
        };
        for (from, to, color) in &marks.lines {
            let line = match &eye {
                Some(eye) => eye.project_line(*from, *to, pixels),
                None => project(*from).zip(project(*to)),
            };
            if let Some((from, to)) = line {
                canvas.draw_line(from, to, *color, 1.6 * unit, true);
            }
        }
        let fonts = self.fonts()?;
        for (at, text, color) in &marks.labels {
            if let Some(at) = project(*at) {
                caption(&mut canvas, fonts, text, at, 13. * unit, *color, Align::Center);
            }
        }
        if !shot.caption.is_empty() {
            let at = Vec2::new(10. * unit, pixels.y - 10. * unit);
            // The cells of a sheet are small, and their names have to be read all the same.
            caption(&mut canvas, fonts, &shot.caption, at, 15. * unit.max(1.), Color::WHITE, Align::Left);
        }
        if !shot.notice.is_empty() {
            notice(&mut canvas, &shot.notice, pixels, unit);
        }
        // The fog is made for the player, who is not as far away as somebody who sees all.
        if matches!(shot.sight, Sight::Side(_) | Sight::All) {
            sky.fog = None;
        }
        let lit = eye.as_ref().map(|eye| self.weather.light(&sky, eye, bounds, session.settings.fine));
        if let Some(lit) = &lit {
            let [radius, strength] = lit.contact;
            self.stage.contact(radius, strength);
        }
        let drawn = canvas.commands.iter().filter_map(|command| match command {
            Draw::Image { image, .. } => Some(image.path.to_string()),
            _ => None,
        });
        let images = images.into_iter().chain(drawn).collect();
        Ok(Composed {
            size,
            eye,
            lit,
            background,
            time: tick,
            canvas,
            own,
            place,
            flat,
            look,
            overlay: plane::overlay(&shot.overlays),
            weight: shot.weight,
            split,
            images,
            faults,
        })
    }

    /// Through the camera of an entity, or at it with some of what is around.
    fn near<G: Game>(&self, session: &Session<G>, world: &World, name: &str, aspect: f64, weight: f64) -> Result<Eye> {
        let entity = world.find(name).ok_or_else(|| Fault::new(format!("there is no entity `{name}`")))?;
        let place = session.places.global(world, entity, weight);
        if let Some(lens) = world.get::<Camera>(entity) {
            return Ok(Eye { place, lens: *lens });
        }
        let below = |mut one: Entity| loop {
            if one == entity {
                return true;
            }
            match world.parent(one) {
                Some(parent) => one = parent,
                None => return false,
            }
        };
        let own = self.stage.items.iter().filter(|item| below(item.entity)).map(|item| item.around());
        let bounds = own.reduce(Aabb::merge).unwrap_or(Aabb::new(place.origin - Vec3::splat(0.5), Vec3::ONE));
        Ok(view::fit(bounds.grow(bounds.size.length() * 0.3), view::SIDES[0].1, aspect))
    }

    fn overlay<G: Game>(
        &self,
        world: &World,
        session: &Session<G>,
        shot: &Shot,
        space: bool,
        drawn_by_hand: bool,
        marks: &mut Marks,
    ) {
        let has = |name: &str| shot.overlays.iter().any(|own| own == name);
        let (names, axes, bounds) = (has("names"), has("axes"), has("bounds"));
        for name in &shot.overlays {
            // The parts of the state, and theirs: a game can keep its physics with other things.
            let mut line = |from: Vec3, to: Vec3, color: Color| marks.line(from, to, color);
            session.state.game.each_part(&mut |part| {
                part.item.overlay_lines(name, &mut line);
                part.item.each_part(&mut |part| part.item.overlay_lines(name, &mut line));
            });
        }
        if has("nav") {
            // The ground has drawn itself, as a part of the state.
            let ways = agentengine_nav::Overlay::walkers(world);
            let ways = if space { ways } else { ways.flat() };
            ways.lines.iter().for_each(|line| marks.line(line.from, line.to, line.color));
            ways.labels.into_iter().for_each(|label| marks.label(label.at, label.text, label.color));
        }
        let soft = Color::rgb(1., 0.82, 0.35);
        if !space {
            for (entity, _) in world.all::<Transform2>().filter(|_| drawn_by_hand) {
                let place = session.places.flat(world, entity, shot.weight);
                let at = Vec3::new(place.position.x, place.position.y, 0.);
                if names {
                    marks.label(at, world.label(entity), Color::WHITE);
                }
            }
            return;
        }
        for item in &self.stage.items {
            if names {
                let around = item.around();
                let top = around.get_center() + Vec3::new(0., around.size.y * 0.5, 0.);
                marks.label(top, world.label(item.entity), Color::WHITE);
            }
            if bounds {
                marks.cuboid(item.place, item.bounds.position, item.bounds.end(), soft);
            }
            if axes {
                let half = around(item.place, item.bounds).size.length() * 0.5;
                marks.axes(item.place, (half * 0.8).clamp(0.2, 3.));
            }
        }
        if axes {
            marks.axes(agentengine_core::Transform3D::IDENTITY, 1.);
        }
        if has("bones") {
            let library = self.library.figures();
            for (entity, _) in world.all::<agentengine_animation::Animator>() {
                if let Some(bones) = agentengine_animation::overlay(world, &library, entity, names) {
                    bones.lines.iter().for_each(|(from, to, color)| marks.line(*from, *to, *color));
                    bones.labels.into_iter().for_each(|(at, text, color)| marks.label(at, text, color));
                }
            }
        }
        if has("lights") {
            for (entity, light) in world.all::<Light>() {
                marks.lamp(session.places.global(world, entity, shot.weight), light);
                if names {
                    marks.label(world.global(entity).origin, world.label(entity), light.color);
                }
            }
        }
        if has("grid") {
            let center = self.stage.bounds().map_or(Vec3::ZERO, |all| all.get_center());
            marks.grid(center);
        }
    }
}

/// Of a thing without the game around it there is a picture, and nothing else.
pub fn only_drawn(what: &crate::alone::Alone) -> Fault {
    Fault::new(format!("`{what}` can only be drawn")).fix(format!("use `shot` or `sheet`, such as `sheet {what}`"))
}

/// A text on a dark ground that can be read on everything. `at` is the lower middle or the lower left.
fn caption(canvas: &mut Canvas, fonts: &mut Fonts, text: &str, at: Vec2, size: f32, color: Color, align: Align) {
    let size = size.round().max(6.);
    let width = fonts.get_string_size(fonts::TEXT, text, Align::Left, -1., size as u16).map_or(0., |s| s.x) + size;
    let left = if align == Align::Center { at.x - width * 0.5 } else { at.x };
    let rect = Rect2 { position: Vec2::new(left, at.y - size * 1.5), size: Vec2::new(width, size * 1.5) };
    let style = StyleBox {
        fill: Color::new(0.05, 0.06, 0.08, 0.72),
        radius: [size * 0.3; 4],
        corner_detail: 4,
        ..Default::default()
    };
    canvas.draw_style_box(&style, rect);
    let base = Vec2::new(left + size * 0.5, at.y - size * 0.42);
    canvas.draw_string(fonts::TEXT, base, text, Align::Left, -1., size as u16, color);
}

/// Several lines on a dark ground.
fn notice(canvas: &mut Canvas, text: &str, pixels: Vec2, unit: f32) {
    let size = (17. * unit).round().max(6.);
    let width = (pixels.x * 0.8).min(1000. * unit);
    // Long lines are broken, which makes about this many.
    let lines: f32 = text.lines().map(|line| (line.chars().count() as f32 * size * 0.55 / width).ceil().max(1.)).sum();
    let height = (lines * size * 1.3 + size * 2.).min(pixels.y);
    let rect = Rect2 {
        position: Vec2::new((pixels.x - width) * 0.5 - size, (pixels.y - height) * 0.5),
        size: Vec2::new(width + size * 2., height),
    };
    let style = StyleBox { fill: Color::new(0.05, 0.06, 0.08, 0.88), radius: [size * 0.5; 4], ..Default::default() };
    canvas.draw_style_box(&style, rect);
    let base = rect.position + Vec2::new(size, size * 2.);
    canvas.draw_multiline_string(fonts::TEXT, base, text, Align::Left, width, size as u16, -1, Color::WHITE);
}

/// A finished picture in main memory.
pub use agentengine_testkit::Image as Pixels;

/// The half of the pictures that needs a graphics card.
pub struct Painter {
    pub gpu: Arc<Gpu>,
    graph: Graph,
    renderer: Option<Renderer>,
    pass: CanvasPass,
    tessellator: Tessellator,
    images: HashMap<String, Option<Image>>,
    library: u32,
    /// Of pictures beside the window, by their size.
    targets: Vec<([u32; 2], Texture)>,
    flat: Option<([u32; 2], wgpu::Texture)>,
    sprites: Option<SpriteRenderer>,
    pub effects: Effects,
    /// Of what is in front of particles in a flat world.
    above: Tessellator,
    shaders: std::path::PathBuf,
    fine: bool,
    timings: Vec<(String, Duration)>,
    pending: Vec<agentengine_gpu::Frame>,
}

/// Where the last picture is.
pub enum Painted {
    Scene,
    Flat,
}

impl Painter {
    pub fn new(gpu: Arc<Gpu>, root: &std::path::Path, fine: bool) -> Result<Self> {
        Ok(Self {
            graph: Graph::new(&gpu, 64)?,
            renderer: None,
            pass: CanvasPass::new(&gpu, OUTPUT, 1)?,
            tessellator: Tessellator::default(),
            images: HashMap::new(),
            library: 0,
            targets: Vec::new(),
            flat: None,
            sprites: None,
            effects: Effects::default(),
            above: Tessellator::default(),
            shaders: root.join("shaders"),
            fine,
            timings: Vec::new(),
            pending: Vec::new(),
            gpu,
        })
    }

    /// Compile now what the first picture of such a world needs.
    pub fn warm(&mut self, flat: bool) -> Result<()> {
        if flat {
            self.sprites = Some(SpriteRenderer::new(&self.gpu, OUTPUT)?);
        } else {
            let quality = self.quality([1280, 720]);
            self.renderer = Some(Renderer::new(&self.gpu, &self.shaders, quality)?);
        }
        Ok(())
    }

    fn quality(&self, size: [u32; 2]) -> Quality {
        let (samples, shadow_size) = if self.fine { (4, 4096) } else { (1, 2048) };
        Quality { size, samples, shadow_size, ..Quality::default() }
    }

    /// Draw. For the window the renderer keeps its own target, whatever other pictures are taken.
    pub fn paint(
        &mut self,
        mut picture: Composed,
        composer: &mut Composer,
        live: Live,
        window: bool,
    ) -> Result<Painted> {
        self.register(&mut picture, &composer.library)?;
        self.effects.follow(&self.gpu, live.trail, &composer.library, picture.weight)?;
        let size = picture.size;
        let (painted, view) = match (&picture.eye, &picture.lit) {
            (Some(eye), Some(lit)) => {
                let view = self.view(eye, lit, picture.time, size, window)?;
                let quality = self.quality(size);
                let renderer = match &mut self.renderer {
                    Some(renderer) => renderer,
                    None => self.renderer.insert(Renderer::new(&self.gpu, &self.shaders, quality)?),
                };
                if window {
                    renderer.resize(size[0], size[1]);
                }
                let scene = &composer.stage.scene;
                match self.effects.scene(&self.gpu, renderer, quality.samples)? {
                    Some(particles) => renderer.record_with(&self.gpu, &mut self.graph, scene, &view, particles)?,
                    None => renderer.record(&self.gpu, &mut self.graph, scene, &view)?,
                };
                (Painted::Scene, renderer.output()?)
            }
            _ => {
                if self.flat.as_ref().is_none_or(|(own, _)| *own != size) {
                    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::TEXTURE_BINDING;
                    let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
                    let made = agentengine_gpu::texture(&self.gpu.device, "flat", extent, OUTPUT, 1, usage);
                    self.gpu.check()?;
                    self.flat = Some((size, made));
                }
                let Some((_, texture)) = &self.flat else { return Err(Fault::new("no picture")) };
                (Painted::Flat, texture.create_view(&wgpu::TextureViewDescriptor::default()))
            }
        };
        let mut load = match painted {
            Painted::Scene => wgpu::LoadOp::Load,
            Painted::Flat => {
                let c = picture.background;
                wgpu::LoadOp::Clear(wgpu::Color { r: c.r.into(), g: c.g.into(), b: c.b.into(), a: 1. })
            }
        };
        let art = composer.library.art();
        let shot = picture.plane(live, &art);
        let mut spray = match picture.flat_eye() {
            Some(eye) => self.effects.flat(&self.gpu, &mut self.graph, &eye, live.world, picture.look, OUTPUT)?,
            None => Spray::default(),
        };
        if let Some(shot) = shot {
            let sprites = match &mut self.sprites {
                Some(sprites) => sprites,
                None => self.sprites.insert(SpriteRenderer::new(&self.gpu, OUTPUT)?),
            };
            let particles = self.effects.particles.as_ref();
            let draw = |pass: &mut wgpu::RenderPass<'_>, index: usize, lit: bool| {
                let Some((particles, item)) = particles.zip(spray.items.get(index)) else { return };
                if lit { particles.draw_flat_lit(pass, *item) } else { particles.draw_flat(pass, *item) }
            };
            let between = sprite::Between { layers: &spray.layers, draw: &draw };
            sprites.draw_with(&self.gpu, &mut self.graph, &shot, &view, between)?;
            load = wgpu::LoadOp::Load;
        } else {
            spray.layers.clear();
        }
        // The others lie between a flat world and the score.
        let front = &spray.items[spray.layers.len()..];
        let above = (!front.is_empty()).then(|| cut(&mut picture.canvas, picture.split));
        let fonts = composer.fonts()?;
        let mut shown = self.tessellator.tessellate(&picture.canvas, picture.place, Some(fonts))?;
        let empty = Canvas::default();
        let over = self.above.tessellate(above.as_ref().unwrap_or(&empty), picture.place, Some(fonts))?;
        if shown.atlas_generation != over.atlas_generation {
            shown = self.tessellator.tessellate(&picture.canvas, picture.place, Some(fonts))?;
        }
        self.pass.prepare(&self.gpu, size, &[Layer::new(shown), Layer::new(over)], Some(fonts), |_| None)?;
        {
            let attachment = wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            };
            let mut pass = self.graph.render("canvas", &[Some(attachment)], None);
            self.pass.draw_layer(&mut pass, 0);
            if let Some(particles) = &self.effects.particles {
                front.iter().for_each(|item| particles.draw_flat(&mut pass, *item));
            }
            self.pass.draw_layer(&mut pass, 1);
        }
        self.pending.push(self.graph.submit(&self.gpu)?);
        self.look_at_times()?;
        Ok(painted)
    }

    fn view(&mut self, eye: &Eye, lit: &Lit, time: f64, size: [u32; 2], window: bool) -> Result<View> {
        let target = if window {
            Target::Window
        } else {
            let known = self.targets.iter().position(|(own, _)| *own == size);
            let index = known.map_or_else(
                || {
                    if self.targets.len() >= 3 {
                        self.targets.remove(0);
                    }
                    self.targets.push((size, Texture::target(size[0], size[1])?));
                    Ok::<_, Fault>(self.targets.len() - 1)
                },
                Ok,
            )?;
            Target::Texture(self.targets[index].1.clone())
        };
        let near = f64::from(eye.lens.near).max(1e-4);
        Ok(View {
            camera: eye.pose(),
            projection: eye.projection(),
            near,
            far: f64::from(eye.lens.far).max(near * 2.),
            environment: lit.environment.clone(),
            target,
            time: time as f32,
            ..View::default()
        })
    }

    /// Give the canvas its pictures, and the pictures their size.
    fn register(&mut self, picture: &mut Composed, library: &Library) -> Result<()> {
        if self.library != library.version() {
            self.library = library.version();
            for image in self.images.drain().filter_map(|(_, image)| image) {
                self.pass.remove_image(&image);
            }
        }
        for file in &picture.images {
            if self.images.contains_key(file) {
                continue;
            }
            let known = match library.texture(file) {
                Texture::White => None,
                texture => {
                    let [width, height] = texture.size();
                    let image = Image::new(file.as_str(), width, height);
                    self.pass.image(&self.gpu, image.clone(), &upload(&self.gpu, &texture)?)?;
                    Some(image)
                }
            };
            self.images.insert(file.clone(), known);
        }
        for command in &mut picture.canvas.commands {
            if let Draw::Image { image, rect, tint, .. } = command {
                match self.images.get(&*image.path) {
                    Some(Some(known)) => *image = known.clone(),
                    // A missing file is a rectangle in a color that nobody chooses.
                    _ => {
                        let color = Color::rgb(1., 0., 0.8).with_alpha(f64::from(tint.a));
                        *command = Draw::Rect { rect: *rect, color, filled: true, width: -1., antialiased: false };
                    }
                }
            }
        }
        Ok(())
    }

    pub fn read(&self, painted: &Painted, size: [u32; 2]) -> Result<Pixels> {
        let rgba = match painted {
            Painted::Scene => match &self.renderer {
                Some(renderer) => renderer.read_back(&self.gpu)?,
                None => return Err(Fault::new("no picture was drawn")),
            },
            Painted::Flat => {
                let Some((_, texture)) = &self.flat else { return Err(Fault::new("no picture was drawn")) };
                read_back(&self.gpu, texture)?
            }
        };
        Ok(Pixels { width: size[0], height: size[1], rgba })
    }

    /// The view of the last picture, to copy it into a window.
    pub fn output(&self, painted: &Painted) -> Result<wgpu::TextureView> {
        match painted {
            Painted::Scene => self.renderer.as_ref().ok_or_else(|| Fault::new("no picture"))?.output(),
            Painted::Flat => {
                let (_, texture) = self.flat.as_ref().ok_or_else(|| Fault::new("no picture"))?;
                Ok(texture.create_view(&wgpu::TextureViewDescriptor::default()))
            }
        }
    }

    /// Take the times of a finished picture without waiting for one.
    fn look_at_times(&mut self) -> Result<()> {
        while self.pending.len() > 4 {
            self.pending.remove(0);
        }
        let mut found = None;
        for (i, frame) in self.pending.iter_mut().enumerate() {
            if let Some(timings) = frame.try_timings(&self.gpu)? {
                found = Some((i, timings));
            }
        }
        if let Some((i, timings)) = found {
            self.pending.drain(..=i);
            self.keep(timings);
        }
        Ok(())
    }
    fn keep(&mut self, timings: agentengine_gpu::Timings) {
        let time = |ms: f64| Duration::from_secs_f64(ms.max(0.) / 1000.);
        let passes = timings.passes.iter().zip(&timings.own_ms);
        self.timings = passes.map(|((name, _), ms)| ((*name).to_owned(), time(*ms))).collect();
        self.timings.push(("whole".into(), time(timings.span_ms)));
    }
    /// Of the last picture that is known to be finished. It waits for nothing.
    pub fn latest(&self) -> &[(String, Duration)] {
        &self.timings
    }
    /// How long the passes of the last picture took on the graphics card.
    pub fn times(&mut self) -> Vec<(String, Duration)> {
        if let Some(frame) = self.pending.pop() {
            self.pending.clear();
            if let Ok(Some(timings)) = frame.wait(&self.gpu) {
                self.keep(timings);
            }
        }
        self.timings.clone()
    }

    /// Read the shaders again. After a fault the old ones stay.
    pub fn reload(&mut self, stage: &Scene) -> Result<()> {
        let size = [64, 64];
        let Some(renderer) = &mut self.renderer else { return Ok(()) };
        let view = View::to(&Texture::target(size[0], size[1])?)?;
        renderer.reload(&self.gpu, stage, &view)
    }
}

/// Leave the first commands in a canvas, and move the others to a new one that goes on in the same way.
fn cut(canvas: &mut Canvas, at: usize) -> Canvas {
    let mut above = canvas.clone();
    canvas.commands.truncate(at);
    let mut place = 0;
    above.commands.retain(|command| {
        place += 1;
        let sets = matches!(command, Draw::Transform(_) | Draw::Clip(_) | Draw::Group { .. } | Draw::EndGroup);
        place > at || sets
    });
    above
}

fn upload(gpu: &Gpu, texture: &Texture) -> Result<wgpu::Texture> {
    let (pixels, levels) = match texture {
        Texture::Image(pixels) => (pixels, 1),
        Texture::Mipmapped(pixels, levels) => (pixels, *levels),
        _ => return Err(Fault::new("this is no picture")),
    };
    let [width, height, _] = pixels.size;
    let made = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas picture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OUTPUT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut start = 0;
    for level in 0..levels {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        let bytes = (w * h * 4) as usize;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { mip_level: level, ..made.as_image_copy() },
            &pixels.bytes[start..start + bytes],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        start += bytes;
    }
    gpu.check()?;
    Ok(made)
}

pub fn read_back(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Vec<u8>> {
    let (width, height) = (texture.width(), texture.height());
    let pitch = (4 * width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: u64::from(pitch) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None },
        },
        texture.size(),
    );
    let index = gpu.submit(encoder)?;
    let data = gpu.map_read(&buffer, index)?;
    Ok(data.chunks_exact(pitch as usize).flat_map(|row| &row[..4 * width as usize]).copied().collect())
}

/// Write a PNG quickly rather than small.
pub fn encode(image: &Pixels, to: impl std::io::Write) -> Result<()> {
    let fault = |e: png::EncodingError| Fault::new(e.to_string()).fix("check the disk and its permissions");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(to), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(fault)?;
    writer.write_image_data(&image.rgba).map_err(fault)?;
    writer.finish().map_err(fault)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use crate::{Light, Material, Mesh, Mood, Start, Step};
    use agentengine_reflect::Reflect;
    use agentengine_world::Transform;

    #[derive(Clone, Reflect)]
    struct Boxes {
        world: World,
    }
    impl Game for Boxes {
        const NAME: &str = "boxes";
        type Command = ();
        fn scenes() -> Vec<String> {
            ["boxes", "shapes", "post"].map(String::from).into()
        }
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let ground = world.spawn("ground");
            world.with(ground, Mesh::plane(20., 20.));
            match start.scene.as_deref() {
                Some("shapes") => shapes(&mut world),
                Some("boxes") => boxes(&mut world),
                _ => {}
            }
            Ok(Self { world })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
    }

    fn boxes(world: &mut World) {
        for i in 0..5 {
            let one = world.spawn(format!("box {i}").as_str());
            let side = 0.7 + 0.15 * i as f32;
            world.with(one, Mesh::cube(side));
            let at = Vec3::new(i as f32 * 1.6 - 3.2, side * 0.5, (i % 2) as f32 * -1.2);
            world.with(one, Transform::at(at).turned(Vec3::UP, 20. * i as f32));
        }
    }

    fn shapes(world: &mut World) {
        let all = [
            ("rounded", Mesh::rounded(Vec3::splat(1.), 0.15), Material::color(Color::rgb(0.9, 0.35, 0.25))),
            ("ball", Mesh::ball(0.5), Material::metal(Color::rgb(0.95, 0.75, 0.4))),
            ("capsule", Mesh::capsule(0.3, 1.2), Material::color(Color::rgb(0.25, 0.55, 0.9))),
            ("cylinder", Mesh::cylinder(0.4, 1.), Material::color(Color::rgb(0.3, 0.7, 0.45))),
            ("cone", Mesh::cone(0.5, 1.), Material::color(Color::rgb(0.95, 0.75, 0.25))),
            ("torus", Mesh::torus(0.45, 0.14), Material::glowing(Color::rgb(0.4, 0.9, 1.), 2.)),
            ("wedge", Mesh::wedge(1., 1., 1.), Material::color(Color::rgb(0.6, 0.4, 0.8))),
            ("glass", Mesh::ball(0.5), Material::glass(Color::rgb(0.6, 0.9, 0.85))),
        ];
        for (i, (name, mesh, material)) in all.into_iter().enumerate() {
            let one = world.spawn(name);
            world.with(one, mesh).with(one, material);
            let at = Vec3::new((i % 4) as f32 * 1.6 - 2.4, 0.6, (i / 4) as f32 * 1.6 - 0.8);
            world.with(one, Transform::at(at));
        }
        let lamp = world.spawn("lamp");
        world
            .with(lamp, Light::lamp(Color::rgb(1., 0.7, 0.4), 3., 5.))
            .with(lamp, Transform::at(Vec3::new(0., 1.5, 1.6)));
    }

    fn host(scene: &str) -> Host<Boxes> {
        let root = std::env::temp_dir().join("agentengine no such folder");
        Host::new(Session::new(1, Some(scene), root).unwrap())
    }

    /// Whatever was drawn before, and in whatever order the things came.
    #[test]
    fn equal_states_give_equal_pictures() {
        let shot = Shot::new([320, 180]);
        let mut fresh = host("shapes");
        let first = fresh.take(&shot).unwrap();
        let lit = first.rgba.chunks(4).filter(|p| p[..3] != first.rgba[..3]).count();
        assert!(lit > first.rgba.len() / 8, "the picture is almost empty");

        let mut old = host("boxes");
        old.take(&shot).unwrap();
        old.sheet(&["front".into(), "top".into()]).unwrap();
        let extra = old.session.state.game.world.spawn("extra");
        old.session.state.game.world.with(extra, Mesh::ball(2.));
        old.take(&Shot { overlays: vec!["names".into(), "bounds".into()], ..shot.clone() }).unwrap();
        old.session.load(&fresh.session.save()).unwrap();
        assert_eq!(old.take(&shot).unwrap().mismatches(&first).unwrap(), 0);
        // As a window draws it.
        let picture = old.composer.compose(&old.session, &shot, None).unwrap();
        let Host { composer, session, .. } = &mut fresh;
        let fresh_live = session.live();
        let mut painter = Painter::new(Arc::new(Gpu::headless().unwrap()), std::path::Path::new(""), true).unwrap();
        let painted = painter.paint(picture, composer, fresh_live, true).unwrap();
        assert_eq!(painter.read(&painted, shot.size).unwrap().mismatches(&first).unwrap(), 0);
    }

    #[test]
    fn what_is_in_a_picture_is_told_without_drawing_it() {
        let mut host = host("boxes");
        let world = &mut host.session.state.game.world;
        let wall = world.spawn("wall");
        world.with(wall, Mesh::cuboid(4., 4., 0.2)).with(wall, Transform::at(Vec3::new(0., 2., 3.)));
        let eye = world.spawn("eye");
        world.with(eye, crate::Camera::default()).with(eye, Transform::at(Vec3::new(0., 1., 9.)));
        let seen = host.inspect(&Shot::new([1280, 720]), 40).unwrap();
        let find =
            |list: &str, name: &str| seen[list].as_array().unwrap().iter().find(|one| one["entity"] == name).cloned();
        let front = find("entities", "wall").unwrap();
        assert_eq!(front["distance"].as_f64().unwrap().round(), 6.);
        assert!(front["share"].as_f64().unwrap() > 0.2, "{front}");
        assert_eq!(find("hidden", "box 2").unwrap()["hidden_by"], "wall");
        // From above nothing is in its way.
        let sight = Sight::parse(&"top".into(), host.session.world()).unwrap();
        let above = host.inspect(&Shot { sight, ..Shot::new([1280, 720]) }, 40).unwrap();
        assert!(above["entities"].as_array().unwrap().iter().any(|one| one["entity"] == "box 2"), "{above}");
    }

    #[test]
    fn the_fog_of_the_player_does_not_hide_a_whole_scene_from_above() {
        let mut host = host("boxes");
        let sky = host.session.state.game.world.spawn("sky");
        let mut seen = |fog, view: &str| {
            host.session.state.game.world.with(sky, Sky { fog, ..Sky::new(Mood::Day) });
            let sight = Sight::parse(&view.into(), host.session.world()).unwrap();
            host.take(&Shot { sight, ..Shot::new([320, 180]) }).unwrap()
        };
        let (thin, thick) = (seen(None, "top"), seen(Some(0.5), "top"));
        assert_eq!(thin.mismatches(&thick).unwrap(), 0);
        let (thin, thick) = (seen(None, "game"), seen(Some(0.5), "game"));
        assert!(thin.mismatches(&thick).unwrap() > 0);
    }

    /// Pictures to look at, with `LOOK=<folder>`.
    #[test]
    #[ignore = "for people"]
    fn look() {
        let folder = std::path::PathBuf::from(std::env::var("LOOK").unwrap());
        let gpu = Arc::new(Gpu::headless().unwrap());
        let root = tempfile::tempdir().unwrap();
        let mut painter = Painter::new(gpu, root.path(), true).unwrap();
        for scene in ["boxes", "shapes"] {
            let mut session = Session::<Boxes>::new(1, Some(scene), root.path().into()).unwrap();
            let mut composer = Composer::new(session.base().library.clone());
            let sky = session.state.game.world.spawn("sky");
            let mut cells = Vec::new();
            for mood in [Mood::Studio, Mood::Day, Mood::Dusk, Mood::Overcast, Mood::Night, Mood::Space] {
                session.state.game.world.with(sky, Sky::new(mood));
                let shot = Shot { caption: format!("{mood:?}"), ..Shot::new([960, 540]) };
                let began = std::time::Instant::now();
                let picture = composer.compose(&session, &shot, None).unwrap();
                assert!(picture.faults.is_empty(), "{:?}", picture.faults);
                let painted = painter.paint(picture, &mut composer, session.live(), false).unwrap();
                cells.push(painter.read(&painted, shot.size).unwrap());
                eprintln!("{scene} {mood:?} {:?} {:?}", began.elapsed(), painter.times());
            }
            Pixels::contact_sheet(&cells, 2).unwrap().write_png(folder.join(format!("{scene}.png"))).unwrap();
        }
    }

    /// The ground beside a post gets darker towards it, evenly and without grain.
    #[test]
    fn contact_shading_is_smooth() {
        let mut host = host("post");
        let world = &mut host.session.state.game.world;
        let (post, eye) = (world.spawn("post"), world.spawn("eye"));
        world.with(post, Mesh::cuboid(0.2, 1.6, 0.2)).with(post, Transform::at(Vec3::new(0., 0.8, 0.)));
        world.with(eye, crate::Camera::default()).with(eye, Transform::at(Vec3::new(0., 2.5, 5.)).look_at(Vec3::ZERO));
        let shot = Shot::new([1280, 720]);
        let gpu = Arc::new(Gpu::headless().unwrap());
        let mut painter = Painter::new(gpu, std::path::Path::new(""), true).unwrap();
        let mut take = |skip: Option<&str>| {
            if let Some(renderer) = &mut painter.renderer {
                renderer.skip = skip.map(str::to_owned);
            }
            let picture = host.composer.compose(&host.session, &shot, None).unwrap();
            let painted = painter.paint(picture, &mut host.composer, host.session.live(), false).unwrap();
            painter.read(&painted, shot.size).unwrap().rgba
        };
        let (with, without) = (take(None), take(Some("contact")));
        // Just below the foot of the post, from its middle to the side.
        let row = |y: usize| -> Vec<i32> {
            let green = |x: usize| (y * 1280 + x) * 4 + 1;
            (660..700).map(|x| i32::from(without[green(x)]) - i32::from(with[green(x)])).collect()
        };
        let rows: Vec<_> = (372..380).map(row).collect();
        assert!(rows.iter().all(|r| r[0] >= 3 && r[39] <= 1), "{rows:?}");
        let rises = rows.iter().flat_map(|r| r.windows(2)).map(|w| (w[1] - w[0]).max(0)).sum::<i32>();
        assert!(rises <= 4, "{rises} steps up on the way to the light: {rows:?}");
    }

    /// What the contact shading costs: the mean time of a picture with it and without.
    #[test]
    #[ignore = "for people"]
    fn contact_time() {
        let gpu = Arc::new(Gpu::headless().unwrap());
        let mut painter = Painter::new(gpu.clone(), std::path::Path::new(""), true).unwrap();
        let session = host("shapes").session;
        let mut composer = Composer::new(session.base().library.clone());
        for size in [[1280, 720], [1920, 1080], [3840, 2160]] {
            let shot = Shot::new(size);
            let mut run = |skip: Option<&str>, count: u32| {
                if let Some(renderer) = &mut painter.renderer {
                    renderer.skip = skip.map(str::to_owned);
                }
                let began = std::time::Instant::now();
                for _ in 0..count {
                    let picture = composer.compose(&session, &shot, None).unwrap();
                    painter.paint(picture, &mut composer, session.live(), false).unwrap();
                    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                }
                began.elapsed().as_secs_f64() * 1000. / f64::from(count)
            };
            // The first ones wake the graphics card.
            run(None, 60);
            let times: Vec<_> = (0..3).map(|_| [run(None, 60), run(Some("contact"), 60)]).collect();
            eprintln!("{size:?} with and without: {times:.2?} ms");
        }
    }
}
