//! A stage on which persons show their movements, with a track around it. The piece itself has no code.
use agentengine_game::animation::Attached;
use agentengine_game::math::{real, vec3};
use agentengine_game::physics::{Character, Physics};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
}

/// Who does what: so many ticks until it begins again, and at which tick what begins. `arms:` is the layer of the arms,
/// and nothing after it lets them go.
type Act = (&'static str, u64, &'static [(u64, &'static str)]);
const ACTS: &[Act] = &[
    (
        "left",
        330,
        &[
            (96, "strike"),
            (118, "strike_2"),
            (142, "strike_3"),
            (200, "arms:block"),
            (221, "arms:blocked"),
            (243, "arms:blocked"),
            (290, "arms:blocked"),
            (320, "arms:"),
        ],
    ),
    (
        "right",
        330,
        &[
            (80, "arms:block"),
            (107, "arms:blocked"),
            (130, "arms:blocked"),
            (162, "arms:blocked"),
            (190, "arms:"),
            (210, "strike"),
            (232, "thrust"),
            (262, "heavy"),
        ],
    ),
    ("brute", 330, &[(56, "strike"), (82, "strike_2"), (108, "strike_3"), (220, "heavy")]),
    ("archer", 200, &[(60, "arms:draw"), (150, "arms:shoot")]),
    ("caster", 360, &[(22, "summon"), (230, "cast"), (290, "cast")]),
    ("dancer", 480, &[(108, "cheer"), (230, "dance"), (400, "ground"), (420, "arms:yes")]),
    ("miner", 600, &[(25, "mine"), (420, "ground"), (450, "drink")]),
    (
        "resting",
        600,
        &[(0, "sit"), (100, "arms:wave"), (190, "arms:"), (300, "arms:talk"), (480, "arms:"), (490, "sit_up")],
    ),
    (
        "climber",
        CLIMB,
        &[(0, "climb"), (74, "hang"), (110, "pull_up"), (190, "arms:wave"), (270, "arms:"), (345, "ground")],
    ),
];
/// Where the climber is at which tick, how far he is turned, and what moves him there.
const CLIMB: u64 = 420;
const WAY: &[(u64, Vec3, f64)] = &[
    (0, vec3(2.72, 0.3, -0.15), -90.),
    (74, vec3(2.75, 1.4, -0.15), -90.),
    (113, vec3(2.75, 1.4, -0.15), -90.),
    (138, vec3(2.8, 2.4, -0.15), -90.),
    (158, vec3(3.2, 2.55, -0.15), -90.),
    (175, vec3(3.3, 2.55, -0.15), -90.),
    (190, vec3(3.3, 2.55, -0.15), -200.),
    (280, vec3(3.3, 2.55, -0.15), -200.),
    (295, vec3(3.3, 2.55, -0.15), -270.),
    (300, vec3(3.1, 2.55, -0.15), -270.),
    (342, vec3(1.95, 0.3, -0.15), -270.),
    (365, vec3(1.95, 0.3, -0.15), -270.),
    (385, vec3(1.95, 0.3, -0.15), -90.),
    (CLIMB, vec3(2.72, 0.3, -0.15), -90.),
];

/// Who goes round, how fast, and how far out.
const HURDLE: f32 = 0.15;
const TRACK: &[(&str, f64, f64)] =
    &[("walker", 1.6, 1.1), ("gunner", 4., 0.98), ("runner", 4., 1.), ("roller", 6., 1.2)];

impl Game for Demo {
    const NAME: &str = "person";
    type Command = ();

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("animation/person")?;
        for who in ["left", "right"] {
            hold(&mut world, who, "handslot.r", "", SWORD);
            hold(&mut world, who, "handslot.l", "", SHIELD);
        }
        hold(&mut world, "brute", "handslot.r", "handslot.l", HAMMER);
        hold(&mut world, "archer", "handslot.l", "", BOW);
        hold(&mut world, "caster", "handslot.r", "", STAFF);
        hold(&mut world, "miner", "handslot.r", "", PICK);
        hold(&mut world, "gunner", "handslot.r", "", RIFLE);
        Ok(Self { world, physics: Physics::new() })
    }

    fn step(&mut self, step: &mut Step<()>) {
        let now = step.tick.0.saturating_sub(1);
        for (who, every, acts) in ACTS {
            let Some(animator) = self.world.find(who).and_then(|who| self.world.get_mut::<Animator>(who)) else {
                continue;
            };
            for (_, act) in acts.iter().filter(|(tick, _)| *tick == now % every) {
                match act.strip_prefix("arms:") {
                    Some("") => animator.stop_on("arms", 0.2),
                    Some(act) => animator.play_on("arms", act, 0.08),
                    None => animator.play(act, 0.08),
                };
            }
        }
        self.climb(now % CLIMB);
        for (who, speed, out) in TRACK {
            self.run(who, *speed, *out);
        }
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

impl Demo {
    /// Whoever has no `character` tells the graph by itself how it moves.
    fn climb(&mut self, now: u64) {
        let Some(who) = self.world.find("climber") else { return };
        let last = WAY.iter().rposition(|(tick, ..)| *tick <= now).unwrap_or(0).min(WAY.len() - 2);
        let ((from, a, turned), (to, b, turn)) = (WAY[last], WAY[last + 1]);
        let part = (now - from) as f64 / (to - from) as f64;
        let seconds = (to - from) as f64 / 60.;
        let mut at = a.lerp(b, part);
        let jumps = from == 300;
        let mut rising = f64::from(b.y - a.y) / seconds;
        if jumps {
            at.y += (part * (1. - part) * 1.9) as f32;
            rising += (1. - 2. * part) * 1.9 / seconds;
        }
        if let Some(place) = self.world.get_mut::<Transform>(who) {
            place.position = at;
            place.rotation = Quat::from_axis_angle(Vec3::UP, (turned + (turn - turned) * part).to_radians());
        }
        if let Some(animator) = self.world.get_mut::<Animator>(who) {
            let ahead = if from >= 175 && !jumps { f64::from((b.x - a.x).abs()) / seconds } else { 0. };
            animator.set("rising", rising).set("grounded", !jumps).set("ahead", ahead).set("speed", ahead);
        }
    }

    /// To the next place on a long round track, with a jump and a roll on the way.
    fn run(&mut self, who: &str, speed: f64, out: f64) {
        let Some(who) = self.world.find(who) else { return };
        let Some(at) = self.world.get::<Transform>(who).map(|own| own.position) else { return };
        let (wide, deep) = (6. * out, 3.75 * out);
        let angle = f64::from(real::atan2f((at.z + 0.35) / deep as f32, at.x / wide as f32)) - 0.25;
        let next = vec3(real::cos(angle) * wide, at.y.into(), real::sin(angle) * deep - 0.35);
        // In front, where it goes to the right.
        let passes = |x: f32| at.z > 0. && (x..x + speed as f32 / 60.).contains(&at.x);
        let (jumps, rolls) = (passes(HURDLE - 1.64), passes(1.2));
        let Some(own) = self.world.get_mut::<Character>(who) else { return };
        own.walk = (next - at).normalized() * speed;
        if speed == 4. && jumps {
            own.jump = 4.;
        }
        if let Some(animator) = self.world.get_mut::<Animator>(who).filter(|_| speed == 6. && rolls) {
            animator.play("roll", 0.05);
        }
    }
}

/// Where a part is, how far it is turned to the left, its shape and its color.
type Piece = (Vec3, f64, Mesh, u32);
const STEEL: u32 = 0xc9d3dcff;
const WOOD: u32 = 0x8a5a36ff;
const GOLD: u32 = 0xf0a93cff;
const fn bar(x: f64, y: f64, z: f64) -> Mesh {
    Mesh::Box { size: vec3(x, y, z) }
}
const SWORD: &[Piece] = &[
    (vec3(0., 0.5, 0.), 0., bar(0.085, 0.78, 0.024), STEEL),
    (vec3(0., 0.1, 0.), 0., bar(0.26, 0.05, 0.06), GOLD),
    (vec3(0., -0.02, 0.), 0., bar(0.04, 0.22, 0.04), WOOD),
];
const SHIELD: &[Piece] = &[
    (vec3(0., 0., -0.06), 0., bar(0.52, 0.52, 0.05), GOLD),
    (vec3(0., 0., -0.09), 0., bar(0.38, 0.38, 0.05), 0x2f6f8fff),
];
const HAMMER: &[Piece] =
    &[(vec3(0., 0.28, 0.), 0., bar(0.05, 1.2, 0.05), WOOD), (vec3(0., 0.88, 0.), 0., bar(0.5, 0.26, 0.26), STEEL)];
const STAFF: &[Piece] = &[
    (vec3(0., 0.05, 0.), 0., bar(0.045, 1.35, 0.045), WOOD),
    (vec3(0., 0.8, 0.), 0., Mesh::Ball { radius: 0.12 }, 0x4fd6b0ff),
];
const PICK: &[Piece] =
    &[(vec3(0., 0.2, 0.), 0., bar(0.045, 0.85, 0.045), WOOD), (vec3(0., 0.6, 0.), 0., bar(0.6, 0.08, 0.06), STEEL)];
const RIFLE: &[Piece] =
    &[(vec3(0.25, 0.03, 0.), 0., bar(0.8, 0.08, 0.06), STEEL), (vec3(-0.15, 0., 0.), 0., bar(0.4, 0.14, 0.07), WOOD)];
const BOW: &[Piece] = &[
    (vec3(0.02, 0., 0.), 0., bar(0.05, 0.05, 0.34), WOOD),
    (vec3(-0.03, 0., 0.29), -20., bar(0.045, 0.045, 0.3), WOOD),
    (vec3(-0.03, 0., -0.29), 20., bar(0.045, 0.045, 0.3), WOOD),
    (vec3(-0.15, 0., 0.51), -42., bar(0.035, 0.035, 0.24), WOOD),
    (vec3(-0.15, 0., -0.51), 42., bar(0.035, 0.035, 0.24), WOOD),
    (vec3(-0.23, 0., 0.), 0., bar(0.008, 0.008, 1.18), 0xf6f0e0ff),
];

/// Puts something made of a few shapes into a hand, or into both.
fn hold(world: &mut World, who: &str, bone: &str, second: &str, pieces: &[Piece]) {
    let Some(who) = world.find(who) else { return };
    let thing = world.spawn_unnamed();
    let _ = world.attach(thing, Some(who));
    let held = Attached { bone: bone.into(), second: second.into(), ..Attached::default() };
    world.with(thing, Transform::default()).with(thing, held);
    for (at, turn, mesh, color) in pieces {
        let part = world.spawn_unnamed();
        let _ = world.attach(part, Some(thing));
        let mut place = Transform::at(*at);
        place.rotation = Quat::from_axis_angle(Vec3::UP, turn.to_radians());
        world.with(part, place).with(part, mesh.clone()).with(part, Material::color(Color::hex(*color)));
    }
}

#[cfg(test)]
const GRAPHS: [&str; 9] =
    ["adventurer", "fighter", "brute", "rogue", "archer", "gunner", "pistol", "caster", "skeleton"];

/// What every person can do, so that a piece or a game can ask for it by name.
#[cfg(test)]
const ALL: &str = "ground crouch jump fall land dodge dodge_back dodge_left dodge_right roll slide slide_up push crawl \
    swim climb hang pull_up strike strike_2 strike_3 punch punch_2 kick hurt hurt_hard knocked die die_back rise \
    rise_back sit sit_up sit_floor sit_floor_up wake pick_up interact open drink throw carry dig chop mine hammer saw \
    water plant harvest fish fish_cast fish_reel fish_catch wave cheer yes no taunt talk wait dance";

#[test]
fn every_graph_has_the_same_names_and_its_blows_come_soon() -> Result<()> {
    use agentengine_game::animation::Graph;
    let mut play = Play::<Demo>::new(1)?;
    for name in GRAPHS {
        // The engine looks for the clips of a graph when somebody uses it.
        play.set("world/dancer/animator/graph", name)?;
        play.step(2);
        let file = format!("assets/animations/{name}.toml");
        let graph = Graph::parse(&file, &std::fs::read_to_string(&file)?).unwrap();
        for state in ALL.split_whitespace() {
            assert!(graph.states.contains_key(state), "{name} has no `{state}`");
        }
        for (clip, rules) in &graph.clips {
            let Some([from, to]) = rules.windows.get("hit") else { continue };
            assert!((0.05..0.45).contains(from) && to > from, "{name}: `{clip}` hits at {from}");
        }
    }
    let faults: Vec<String> = play.log().into_iter().filter(|line| line.starts_with("error")).collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    play.check()
}

#[test]
fn a_blow_counts_a_fifth_of_a_second_after_it_began() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let left = |game: &Demo| game.world.get::<Animator>(game.world.find("left").unwrap()).unwrap().clone();
    let begins = play.until(200, |game| left(game).state == "strike")?;
    let hits = play.until(60, |game| left(game).is_in("hit"))?;
    assert!((8..=14).contains(&hits), "it began after {begins} ticks and hit {hits} later");
    // The next one follows out of the first.
    play.until(30, |game| left(game).state == "strike_2" && left(game).is_in("hit"))?;
    play.check()
}

#[test]
fn feet_stay_where_they_are_while_somebody_walks_and_runs() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    // Before the first of them rolls: out of a roll a foot has to find the ground again.
    let motion = play.motion(|play| {
        play.step(110);
    })?;
    for who in ["walker", "gunner", "runner", "roller"] {
        let steps = motion.feet.iter().find(|steps| steps.name == who && steps.state == "ground").unwrap();
        assert!(steps.slide < 0.5, "{who}: {} steps slide {} cm", steps.steps, steps.slide);
    }
    play.check()
}
