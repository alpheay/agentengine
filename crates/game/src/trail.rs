//! The streak that a blade leaves in the air, or the tip of a wing.
use crate::look::Hidden;
use crate::places::Places;
use crate::stage::{belongs, hidden};
use agentengine_animation::Animator;
use agentengine_core::{Aabb, Basis, Color, Tick, Transform3D, Vec3, Vec4};
use agentengine_reflect::{Component, Reflect};
use agentengine_render::{Material, Mesh, Node, NodeId, Scene, Shadow, Surface, params};
use agentengine_world::{Entity, World};

/// A streak in the air behind an edge that moves fast, such as a blade: `trail = {}` beside the mesh of a sword shows
/// each strike and nothing else. It is soft, gets narrower to its end, and no light changes it.
///
/// The edge goes `from` the hand `to` the tip. For the tip of a wing both are the same place, and it is a line:
/// `trail = { from = [2, 0, 0], to = [2, 0, 0], width = 0.1, speed = 0, seconds = 1.5 }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Trail {
    /// The end of the edge that moves less, in the space of the entity.
    pub from: Vec3,
    /// The other end. There the streak is brightest, and it lasts longest.
    pub to: Vec3,
    /// With its alpha for how much is seen of it.
    pub color: Color,
    /// How long the air keeps it.
    #[reflect(min = 0, max = 4)]
    pub seconds: f32,
    /// Metres per second of `to` at which it begins to show. At twice that all of it is there. What counts is how it
    /// moves compared to whoever carries it, so nobody has one from running. 0 shows it always.
    #[reflect(min = 0)]
    pub speed: f32,
    /// Bright like light, which adds to what is behind it. Good for magic and at night, and hardly seen before a bright
    /// sky.
    pub glow: bool,
    /// In metres, if `from` and `to` are the same place. Such a line turns its broad side to the eye.
    #[reflect(min = 0)]
    pub width: f32,
    pub on: bool,
    /// Where the edge was, the last one now.
    #[reflect(memory)]
    past: Vec<Edge>,
    /// `to` as whoever carries it sees it.
    #[reflect(memory)]
    carried: Vec3,
    /// How many ticks it has seen.
    #[reflect(memory)]
    ticks: u32,
    /// It stands still with a world or a figure that is frozen.
    #[reflect(memory)]
    held: bool,
}

/// Where the edge was in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Edge {
    at: u32,
    from: Vec3,
    to: Vec3,
    /// How much is seen, from 0 to 1.
    strength: f32,
}

impl Default for Trail {
    fn default() -> Self {
        Self {
            from: Vec3::new(0., 0.2, 0.),
            to: Vec3::new(0., 1., 0.),
            color: Color::new(1., 1., 1., 0.8),
            seconds: 0.18,
            speed: 6.,
            glow: false,
            width: 0.05,
            on: true,
            past: Vec::new(),
            carried: Vec3::ZERO,
            ticks: 0,
            held: false,
        }
    }
}

/// So many places are enough for a round streak, however long it is.
const KEPT: u32 = 30;
/// Into so many parts the picture cuts it.
const PARTS: usize = 48;

impl Trail {
    /// How many ticks the air keeps it.
    fn length(&self) -> f64 {
        f64::from(self.seconds.clamp(0., 4.)) / Tick::DT
    }
    fn is_seen(&self) -> bool {
        self.past.iter().any(|edge| edge.strength > 0.)
    }

    /// One more tick: the edge is at `place` now, and who carries it at `carrier`.
    fn step(&mut self, place: Transform3D, carrier: Transform3D, cut: bool) {
        let to = place * self.to;
        let carried = carrier.affine_inverse() * to;
        let before = std::mem::replace(&mut self.carried, carried);
        self.held = false;
        self.ticks += 1;
        if cut || self.past.is_empty() {
            self.past.clear();
            self.past.push(Edge { at: self.ticks, from: place * self.from, to, strength: 0. });
            return;
        }
        let pace = (carrier.basis * (carried - before)).length() / Tick::DT;
        let speed = f64::from(self.speed);
        let strength = if !self.on {
            0.
        } else if speed <= 0. {
            1.
        } else {
            ((pace - speed) / speed).clamp(0., 1.) as f32
        };
        // Those between that are not needed go. The one that is now is always there.
        let apart = (self.length().ceil() as u32).div_ceil(KEPT).max(1);
        if self.past.len() > 1 && self.past.last().is_some_and(|last| !last.at.is_multiple_of(apart)) {
            self.past.pop();
        }
        self.past.push(Edge { at: self.ticks, from: place * self.from, to, strength });
        let oldest = f64::from(self.ticks) - self.length() - f64::from(apart) - 1.;
        let gone = self.past.iter().take_while(|edge| f64::from(edge.at) < oldest).count();
        self.past.drain(..gone);
        if !self.is_seen() {
            self.past.drain(..self.past.len() - 1);
        }
    }

