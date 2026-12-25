//! Where things grow: the same places for the same numbers, on every computer.
use crate::field::{Field, Spot};
use crate::noise::{hash, layers, mix, step, unit};
use crate::plants::Plant;
use agentengine_core::{Basis, Color, Quat, Transform3D, Vec2, Vec3, jobs};
use agentengine_reflect::{Component, Reflect};

/// Which places are good enough.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Limits {
    /// The least and the most slope of the ground in degrees.
    #[reflect(min = 0, max = 90)]
    pub slope: [f32; 2],
    /// Only between these heights above the terrain, such as above the water of a lake.
    pub height: Option<[f32; 2]>,
    /// How many metres it keeps away from painted paths and shores.
    #[reflect(min = 0)]
    pub paths: f32,
    /// 0 is evenly everywhere, 1 is only in groups with nothing between them.
    #[reflect(min = 0, max = 1)]
    pub clumps: f32,
    /// From one group to the next, in metres.
    #[reflect(min = 0.5)]
    pub clump_width: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { slope: [0., 38.], height: None, paths: 1., clumps: 0., clump_width: 30. }
    }
}

/// Many things over a terrain, or over the plane or box of the same entity: a forest, stones, bushes. On the entity of
/// a terrain, or attached to it, it covers all of that. Elsewhere it takes the terrain below it, and `radius` or `area`
/// say how far it reaches.
///
/// The same numbers always give the same places. For a meadow there is [`Grass`].
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Scatter {
    /// Made in code, if there are no `models` and no `prefabs`.
    pub plant: Plant,
    /// Files below `assets` in place of `plant`, such as `models/oak.glb`. Several are mixed.
    pub models: Vec<String>,
    /// Prefabs in place of `plant`. Each becomes an entity with all that it can do, so not more than 1000.
    /// Their files say `spawned = true`.
    pub prefabs: Vec<String>,
    /// How many there would be on 10 x 10 metres where every place is good.
    #[reflect(min = 0)]
    pub density: f32,
    /// The least distance between two, in metres. It can make them fewer.
    #[reflect(min = 0)]
    pub spacing: f32,
    /// The smallest and the largest, compared to the shape or the file.
    #[reflect(min = 0.001)]
    pub size: [f32; 2],
    /// Each is turned by up to this many degrees.
    #[reflect(min = 0, max = 360)]
    pub turn: f32,
    /// 0 stands upright, 1 stands straight out of the slope.
    #[reflect(min = 0, max = 1)]
    pub lean: f32,
    /// How deep it stands in the ground, in metres.
    pub sink: f32,
    /// How far it reaches from the entity. Without `radius` and `area` it covers all the ground.
    #[reflect(min = 0)]
    pub radius: Option<f32>,
    /// The same as a rectangle, along x and z.
    pub area: Option<Vec2>,
    pub limits: Limits,
    /// Another number is another forest.
    pub seed: u32,
    /// Of leaves in the shade, or of the sides of a stone. Without it the plant decides.
    pub color: Option<Color>,
    /// Of what the light reaches from above.
    pub tops: Option<Color>,
    /// How much the colors differ from one to the next.
    #[reflect(min = 0, max = 1)]
    pub variety: f32,
    /// Snow or sand on everything that looks up: 0 is none, 1 is thick.
    #[reflect(min = 0, max = 1)]
    pub cover: f32,
    pub cover_color: Color,
    /// Stops bodies, and walkers go around it. Without it trees, rocks and models do and bushes do not.
    pub solid: Option<bool>,
    /// How much it moves in the [`Wind`](crate::Wind). Without it plants do, and rocks and models do not.
    #[reflect(min = 0)]
    pub sway: Option<f32>,
    /// Where it has vanished, in metres from the eye. 0 is never.
    #[reflect(min = 0)]
    pub distance: f32,
    /// Flat triangles with one shade each.
    pub faceted: bool,
    pub shadow: bool,
}

impl Default for Scatter {
    fn default() -> Self {
        Self {
            plant: Plant::Tree,
            models: Vec::new(),
            prefabs: Vec::new(),
            density: 1.,
            spacing: 2.,
            size: [0.8, 1.25],
            turn: 360.,
            lean: 0.,
            sink: 0.,
            radius: None,
            area: None,
            limits: Limits::default(),
            seed: 0,
            color: None,
            tops: None,
            variety: 0.4,
            cover: 0.,
            cover_color: Color::rgb(0.95, 0.97, 1.),
            solid: None,
            sway: None,
            distance: 0.,
            faceted: false,
            shadow: true,
        }
    }
}

