//! Pictures and signs on whatever is there.
use agentengine_core::{Basis, Color, Tick, Vec2, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, Transform, World};

/// Shapes that need no picture. Their top is at -Z of the entity, forward. Widths are in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Mark {
    /// Strong in the middle and gone at the edge. In black it is the shadow of something that has none.
    #[default]
    Dot,
    Circle,
    Ring {
        #[reflect(default = 0.08, min = 0)]
        width: f32,
        /// How much of the color lies inside, from 0 to 1.
        #[reflect(default, min = 0, max = 1)]
        fill: f32,
    },
    /// A piece of a cake that opens forward, for what somebody sees or strikes.
    Sector {
        /// In degrees, all of it.
        #[reflect(default = 90.0, min = 1, max = 360)]
        angle: f32,
        /// Where it begins, as a share of the radius.
        #[reflect(default, min = 0, max = 1)]
        inner: f32,
        /// Of its outline.
        #[reflect(default = 0.06, min = 0)]
        width: f32,
        #[reflect(default = 0.3, min = 0, max = 1)]
        fill: f32,
    },
    /// Points forward.
    Arrow {
        /// How much of the length the head takes.
        #[reflect(default = 0.45, min = 0, max = 1)]
        head: f32,
        /// How wide the shaft is, compared to the head.
        #[reflect(default = 0.4, min = 0, max = 1)]
        shaft: f32,
    },
    Cross {
        #[reflect(default = 0.12, min = 0)]
        width: f32,
    },
    /// The outline of a cell of a grid.
    Square {
        #[reflect(default = 0.06, min = 0)]
        width: f32,
        #[reflect(default, min = 0, max = 1)]
        fill: f32,
        /// How much of each side is open in its middle, so that only the corners are left.
        #[reflect(default, min = 0, max = 1)]
        gap: f32,
    },
    /// A blot with drops around it: paint, mud or water.
    Splat {
        #[reflect(default = 0.5, min = 0, max = 1)]
        rough: f32,
    },
    /// Black in the middle with a ragged edge of soot.
    Scorch,
    /// Of a bullet: a dark hole in a paler, broken rim.
    Hole,
    /// The sole of a left or a right shoe.
    Foot {
        #[reflect(default)]
        right: bool,
    },
}

/// What a [`Decal`] is painted on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Paints {
    /// Whatever stands still: not on figures, characters and bodies that move.
    #[default]
    Scenery,
    Everything,
}

/// Paints a picture or a sign on what is below its entity, without changing that: scorch marks, footprints, puddles,
/// the circle around a target. It looks down along -Y, so on level ground it needs no turn. For a wall turn it, or
/// call `step.decal` with the normal of the wall.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Decal {
    pub shape: Mark,
    /// A file below `assets` in place of the shape. Its alpha says where there is something.
    pub picture: Option<String>,
    /// A file with bumps that belongs to the picture.
    pub normal: Option<String>,
    /// The alpha says how strong it is, and a picture is multiplied with it. `null` is thin black for a shape and
    /// white for a picture.
    pub color: Option<Color>,
    /// Along x and z, in metres.
    pub size: Vec2,
    /// How far it reaches above and below its entity, in metres.
    #[reflect(min = 0.001)]
    pub depth: f32,
    /// How soft the edge of a shape is, in metres.
    #[reflect(min = 0)]
    pub soft: f32,
    /// 0 is wet, 1 is dry.
    #[reflect(min = 0, max = 1)]
    pub roughness: f32,
    /// How much it shines by itself: 0 is only lit by others, and at 1 a sign has its color in the dark too.
    #[reflect(min = 0)]
    pub glow: f32,
    /// Surfaces that are turned away further than this many degrees stay clean. At 90 a sign is also on the blades of
    /// grass.
    #[reflect(min = 1, max = 90)]
    pub angle: f32,
    /// For how many seconds it stays before it fades. 0 is for ever.
    #[reflect(min = 0)]
    pub life: f32,
    /// How many seconds it takes to fade.
    #[reflect(min = 0)]
    pub fade: f32,
    /// Those with a higher number lie on top.
    #[reflect(min = -100, max = 100)]
    pub priority: i32,
    pub on: Paints,
    /// The tick in which it appeared, once it is known.
    #[reflect(memory)]
    pub since: Option<u64>,
}

impl Default for Decal {
    fn default() -> Self {
        Self {
            shape: Mark::Dot,
            picture: None,
            normal: None,
            color: None,
            size: Vec2::ONE,
            depth: 0.5,
            soft: 0.02,
            roughness: 0.9,
            glow: 0.,
            angle: 65.,
            life: 0.,
            fade: 0.,
            priority: 0,
            on: Paints::Scenery,
            since: None,
        }
    }
}

/// The looks that need no file.
pub const NAMES: [&str; 12] =
    ["scorch", "hole", "footprint", "puddle", "splat", "shadow", "target", "ring", "cursor", "cone", "arrow", "cross"];