    /// The edge at a time in ticks, on a round way through all that is known.
    fn at(&self, time: f64) -> Edge {
        let next = self.past.partition_point(|edge| f64::from(edge.at) <= time);
        let Some(b) = self.past.get(next) else { return self.past.last().copied().unwrap_or_default() };
        let Some(a) = next.checked_sub(1).map(|i| self.past[i]) else { return Edge { strength: 0., ..*b } };
        let long = f64::from(b.at - a.at);
        let t = (time - f64::from(a.at)) / long;
        // The way into a place and out of it goes from the one before to the one after.
        let slope = |i: usize, end: fn(&Edge) -> Vec3| {
            let (one, two) = (self.past[i.saturating_sub(1)], self.past[(i + 1).min(self.past.len() - 1)]);
            (end(&two) - end(&one)) * (long / f64::from((two.at - one.at).max(1)))
        };
        let round = |end: fn(&Edge) -> Vec3| {
            let (p, q) = (slope(next - 1, end), slope(next, end));
            let (t2, t3) = (t * t, t * t * t);
            end(&a) * (2. * t3 - 3. * t2 + 1.) + p * (t3 - 2. * t2 + t) + end(b) * (3. * t2 - 2. * t3) + q * (t3 - t2)
        };
        let strength = a.strength + (b.strength - a.strength) * t as f32;
        Edge { at: a.at, from: round(|edge| edge.from), to: round(|edge| edge.to), strength }
    }
}

impl Trail {
    /// The mean of the edges around a time. A clip can turn in a single tick, and that would be a corner.
    fn soft(&self, time: f64, around: f64) -> Edge {
        let [a, b, c] = [-around, 0., around].map(|by| self.at(time + by));
        let mean = |a: Vec3, b: Vec3, c: Vec3| (a + b * 2. + c) * 0.25;
        // Nor does it begin at once.
        let strength =
            [-2., -1., 1., 2.].map(|by| self.at(time + by * around).strength).iter().sum::<f32>() + b.strength;
        Edge { from: mean(a.from, b.from, c.from), to: mean(a.to, b.to, c.to), strength: strength / 5., ..b }
    }
}

/// After each tick, when all things are where it leaves them. Whatever is in `cuts` was put elsewhere.
pub fn pass(world: &mut World, cuts: &[Entity], frozen: bool) {
    if world.first::<Trail>().is_none() {
        return;
    }
    let mut now = Vec::new();
    for (entity, _) in world.all::<Trail>() {
        let above = || std::iter::successors(Some(entity), |one| world.parent(*one));
        let carrier = above().last().filter(|one| *one != entity);
        let held = frozen || above().any(|one| world.get::<Animator>(one).is_some_and(|figure| figure.paused > 0));
        let place = world.global(entity);
        let carrier = carrier.map_or(Transform3D::IDENTITY, |one| world.global(one));
        let cut = above().any(|one| cuts.contains(&one));
        now.push((entity, place, carrier, cut, held));
    }
    for (entity, place, carrier, cut, held) in now {
        let Some(trail) = world.get_mut::<Trail>(entity) else { continue };
        if held || !place.is_finite() || !carrier.is_finite() {
            trail.held = true;
        } else {
            trail.step(place, carrier, cut);
        }
    }
}

params! {
    /// Of the shaders `trail` and `trail_glow`.
    struct Streak("trail") {
        // From the head to the end: one side, and the other with how much is seen.
        hand: [Vec4; PARTS + 1] = [Vec4::ZERO; PARTS + 1],
        tip: [Vec4; PARTS + 1] = [Vec4::ZERO; PARTS + 1],
        color: Color = Color::WHITE,
        /// More than 0 for a line.
        width: f32 = 0.,
    }
}
params! {
    struct Shine("trail_glow") {
        hand: [Vec4; PARTS + 1] = [Vec4::ZERO; PARTS + 1],
        tip: [Vec4; PARTS + 1] = [Vec4::ZERO; PARTS + 1],
        color: Color = Color::WHITE,
        width: f32 = 0.,
    }
}

struct Drawn {
    entity: Entity,
    glow: bool,
    node: NodeId,
    material: Material,
    /// Nothing of it was seen in the last picture.
    empty: bool,
}

