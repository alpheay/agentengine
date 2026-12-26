//! What an effect consists of. All of it is data, and `describe` shows these comments to agents.
use crate::amount::{Amount, Curve, Tint};
use agentengine_core::table::Problems;
use agentengine_core::{Color, Vec2, Vec3};
use agentengine_reflect::{Reflect, closest};
use std::collections::BTreeMap;

/// A particle effect: one or more emitters that run together.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Effect {
    /// What it shows, for whoever looks for one. Nothing else reads it.
    pub about: String,
    /// Seconds that it emits. With `loop` it then starts again.
    #[reflect(min = 0.01, max = 3600)]
    pub duration: f32,
    pub r#loop: bool,
    /// Seconds that have passed already when it starts, so that smoke does not begin with nothing.
    #[reflect(min = 0, max = 120)]
    pub warm_up: f32,
    /// For flat games: everything stays in the plane of X and Y. An entity with a `transform2` always does.
    pub flat: bool,
    /// By name. Where two are equally far away, `layer` decides which one covers the other.
    pub emitters: BTreeMap<String, Source>,
}
impl Default for Effect {
    fn default() -> Self {
        Self { about: String::new(), duration: 1., r#loop: true, warm_up: 0., flat: false, emitters: BTreeMap::new() }
    }
}

/// One emitter of an effect. Lengths are metres and times seconds, before the `scale` and `speed` of the entity.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Source {
    /// Particles per second.
    #[reflect(min = 0, max = 10000000)]
    pub rate: f32,
    /// Multiplies `rate` over the `duration`: `[[0, 1], [1, 0]]` fades out.
    pub rate_over_time: Curve,
    /// Particles at the start, all at once.
    #[reflect(max = 1048576)]
    pub burst: u32,
    /// More of them at other times.
    pub bursts: Vec<Burst>,
    /// Particles per metre that the entity moves, for dust behind a wheel.
    #[reflect(min = 0, max = 1000)]
    pub per_metre: f32,
    /// Seconds after the start of the effect until this emitter begins.
    #[reflect(min = 0, max = 600)]
    pub delay: f32,
    /// Emit where the particles of another emitter are born, die or hit something.
    pub after: Option<After>,
    /// The most particles that live at the same time, or 0 for as many as it takes. Above it the oldest go early.
    #[reflect(max = 1048576)]
    pub limit: u32,

    /// Where they appear.
    pub shape: Form,
    /// Moves the shape, from the entity.
    pub offset: Vec3,
    /// Where a cone, disc, line or box points, and the way that particles fly from a point, disc, line or box.
    /// Without it: up, and all around from a point.
    pub direction: Option<Vec3>,
    /// Degrees by which they leave `direction`. Without it they keep to it.
    #[reflect(min = 0, max = 180)]
    pub spread: Option<f32>,
    /// Particles move with the entity. Otherwise they stay behind in the world.
    pub local: bool,

    /// Seconds.
    pub lifetime: Amount,
    /// Metres per second along the direction of the shape. `over_life` slows the whole motion down or up.
    pub speed: Amount,
    /// Added to the motion, turned with the entity.
    pub velocity: Vec3,
    /// How much of the motion of the entity they take along, from 0 to 1.
    pub inherit: f32,
    /// The height of a picture or mesh, in metres.
    pub size: Amount,
    /// Width divided by height.
    #[reflect(min = 0.001, max = 1000)]
    pub aspect: f32,
    pub color: Tint,
    /// Multiplies the alpha of the colour. Without it, particles fade in and out softly. `alpha = 1` keeps them.
    pub alpha: Amount,
    /// Multiplies the colour, for a hotter core with `add`.
    #[reflect(min = 0, max = 100)]
    pub brightness: f32,
    /// Degrees at birth.
    pub angle: Amount,
    /// Degrees per second.
    pub spin: Amount,

    /// Metres per second squared downwards. 9.8 falls like a stone, below 0 rises.
    pub gravity: f32,
    /// How fast the air stops them. At 1 a third of the speed is left after one second.
    #[reflect(min = 0, max = 1000)]
    pub drag: f32,
    /// The motion of the air in the world, in metres per second. It takes `drag` to be carried along.
    pub wind: Vec3,
    /// Swirling air.
    pub turbulence: Option<Turbulence>,
    /// Points that pull or push, up to 4.
    pub attractors: Vec<Attractor>,
    /// Circling around the `direction` through the entity.
    pub orbit: Option<Orbit>,
    /// What stops them.
    pub collide: Option<Collide>,