impl Decal {
    /// A look of the engine by its name, one of [`NAMES`].
    pub fn named(name: &str) -> Option<Self> {
        let sign = |shape, color: u32| Self {
            shape,
            color: Some(Color::hex(color)),
            glow: 1.,
            roughness: 1.,
            depth: 1.,
            priority: 20,
            ..Self::default()
        };
        let mark = |shape, color: u32| Self { shape, color: Some(Color::hex(color)), ..Self::default() };
        Some(match name {
            "scorch" => Self { life: 20., fade: 5., ..mark(Mark::Scorch, 0x120d0ae6) },
            "hole" => Self { life: 30., fade: 4., depth: 0.12, priority: 5, ..mark(Mark::Hole, 0x15110fff) },
            "footprint" => Self { life: 12., fade: 6., depth: 0.15, ..mark(Mark::Foot { right: false }, 0x1e140c80) },
            "puddle" => {
                Self { roughness: 0.05, depth: 0.2, angle: 30., ..mark(Mark::Splat { rough: 0.25 }, 0x1c262c80) }
            }
            "splat" => Self { roughness: 0.35, ..mark(Mark::Splat { rough: 0.6 }, 0x2f7fd6ff) },
            "shadow" => Self { angle: 80., depth: 1.5, priority: -20, ..mark(Mark::Dot, 0x0a0c1299) },
            "target" => sign(Mark::Ring { width: 0.1, fill: 0.18 }, 0xe5432eff),
            "ring" => sign(Mark::Ring { width: 0.07, fill: 0. }, 0x5fd16bff),
            "cursor" => sign(Mark::Square { width: 0.07, fill: 0.12, gap: 0.5 }, 0xffe08aff),
            "cone" => sign(Mark::Sector { angle: 70., inner: 0., width: 0.05, fill: 0.25 }, 0xf08a3cff),
            "arrow" => sign(Mark::Arrow { head: 0.45, shaft: 0.4 }, 0xf4f1e6ff),
            "cross" => sign(Mark::Cross { width: 0.14 }, 0xd8362fff),
            _ => return None,
        })
    }
    /// Its color, or the usual one.
    pub fn paint(&self) -> Color {
        let usual = if self.picture.is_some() { Color::WHITE } else { Color::rgb(0., 0., 0.).with_alpha(0.6) };
        self.color.unwrap_or(usual)
    }
    /// How strong it still is at a tick, from 0 to 1.
    pub fn strength(&self, tick: f64) -> f64 {
        let Some(since) = self.since.filter(|_| self.life > 0. || self.fade > 0.) else { return 1. };
        let age = (tick - since as f64) * Tick::DT - f64::from(self.life);
        if age <= 0. { 1. } else { (1. - age / f64::from(self.fade).max(1e-6)).clamp(0., 1.) }
    }
}

/// Marks what `step.decal` has made, so that there are never too many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
pub struct Played;

/// The most that [`play`] leaves in a world. The oldest go first.
pub const MOST_PLAYED: usize = 400;

/// The pose of a decal on a surface: it looks against the normal, and its top points up along a wall or north on the
/// ground.
pub fn pose(at: Vec3, normal: Vec3) -> Transform {
    let up = if normal.length_squared() > 1e-9 { normal.normalized() } else { Vec3::UP };
    let ahead = if up.y.abs() > 0.8 { Vec3::FORWARD } else { Vec3::UP };
    let back = (up * up.dot(ahead) - ahead).normalized();
    let basis = Basis::from_columns(up.cross(back), up, back);
    Transform { position: at, rotation: basis.get_rotation_quaternion(), ..Transform::default() }
}

/// Paint once, at a place with a normal, this many metres wide. The entity that comes back goes by itself after its
/// life, and before that if there are more than [`MOST_PLAYED`].
pub fn play(world: &mut World, look: Decal, at: Vec3, normal: Vec3, size: f32, tick: u64) -> Entity {
    let old: Vec<Entity> = world.all::<Played>().map(|(entity, _)| entity).collect();
    if old.len() >= MOST_PLAYED {
        let born = |entity: &Entity| world.get::<Decal>(*entity).and_then(|decal| decal.since).unwrap_or(0);
        if let Some(oldest) = old.iter().copied().min_by_key(born) {
            world.despawn(oldest);
        }
    }
    let entity = world.spawn_unnamed();
    // It keeps its shape.
    let long = look.size.y / look.size.x.max(1e-6);
    world.insert(entity, pose(at, normal));
    world.insert(entity, Decal { size: Vec2::new(size, size * long), since: Some(tick), ..look });
    world.insert(entity, Played);
    entity
}

/// After each tick: note when new ones have appeared, and take away what has faded.
pub fn sweep(world: &mut World, tick: u64) {
    if world.first::<Decal>().is_none() {
        return;
    }
    let mut new = Vec::new();
    let mut gone = Vec::new();
    for (entity, decal) in world.all::<Decal>() {
        if decal.since.is_none() && (decal.life > 0. || decal.fade > 0.) {
            new.push(entity);
        } else if decal.strength(tick as f64) <= 0. {
            gone.push(entity);
        }
    }
    for entity in new {
        if let Some(decal) = world.get_mut::<Decal>(entity) {
            decal.since = Some(tick);
        }
    }
    for entity in gone {
        // An entity that is more than its decal stays.
        if world.has::<Played>(entity) {
            world.despawn(entity);
        } else {
            world.remove::<Decal>(entity);
        }
    }
}