/// Those of a picture.
#[derive(Default)]
pub struct Trails {
    all: Vec<Drawn>,
    mesh: Option<Mesh>,
}

impl Trails {
    /// The scene was made again.
    pub fn forget(&mut self) {
        self.all.clear();
    }

    /// `unseen` has whoever is so near to the eye that nothing of him is drawn, see `Stage::unseen`.
    pub fn sync(
        &mut self,
        world: &World,
        places: &Places,
        weight: f64,
        unseen: Option<[Entity; 2]>,
        scene: &mut Scene,
    ) {
        if self.all.is_empty() && world.first::<Trail>().is_none() {
            return;
        }
        let hides = world.first::<Hidden>().is_some();
        let same = self.all.iter().map(|one| (one.entity, one.glow));
        if !same.eq(world.all::<Trail>().map(|(entity, trail)| (entity, trail.glow))) {
            for one in self.all.drain(..) {
                scene.remove(one.node);
            }
            for (entity, trail) in world.all::<Trail>() {
                let mesh = self.mesh.get_or_insert_with(|| Mesh::single(ladder()).expect("a ladder is a mesh"));
                // One of each is there from the beginning, so the first strike compiles nothing.
                let material =
                    if trail.glow { Material::new(Shine::default()) } else { Material::new(Streak::default()) };
                let node = scene.add(Node {
                    shadow: Shadow::Off,
                    bounds: Some(Aabb::new(Vec3::ZERO, Vec3::ZERO)),
                    transform: places.global(world, entity, weight),
                    ..Node::from(mesh.clone()).material(material.clone())
                });
                self.all.push(Drawn { entity, glow: trail.glow, node, material, empty: true });
            }
        }
        for (one, (entity, trail)) in self.all.iter_mut().zip(world.all::<Trail>()) {
            let is_near = unseen.is_some_and(|ends| belongs(world, entity, ends));
            let seen = trail.is_seen() && !is_near && !(hides && hidden(world, entity));
            if !seen && one.empty {
                continue;
            }
            let mut look = Streak::default();
            let place = places.global(world, entity, weight);
            if !place.is_finite() {
                continue;
            }
            // Numbers near the thing are exact, wherever in the world it is.
            let middle = place * trail.to;
            let mut bounds = Aabb::new(Vec3::ZERO, Vec3::ZERO);
            if seen {
                look.color = trail.color;
                look.width = if trail.from == trail.to { trail.width.max(1e-4) } else { 0. };
                let weight = if trail.held { 1. } else { weight };
                let now = f64::from(trail.ticks) - 1. + weight;
                for i in 0..=PARTS {
                    let age = trail.length() * i as f64 / PARTS as f64;
                    let mut edge = trail.soft(now - age, age.min(1.));
                    // The first part is where the thing itself is drawn.
                    if age < weight && !trail.held {
                        let place = places.global(world, entity, weight - age);
                        (edge.from, edge.to) = (place * trail.from, place * trail.to);
                    }
                    let (from, to) = (edge.from - middle, edge.to - middle);
                    bounds = bounds.expand(from).expand(to);
                    look.hand[i] = Vec4::new(from.x, from.y, from.z, 0.);
                    look.tip[i] = Vec4::new(to.x, to.y, to.z, edge.strength);
                }
                bounds = bounds.grow(f64::from(look.width));
            }
            let Streak { hand, tip, color, width } = look.clone();
            // It has the type that it was made with.
            let _ = if one.glow { one.material.set(Shine { hand, tip, color, width }) } else { one.material.set(look) };
            scene[one.node].transform = Transform3D::new(Basis::IDENTITY, middle);
            scene[one.node].bounds = Some(bounds);
            one.empty = !seen;
        }
    }
}