    pub draw: Draw,
    /// A tail behind each particle.
    pub trail: Option<Trail>,
    /// One of the engine's (`soft`, `disc`, `smoke`, `flame`, `spark`, `flare`, `ring`, `drop`, `splash`, `flake`,
    /// `leaf`, `square`, `streak`), or one that the program has added under this name.
    pub texture: String,
    /// Several pictures in the texture.
    pub sheet: Option<Sheet>,
    pub blend: Blend,
    /// Lit by the sun, the lamps and the ambient light of the scene.
    pub lit: bool,
    /// How dark the shadow of the particles is, from 0 for none to 1: where they cover everything they then let no light
    /// through. They take it from the sun and from lamps with shadows, and also from what is `lit` in the effect itself, so
    /// thick smoke gets dark on the other side. 0.6 is a good start. It costs 0.1 to 0.3 ms, and nothing if no effect of the
    /// game has it. A flat game has no such shadows.
    #[reflect(min = 0, max = 1)]
    pub shadow: f32,
    /// Fades where it reaches into something solid, over this part of its size. 0 gives a hard edge.
    #[reflect(min = 0, max = 10)]
    pub soft: f32,
    /// Fades near to the camera and far away from it.
    pub fade: Fade,
    /// Emitters of one effect with a higher number are drawn over the others.
    #[reflect(min = -100, max = 100)]
    pub layer: i32,
}
impl Default for Source {
    fn default() -> Self {
        Self {
            rate: 0.,
            rate_over_time: Curve::default(),
            burst: 0,
            bursts: Vec::new(),
            per_metre: 0.,
            delay: 0.,
            after: None,
            limit: 0,
            shape: Form::Point,
            offset: Vec3::ZERO,
            direction: None,
            spread: None,
            local: false,
            lifetime: 1.0.into(),
            speed: 1.0.into(),
            velocity: Vec3::ZERO,
            inherit: 0.,
            size: 0.1.into(),
            aspect: 1.,
            color: Color::WHITE.into(),
            alpha: Amount::from(1.).over_life([(0., 0.), (0.1, 1.), (0.6, 1.), (1., 0.)]),
            brightness: 1.,
            angle: 0.0.into(),
            spin: 0.0.into(),
            gravity: 0.,
            drag: 0.,
            wind: Vec3::ZERO,
            turbulence: None,
            attractors: Vec::new(),
            orbit: None,
            collide: None,
            draw: Draw::Billboard,
            trail: None,
            texture: "soft".into(),
            sheet: None,
            blend: Blend::Alpha,
            lit: false,
            shadow: 0.,
            soft: 0.5,
            fade: Fade::default(),
            layer: 0,
        }
    }
}

/// Many particles at once.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Burst {
    /// Seconds after the start.
    #[reflect(min = 0, max = 3600)]
    pub at: f32,
    #[reflect(max = 1048576)]
    pub count: u32,
    /// How often, `every` so many seconds.
    #[reflect(min = 1, max = 1000)]
    pub times: u32,
    #[reflect(min = 0, max = 3600)]
    pub every: f32,
}
impl Default for Burst {
    fn default() -> Self {
        Self { at: 0., count: 10, times: 1, every: 0.1 }
    }
}

