//! From a session to a picture. The first half needs no graphics card, the second is all of it.
use crate::effects::{Effects, Spray};
use crate::figures;
use crate::focus;
use crate::frame::{self, Frame, Marks, fonts};
use crate::framing::{self, Framed};
use crate::game::{Game, Mouse};
use crate::library::Library;
use crate::look::{Camera, Light, Sky, Smoothing};
use crate::menu::{Menu, append};
use crate::plane;
use crate::portrait::{self, Second};
use crate::probes;
use crate::rig;
use crate::saves;
use crate::session::{Live, Session};
use crate::sky::{Lit, Weather};
use crate::sound::Ear;
use crate::stage::{Item, Stage, around, has_scene};
use crate::veil::Line;
use crate::view::{self, Eye, Sight};
#[cfg(not(feature = "packaged"))]
mod findings;
#[cfg(not(feature = "packaged"))]
mod measured;
#[cfg(not(feature = "packaged"))]
mod passes;
use agentengine_canvas::{Align, Canvas, Draw, Fonts, Image, StyleBox, Tessellator};
use agentengine_core::{Aabb, Color, Fault, Rect2, Result, Transform2D, Vec2, Vec3, Vec4};
use agentengine_gpu::{Coming, Gpu, Graph};
use agentengine_particles::FlatEye;
use agentengine_reflect::{Value, json};
use agentengine_render::canvas::{CanvasPass, Layer};
use agentengine_render::{LampQuality, Quality, Renderer, Scene, Target, Texture, View};
use agentengine_sprite::{self as sprite, SpriteRenderer, View2};
use agentengine_world::{Entity, Transform2, World};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

#[cfg(not(feature = "packaged"))]
pub use agentengine_render::{Asked, Values};
#[cfg(not(feature = "packaged"))]
pub use measured::Measured;

/// The format of every picture of the renderer.
const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A rectangle of a picture that is `zoom` times as large as it would be, in the pixels of that large one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub corner: [u32; 2],
    pub size: [u32; 2],
    pub zoom: f64,
}

impl Part {
    /// How large all of it is.
    pub fn whole(&self, size: [u32; 2]) -> [u32; 2] {
        size.map(|side| (f64::from(side) * self.zoom).round().max(1.) as u32)
    }
}

/// What to show, and how large.
#[derive(Clone, Debug)]
pub struct Shot {
    pub size: [u32; 2],
    /// Draw only this. It is as sharp as a picture of its own, and costs only its own pixels.
    pub part: Option<Part>,
    /// The mean of so many pictures of a scene, each a part of a pixel beside the others. 1 is a picture as in a window.
    /// Only [`Host::take`](crate::host::Host::take) knows it.
    pub fine: u32,
    pub sight: Sight,
    pub overlays: Vec<String>,
    /// Between the tick before, 0, and the last one, 1.
    pub weight: f64,
    /// See [`Frame::motion`].
    pub motion: Vec2,
    /// Equal states give equal pictures, whatever was drawn before.
    pub exact: bool,
    /// Only the scene: nothing that the game draws over it, no interface and no marks. A game without a scene is drawn
    /// by nothing else, so there it stays.
    pub bare: bool,
    /// Whether it has the grain of its sky. Each tick has another one, so whoever compares pictures leaves it out.
    pub grain: bool,
    /// Written into a corner.
    pub caption: String,
    /// In the middle, over everything: why the game stands still.
    pub notice: String,
}

impl Shot {
    pub fn new(size: [u32; 2]) -> Self {
        Self {
            size,
            part: None,
            fine: 1,
            sight: Sight::Game,
            overlays: Vec::new(),
            weight: 1.,
            motion: Vec2::ZERO,
            exact: true,
            bare: false,
            grain: true,
            caption: String::new(),
            notice: String::new(),
        }
    }
}

/// The overlays of this crate. A game can have more, see [`Frame::overlay`].
pub const OVERLAYS: [&str; 9] = ["names", "bounds", "axes", "physics", "nav", "bones", "lights", "probes", "grid"];
/// What a person sees with F3, one after the other.
pub const STAGES: [&[&str]; 2] = [&["names", "bounds"], &["physics", "nav", "bones", "lights"]];

/// What is drawn around a part, compared to the height of the whole picture, when light spreads: a lamp beside the part
/// lights it up too, and what a lens blurs gets into it. What comes from further away is hardly seen.
const AROUND: f64 = 0.125;
/// A side is not made larger than this for it.
const WIDEST: u32 = 4096;
/// A part begins on such a step, so that the levels of the light lie as in the whole picture.
const STEP: u32 = 64;

/// This part with what lights it up.
fn widened(part: Part, whole: [u32; 2]) -> Part {
    let more = (f64::from(whole[1]) * AROUND) as u32;
    let mut wide = part;
    for i in 0..2 {
        let more = more.min(WIDEST.saturating_sub(part.size[i]) / 2);
        let begin = part.corner[i].saturating_sub(more) / STEP * STEP;
        let end = (part.corner[i] + part.size[i] + more).next_multiple_of(STEP).min(whole[i]);
        (wide.corner[i], wide.size[i]) = (begin, end - begin);
    }
    wide
}

/// Everything that makes a picture, before the graphics card.
pub struct Composed {
    /// What is drawn.
    pub size: [u32; 2],
    /// Where that begins which somebody wants to have of it, and how large it is, if it is not all.
    pub keep: Option<([u32; 2], [u32; 2])>,
    /// So much further to the right and down, in pixels, is the scene seen.
    pub shift: [f64; 2],
    /// The size of the whole picture and where this one begins in it, if it is only a part.
    pub whole: Option<([u32; 2], [u32; 2])>,
    /// Where the scene is seen from. `None` for a flat game.
    pub eye: Option<Eye>,
    /// How that place was found, if somebody has asked for one.
    pub framed: Option<Framed>,
    pub lit: Option<Lit>,
    /// `None` is up to the settings of the game.
    pub smoothing: Option<Smoothing>,
    /// See [`Sky::lamps`].
    pub lamps: u32,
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
    /// Whether the probes are drawn over it. Only the renderer knows their light.
    pub shows_probes: bool,
    pub weight: f64,
    /// How many commands of the canvas belong to a flat world, which particles are in front of.
    pub split: usize,
    pub images: BTreeSet<String>,
    /// Pictures of the same scene inside this one.
    pub seconds: Vec<Second>,
    pub faults: Vec<Fault>,
}

impl Composed {
    /// The size of the picture that comes of it.
    pub fn kept(&self) -> [u32; 2] {
        self.keep.map_or(self.size, |(_, size)| size)
    }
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
    /// Keep only a part.
    fn cut(&mut self, part: Part) {
        let [x, y] = part.corner;
        self.whole = Some((self.size, part.corner));
        self.size = part.size;
        self.place.origin -= Vec2::new(x as f32, y as f32);
        self.look = self.look.map(|look| look.part(part.corner, part.size));
    }
    /// Through the camera of the scene, onto this part of the picture.
    fn projection(&self, eye: &Eye) -> agentengine_render::Projection {
        let pixels = |size: [u32; 2]| size.map(f64::from);
        if self.whole.is_none() && self.shift == [0.; 2] {
            return eye.projection();
        }
        let (whole, corner) = self.whole.unwrap_or((self.size, [0; 2]));
        let corner = [0, 1].map(|i| f64::from(corner[i]) + self.shift[i]);
        eye.projection().part(pixels(whole), corner, pixels(self.size))
    }
    fn flat_eye(&self) -> Option<FlatEye> {
        match self.look.map(|look| look.drawn()) {
            Some(look) => Some(FlatEye {
                center: look.focus(),
                height: look.size[1] as f32 / look.scale,
                degrees: look.degrees,
                size: look.size,
            }),
            None if self.eye.is_some() => None,
            None => self.flat.map(|flat| plane::flat_eye(&flat, self.place, self.size)),
        }
    }
}