impl Scatter {
    pub fn is_solid(&self) -> bool {
        self.prefabs.is_empty() && self.solid.unwrap_or_else(|| !self.models.is_empty() || self.plant.is_solid())
    }
    /// How many different things it places.
    pub fn kinds(&self) -> u32 {
        let own = if self.models.is_empty() { crate::plants::FORMS as usize } else { self.models.len() };
        (if self.prefabs.is_empty() { own } else { self.prefabs.len() }) as u32
    }
}

/// A meadow with one entity: blades of grass and flowers, made in code, that move in the [`Wind`](crate::Wind) and give
/// way to whoever walks through them. It covers the ground as [`Scatter`] does, and it is not solid.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Grass {
    /// Of a blade, in metres.
    #[reflect(min = 0.01)]
    pub height: f32,
    /// Of a blade at its root, in metres.
    #[reflect(min = 0.001)]
    pub width: f32,
    /// Blades on a square metre near the eye. Further away there are fewer and wider ones.
    #[reflect(min = 0)]
    pub density: f32,
    /// At the root. Without it the color of the ground, if that is a terrain with a look.
    pub color: Option<Color>,
    pub tips: Option<Color>,
    /// How much of the meadow has gone dry, in large soft spots.
    #[reflect(min = 0, max = 1)]
    pub dry: f32,
    pub dry_color: Color,
    /// Flowers on a square metre.
    #[reflect(min = 0)]
    pub flowers: f32,
    /// Each flower has one of these.
    pub flower_colors: Vec<Color>,
    /// How far it reaches from the entity. Without `radius` and `area` it covers all the ground.
    #[reflect(min = 0)]
    pub radius: Option<f32>,
    pub area: Option<Vec2>,
    pub limits: Limits,
    pub seed: u32,
    /// Where it has vanished, in metres from the eye.
    #[reflect(min = 1)]
    pub distance: f32,
}

impl Default for Grass {
    fn default() -> Self {
        Self {
            height: 0.36,
            width: 0.026,
            density: 160.,
            color: None,
            tips: None,
            dry: 0.25,
            dry_color: Color::hex(0xc2b45eff),
            flowers: 0.,
            flower_colors: [0xf7f3e8ff, 0xf2c14eff, 0xd96c8aff, 0x8a7fd6ff].map(Color::hex).into(),
            radius: None,
            area: None,
            limits: Limits { slope: [0., 34.], paths: 0.1, clumps: 0.15, ..Limits::default() },
            seed: 0,
            distance: 90.,
        }
    }
}

/// Nothing is scattered here: room for a house or a view. It counts from its entity, for all [`Scatter`] and
/// [`Grass`], or only for that on the entities it names.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Clearing {
    #[reflect(min = 0)]
    pub radius: f32,
    /// Along x and z, for a place with corners instead.
    pub size: Option<Vec2>,
    /// How ragged its edge is, in metres.
    #[reflect(min = 0)]
    pub soft: f32,
    /// The names of the entities whose plants stay away. Empty is all.
    pub of: Vec<String>,
}

impl Default for Clearing {
    fn default() -> Self {
        Self { radius: 8., size: None, soft: 1.5, of: Vec::new() }
    }
}

/// How the air moves, for [`Grass`] and [`Scatter`]. The first one of a world counts, and without one there is a light
/// breeze.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Wind {
    /// Where it blows to, around from north (-Z) by east (+X), in degrees.
    pub toward: f32,
    /// 0 is still, 1 is a storm.
    #[reflect(min = 0, max = 2)]
    pub strength: f32,
    /// How uneven it is.
    #[reflect(min = 0, max = 1)]
    pub gusts: f32,
}

impl Default for Wind {
    fn default() -> Self {
        Self { toward: 65., strength: 0.3, gusts: 0.5 }
    }
}

/// A place that a rule reaches: a clearing, or where a scatter grows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    /// From the ground to the zone, both seen from above.
    pub to: [[f64; 2]; 3],
    /// Its middle on the ground, and how far it reaches there in any direction.
    pub middle: [f64; 2],
    pub reach: f64,
    pub radius: f64,
    pub half: Option<[f64; 2]>,
    pub soft: f64,
}

impl Zone {
    /// Metres to its edge. Below 0 is inside.
    pub fn away(&self, x: f64, z: f64) -> f64 {
        let [right, down, at] = self.to;
        let (u, v) = (right[0] * x + down[0] * z + at[0], right[1] * x + down[1] * z + at[1]);
        match self.half {
            Some([wide, long]) => {
                let (u, v) = (u.abs() - wide, v.abs() - long);
                let out = (u.max(0.) * u.max(0.) + v.max(0.) * v.max(0.)).sqrt();
                out + u.max(v).min(0.)
            }
            None => (u * u + v * v).sqrt() - self.radius,
        }
    }
}