/// Particles that come from other particles.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct After {
    /// The name of the other emitter.
    pub emitter: String,
    pub on: Event,
    /// Particles for each event.
    #[reflect(min = 1, max = 256)]
    pub count: u32,
    /// How often it happens at all, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub chance: f32,
    /// How much of the motion of the other particle they take along.
    pub inherit: f32,
}
impl Default for After {
    fn default() -> Self {
        Self { emitter: String::new(), on: Event::Death, count: 1, chance: 1., inherit: 0. }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Event {
    Birth,
    /// Of age or because of a collision.
    Death,
    /// The first time that it touches something.
    Hit,
}

/// Where particles appear, and which way they fly.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Form {
    /// All around, or in a `direction`.
    Point,
    /// Outwards.
    Sphere {
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
        /// Only on the surface.
        #[reflect(default)]
        shell: bool,
    },
    /// In `direction`.
    Box {
        #[reflect(default = Vec3::ONE)]
        size: Vec3,
        #[reflect(default)]
        shell: bool,
    },
    /// Apart from each other, up to `angle` degrees from `direction`.
    Cone {
        #[reflect(default = 20.0, min = 0, max = 89)]
        angle: f32,
        /// Of its narrow end.
        #[reflect(default)]
        radius: f32,
        /// They appear up to this far inside.
        #[reflect(default)]
        length: f32,
    },
    /// A flat circle that `direction` is upright on.
    Disc {
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
        /// The part in the middle without particles, from 0 to 1. At 1 only the edge is left.
        #[reflect(default, min = 0, max = 1)]
        hole: f32,
        /// Metres per second away from the middle, instead of along `direction`.
        #[reflect(default)]
        outwards: bool,
    },
    /// Along X, in the middle of the entity. They fly in `direction`.
    Line {
        #[reflect(default = 1.0, min = 0)]
        length: f32,
    },
    /// From the surface of a mesh, along its normals: `cube`, `ball`, `shard`, or one that the program has added.
    Mesh { name: String },
}

/// Air that swirls without gathering particles anywhere.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Turbulence {
    /// Metres per second.
    #[reflect(min = 0, max = 1000)]
    pub strength: f32,
    pub over_life: Curve,
    /// Metres from one swirl to the next.
    #[reflect(min = 0.01, max = 1000)]
    pub size: f32,
    /// How fast the pattern changes: 1 is a new one about every second.
    #[reflect(min = 0, max = 100)]
    pub change: f32,
}
impl Default for Turbulence {
    fn default() -> Self {
        Self { strength: 0.5, over_life: Curve::default(), size: 1., change: 0.3 }
    }
}

/// A point that pulls.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Attractor {
    /// From the entity.
    pub position: Vec3,
    /// Metres per second squared. Below 0 it pushes away.
    pub strength: f32,
    /// The pull ends at this distance.
    #[reflect(min = 0.01, max = 10000)]
    pub reach: f32,
    /// Particles this near to it die.
    #[reflect(min = 0)]
    pub swallow: f32,
}
impl Default for Attractor {
    fn default() -> Self {
        Self { position: Vec3::ZERO, strength: 5., reach: 10., swallow: 0. }
    }
}

/// Motion in circles, on top of all other motion.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Orbit {
    /// Degrees per second.
    pub turn: f32,
    /// Metres per second away from the axis.
    pub outwards: f32,
}
impl Default for Orbit {
    fn default() -> Self {
        Self { turn: 90., outwards: 0. }
    }
}

/// What particles bounce off. An entity with a `floor` puts that in the place of the planes.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Collide {
    /// Up to 4.
    pub planes: Vec<Ground>,
    /// Everything solid in the last picture. What the camera does not see stops nothing, and so another camera gives
    /// other particles: the only part of an effect that a jump to a tick does not repeat.
    pub depth: bool,
    /// The part of the speed that is left when it bounces. At 0 it slides.
    #[reflect(min = 0, max = 1)]
    pub bounce: f32,
    /// The part of the speed along the surface that is lost.
    #[reflect(min = 0, max = 1)]
    pub friction: f32,
    /// They die when they touch something.
    pub die: bool,
}
impl Default for Collide {
    fn default() -> Self {
        Self { planes: Vec::new(), depth: false, bounce: 0.4, friction: 0.2, die: false }
    }
}

/// An endless plane. Particles stay on the side of its normal.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Ground {
    /// From the place of the entity, but not turned with it.
    pub point: Vec3,
    pub normal: Vec3,
}
impl Default for Ground {
    fn default() -> Self {
        Self { point: Vec3::ZERO, normal: Vec3::UP }
    }
}

/// What stands for a particle in the picture.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Draw {
    /// A picture that faces the camera.
    Billboard,
    /// A picture that is drawn out along its motion, for sparks and rain.
    Stretched {
        /// Its length for each metre per second. It is never shorter than `size`.
        #[reflect(default = 0.05, min = 0, max = 10)]
        by_speed: f32,
    },
    /// Flat on the ground.
    Horizontal,
    /// Upright, and turned to the camera only about Y.
    Vertical,
    /// `quad`, `cube`, `ball`, `shard`, or one that the program has added under this name. It tumbles by `spin`.
    Mesh { name: String },
    /// A band from each particle to the one that was born before it. They should have the same `lifetime`.
    Ribbon {
        /// Metres after which the texture repeats. At 0 it runs once from birth to death.
        #[reflect(default, min = 0)]
        tile: f32,
    },
    /// Nothing, for particles that only have a `trail` or that others come `after`.
    Nothing,
}

