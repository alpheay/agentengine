//! A course: rings on a closed way through a few points, a valley or rocks around it, and what stands beside it. All of
//! it comes from the lines of a scene, and a running game takes a change over.
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts};
use std::f64::consts::TAU;

/// A race through rings. `assets/scenes/valley.toml` tells how to write one.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Course {
    /// The middles of the rings, in metres. The first is the start and the finish. A smooth way leads through all of them.
    pub points: Vec<Vec3>,
    pub laps: u32,
    /// The hole of a ring, in metres from its middle.
    pub ring: f32,
    /// Cuts a valley into the `terrain` of the scene, below the whole way: how deep, half of its width, and the slope
    /// beside it, in metres.
    pub valley: Option<[f32; 3]>,
    /// Rocks around the way, anywhere but in it.
    pub rocks: Option<Rocks>,
    /// Prefabs beside the way.
    pub along: Vec<Along>,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Rocks {
    pub put: Vec<String>,
    pub many: u32,
    /// Metres from the way to the side of the nearest rock, and from there to the farthest.
    pub clear: f32,
    pub far: f32,
    /// The smallest and the largest. 1 is about 7 metres.
    pub size: [f32; 2],
    pub seed: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Along {
    /// They take turns. They look at the way, and those in its middle look along it.
    pub put: Vec<String>,
    /// Metres from the start, one by one, or one `every` so many metres.
    pub at: Vec<f32>,
    pub every: f32,
    /// Metres to the right, or to the left below 0, and up.
    pub side: Vec<f32>,
    pub high: f32,
}

/// The way as places that are equally far from each other, how long it is, and where on it the rings are, in metres.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Way {
    pub places: Vec<Vec3>,
    pub long: f32,
    pub rings: Vec<f32>,
}

impl Way {
    pub fn new(points: &[Vec3]) -> Self {
        let n = points.len();
        if n < 3 {
            return Self::default();
        }
        let (mut fine, mut rings, mut long) = (vec![(0., points[0])], Vec::new(), 0.);
        for i in 0..n {
            rings.push(long as f32);
            // A curve of Catmull and Rom: at each point it goes the way from the one before to the one after.
            let [a, b, c, d] = [i + n - 1, i, i + 1, i + 2].map(|i| points[i % n]);
            let [one, two, three] = [c - a, a * 2. - b * 5. + c * 4. - d, b * 3. - a - c * 3. + d];
            for t in (1..=24).map(|j| f64::from(j) / 24.) {
                let place = (b * 2. + (one + (two + three * t) * t) * t) * 0.5;
                long += (place - fine[fine.len() - 1].1).length();
                fine.push((long, place));
            }
        }
        let (many, mut next) = ((long / 4.).round(), 1);
        let places = (0..many as usize).map(|i| {
            let at = long * i as f64 / many;
            while fine[next].0 < at {
                next += 1;
            }
            let (from, to) = (fine[next - 1], fine[next]);
            from.1.lerp(to.1, (at - from.0) / (to.0 - from.0).max(1e-6))
        });
        Self { places: places.collect(), long: long as f32, rings }
    }

    /// The place so many metres from the start, on any lap, and the direction there.
    pub fn at(&self, metres: f32) -> (Vec3, Vec3) {
        let n = self.places.len();
        let at = f64::from(metres / self.long).rem_euclid(1.) * n as f64;
        let [a, b, c] = [0, 1, 2].map(|i| self.places[(at as usize + i) % n]);
        (a.lerp(b, at.fract()), (b - a).lerp(c - b, at.fract()).normalized())
    }
    /// The same, moved to the right and up, for somebody who looks along the way.
    pub fn spot(&self, metres: f32, side: Vec2) -> Transform {
        let (at, ahead) = self.at(metres);
        let right = ahead.cross(Vec3::UP).normalized();
        let at = at + right * side.x() + right.cross(ahead) * side.y();
        Transform::at(at).look_at(at + ahead)
    }
    /// How far somebody is who was at `was` a moment ago.
    pub fn follow(&self, place: Vec3, was: f32) -> f32 {
        let far = |metres: f32| (self.at(metres).0 - place).length_squared();
        let near = (-10..=20).map(|i| was + i as f32 * 4.).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(was);
        let (at, ahead) = self.at(near);
        near + ((place - at).dot(ahead) as f32).clamp(-4., 4.)
    }
}