/// What something grows on, seen from its middle.
#[derive(Clone, Copy, Debug)]
pub enum Floor<'a> {
    Land(&'a Field),
    /// Level, this many metres along x and z.
    Level(Vec2),
}

impl Floor<'_> {
    pub fn size(&self) -> Vec2 {
        match self {
            Self::Land(field) => field.size,
            Self::Level(size) => *size,
        }
    }
    pub fn spot(&self, x: f64, z: f64) -> Option<Spot> {
        match self {
            Self::Land(field) => field.spot(x, z),
            Self::Level(size) => (x.abs() * 2. <= size.x.into() && z.abs() * 2. <= size.y.into()).then_some(Spot {
                height: 0.,
                normal: Vec3::UP,
                paint: [0.; 4],
            }),
        }
    }
}

/// All that decides whether a place is good.
pub struct Rules<'a> {
    pub floor: Floor<'a>,
    pub limits: &'a Limits,
    pub seed: u32,
    /// Where it grows, if not everywhere.
    pub zone: Option<Zone>,
    pub clearings: &'a [Zone],
}

impl Rules<'_> {
    /// From 0, nothing grows here, to 1.
    pub fn good(&self, x: f64, z: f64) -> (f64, Option<Spot>) {
        let Some(spot) = self.floor.spot(x, z) else { return (0., None) };
        let ragged = |soft: f64| if soft > 0. { soft * layers(9011, [x / 2.5, z / 2.5], 2, 0.5) } else { 0. };
        if let Some(zone) = &self.zone
            && zone.away(x, z) + ragged(zone.soft) > 0.
        {
            return (0., None);
        }
        if self.clearings.iter().any(|zone| zone.away(x, z) + ragged(zone.soft) < 0.) {
            return (0., None);
        }
        let limits = self.limits;
        if let Some([low, high]) = limits.height
            && !(low..=high).contains(&spot.height)
        {
            return (0., None);
        }
        let slope = spot.slope();
        if slope < limits.slope[0] - 0.01 || slope > limits.slope[1] {
            return (0., None);
        }
        let mut good = 1.;
        if let Floor::Land(field) = self.floor {
            let trodden = |x: f64, z: f64| field.spot(x, z).map_or(0., |spot| spot.paint[0].max(spot.paint[1]));
            let mut most = spot.paint[0].max(spot.paint[1]);
            let away = f64::from(limits.paths);
            if away > 0.3 {
                const AROUND: [[f64; 2]; 8] =
                    [[1., 0.], [0.7, 0.7], [0., 1.], [-0.7, 0.7], [-1., 0.], [-0.7, -0.7], [0., -1.], [0.7, -0.7]];
                for [a, b] in AROUND {
                    most = most.max(trodden(x + a * away, z + b * away));
                }
            }
            if limits.paths > 0. {
                good *= 1. - step(0.25, 0.6, most.into());
            }
        }
        if limits.clumps > 0. {
            let wide = f64::from(limits.clump_width);
            let group = layers(self.seed.wrapping_add(33), [x / wide, z / wide], 3, 0.5);
            good *= mix(1., step(-0.05, 0.3, group), limits.clumps.into());
        }
        (good, Some(spot))
    }
}

/// One tree or stone, seen from the ground that it stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    pub at: Vec3,
    pub rotation: Quat,
    pub size: f32,
    /// Which form, model or prefab.
    pub kind: u32,
    /// From 0 to 1, for its color.
    pub chance: [f32; 2],
}

impl Thing {
    pub fn place(&self) -> Transform3D {
        Transform3D { basis: Basis::from(self.rotation).scaled(Vec3::splat(self.size)), origin: self.at }
    }
}

/// The most things of one scatter.
pub const MOST_THINGS: usize = 200_000;

/// How many a scatter would place where every place is good.
pub fn expected(scatter: &Scatter, size: Vec2) -> f64 {
    let all = f64::from(size.x) * f64::from(size.y);
    let own = scatter.area.map(|area| f64::from(area.x) * f64::from(area.y));
    let own = own.or_else(|| scatter.radius.map(|radius| f64::from(radius) * f64::from(radius) * 3.142));
    own.map_or(all, |own| own.min(all)) * f64::from(scatter.density) / 100.
}

