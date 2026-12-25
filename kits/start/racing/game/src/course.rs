//! A track with everything along it, from the lines of a scene. The road is that of `level/track`; this file puts houses,
//! lamps, coins and trees beside it, by the metres from the start.
use crate::kit::track::Track;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts};

/// The track of a race: its road as `way` of `level/track` has it, how many laps, and what stands along it.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Course {
    /// The road, piece by piece, as `describe track` tells.
    pub way: String,
    /// `asphalt`, `dirt`, `ice` or `toy`.
    pub kind: String,
    /// Barriers: `none`, `curves` or `all`.
    pub rails: String,
    pub laps: u32,
    /// How much of their grip all cars have: below 1 in rain or on ice.
    #[reflect(min = 0.2, max = 1.5)]
    pub grip: f32,
    /// Water on the road: from 0.4 on there are puddles.
    #[reflect(min = 0, max = 1)]
    pub wet: f32,
    /// The seconds of a lap that a good player needs in the middle class. Medals of the time trial come from it.
    #[reflect(min = 5)]
    pub par: f32,
    /// What the camera shows before the start: metres from the start, how far to the right, and how high, for each view.
    pub views: Vec<[f32; 3]>,
    pub cuts: Vec<Cut>,
    pub along: Vec<Along>,
}

/// A short cut: an open way of sand beside the road. It may save up to 60 metres, see `move/driver`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Cut {
    /// Where it leaves the road, seen from the start, and how far it is turned to the left there, in degrees.
    pub at: Vec3,
    pub turn: f32,
    pub way: String,
}

/// One thing beside the road, or many of them at equal distances.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Along {
    /// The prefab. Several take turns.
    pub put: Vec<String>,
    /// Metres from the start: a list of places, or all `every` metres `from` here `to` there.
    pub at: Vec<f32>,
    pub from: f32,
    pub to: f32,
    pub every: f32,
    /// Metres to the right of the middle of the road, and to the left below 0. Several stand beside each other.
    pub side: Vec<f32>,
    /// Up to so many metres farther away, by chance, so that nothing stands in a row.
    pub spread: f32,
    /// Its front looks to the road, turned by so many degrees. With `toward = "ahead"` it looks along the road.
    pub turn: f32,
    pub toward: Toward,
    pub scale: [f32; 2],
    /// Metres above the road. What stands on the land has none.
    pub high: Option<f32>,
    /// Level land around each, to this radius in metres.
    pub level: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Toward {
    #[default]
    Road,
    Ahead,
    /// Any direction, by chance.
    Any,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            way: String::new(),
            kind: "asphalt".into(),
            rails: "curves".into(),
            laps: 3,
            grip: 1.,
            wet: 0.,
            par: 30.,
            views: vec![[60., 14., 9.], [-40., -5., 4.]],
            cuts: Vec::new(),
            along: Vec::new(),
        }
    }
}

impl Default for Along {
    fn default() -> Self {
        Self {
            put: Vec::new(),
            at: Vec::new(),
            from: 0.,
            to: 0.,
            every: 0.,
            side: vec![0.],
            spread: 0.,
            turn: 0.,
            toward: Toward::Road,
            scale: [1., 1.],
            high: None,
            level: 0.,
        }
    }
}

impl Course {
    /// The middle of the road, seen from the entity.
    pub fn points(&self) -> Vec<Vec3> {
        Track { way: self.way.clone(), ..Track::default() }.points()
    }
}

/// How far the next road is, seen from above.
fn far(ways: &[Vec<Vec3>], place: Vec3) -> f64 {
    let flat = |at: Vec3| Vec2::new(at.x, at.z);
    let place = flat(place);
    let parts = ways.iter().flat_map(|way| way.windows(2));
    let far = parts.map(|part| {
        let (from, way) = (flat(part[0]), flat(part[1]) - flat(part[0]));
        let share = ((place - from).dot(way) / way.length_squared().max(1e-6)).clamp(0., 1.);
        (from + way * share - place).length()
    });
    far.fold(f64::MAX, f64::min)
}

/// The place so many metres from the start, and the direction there.
pub fn at(points: &[Vec3], metres: f32) -> (Vec3, Vec3) {
    let long: f64 = (0..points.len()).map(|i| (points[(i + 1) % points.len()] - points[i]).length()).sum();
    let mut left = f64::from(metres).rem_euclid(long.max(1.));
    for i in 0..points.len() {
        let way = points[(i + 1) % points.len()] - points[i];
        if left <= way.length() {
            return (points[i] + way.normalized() * left, way.normalized());
        }
        left -= way.length();
    }
    (points[0], Vec3::FORWARD)
}