impl Maker for Course {
    fn make(&self, parts: &mut Parts) {
        let way = Way::new(&self.points);
        if way.places.is_empty() {
            return parts.mistake("points", "a way needs three points", "write `points = [[0, 20, 0], ..]`");
        }
        let put = |at: Vec3, prefab: &str, turn: [f64; 3], size: f64| {
            let place = json!({"rotation": turn, "scale": [size, size, size]});
            json!({"prefab": prefab, "at": [at.x, at.y, at.z], "transform": place})
        };
        // How far somebody looks up and to the left there, in degrees.
        let turned = |metres: f32| {
            let ahead = way.at(metres).1;
            [real::asin(ahead.y()).to_degrees(), real::atan2(-ahead.x(), -ahead.z()).to_degrees()]
        };
        for (i, metres) in way.rings.iter().enumerate() {
            let ([up, left], prefab) = (turned(*metres), if i == 0 { "sky/start" } else { "sky/ring" });
            let mut ring = put(way.at(*metres).0, prefab, [up, left, 0.], 1.);
            // Whoever scratches it is through.
            ring["flight_ring"] = json!({"radius": self.ring * 1.25});
            parts.add(format!("ring-{i:02}"), ring, format!("points/{i}"));
        }
        for (i, at) in way.places.iter().enumerate().step_by(5) {
            let Some([deep, wide, soft]) = self.valley else { break };
            let stamp = json!({"flatten": {"radius": wide, "height": at.y - deep, "soft": soft}});
            parts.add(format!("floor-{i}"), json!({"at": [at.x, 0, at.z], "stamp": stamp}), "valley");
        }
        if let Some(rocks) = &self.rocks {
            let mut random = Random::new(rocks.seed);
            for i in 0..rocks.many {
                let (at, ahead) = way.at(random.range(0., way.long.into()) as f32);
                // Most of them are near and small.
                let [far, large] = [2, 3].map(|power| random.range(0f64, 1.).powi(power));
                let size = f64::from(rocks.size[0]) + f64::from(rocks.size[1] - rocks.size[0]) * large;
                let clear = f64::from(rocks.clear) + size * 4.;
                let side = ahead.cross(Vec3::UP).normalized().rotated(ahead, random.range(0., TAU));
                let at = at + side * (clear + f64::from(rocks.far) * far);
                let turn = [0; 3].map(|_| random.range(0., 360.));
                if way.places.iter().all(|place| (*place - at).length() > clear - 0.5) {
                    let prefab = &rocks.put[i as usize % rocks.put.len()];
                    parts.add(format!("rock-{i}"), put(at, prefab, turn, size), "rocks");
                }
            }
        }
        for (row, own) in self.along.iter().enumerate() {
            let many = if own.every > 0. { (way.long / own.every) as usize } else { 0 };
            let places = own.at.iter().copied().chain((0..many).map(|i| own.every * i as f32));
            for (i, metres) in places.enumerate() {
                for (j, side) in own.side.iter().enumerate() {
                    let [up, left] = turned(metres);
                    let turn = match *side {
                        0. => [up, left, 0.],
                        side if side > 0. => [0., left + 90., up],
                        _ => [0., left - 90., -up],
                    };
                    let at = way.spot(metres, Vec2::new(*side, own.high)).position;
                    let part = put(at, &own.put[(i + j) % own.put.len()], turn, 1.);
                    parts.add(format!("{row}-{i}-{j}"), part, format!("along/{row}"));
                }
            }
        }
    }
}

/// Goes to a place beside its own and back, for a gate that opens and closes or a rock that comes and goes.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Slides {
    /// Where it goes to, as its parent sees it.
    pub by: Vec3,
    /// Seconds for there and back.
    #[reflect(min = 0.5)]
    pub seconds: f32,
    /// Degrees per second around its own axes.
    pub turn: Vec3,
    #[reflect(memory)]
    pub from: Option<Vec3>,
}

/// Moves them by a clock that begins with the race.
pub fn step(world: &mut World, clock: f64, seconds: f64) {
    world.each::<(&mut Transform, &mut Slides)>(|_, (place, own)| {
        let from = *own.from.get_or_insert(place.position);
        let turn = clock / f64::from(own.seconds) * TAU;
        *place = place.turned(own.turn.normalized(), (own.turn.length() * seconds) as f32);
        // It waits a little at both ends.
        place.position = from + own.by * (0.5 - 0.72 * real::cos(turn)).clamp(0., 1.);
    });
}