/// The places of all things, row after row.
pub fn places(scatter: &Scatter, rules: &Rules) -> Vec<Thing> {
    let size = rules.floor.size();
    let share = (MOST_THINGS as f64 * 0.9 / expected(scatter, size).max(1.)).min(1.);
    let density = f64::from(scatter.density) / 100. * share;
    if density <= 0. {
        return Vec::new();
    }
    // Each square of a grid has one thing somewhere in it.
    let side = 1. / density.sqrt();
    let (columns, rows) = ((f64::from(size.x) / side).ceil() as i32, (f64::from(size.y) / side).ceil() as i32);
    let seed = scatter.seed.wrapping_mul(7919).wrapping_add(17);
    let corner = [-f64::from(size.x) / 2., -f64::from(size.y) / 2.];
    // Only the squares that a zone can reach.
    let range = |n: usize, count: i32| {
        let Some(zone) = &rules.zone else { return 0..count };
        let square = |way: f64| (zone.middle[n] + way * (zone.reach + zone.soft) - corner[n]) / side;
        (square(-1.).floor() as i32).clamp(0, count)..(square(1.).ceil() as i32).clamp(0, count)
    };
    let (across, lines) = (range(0, columns), range(1, rows));
    let at = |i: i32, j: i32| {
        [
            corner[0] + (f64::from(i) + unit(seed, i, j, 1)) * side,
            corner[1] + (f64::from(j) + unit(seed, i, j, 2)) * side,
        ]
    };
    let lines: Vec<i32> = lines.collect();
    let good: Vec<Vec<Option<Spot>>> = jobs::map(&lines, |j| {
        let one = |i: i32| {
            let [x, z] = at(i, *j);
            let (good, spot) = rules.good(x, z);
            spot.filter(|_| good > unit(seed, i, *j, 3))
        };
        across.clone().map(one).collect()
    });
    let found = |i: i32, j: i32| {
        let line = good.get(usize::try_from(j - lines.first()?).ok()?)?;
        line.get(usize::try_from(i - across.start).ok()?)?.as_ref()
    };
    let spacing = f64::from(scatter.spacing);
    let reach = (spacing / side).ceil() as i32;
    let kinds = scatter.kinds().max(1);
    let made = jobs::map(&lines, |j| {
        let mut line = Vec::new();
        for i in across.clone() {
            let Some(spot) = found(i, *j) else { continue };
            let [x, z] = at(i, *j);
            let rank = (hash(seed + 4, i, *j), i, *j);
            // Of two that are too close the one with the higher number stays.
            let crowded = (-reach..=reach).any(|dj| {
                (-reach..=reach).any(|di| {
                    let (a, b) = (i + di, *j + dj);
                    (di, dj) != (0, 0) && found(a, b).is_some() && (hash(seed + 4, a, b), a, b) > rank && {
                        let [u, v] = at(a, b);
                        (u - x) * (u - x) + (v - z) * (v - z) < spacing * spacing
                    }
                })
            });
            if crowded {
                continue;
            }
            let chance = |which: u32| unit(seed, i, *j, 10 + which);
            let turn = Quat::from_axis_angle(Vec3::UP, chance(0) * f64::from(scatter.turn).to_radians());
            let lean = if scatter.lean > 0. && spot.normal.y < 0.9999 {
                let up =
                    (Vec3::UP * (1. - f64::from(scatter.lean)) + spot.normal * f64::from(scatter.lean)).normalized();
                Quat::from_vectors(Vec3::UP, up)
            } else {
                Quat::IDENTITY
            };
            line.push(Thing {
                at: Vec3::new(x as f32, spot.height - scatter.sink, z as f32),
                rotation: (lean * turn).normalized(),
                size: mix(scatter.size[0].into(), scatter.size[1].into(), chance(1) * chance(4).max(0.35)) as f32,
                kind: (chance(2) * f64::from(kinds)) as u32 % kinds,
                chance: [chance(3) as f32, chance(5) as f32],
            });
        }
        line
    });
    made.into_iter().flatten().collect()
}

/// How much grass each square metre has, for a picture: bytes in rows from north to south, and the number of columns.
pub fn cover(rules: &Rules) -> (u32, Vec<u8>) {
    let size = rules.floor.size();
    let count = |side: f32| (side.ceil() as u32).clamp(1, 1024);
    let (columns, rows) = (count(size.x), count(size.y));
    let lines: Vec<u32> = (0..rows).collect();
    let made = jobs::map(&lines, |j| {
        let z = ((f64::from(*j) + 0.5) / f64::from(rows) - 0.5) * f64::from(size.y);
        let one = |i: u32| {
            let x = ((f64::from(i) + 0.5) / f64::from(columns) - 0.5) * f64::from(size.x);
            (rules.good(x, z).0 * 255.).round() as u8
        };
        (0..columns).map(one).collect::<Vec<_>>()
    });
    (columns, made.into_iter().flatten().collect())
}