/// A tail that follows each particle.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Trail {
    /// How long ago its end is.
    #[reflect(min = 0.01, max = 60)]
    pub seconds: f32,
    /// How finely it bends.
    #[reflect(min = 2, max = 64)]
    pub points: u32,
    /// Of the size of the particle.
    #[reflect(min = 0, max = 100)]
    pub width: f32,
    /// Gets thin towards the end.
    pub taper: bool,
    /// Multiplies the colour of the particle at the end of the tail. Between there and the particle it blends over.
    pub end: Color,
}
impl Default for Trail {
    fn default() -> Self {
        Self { seconds: 0.4, points: 12, width: 0.6, taper: true, end: Color::new(1., 1., 1., 0.) }
    }
}

/// Pictures in rows, from the top left.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sheet {
    #[reflect(min = 1, max = 256)]
    pub columns: u32,
    #[reflect(min = 1, max = 256)]
    pub rows: u32,
    /// How many of them are used, or 0 for all.
    pub frames: u32,
    pub play: Play,
    /// Blend each one over into the next.
    pub smooth: bool,
}
impl Default for Sheet {
    fn default() -> Self {
        Self { columns: 4, rows: 4, frames: 0, play: Play::OverLife, smooth: true }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub enum Play {
    /// Once from birth to death.
    OverLife,
    /// Again and again, from another picture for each particle.
    Loop { per_second: f32 },
    /// Each particle keeps one of them.
    Random,
}

/// How a particle covers what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Blend {
    /// Covers by its alpha, for smoke and dust. Sorted from back to front.
    Alpha,
    /// Only makes brighter, for fire and light.
    Add,
    /// Covers by its alpha, with the colour already multiplied by it in the texture. Sorted.
    Premultiplied,
    /// Covers everything behind it where the texture is not empty, for debris and leaves.
    Solid,
}

/// Distances from the camera in metres. `[0, 0]` changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Fade {
    /// Nothing is seen up to the first distance, and everything from the second.
    pub near: Vec2,
    /// Everything is seen up to the first distance, and nothing from the second.
    pub far: Vec2,
}

/// The most emitters that one effect can have.
pub const EMITTERS: usize = 32;
/// How many generations of particles can follow each other by `after`.
pub const GENERATIONS: usize = 4;

impl Effect {
    /// What the types cannot say. Keys are separated by dots.
    pub(crate) fn check(&self, problems: &mut Problems) {
        if self.emitters.is_empty() {
            problems.at("emitters", "the effect has no emitters", "add one, such as `[emitters.smoke]`");
        }
        if self.emitters.len() > EMITTERS {
            problems.at("emitters", format!("{} emitters", self.emitters.len()), format!("use up to {EMITTERS}"));
        }
        for (name, source) in &self.emitters {
            let mut at = |key: &str, cause: String, fix: &str| {
                problems.at(format!("emitters.{name}.{key}"), cause, fix);
            };
            source.check(&mut at);
            if let Some(after) = &source.after {
                if !self.emitters.contains_key(&after.emitter) {
                    let known = self.emitters.keys().filter(|key| *key != name).map(String::as_str);
                    let cause = format!("there is no emitter `{}`", after.emitter);
                    at("after.emitter", cause, &closest(&after.emitter, known));
                } else if self.generation(name).is_none() {
                    let cause = format!("`after` leads back to `{name}`, or through more than {GENERATIONS} emitters");
                    at("after.emitter", cause, "let the chain begin with an emitter that has a `rate` or a `burst`");
                }
            }
        }
    }

    /// How many emitters are before this one in its chain of `after`.
    pub(crate) fn generation(&self, name: &str) -> Option<usize> {
        let mut source = self.emitters.get(name)?;
        for generation in 0..GENERATIONS {
            let Some(after) = &source.after else { return Some(generation) };
            source = self.emitters.get(&after.emitter)?;
        }
        None
    }
}