/// The road shines in the rain. It is the one of `level/track`, with water on it.
pub fn soak(world: &mut World) {
    let wet = world.first::<Course>().map_or(0., |(_, course)| course.wet);
    if wet <= 0. {
        return;
    }
    for part in world.having::<&Mesh>() {
        let Some(Mesh::Model { file, .. }) = world.get::<Mesh>(part) else { continue };
        let name = file.strip_prefix("models/track/").and_then(|name| name.strip_suffix(".glb")).unwrap_or_default();
        if ["straight", "short", "left", "tight", "wide", "swerve-left", "swerve-right", "up", "bump"].contains(&name) {
            let road = Material { texture: Some("textures/track/asphalt.webp".into()), wet, ..Material::default() };
            world.insert(part, road);
        }
    }
}

impl Maker for Course {
    fn make(&self, parts: &mut Parts) {
        let track = json!({"way": self.way, "kind": self.kind, "rails": self.rails});
        parts.add("road", json!({"transform": {}, "track": track}), "way");
        let points = self.points();
        if points.len() < 2 {
            return;
        }
        let mut ways = vec![points.clone()];
        ways[0].push(points[0]);
        for (i, cut) in self.cuts.iter().enumerate() {
            let track = json!({
                "way": cut.way, "closed": false, "kind": "dirt", "surface": "sand", "rails": "none", "signs": false,
            });
            let at = [cut.at.x, cut.at.y, cut.at.z];
            let table = json!({"at": at, "transform": {"rotation": [0, cut.turn, 0]}, "track": track});
            parts.add(format!("cut-{}", i + 1), table, format!("cuts/{i}"));
            let place = Transform::at(cut.at).turned(Vec3::UP, cut.turn);
            let own = Track { way: cut.way.clone(), closed: false, ..Track::default() }.points();
            ways.push(own.into_iter().map(|at| place.position + place.rotation * at).collect());
        }
        // The three lamps of the start, under the arch.
        parts.add("lights", json!({"prefab": "race/lights"}), "way");
        let mut random = Random::new(7);
        for (row, own) in self.along.iter().enumerate() {
            let spot = format!("along/{row}");
            if own.put.is_empty() {
                parts.mistake(spot, "nothing is put here", "name a prefab: `put = [\"nature/oak\"]`");
                continue;
            }
            let mut places = own.at.clone();
            if own.every > 0. {
                let count = ((own.to - own.from) / own.every).floor().max(0.) as u32;
                places.extend((0..=count.min(400)).map(|i| own.from + own.every * i as f32));
            } else if own.at.is_empty() {
                parts.mistake(spot, "it has no place", "write `at = [40]`, or `from = 0, to = 200, every = 20`");
                continue;
            }
            let mut count = 0;
            for metres in places {
                for side in &own.side {
                    count += 1;
                    let (middle, ahead) = at(&points, metres);
                    let right = ahead.cross(Vec3::UP).normalized();
                    let side = side + side.signum() * random.range(0., f64::from(own.spread).max(0.001)) as f32;
                    let mut place = middle + right * f64::from(side);
                    // Where the road comes back there is no room.
                    if side.abs() > 7. && far(&ways, place) < f64::from(side.abs().min(20.)) - 3. {
                        continue;
                    }
                    place.y = own.high.map_or(0., |high| middle.y + 0.08 + high);
                    let toward = match own.toward {
                        Toward::Road => right * -f64::from(side.signum()),
                        Toward::Ahead => ahead,
                        Toward::Any => Vec3::FORWARD.rotated(Vec3::UP, random.range(0., std::f64::consts::TAU)),
                    };
                    let turn = real::atan2(-toward.x(), -toward.z()).to_degrees() + f64::from(own.turn);
                    let size = random.range(f64::from(own.scale[0]), f64::from(own.scale[1]) + 1e-6);
                    let mut table = json!({
                        "prefab": own.put[(count - 1) % own.put.len()],
                        "at": [place.x, place.y, place.z],
                        "transform": {"rotation": [0, turn, 0], "scale": [size, size, size]},
                    });
                    if own.high.is_none() && own.level == 0. {
                        table["on_ground"] = json!({});
                    }
                    parts.add(format!("{}-{count}", row + 1), table, spot.as_str());
                    if own.level > 0. {
                        let ground = json!({
                            "at": [place.x, 0, place.z],
                            "stamp": {"flatten": {"radius": own.level, "height": 0, "soft": 14}},
                            "clearing": {"radius": own.level, "soft": 1},
                        });
                        parts.add(format!("{}-ground-{count}", row + 1), ground, spot.as_str());
                    }
                }
            }
        }
    }
}