/// Two corners for each place: the number of the place, and which side. The shader does the rest.
fn ladder() -> Surface {
    let mut surface = Surface::default();
    for i in 0..=PARTS {
        surface.positions.extend([Vec3::new(i as f32, 0., 0.), Vec3::new(i as f32, 1., 0.)]);
    }
    surface.normals = vec![Vec3::UP; surface.positions.len()];
    for i in 0..PARTS as u32 {
        let a = i * 2;
        surface.indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
    }
    surface
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::Quat;
    use agentengine_world::Transform;

    /// A hero who turns a blade by so many degrees in each tick, and runs.
    fn swing(world: &mut World, degrees: f64, ticks: u32, cuts: &[Entity]) {
        for _ in 0..ticks {
            let (hero, sword) = (world.find("hero").unwrap(), world.find("sword").unwrap());
            world.get_mut::<Transform>(hero).unwrap().position += Vec3::new(0.2, 0., 0.);
            let place = world.get_mut::<Transform>(sword).unwrap();
            place.rotation = Quat::from_axis_angle(Vec3::RIGHT, degrees.to_radians()) * place.rotation;
            pass(world, cuts, false);
        }
    }
    fn armed(trail: Trail) -> (World, Entity) {
        let mut world = World::new();
        let (hero, sword) = (world.spawn("hero"), world.spawn("sword"));
        world.with(hero, Transform::default()).with(sword, Transform::at(Vec3::UP)).with(sword, trail);
        world.attach(sword, Some(hero)).unwrap();
        (world, sword)
    }

    #[test]
    fn a_strike_is_seen_and_running_is_not() {
        let (mut world, sword) = armed(Trail::default());
        let trail = |world: &World| world.get::<Trail>(sword).unwrap().clone();
        // At 12 metres per second, and with a weapon that swings a little.
        swing(&mut world, 2., 60, &[]);
        assert_eq!((trail(&world).is_seen(), trail(&world).past.len()), (false, 1));
        swing(&mut world, 14., 9, &[]);
        let strike = trail(&world);
        assert!(strike.is_seen() && strike.past.len() >= 9, "{strike:?}");
        // Between two ticks it is on the circle of the tip and not on a line between them.
        let edge = strike.at(f64::from(strike.ticks) - 2.5);
        let hand = world.global(sword).origin - Vec3::new(0.2 * 2.5, 0., 0.);
        assert!(((edge.to - hand).length() - 1.).abs() < 2e-3, "{edge:?} {hand:?}");
        // Afterwards nothing is left of it, neither in the picture nor in a save.
        swing(&mut world, 1., 20, &[]);
        assert_eq!(trail(&world).past.len(), 1);
        // Whoever is put elsewhere draws no line through the world.
        swing(&mut world, 14., 5, &[]);
        let hero = world.find("hero").unwrap();
        swing(&mut world, 14., 1, &[hero]);
        assert_eq!(trail(&world).past.len(), 1);
        world.get_mut::<Trail>(sword).unwrap().on = false;
        swing(&mut world, 14., 9, &[]);
        assert!(!trail(&world).is_seen());
    }

    #[test]
    fn a_long_line_keeps_few_places_and_stands_still_with_the_world() {
        let line = Trail { from: Vec3::UP, seconds: 4., speed: 0., ..Trail::default() };
        let (mut world, wing) = armed(line);
        swing(&mut world, 0., 400, &[]);
        let trail = world.get::<Trail>(wing).unwrap().clone();
        assert!((25..=33).contains(&trail.past.len()), "{}", trail.past.len());
        let behind = trail.at(f64::from(trail.ticks) - 200.);
        assert!(((trail.at(f64::from(trail.ticks)).to - behind.to).x - 40.).abs() < 0.01, "{behind:?}");
        pass(&mut world, &[], true);
        let held = world.get::<Trail>(wing).unwrap();
        assert!(held.held && held.past == trail.past && held.ticks == trail.ticks);
    }

    #[test]
    fn the_picture_begins_at_the_thing_itself() {
        let (mut world, sword) = armed(Trail::default());
        swing(&mut world, 14., 8, &[]);
        let mut places = Places::default();
        places.keep(Some(&world));
        swing(&mut world, 14., 1, &[]);
        let (mut trails, mut scene) = (Trails::default(), Scene::new());
        trails.sync(&world, &places, 0.5, None, &mut scene);
        let one = &trails.all[0];
        let fields: std::collections::BTreeMap<_, _> = one.material.fields().into_iter().collect();
        let agentengine_render::Uniform::Array(tips) = &fields["tip"] else { panic!("{fields:?}") };
        let agentengine_render::Uniform::Vec4(first) = tips[0] else { panic!("{tips:?}") };
        assert!(first[..3].iter().all(|v| v.abs() < 1e-5) && first[3] > 0.5, "{first:?}");
        assert_eq!(scene[one.node].transform.origin, places.global(&world, sword, 0.5) * Vec3::UP);
        assert!(scene[one.node].bounds.unwrap().size.length() > 1.);
        // Whoever is not drawn because the eye is in the head draws no streak either.
        let hero = world.find("hero").unwrap();
        trails.sync(&world, &places, 0.5, Some([hero, hero]), &mut scene);
        assert!(trails.all[0].empty && scene[trails.all[0].node].bounds.unwrap().size == Vec3::ZERO);
        world.remove::<Trail>(sword);
        trails.sync(&world, &places, 1., None, &mut scene);
        assert!(scene.is_empty());
    }
}