fn entity(world: &World, name: &str) -> Result<Entity> {
    world.find(name).ok_or_else(|| Fault::new(format!("there is no entity `{name}`")))
}

/// Does all of the work that needs no graphics card.
pub struct Composer {
    pub library: Library,
    pub stage: Stage,
    fonts: Option<Fonts>,
    weather: Weather,
}

/// Of the interface in a window of this size, in units of the canvas.
fn unit(size: [u32; 2], wanted: f32, canvas: [f32; 2]) -> f32 {
    crate::menu::scale(size, wanted) / frame::scale(size, canvas.into()) as f32
}

fn on(mut look: View2, background: Color) -> View2 {
    look.background = background;
    look
}

/// The camera with the highest priority.
pub fn camera(world: &World, places: &crate::places::Places, weight: f64) -> Option<Eye> {
    rig::front(world).map(|(entity, lens)| Eye { place: places.global(world, entity, weight), lens: *lens })
}

/// What is said of a scene in which somebody walks and nobody looks. The critic knows it by these words.
pub(crate) const BLIND: &str = "no entity has a camera, so the picture shows the whole scene";
/// Whether somebody walks in this world, and nothing in it is a camera.
pub(crate) fn is_blind(world: &World) -> bool {
    world.first::<Camera>().is_none()
        && (world.find("player").is_some()
            || world.entities().any(|one| crate::motion::record::walk(world, one).is_some()))
}
pub(crate) fn blind() -> Fault {
    Fault::new(format!("warning: {BLIND}"))
        .fix("write `[entities.camera]`, `camera = { lens = 35 }` and `rig = { target = \"player\" }` in the scene")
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

    /// `menus` are the interfaces over the picture, from below, with the size that they were described for.
    pub fn compose<G: Game>(
        &mut self,
        session: &Session<G>,
        shot: &Shot,
        menus: &[(&Menu, [u32; 2])],
    ) -> Result<Composed> {
        let size = shot.part.map_or(shot.size, |part| part.whole(shot.size));
        let enlarge = |look: View2| shot.part.map_or(look, |part| look.enlarge(part.zoom, size));
        let world = session.world();
        let scene = world.filter(|world| has_scene(world));
        let scale = frame::scale(size, session.settings.canvas.into());
        let extent = Vec2::new((f64::from(size[0]) / scale) as f32, (f64::from(size[1]) / scale) as f32);
        let aspect = f64::from(size[0]) / f64::from(size[1].max(1));
        if let Some(world) = world {
            self.library.prepare(world);
        }
        let (game, wanted) = (&session.state.game, session.preferences());
        // A camera that follows somebody, for the player. Whoever looks from elsewhere sees it where the tick put it.
        let captured = game.mouse() == Mouse::Captured;
        let motion = if captured { shot.motion } else { Vec2::ZERO };
        let follows = scene
            .filter(|_| shot.sight == Sight::Game)
            .and_then(|_| rig::shown(game, &self.library, shot.weight, motion, wanted.shake));
        session.places.camera.set(follows.as_ref().map(|one| (one.camera, one.place)));
        let mut shown = Vec::new();
        if let Some(world) = scene {
            shown = figures::shown(world, &self.library, &session.poses, shot.weight);
            self.stage.unseen = follows.as_ref().and_then(|one| Some([one.unseen?, one.camera]));
            self.stage.thin = follows.as_ref().and_then(|one| Some(([one.thin?.0, one.camera], one.thin?.1)));
            self.stage.fading = follows.as_ref().and_then(|one| {
                let (target, radius) = one.fades?;
                let feet = session.places.global(world, target, shot.weight).origin;
                Some((Line { eye: one.eye.place.origin, feet, radius: radius.into() }, [target, one.camera]))
            });
            self.stage.scenery.tick = session.tick.0 as f64 - (1. - shot.weight);
            self.stage.sync(world, &session.places, shot.weight, &shown, &self.library, shot.exact);
        }
        let art = self.library.art();
        let mut look = world.filter(|world| plane::has_plane(world)).map(|world| {
            let own = sprite::Shot::new(world, &art, shot.size).between(&session.past, shot.weight);
            let look = enlarge(own.shaking(wanted.shake).look());
            let own = world.all::<sprite::Camera2>().any(|(_, camera)| camera.active);
            if own { look } else { on(look, session.settings.background) }
        });
        let sky = scene.and_then(|world| world.first::<Sky>()).map_or_else(Sky::default, |(_, sky)| sky.clone());
        let tick = session.tick.seconds() - (1. - shot.weight) * agentengine_core::Tick::DT;
        self.fonts()?;
        let Some(fonts) = &mut self.fonts else { return Err(Fault::new("no fonts")) };
        let now = game.view().unwrap_or_default();
        let view = match &follows {
            // The game has no other view than this camera.
            Some(one) if rig::view(world) == Some(now) => one.view,
            _ => {
                let view = view::View::between(session.view.as_ref().unwrap_or(&now), &now, shot.weight);
                if captured { view.followed(shot.motion) } else { view }
            }
        };
        let eye = follows.map(|one| one.eye);
        let mut frame = Frame {
            canvas: Canvas::default(),
            size: extent,
            unit: unit(menus.first().map_or(size, |(_, size)| *size), wanted.interface, session.settings.canvas),
            tick: session.tick,
            time: tick.max(0.),
            weight: shot.weight,
            view,
            motion: shot.motion,
            eye: eye.or_else(|| scene.and_then(|world| camera(world, &session.places, shot.weight))),
            pointer: session.controls.pointer(),
            sky,
            background: session.settings.background,
            preferences: wanted,
            kept: &session.state.kept,
            grip: session.grip(),
            cursors: session.settings.cursors,
            cursor: None,
            faults: Vec::new(),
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
        let Frame {
            mut canvas, eye, mut sky, background, mut marks, images, mut flat, mut split, cursors, cursor, ..
        } = frame;
        let told = frame.faults;
        if shot.bare && (scene.is_some() || look.is_some()) {
            canvas.clear();
            marks = Marks::default();
            split = 0;
        }
        let known = || session.settings.overlays.iter().map(String::as_str).chain(OVERLAYS).chain(plane::OVERLAYS);
        if let Some(name) = shot.overlays.iter().find(|name| !known().any(|own| own == *name)) {
            return Err(
                Fault::new(format!("there is no overlay `{name}`")).fix(agentengine_reflect::closest(name, known()))
            );
        }
        let mut faults = self.library.take_faults();
        faults.append(&mut self.stage.faults);
        faults.extend(told);
        if let (Sight::Free { eye, .. }, Some(world)) = (&shot.sight, scene) {
            faults.extend(crate::ground::below_ground(world, *eye, &self.library));
        }

        let mut place =
            Transform2D { x: Vec2::new(scale as f32, 0.), y: Vec2::new(0., scale as f32), origin: Vec2::ZERO };
        let bounds = self.stage.bounds();
        // Another view of the flat world, or of the scene without it.
        let flat_sight = match (&shot.sight, world, look) {
            (_, _, None) | (_, None, _) | (Sight::Game, ..) => None,
            (Sight::Entity(name), Some(world), Some(old)) => {
                let entity = world.find(name).filter(|entity| scene.is_none() || plane::is_flat(world, *entity));
                entity.map(|entity| on(enlarge(plane::near(world, &art, shot.size, entity)), old.background))
            }
            (Sight::All, Some(world), Some(old)) if scene.is_none() => {
                Some(on(enlarge(plane::whole(world, &art, shot.size)), old.background))
            }
            (Sight::Flat { center, height }, _, Some(old)) => {
                Some(on(enlarge(View2::new(*center, *height, shot.size)), old.background))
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
        let mut framed = None;
        let eye = match (scene, &shot.sight) {
            (None, Sight::Framed(framing)) => {
                return Err(Fault::new(
                    "a camera finds its place in a scene with `mesh` and `transform`, and this game is flat",
                )
                .fix(format!("`--view {0}` is near it, and `--around {0}` a part of the picture", framing.frame)));
            }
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
                } else {
                    faults.extend((eye.is_none() && is_blind(world)).then(blind));
                    faults.extend(rig::front(world).and_then(|(_, lens)| focus::idle(lens)));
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
                    Sight::Plan(name) => {
                        view::plan(world.find(name).map_or(Vec3::ZERO, |one| world.global(one).origin))
                    }
                    Sight::Entity(name) => self.near(session, world, name, aspect, shot.weight)?,
                    Sight::Orbit { around, degrees } => {
                        let whole = match around {
                            Some(name) => {
                                let entity = entity(world, name)?;
                                self.around(world, entity, session.places.global(world, entity, shot.weight).origin)
                            }
                            None => whole,
                        };
                        view::fit(whole, view::turned(*degrees), aspect)
                    }
                    Sight::Through(eye) => *eye,
                    Sight::Framed(framing) => {
                        let around = framing::Around {
                            stage: &self.stage,
                            world,
                            places: &session.places,
                            poses: &session.poses,
                            weight: shot.weight,
                            library: &self.library,
                        };
                        // A part of the picture is taken from the same place.
                        framed.insert(framing::find(framing, &around, shot.size)?).eye
                    }
                })
            }
        };
        if let Some(world) = world {
            self.overlay(world, session, shot, eye.is_some(), look.is_none() && flat.is_some(), &mut marks);
        }
        let back = place.affine_inverse();
        for (at, (menu, laid_out)) in menus.iter().enumerate() {
            let pixels = menu.scale * (f64::from(size[1]) / f64::from(laid_out[1].max(1))) as f32;
            let view = Transform2D { x: Vec2::new(pixels, 0.), y: Vec2::new(0., pixels), origin: Vec2::ZERO };
            if !menu.canvas.commands.is_empty() {
                append(&mut canvas, &menu.canvas, back * view, pixels);
            }
            // The pointer lies above everything.
            let last = at + 1 == menus.len() && session.state.game.mouse() == Mouse::Visible;
            let cursors = cursors.filter(|_| last);
            match cursors.map(|cursors| cursors.get().draw(menu, cursor.as_deref())).transpose() {
                Ok(Some(Some(pointer))) => append(&mut canvas, &pointer, back * view, pixels),
                Ok(_) => {}
                Err(fault) => faults.push(fault),
            }
        }
        let own = canvas.commands.len();
        // From here on in pixels, so that it is as clear in a small picture.
        canvas.clip(None);
        canvas.draw_set_transform_matrix(back);
        canvas.text_options.oversampling = 1.;
        let pixels = Vec2::new(size[0] as f32, size[1] as f32);
        // What will be seen of it: marks and names shall be as large in a part as in any other picture.
        let part = shot.part.unwrap_or(Part { corner: [0; 2], size, zoom: 1. });
        let [corner, seen] = [part.corner, part.size].map(|v| Vec2::new(v[0] as f32, v[1] as f32));
        let unit = (seen.y() / 720.).clamp(0.6, 3.) as f32;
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
            let at = corner + Vec2::new(10. * unit, seen.y - 10. * unit);
            // The cells of a sheet are small, and their names have to be read all the same.
            caption(&mut canvas, fonts, &shot.caption, at, 15. * unit.max(1.), Color::WHITE, Align::Left);
        }
        if !shot.notice.is_empty() {
            notice(&mut canvas, &shot.notice, pixels, unit);
        }
        // The fog is made for the player, who is not as far away as somebody who sees all.
        let far = matches!(shot.sight, Sight::Side(_) | Sight::All | Sight::Plan(_) | Sight::Orbit { .. });
        if far {
            (sky.fog, sky.air) = (None, None);
        }
        let (fine, grain) = (session.settings.fine, shot.grain.then_some(session.tick));
        let mut lit = eye.as_ref().map(|eye| self.weather.light(&sky, eye, bounds, fine, grain, &self.library));
        if let (Some(lit), Some(world)) = (&mut lit, scene) {
            lit.environment.probes = probes::wanted(world, &session.places, shot.weight, &mut faults);
            if lit.environment.probes.is_none() && shot.overlays.iter().any(|own| own == "probes") {
                let fix = "give an entity `probes = {}`, see `agentengine describe probes`";
                faults.push(Fault::new("no probes are here to draw over the picture").fix(fix));
            }
        }
        if let Some(lit) = &lit {
            let [radius, strength] = lit.contact;
            self.stage.contact(radius, strength);
        }
        if let (Some(lit), Some(world), false) = (&mut lit, scene, far) {
            crate::sky::add_air(&mut lit.environment, world, &session.places, shot.weight, session.settings.fine);
        }
        if let Some(eye) = &eye {
            self.stage.look(eye, size);
        }
        // Of the eye and of every second one. A lens that cannot be sharp at anything is sharp everywhere.
        let unseen = self.stage.unseen;
        let focus = |eye: &Eye, items: &[Item], faults: &mut Vec<Fault>| {
            let focus =
                scene.map(|world| focus::of(eye, world, &session.places, shot.weight, items, unseen)).transpose();
            focus.map(Option::flatten).unwrap_or_else(|fault| {
                faults.push(fault);
                None
            })
        };
        let drawn = canvas.commands.iter().filter_map(|command| match command {
            Draw::Image { image, .. } => Some(image.path.to_string()),
            _ => None,
        });
        let images = images.into_iter().chain(drawn).filter(|name: &String| !portrait::is_alive(name)).collect();
        let mut seconds = Vec::new();
        if let (Some(world), Some(lit)) = (scene, &lit) {
            let asked = portrait::asked(&canvas);
            let figures = portrait::figures(&asked, world);
            // Only now is it known who stands alone. It changes when a page opens or closes.
            if self.stage.alone != figures {
                self.stage.alone.clone_from(&figures);
                self.stage.sync(world, &session.places, shot.weight, &shown, &self.library, shot.exact);
                self.stage.faults.clear();
                if let Some(eye) = &eye {
                    self.stage.look(eye, size);
                }
            }
            self.stage.set_apart(world, &figures);
            for (name, size) in asked {
                let (places, items) = (&session.places, &self.stage.items);
                match portrait::eye((&name, size), world, places, shot.weight, items, &self.library) {
                    Ok(eye) => {
                        let eye = portrait::follow(eye, &name, world, &session.poses, shot.weight, &self.library);
                        let mut lit = portrait::light(&name, &eye, lit, &self.weather);
                        lit.environment.focus = focus(&eye, items, &mut faults);
                        let layers = portrait::layers(&name, world, &figures);
                        seconds.push(Second { name, size, eye, lit, layers });
                    }
                    Err(fault) => faults.push(fault),
                }
            }
        }
        if let (Some(lit), Some(eye)) = (&mut lit, &eye) {
            lit.environment.focus = focus(eye, &self.stage.items, &mut faults);
        }
        let spreads = lit.as_ref().is_some_and(|Lit { environment, .. }| {
            environment.bloom.is_some() && sky.tone.is_some() || environment.focus.is_some()
        });
        let drawn = shot.part.map(|part| if spreads { widened(part, size) } else { part });
        let keep = shot.part.zip(drawn).filter(|(part, drawn)| part != drawn);
        let keep = keep.map(|(part, drawn)| ([0, 1].map(|i| part.corner[i] - drawn.corner[i]), part.size));
        if let (Some(lit), Some(part)) = (&mut lit, drawn) {
            let share = |v: [u32; 2], i: usize| v[i] as f32 / size[i].max(1) as f32;
            let [x, y, w, h] = [share(part.corner, 0), share(part.corner, 1), share(part.size, 0), share(part.size, 1)];
            self.weather.cut(lit, Vec4::new(x, y, w, h));
        }
        let mut composed = Composed {
            size,
            keep,
            shift: [0.; 2],
            whole: None,
            eye,
            framed,
            lit,
            smoothing: session.preferences().smoothing.or(sky.smoothing),
            lamps: sky.lamps,
            background,
            time: tick,
            canvas,
            own,
            place,
            flat,
            look,
            overlay: plane::overlay(&shot.overlays),
            shows_probes: shot.overlays.iter().any(|own| own == "probes"),
            weight: shot.weight,
            split,
            images,
            seconds,
            faults,
        };
        if let Some(part) = drawn {
            composed.cut(part);
        }
        Ok(composed)
    }

    /// Through the camera of an entity, or at it with some of what is around.
    fn near<G: Game>(&self, session: &Session<G>, world: &World, name: &str, aspect: f64, weight: f64) -> Result<Eye> {
        let entity = entity(world, name)?;
        let place = session.places.global(world, entity, weight);
        if let Some(lens) = world.get::<Camera>(entity) {
            let resting = rig::resting(&session.state.game, world, &self.library, entity);
            return Ok(resting.unwrap_or(Eye { place, lens: *lens }));
        }
        Ok(view::fit(self.around(world, entity, place.origin), view::SIDES[0].1, aspect))
    }
    /// The box around an entity and what belongs to it, with some of what is around. `at` is its place.
    fn around(&self, world: &World, entity: Entity, at: Vec3) -> Aabb {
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
        let bounds = own.reduce(Aabb::merge).unwrap_or(Aabb::new(at - Vec3::splat(0.5), Vec3::ONE));
        bounds.grow(bounds.size.length() * 0.3)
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
    /// Of pictures inside the picture, by their names.
    seconds: HashMap<String, Texture>,
    flat: Option<([u32; 2], wgpu::Texture)>,
    sprites: Option<SpriteRenderer>,
    pub effects: Effects,
    /// Of what is in front of particles in a flat world.
    above: Tessellator,
    shaders: std::path::PathBuf,
    fine: bool,
    timings: Vec<(String, Duration)>,
    /// What the last picture of a scene was made of.
    drawn: Option<agentengine_render::Stats>,
    pending: Vec<agentengine_gpu::Frame>,
    /// Not there before somebody asks for one.
    #[cfg(not(feature = "packaged"))]
    passes: Option<agentengine_render::Passes>,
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
            seconds: HashMap::new(),
            flat: None,
            sprites: None,
            effects: Effects::default(),
            above: Tessellator::default(),
            shaders: root.join("shaders"),
            fine,
            timings: Vec::new(),
            drawn: None,
            pending: Vec::new(),
            #[cfg(not(feature = "packaged"))]
            passes: None,
            gpu,
        })
    }

    /// Compile now what the first picture of such a world needs.
    pub fn warm(&mut self, flat: bool) -> Result<()> {
        if flat {
            self.sprites = Some(SpriteRenderer::new(&self.gpu, OUTPUT)?);
        } else {
            let quality = self.quality([1280, 720], None);
            self.renderer = Some(renderer(&self.gpu, &self.shaders, quality)?);
        }
        Ok(())
    }

    fn quality(&self, size: [u32; 2], wanted: Option<Smoothing>) -> Quality {
        use agentengine_render::Smoothing as How;
        let usual = if self.fine { Smoothing::Samples } else { Smoothing::None };
        let (samples, smoothing) = match wanted.unwrap_or(usual) {
            Smoothing::None => (1, How::Samples),
            Smoothing::Soft => (1, How::Picture),
            Smoothing::Samples => (4, How::Samples),
            Smoothing::Best => (4, How::Best),
        };
        let shadow_size = if self.fine { 4096 } else { 2048 };
        Quality { size, samples, shadow_size, smoothing, ..Quality::default() }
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
        if let Some(particles) = &mut self.effects.particles {
            particles.hide(composer.stage.gone.clone());
        }
        if let Some(lit) = &mut picture.lit {
            // Also inside of it, where no particles are: otherwise its materials would be compiled once more in play.
            let casts = self.effects.cast(&composer.library)?;
            let all = picture.seconds.iter_mut().map(|one| &mut one.lit).chain([lit]);
            all.for_each(|lit| lit.environment.guest_shadows = casts);
        }
        let size = picture.size;
        self.drawn = None;
        let (painted, view) = match (&picture.eye, &picture.lit) {
            (Some(eye), Some(lit)) => {
                let target = self.target(size, window)?;
                let view = View { projection: picture.projection(eye), ..seen(eye, lit, picture.time, target) };
                let inside = self.inside(&picture)?;
                let quality = self.quality(size, picture.smoothing);
                let renderer = match &mut self.renderer {
                    Some(renderer) => renderer,
                    None => self.renderer.insert(renderer(&self.gpu, &self.shaders, quality)?),
                };
                renderer.set_smoothing(quality.samples, quality.smoothing);
                // A person rather sees a shadow of before for a moment, or the scene without the light of probes, than
                // nothing. A picture on its own waits for both, and is the same whatever was drawn before.
                let redraws = if window { LampQuality::default().redraws } else { u32::MAX };
                renderer.set_lamp_quality(LampQuality { lamps: picture.lamps, redraws, ..LampQuality::default() });
                renderer.wait_for_probes(!window);
                if window {
                    renderer.resize(size[0], size[1]);
                }
                let scene = &composer.stage.scene;
                for (image, target, view) in &inside {
                    renderer.record(&self.gpu, &mut self.graph, scene, view)?;
                    self.pass.image(&self.gpu, image.clone(), &renderer.texture(&self.gpu, target)?)?;
                }
                self.drawn =
                    Some(match self.effects.scene(&self.gpu, renderer, quality.samples, &view.environment)? {
                        Some(particles) => renderer.record_with(&self.gpu, &mut self.graph, scene, &view, particles)?,
                        None => renderer.record(&self.gpu, &mut self.graph, scene, &view)?,
                    });
                if let Some(report) = renderer.probes().filter(|_| picture.shows_probes) {
                    let whole = picture.whole.map_or(size, |(whole, _)| whole);
                    probes::show(&report, eye, whole, &mut picture.canvas);
                }
                (Painted::Scene, renderer.output()?)
            }
            _ => {
                let view = self.flat(size)?.create_view(&wgpu::TextureViewDescriptor::default());
                (Painted::Flat, view)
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
        let Some(([x, y], size)) = picture.keep else { return Ok(painted) };
        let whole = view.texture().clone();
        let kept = self.flat(size)?.clone();
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let from = wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z: 0 }, ..whole.as_image_copy() };
        encoder.copy_texture_to_texture(from, kept.as_image_copy(), kept.size());
        self.gpu.queue.submit([encoder.finish()]);
        Ok(Painted::Flat)
    }

    /// The picture that does not belong to the renderer.
    fn flat(&mut self, size: [u32; 2]) -> Result<&wgpu::Texture> {
        if self.flat.as_ref().is_none_or(|(own, _)| *own != size) {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::TEXTURE_BINDING;
            let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
            let made = agentengine_gpu::texture(&self.gpu.device, "flat", extent, OUTPUT, 1, usage);
            self.gpu.check()?;
            self.flat = Some((size, made));
        }
        self.flat.as_ref().map(|(_, texture)| texture).ok_or_else(|| Fault::new("no picture"))
    }

    fn target(&mut self, size: [u32; 2], window: bool) -> Result<Target> {
        if window {
            return Ok(Target::Window);
        }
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
        Ok(Target::Texture(self.targets[index].1.clone()))
    }

    /// What is drawn before the picture, because it is shown in it.
    fn inside(&mut self, picture: &Composed) -> Result<Vec<(Image, Texture, View)>> {
        let asked = |name: &String, target: &Texture| {
            picture.seconds.iter().any(|one| one.name == *name && Some(one.size) == size_of(target))
        };
        let mut free: Vec<Texture> = Vec::new();
        for (name, target) in self.seconds.extract_if(|name, target| !asked(name, target)) {
            if let Some([width, height]) = size_of(&target) {
                self.pass.remove_image(&Image::new(name.as_str(), width, height));
            }
            free.push(target);
        }
        let mut all = Vec::new();
        for one in &picture.seconds {
            let target = match self.seconds.get(&one.name) {
                Some(target) => target.clone(),
                None => {
                    // A figure that turns has another name in each picture.
                    let old = free.iter().position(|old| size_of(old) == Some(one.size));
                    let target = match old {
                        Some(old) => free.swap_remove(old),
                        None => Texture::target(one.size[0], one.size[1])?,
                    };
                    self.seconds.insert(one.name.clone(), target.clone());
                    target
                }
            };
            let target_view = Target::Texture(target.clone());
            let layers = one.layers & !probes::LAYER;
            let view = View { layers, ..seen(&one.eye, &one.lit, picture.time, target_view) };
            all.push((Image::new(one.name.as_str(), one.size[0], one.size[1]), target, view));
        }
        Ok(all)
    }

    /// Give the canvas its pictures, and the pictures their size.
    fn register(&mut self, picture: &mut Composed, library: &Library) -> Result<()> {
        // Pictures of saved games come and go with their page.
        let gone = |file: &String| file.starts_with(saves::PREFIX) && !picture.images.contains(file);
        for (_, image) in self.images.extract_if(|file, _| gone(file)) {
            image.iter().for_each(|image| self.pass.remove_image(image));
        }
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
                if portrait::is_alive(&image.path) {
                    match picture.seconds.iter().find(|one| *one.name == *image.path) {
                        Some(one) => image.size = one.size,
                        // Nobody is there, or the game is flat. The fault was told.
                        None => {
                            let (rect, color) = (*rect, Color::new(0., 0., 0., 0.));
                            *command = Draw::Rect { rect, color, filled: true, width: -1., antialiased: false };
                        }
                    }
                    continue;
                }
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
                self.gpu.arrived(self.gpu.bring(texture)?)?
            }
        };
        Ok(Pixels { width: size[0], height: size[1], rgba })
    }

    /// Begin to bring the last picture into main memory, and draw the next one meanwhile.
    pub fn bring(&self, painted: &Painted) -> Result<Coming> {
        let none = || Fault::new("no picture was drawn");
        match painted {
            Painted::Scene => self.renderer.as_ref().ok_or_else(none)?.bring(&self.gpu),
            Painted::Flat => self.gpu.bring(&self.flat.as_ref().ok_or_else(none)?.1),
        }
    }
    /// What [`bring`](Self::bring) has begun.
    pub fn arrived(&self, coming: Coming) -> Result<Vec<u8>> {
        self.gpu.arrived(coming)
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

    /// How the light of the probes was made, if the last scene has any.
    pub fn probes(&self) -> Option<agentengine_render::ProbeReport> {
        self.renderer.as_ref()?.probes()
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
    /// The name of the graphics card, how many pipelines were made on it so far, and how much it had to draw for the last
    /// picture. A flat one is not counted.
    pub fn drawn(&self) -> Value {
        let mut value = json!({"card": self.gpu.adapter.get_info().name, "pipelines": self.gpu.pipelines_made()});
        if let Some(stats) = &self.drawn {
            value["triangles"] = stats.visible.into();
            value["shadow_triangles"] = stats.shadow.into();
            value["draws"] = stats.draws.into();
            if let Some(report) = self.probes() {
                value["probes"] = probes::told(&report).into();
            }
        }
        value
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
        #[cfg(not(feature = "packaged"))]
        {
            self.passes = None;
        }
        renderer.reload(&self.gpu, stage, &view)
    }
}

fn size_of(target: &Texture) -> Option<[u32; 2]> {
    if let Texture::Target(size) = target { Some(**size) } else { None }
}

/// One that keeps the light of its probes beside the folder of the shaders.
fn renderer(gpu: &Gpu, shaders: &std::path::Path, quality: Quality) -> Result<Renderer> {
    let mut made = Renderer::new(gpu, shaders, quality)?;
    if let Some(root) = shaders.parent() {
        made.keep_probes(Some(Box::new(probes::Kept::new(root))));
    }
    Ok(made)
}

fn seen(eye: &Eye, lit: &Lit, time: f64, target: Target) -> View {
    let near = f64::from(eye.lens.near).max(1e-4);
    View {
        camera: eye.pose(),
        projection: eye.projection(),
        near,
        far: f64::from(eye.lens.far).max(near * 2.),
        environment: lit.environment.clone(),
        target,
        time: time as f32,
        layers: !probes::LAYER,
        ..View::default()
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

/// Write a PNG small rather than quickly, without its alpha. A model gets it over the network.
pub fn encode_small(image: &Pixels, file: &std::path::Path) -> Result<()> {
    let at = |e: String| Fault::new(e).at(file.to_string_lossy(), 0).fix("check the disk and its permissions");
    let to = std::io::BufWriter::new(std::fs::File::create(file).map_err(|e| at(e.to_string()))?);
    let mut encoder = png::Encoder::new(to, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    let rgb: Vec<u8> = image.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut writer = encoder.write_header().map_err(|e| at(e.to_string()))?;
    writer.write_image_data(&rgb).map_err(|e| at(e.to_string()))?;
    writer.finish().map_err(|e| at(e.to_string()))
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
    use crate::{Light, Material, Mesh, Mood, SkyAir, Start, Step};
    use agentengine_reflect::Reflect;
    use agentengine_world::Transform;

    #[derive(Clone, Reflect)]
    struct Boxes {
        world: World,
        smoothing: Option<Smoothing>,
        /// A picture over all of it.
        page: String,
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
            Ok(Self { world, smoothing: None, page: String::new() })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn draw(&self, frame: &mut Frame) {
            if !self.page.is_empty() {
                let page = Image::new(self.page.as_str(), 320, 180);
                frame.canvas.draw_texture_rect(&page, Rect2::new(Vec2::ZERO, frame.size), false, Color::WHITE, false);
            }
        }
        fn preferences(&self) -> crate::Preferences {
            crate::Preferences { smoothing: self.smoothing, ..Default::default() }
        }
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
        let picture = old.composer.compose(&old.session, &shot, &[]).unwrap();
        let Host { composer, session, .. } = &mut fresh;
        let fresh_live = session.live();
        let mut painter = Painter::new(Arc::new(Gpu::headless().unwrap()), std::path::Path::new(""), true).unwrap();
        let painted = painter.paint(picture, composer, fresh_live, true).unwrap();
        assert_eq!(painter.read(&painted, shot.size).unwrap().mismatches(&first).unwrap(), 0);
    }

    /// The next level can have as many things as the one before, and a window only looks for what has changed.
    #[test]
    fn a_window_shows_the_next_level_and_not_the_colors_of_the_last_one() {
        let level = |color, size| {
            let mut host = host("post");
            let world = &mut host.session.state.game.world;
            let one = world.spawn("one");
            world.with(one, Mesh::cube(size)).with(one, Material::color(color));
            host
        };
        let shot = Shot { exact: false, ..Shot::new([320, 180]) };
        let (mut host, mut next) = (level(Color::rgb(1., 0., 0.), 1.), level(Color::rgb(0., 0., 1.), 2.));
        host.take(&shot).unwrap();
        host.session.state.game.world = next.session.state.game.world.clone();
        let (shown, wanted) = (host.take(&shot).unwrap(), next.take(&shot).unwrap());
        assert_eq!(shown.mismatches(&wanted).unwrap(), 0);
    }

    /// A lamp that was nearer has a finer shadow map, and in a window it keeps that for a while.
    #[test]
    fn shadows_of_lamps_have_nothing_of_the_picture_before() {
        let take = |ways: &mut dyn Iterator<Item = usize>| -> Vec<(usize, Pixels)> {
            let mut host = host("post");
            let world = &mut host.session.state.game.world;
            let [floor, eye] = ["floor", "eye"].map(|name| world.spawn(name));
            world.with(floor, Mesh::cuboid(12., 0.2, 8.)).with(floor, Transform::at(Vec3::new(0., -0.7, 0.)));
            for i in 0..12u8 {
                let post = world.spawn("post");
                let at = Vec3::new(f32::from(i % 4) * 2.2 - 3.3, 0., f32::from(i / 4) * 2. - 2.);
                world.with(post, Mesh::cuboid(0.3, 1.2, 0.3)).with(post, Transform::at(at));
            }
            for x in [-2., 2.5] {
                let lamp = world.spawn("lamp");
                world.with(lamp, Light { shadow: true, ..Light::lamp(Color::rgb(1., 0.8, 0.6), 3., 8.) });
                world.with(lamp, Transform::at(Vec3::new(x, 2., 1.)));
            }
            world.with(eye, crate::Camera::default());
            let mut step = |way: usize| {
                let from = Vec3::new(0., 5. + 5. * way as f32, 4.);
                host.session.state.game.world.with(eye, Transform::at(from).look_at(Vec3::ZERO));
                (way, host.take(&Shot::new([320, 180])).unwrap())
            };
            ways.map(&mut step).collect()
        };
        let mut back = take(&mut (0..6).rev());
        back.reverse();
        for ((way, there), (_, back)) in take(&mut (0..6)).iter().zip(&back) {
            assert_eq!(there.mismatches(back).unwrap(), 0, "step {way}");
        }
    }

    /// Not even with something beside it that looks the same.
    #[test]
    fn a_figure_stands_alone_in_its_picture() {
        let mut host = host("post");
        let world = &mut host.session.state.game.world;
        let (one, two) = (world.spawn("one"), world.spawn("two"));
        world.with(one, Mesh::cube(1.)).with(two, Mesh::cube(1.));
        world.with(two, Transform::at(Vec3::new(1.2, 0., 0.)));
        let bare = |host: &mut Host<Boxes>, page: &str| {
            host.session.state.game.page = page.into();
            let picture = host.take(&Shot::new([320, 180])).unwrap();
            picture.rgba.chunks(4).filter(|pixel| pixel[..3] == [255, 0, 255]).count()
        };
        assert_eq!(bare(&mut host, ""), 0);
        let both = ["figure:one#ff00ff", "figure:two#ff00ff"].map(|page| bare(&mut host, page));
        host.session.state.game.world.despawn(two);
        let alone = bare(&mut host, "figure:one#ff00ff");
        assert!((20_000..55_000).contains(&alone), "{alone} of 57600");
        assert_eq!(both, [alone; 2]);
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

    /// A sky can ask for all of them, and for the edges what the player wants comes first.
    #[test]
    fn occlusion_smoothing_and_a_tone_come_from_the_sky() {
        let mut host = host("boxes");
        let sky = host.session.state.game.world.spawn("sky");
        let mut seen = |wanted: Sky, player| {
            host.session.state.game.world.with(sky, wanted);
            host.session.state.game.smoothing = player;
            host.take(&Shot::new([320, 180])).unwrap()
        };
        let day = || Sky::new(Mood::Day);
        let plain = seen(day(), None);
        let mut apart = |wanted, player| seen(wanted, player).mismatches(&plain).unwrap();
        assert!(apart(Sky { occlusion: 1., ..day() }, None) > 500);
        let best = || Sky { smoothing: Some(Smoothing::Best), ..day() };
        assert!(apart(best(), None) > 0);
        assert_eq!(apart(best(), Some(Smoothing::Samples)), 0);
        assert!(apart(day(), Some(Smoothing::Soft)) > 100);
        let toned = [crate::Tone::Neutral, crate::Tone::Agx].map(|tone| apart(Sky { tone: Some(tone), ..day() }, None));
        assert!(toned[0] > 100 && toned[1] > 10_000, "{toned:?}");
        assert_eq!(apart(day(), None), 0);
    }

    /// A scene that has lamps, with a table of colors in the folder.
    fn at_night(folder: &std::path::Path) -> Host<Boxes> {
        std::fs::create_dir_all(folder.join("assets/looks")).unwrap();
        // Without red.
        let lines = (0..8).map(|i| format!("0 {} {}\n", i / 2 % 2, i / 4));
        let table = lines.fold("LUT_3D_SIZE 2\n".to_owned(), |all, line| all + &line);
        std::fs::write(folder.join("assets/looks/cold.cube"), table).unwrap();
        let mut host = Host::new(Session::<Boxes>::new(1, Some("boxes"), folder.into()).unwrap());
        let world = &mut host.session.state.game.world;
        for (i, x) in [-3.4, 0.4, 3.1].into_iter().enumerate() {
            let lamp = world.spawn(format!("lamp {i}").as_str());
            world.with(lamp, Mesh::ball(0.12)).with(lamp, Transform::at(Vec3::new(x, 2.2, 0.5)));
            world.with(lamp, Material::glowing(Color::rgb(1., 0.8, 0.5), 16.));
        }
        host
    }
    fn dark() -> Sky {
        Sky { tone: Some(crate::Tone::Agx), ..Sky::new(Mood::Night) }
    }

    #[test]
    fn a_part_of_a_picture_has_the_light_of_lamps_beside_it() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = at_night(folder.path());
        let sky = host.session.state.game.world.spawn("sky");
        host.session.state.game.world.with(sky, Sky { bloom: 1., halation: 0.5, vignette: Some(0.5), ..dark() });
        let whole = host.take(&Shot::new([960, 540])).unwrap();
        for (corner, size) in [([500, 60], [200, 120]), ([0, 300], [333, 240]), ([0, 0], [960, 540])] {
            let part = Some(Part { corner, size, zoom: 1. });
            let own = host.take(&Shot { part, ..Shot::new([960, 540]) }).unwrap();
            assert_eq!([own.width, own.height], size);
            let (mut most, mut sum) = (0, 0);
            for (y, row) in own.rgba.chunks((size[0] * 4) as usize).enumerate() {
                let at = (((corner[1] as usize + y) * 960) + corner[0] as usize) * 4;
                for (a, b) in row.iter().zip(&whole.rgba[at..]) {
                    let apart = u32::from(a.abs_diff(*b));
                    (most, sum) = (most.max(apart), sum + apart);
                }
            }
            let mean = f64::from(sum) / own.rgba.len() as f64;
            assert!(mean < 0.6 && most < 12, "{corner:?}: {mean} {most}");
        }
    }

    #[test]
    fn a_table_and_grain_come_from_the_sky() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = at_night(folder.path());
        let sky = host.session.state.game.world.spawn("sky");
        let seen = |host: &mut Host<Boxes>, wanted: Sky| {
            host.session.state.game.world.with(sky, wanted);
            host.take(&Shot::new([320, 180])).unwrap()
        };
        let red = |picture: &Pixels| picture.rgba.iter().step_by(4).map(|v| u64::from(*v)).sum::<u64>();
        let plain = seen(&mut host, dark());
        let cold = || Sky { lut: Some("cold".into()), ..dark() };
        assert!(red(&plain) > 100_000 && red(&seen(&mut host, cold())) == 0);
        // Saved again, it counts at once.
        let file = folder.path().join("assets/looks/cold.cube");
        let table = std::fs::read_to_string(&file).unwrap().replace("\n0 ", "\n1 ");
        std::fs::write(&file, table).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while red(&seen(&mut host, cold())) == 0 && std::time::Instant::now() < until {
            host.composer.library.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(red(&seen(&mut host, cold())), 255 * 320 * 180);
        assert_eq!(host.composer.library.take_faults().len(), 0);
        // One that is not there says so and changes nothing.
        let without = seen(&mut host, Sky { lut: Some("colt".into()), ..dark() });
        assert_eq!(without.mismatches(&plain).unwrap(), 0);
        let told = format!("{:?}", host.session.log(Default::default()));
        assert!(told.contains("colt") && told.contains("cold.cube"), "{told}");

        // A mood has contrast, dark corners and glow for finished colors, and a table for the logarithm gets none of it.
        let log = || Sky { tone: Some(crate::Tone::Log), lut: Some("cold".into()), ..dark() };
        let bare = Sky { contrast: Some(1.), vignette: Some(0.), glow: Some(0.), ..log() };
        let bare = seen(&mut host, bare).rgba;
        assert!(seen(&mut host, log()).rgba == bare && seen(&mut host, Sky { halo: 1., ..log() }).rgba == bare);

        let grain = || Sky { grain: 0.5, ..dark() };
        let first = seen(&mut host, grain());
        assert!(first.mismatches(&plain).unwrap() > 1000);
        assert_eq!(seen(&mut host, grain()).mismatches(&first).unwrap(), 0);
        host.session.state.game.world.with(sky, grain());
        host.session.step();
        assert!(seen(&mut host, grain()).mismatches(&first).unwrap() > 1000, "another tick has another grain");
    }

    /// The mean of many looks like a picture with many times the pixels, made smaller.
    #[test]
    fn a_fine_picture_has_no_steps() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = at_night(folder.path());
        let sky = host.session.state.game.world.spawn("sky");
        host.session.state.game.world.with(sky, dark());
        let shot = Shot::new([240, 135]);
        let large = host.take(&Shot::new([1920, 1080])).unwrap();
        let light = |v: u8| Color::rgb(f64::from(v) / 255., 0., 0.).srgb_to_linear().r;
        let mut wanted = vec![0f32; 240 * 135];
        for (i, pixel) in large.rgba.chunks_exact(4).enumerate() {
            wanted[i / 1920 / 8 * 240 + i % 1920 / 8] += light(pixel[0]) / 64.;
        }
        let far = |picture: &Pixels| -> f32 {
            let all = picture.rgba.iter().step_by(4).zip(&wanted);
            (all.map(|(a, b)| (light(*a) - b).powi(2)).sum::<f32>() / wanted.len() as f32).sqrt()
        };
        let plain = host.take(&shot).unwrap();
        let fine = host.take(&Shot { fine: 16, ..shot.clone() }).unwrap();
        println!("{} {}", far(&plain), far(&fine));
        assert!(far(&fine) < far(&plain) * 0.5, "{} {}", far(&fine), far(&plain));
        assert_eq!(host.take(&Shot { fine: 16, ..shot.clone() }).unwrap().mismatches(&fine).unwrap(), 0);
        assert_eq!(host.take(&shot).unwrap().mismatches(&plain).unwrap(), 0);
        assert!(host.take(&Shot { fine: 65, ..shot }).is_err());
    }

    /// The sky and an entity can have it, and both only in the picture of the player.
    #[test]
    fn air_is_in_the_picture_of_the_player_alone() {
        let mut host = host("boxes");
        let world = &mut host.session.state.game.world;
        let (sky, mist) = (world.spawn("sky"), world.spawn("mist"));
        world.with(mist, Transform::at(Vec3::new(0., 1., 0.)));
        let mut seen = |air: Option<SkyAir>, cloud: Option<f32>, view: &str| {
            let world = &mut host.session.state.game.world;
            world.with(sky, Sky { air, ..Sky::new(Mood::Day) });
            world.remove::<crate::Air>(mist);
            if let Some(density) = cloud {
                world.with(mist, crate::Air { density, ..Default::default() });
            }
            let sight = Sight::parse(&view.into(), host.session.world()).unwrap();
            host.take(&Shot { sight, ..Shot::new([320, 180]) }).unwrap()
        };
        let thick = Some(SkyAir { density: 0.1, ..SkyAir::default() });
        for view in ["top", "game"] {
            let plain = seen(None, None, view);
            let mut apart = |air, cloud| seen(air, cloud, view).mismatches(&plain).unwrap();
            let [all, mist, off] = [apart(thick, None), apart(None, Some(0.5)), apart(None, Some(0.))];
            assert!(
                off == 0 && if view == "top" { all + mist == 0 } else { all > mist && mist > 500 },
                "{view} {all} {mist}"
            );
            assert_eq!(apart(None, None), 0);
        }
    }

    /// It is in the picture of its camera alone, a part of that is as blurred as the whole, and what a game draws over it
    /// stays sharp.
    #[test]
    fn a_focus_blurs_the_scene_of_its_camera() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = at_night(folder.path());
        let world = &mut host.session.state.game.world;
        let (sky, camera) = (world.spawn("sky"), world.spawn("camera"));
        world.with(sky, dark());
        world.with(camera, Transform::at(Vec3::new(0., 1.2, 6.)));
        let lens = Camera { aperture: 1.4, ..Camera::lens(50.) };
        let mut seen = |focus: Option<f32>, view: &str, part: Option<Part>| {
            let focus = focus.map(crate::Focus::At);
            host.session.state.game.world.with(camera, Camera { focus, ..lens });
            let sight = Sight::parse(&view.into(), host.session.world()).unwrap();
            host.take(&Shot { part, sight, ..Shot::new([960, 540]) }).unwrap()
        };
        assert_eq!(seen(Some(2.), "top", None).mismatches(&seen(None, "top", None)).unwrap(), 0);
        let whole = seen(Some(2.), "game", None);
        assert!(whole.mismatches(&seen(None, "game", None)).unwrap() > 20_000);
        let (corner, size) = ([500, 60], [200, 120]);
        let part = seen(Some(2.), "game", Some(Part { corner, size, zoom: 1. }));
        let own = whole.rgba.chunks(960 * 4).skip(60).flat_map(|row| &row[500 * 4..700 * 4]);
        let apart: Vec<_> = part.rgba.iter().zip(own).map(|(a, b)| a.abs_diff(*b)).collect();
        let mean = apart.iter().map(|one| f64::from(*one)).sum::<f64>() / apart.len() as f64;
        assert!(mean < 0.6 && apart.iter().all(|one| *one < 12), "{mean} {:?}", apart.iter().max());
    }

    /// Whoever is behind a wall can be seen through it, the rest of the picture stays, and the shadow too.
    #[test]
    fn what_hides_the_target_of_a_rig_fades() {
        let mut host = host("post");
        let world = &mut host.session.state.game.world;
        let red = |p: &[u8]| u32::from(p[0]) > 2 * u32::from(p[1]);
        let hero = world.spawn("hero");
        world.with(hero, Mesh::cuboid(0.6, 1.8, 0.6)).with(hero, Transform::at(Vec3::new(0., 0.9, 0.)));
        world.with(hero, Material::color(Color::rgb(0.9, 0.05, 0.05)));
        let eye = world.spawn("eye");
        world.with(eye, crate::Camera::default());
        for (name, x) in [("wall", 0.), ("beside", 4.)] {
            let wall = world.spawn(name);
            world.with(wall, Mesh::cuboid(2.5, 3., 0.2)).with(wall, Transform::at(Vec3::new(x, 1.5, 2.)));
        }
        let mut seen = |fades| {
            let rig = crate::Rig { target: Some(hero), distance: Some(7.), fades, ..Default::default() };
            host.session.state.game.world.with(eye, rig);
            host.take(&Shot::new([320, 180])).unwrap()
        };
        let (closed, open) = (seen(0.), seen(1.));
        let reds = |picture: &Pixels| picture.rgba.chunks(4).filter(|p| red(p)).count();
        assert_eq!(reds(&closed), 0);
        assert!(reds(&open) > 200, "{}", reds(&open));
        // The right quarter has the wall that is in nobody's way.
        let right = |picture: &Pixels| -> Vec<u8> {
            picture.rgba.chunks(320 * 4).flat_map(|row| row[270 * 4..].to_vec()).collect()
        };
        assert_eq!(right(&closed), right(&open));
        assert_eq!(seen(0.).mismatches(&closed).unwrap(), 0);
    }

    /// Eight lamps are enough for one thing, and more need `Sky::lamps`.
    #[test]
    fn a_floor_can_have_more_lamps_than_eight() {
        let mut host = host("boxes");
        let world = &mut host.session.state.game.world;
        for i in 0..12 {
            let lamp = world.spawn("");
            world.with(lamp, Light::lamp(Color::WHITE, 3., 3.));
            world.with(lamp, Transform::at(Vec3::new(i as f32 * 1.6 - 8.8, 1.5, 3.)));
        }
        let sky = world.spawn("sky");
        let mut seen = |lamps| {
            host.session
                .state
                .game
                .world
                .with(sky, Sky { lamps, ambient: 0.1, sun_energy: 0., ..Sky::new(Mood::Night) });
            let sight = Sight::parse(&"top".into(), host.session.world()).unwrap();
            host.take(&Shot { sight, ..Shot::new([320, 320]) }).unwrap()
        };
        let bright = |picture: &Pixels| picture.rgba.iter().map(|part| u64::from(*part)).sum::<u64>();
        let (few, many) = (seen(32), seen(33));
        assert!(bright(&many) > bright(&few) * 103 / 100, "{} {}", bright(&many), bright(&few));
        assert_eq!(seen(32).mismatches(&few).unwrap(), 0);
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
                let picture = composer.compose(&session, &shot, &[]).unwrap();
                assert!(picture.faults.is_empty(), "{:?}", picture.faults);
                let painted = painter.paint(picture, &mut composer, session.live(), false).unwrap();
                cells.push(painter.read(&painted, shot.size).unwrap());
                eprintln!("{scene} {mood:?} {:?} {:?}", began.elapsed(), painter.times());
            }
            Pixels::contact_sheet(&cells, 2).unwrap().write_png(folder.join(format!("{scene}.png"))).unwrap();
        }
    }

    /// A picture with the contact shading, and one without.
    fn contact(host: &mut Host<Boxes>, shot: &Shot) -> [Vec<u8>; 2] {
        let gpu = Arc::new(Gpu::headless().unwrap());
        let mut painter = Painter::new(gpu, std::path::Path::new(""), true).unwrap();
        [None, Some("contact")].map(|skip| {
            if let Some(renderer) = &mut painter.renderer {
                renderer.skip = skip.map(str::to_owned);
            }
            let picture = host.composer.compose(&host.session, shot, &[]).unwrap();
            let painted = painter.paint(picture, &mut host.composer, host.session.live(), false).unwrap();
            painter.read(&painted, shot.size).unwrap().rgba
        })
    }

    /// The ground beside a post gets darker towards it, evenly and without grain.
    #[test]
    fn contact_shading_is_smooth() {
        let mut host = host("post");
        let world = &mut host.session.state.game.world;
        let (post, eye) = (world.spawn("post"), world.spawn("eye"));
        world.with(post, Mesh::cuboid(0.2, 1.6, 0.2)).with(post, Transform::at(Vec3::new(0., 0.8, 0.)));
        world.with(eye, crate::Camera::default()).with(eye, Transform::at(Vec3::new(0., 2.5, 5.)).look_at(Vec3::ZERO));
        let [with, without] = contact(&mut host, &Shot::new([1280, 720]));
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

    /// The ground goes on outside of the picture, also where a narrow lens sees no sky.
    #[test]
    fn contact_shading_has_no_dark_rim_with_a_tone() {
        let mut host = host("post");
        let world = &mut host.session.state.game.world;
        let (sky, eye, ground) = (world.spawn("sky"), world.spawn("eye"), world.spawn("ground"));
        world.with(ground, Mesh::plane(200., 200.));
        world.with(sky, crate::Sky { tone: Some(crate::look::Tone::Agx), ..crate::Sky::new(crate::Mood::Day) });
        let place = Transform::at(Vec3::new(0., 8., 18.)).turned(Vec3::RIGHT, -22.);
        world.with(eye, crate::Camera { fov: 18., ..crate::Camera::default() }).with(eye, place);
        let [with, without] = contact(&mut host, &Shot::new([320, 180]));
        let most = with.iter().zip(&without).map(|(with, without)| with.abs_diff(*without)).max();
        assert!(most <= Some(3), "{most:?}");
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
                    let picture = composer.compose(&session, &shot, &[]).unwrap();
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