impl Source {
    pub(crate) fn way(&self) -> Vec3 {
        self.direction.unwrap_or(Vec3::UP)
    }
    /// Degrees by which particles leave their way.
    pub(crate) fn spreads(&self) -> f32 {
        let around = self.shape == Form::Point && self.direction.is_none();
        self.spread.unwrap_or(if around { 180. } else { 0. })
    }
    fn check(&self, at: &mut dyn FnMut(&str, String, &str)) {
        let emits = self.rate > 0. || self.burst > 0 || self.per_metre > 0. || self.bursts.iter().any(|b| b.count > 0);
        if !emits && self.after.is_none() {
            at("rate", "it emits nothing".into(), "give it a `rate`, a `burst`, `per_metre` or `after`");
        }
        if emits && self.after.is_some() {
            at("after", "it has both `after` and a `rate` or `burst`".into(), "use two emitters");
        }
        let positive = |amount: &Amount| amount.limits().0 >= 0. && amount.limits().1 > 0.;
        let finite = |amount: &Amount| amount.limits().0.is_finite() && amount.limits().1.is_finite();
        if !(self.lifetime.low > 0. && self.lifetime.low <= self.lifetime.high && self.lifetime.high <= 600.) {
            at("lifetime", "a lifetime must be above 0 and up to 600 seconds".into(), "write `1.5` or `[1, 2]`");
        }
        if !self.lifetime.over_life.points().is_empty() {
            at("lifetime", "a lifetime cannot change over the life".into(), "write only a number or a range");
        }
        if !positive(&self.size) || !finite(&self.size) {
            let cause = format!("the size is {} to {}, so nothing is seen", self.size.limits().0, self.size.limits().1);
            at("size", cause, "use sizes from 0, and at some time above it");
        }
        for (name, amount) in [("speed", &self.speed), ("angle", &self.angle), ("spin", &self.spin)] {
            if !finite(amount) {
                at(name, "a number is not finite".into(), "use ordinary numbers");
            }
        }
        let limits = self.alpha.limits();
        if limits.1 <= 0. || !finite(&self.alpha) {
            at("alpha", "the alpha never gets above 0, so nothing is seen".into(), "use up to 1");
        }
        let start = self.color.starts().iter().any(|c| c.a > 0.);
        let later = self.color.over_life.is_empty() || self.color.over_life.iter().any(|p| p.1.a > 0.);
        if !(start && later) {
            let fix = "give the colour an alpha above 0, or leave the last two digits of `#rrggbbaa` away";
            at("color", "the colour is transparent all the time, so nothing is seen".into(), fix);
        }
        if self.way().is_zero_approx() || !self.way().is_finite() {
            at("direction", "the direction has no length".into(), "use [0, 1, 0] for up, or [0, 0, -1] for forward");
        }
        if self.wind != Vec3::ZERO && self.drag == 0. {
            at("wind", "the wind moves nothing without `drag`".into(), "add `drag = 1`");
        }
        if self.attractors.len() > 4 {
            at("attractors", format!("{} attractors", self.attractors.len()), "use up to 4");
        }
        if let Some(collide) = &self.collide {
            if collide.planes.len() > 4 {
                at("collide.planes", format!("{} planes", collide.planes.len()), "use up to 4");
            }
            for (i, plane) in collide.planes.iter().enumerate() {
                if plane.normal.is_zero_approx() {
                    at(&format!("collide.planes.{i}.normal"), "the normal has no length".into(), "use [0, 1, 0]");
                }
            }
        }
        for (key, [begin, end]) in [("near", self.fade.near.to_array()), ("far", self.fade.far.to_array())] {
            if !(0. <= begin && begin <= end) {
                let cause = format!("the fade goes from {begin} to {end}");
                at(&format!("fade.{key}"), cause, "write the smaller distance first");
            }
        }
        if let Some(sheet) = &self.sheet
            && sheet.frames > sheet.columns * sheet.rows
        {
            let cause = format!("{} frames in {} cells", sheet.frames, sheet.columns * sheet.rows);
            at("sheet.frames", cause, "use 0 for all");
        }
        if self.draw == Draw::Nothing && self.trail.is_none() && self.after.is_some() {
            at("draw", "it draws nothing and has no `trail`".into(), "give it a `trail` or another `draw`");
        }
        if self.blend == Blend::Solid && (self.trail.is_some() || matches!(self.draw, Draw::Ribbon { .. })) {
            at("blend", "a trail or ribbon cannot be solid".into(), "use `alpha` or `add`");
        }
    }
}
