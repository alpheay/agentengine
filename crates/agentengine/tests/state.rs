//! All parts of the state in one game: scenes, physics, walkers, figures and effects want to move the same
//! entities, while random commands change the world. A copy that was saved and loaded goes the same way, and so does one
//! that was only copied.
use agentengine::animation::{Animator, Library, animate, attach_to_bone, plant_feet};
use agentengine::core::{Aabb, Quat, Vec3};
use agentengine::nav::{Happened, Link, NavMesh, NavSettings, Piece, Walker, navigate};
use agentengine::particles::{play, sweep};
use agentengine::physics::{Body, Character, Collider, Event, Filter, Joint, JointKind, Physics};
use agentengine::reflect::{Reader, Reflect, Value, copy_with, diff, load_with, save, state_hash, write};
use agentengine::scene::Scenes;
use agentengine::world::{Component, Entity, Random, Transform, Types, World};
use std::sync::Arc;

const STEP: f64 = 1. / 60.;

#[derive(Clone, Reflect, Component)]
#[reflect(default)]
struct Life {
    #[reflect(min = 0, max = 100)]
    now: i32,
    steps: u32,
    foe: Option<Entity>,
}
impl Default for Life {
    fn default() -> Self {
        Self { now: 100, steps: 0, foe: None }
    }
}

#[derive(Clone, Reflect)]
struct Game {
    world: World,
    physics: Physics,
    mesh: NavMesh,
    tick: u64,
}

fn types() -> Types {
    let mut types = Types::new();
    agentengine::scene::types(&mut types);
    agentengine::physics::types(&mut types);
    agentengine::nav::types(&mut types);
    agentengine::animation::types(&mut types);
    agentengine::particles::types(&mut types);
    types.add::<Life>();
    types
}

const HERO: &str = r#"
    start = "ground"
    [parameters]
    speed = 0.0
    jump = "trigger"
    [states.ground]
    blend = "speed"
    clips = { idle = 0, walk = 1.4, run = 4 }
    pace = "speed"
    [states.jump]
    clip = "jump"
    once = true
    then = "ground"
    [[transitions]]
    to = "jump"
    when = "jump"
    fade = 0.1
    [clips.walk]
    events = { footstep = [0.04, 0.54] }
    root = "move"
    [clips.run]
    events = { footstep = [0.04, 0.54] }
"#;

fn scenes() -> Scenes {
    Scenes::from_texts([
        (
            "prefabs/figure.toml",
            r#"
            animator = { model = "mannequin", graph = "hero" }
            feet = {}
            life = {}
            [parts.sword]
            attached = { bone = "hand.r" }
            collider = { shape = { box.size = [0.1, 0.1, 0.8] }, sensor = true }
            [parts.sword.parts.spark]
            at = [0, 0.4, 0]
            emitter = { effect = "spark" }
            "#,
        ),
        (
            "prefabs/guard.toml",
            r#"
            extends = "figure"
            walker = { speed = 2.5 }
            "#,
        ),
        (
            "prefabs/soldier.toml",
            r#"
            extends = "figure"
            character = {}
            walker = { speed = 3, moves = false, lift = 0.9 }
            "#,
        ),
        (
            "prefabs/crate.toml",
            r#"
            body = { kind = "dynamic", mass = 5 }
            collider = { shape = { box.size = [0.8, 0.8, 0.8] } }
            [parts.lid]
            at = [0, 0.5, 0]
            collider = { shape = { box.size = [0.6, 0.1, 0.6] } }
            "#,
        ),
        (
            "scenes/level.toml",
            r#"
            [entities.floor]
            at = [0, -0.5, 0]
            collider = { shape = { box.size = [40, 1, 40] } }
            [entities.wall]
            at = [0, 1, 0]
            collider = { shape = { box.size = [1, 2, 20] } }
            [entities.ramp]
            transform = { position = [8, 0, 8], rotation = [12, 0, 0] }
            collider = { shape = { box.size = [5, 0.4, 8] } }
            [entities.lift]
            at = [-8, 0.2, -8]
            body.kind = "kinematic"
            collider = { shape = { box.size = [3, 0.2, 3] } }
            [entities.guard]
            prefab = "guard"
            at = { ring = 4, radius = 6 }
            life.foe = "soldier-1"
            [entities.soldier]
            prefab = "soldier"
            at = [[3, 1, 3], [-3, 1, 5], [-8, 1.4, -8]]
            life.foe = "guard-2"
            [entities.crate]
            prefab = "crate"
            at = { grid = [2, 3, 2], step = 1.1, center = [6, 2, -6] }
            "#,
        ),
    ])
}

fn library() -> Library {
    let mut library = Library::with_mannequin();
    library.add_graph("hero", "hero.toml", HERO).unwrap();
    library.check("mannequin", "hero").unwrap();
    library
}

fn block(x: f32, z: f32, wide: f32, high: f32, deep: f32) -> Piece {
    let size = Vec3::new(wide, high, deep);
    Piece::block(Aabb::new(Vec3::new(x - wide / 2., 0., z - deep / 2.), size))
}

impl Game {
    fn new(scenes: &Scenes) -> Self {
        let mut world = World::with_types(types());
        let faults = scenes.check(world.types());
        assert!(faults.is_empty(), "{faults:?}");
        scenes.load(&mut world, "level").unwrap();
        let floor = Piece::block(Aabb::new(Vec3::new(-20., -1., -20.), Vec3::new(40., 1., 40.)));
        let mut mesh =
            NavMesh::build(NavSettings::default(), [("floor", floor), ("wall", block(0., 0., 1., 2., 20.))]).unwrap();
        mesh.put_link("gate", Link::new(Vec3::new(-1.5, 0., 0.), Vec3::new(1.5, 0., 0.)).wait()).unwrap();
        Self { world, physics: Physics::new(), mesh, tick: 0 }
    }

    /// What players, agents and scripts do. It depends on the state only through the entities that there are.
    fn command(&mut self, scenes: &Scenes, random: &mut Random) {
        let Self { world, physics, mesh, tick } = self;
        let all: Vec<Entity> = world.entities().collect();
        let (Some(one), Some(two)) = (random.pick(&all).copied(), random.pick(&all).copied()) else { return };
        let mut spot = |high: f64| {
            let mut at = || random.range(-12., 12.) as f32;
            Vec3::new(at(), high as f32, at())
        };
        let (place, goal) = (spot(1.5), spot(0.));
        let prefab = *random.pick(&["guard", "soldier", "crate", "figure"]).unwrap();
        let small = random.range(-2., 2.) as f32;
        match random.whole(0, 27) {
            0 | 1 if all.len() < 160 => drop(scenes.spawn(world, prefab, prefab, place).unwrap()),
            2 | 3 if all.len() > 40 => drop(world.despawn(one)),
            4 => drop(world.attach(one, Some(two))),
            5 => drop(world.attach(one, None)),
            6 => {
                if let Some(transform) = world.get_mut::<Transform>(one) {
                    transform.scale = Vec3::new(1. + small.abs(), 1., 1.);
                }
            }
            7 => {
                if let Some(transform) = world.get_mut::<Transform>(one) {
                    transform.position = place;
                    transform.rotation = Quat::from_euler(Vec3::new(small, small * 2., 0.));
                }
            }
            8..=11 => world.each::<&mut Walker>(|entity, walker| {
                if entity.index() % 3 == two.index() % 3 {
                    walker.goal = Some(if small > 0. { goal.into() } else { two.into() });
                }
            }),
            12 => world.each::<&mut Animator>(|_, animator| {
                animator.trigger("jump");
            }),
            13 => {
                if let Some(animator) = world.get_mut::<Animator>(one) {
                    animator.play_once_on("shoulder.l", "wave", 0.2);
                    animator.reach("hand.l", place);
                }
            }
            14 => physics.hit(one, Vec3::new(small * 10., 20., 0.)),
            15 => physics.explode(goal, 4., 30.),
            16 => drop(play(world, "boom", place, *tick)),
            17 => {
                let mut nothing = Reader::tolerant();
                let names = world.component_names(one);
                let name = random.pick(&names).copied().unwrap_or("life");
                world.set_component(one, name, &[], &().to_value(), &mut nothing);
            }
            18 => drop(mesh.put(&format!("box{}", *tick % 5), block(goal.x, goal.z, 1.5, 1., 1.5))),
            19 => drop(mesh.remove(&format!("box{}", *tick % 5))),
            20 => drop(mesh.open_link("gate", small > 0.)),
            21 => drop(world.insert(one, Body { velocity: Vec3::new(small, 1., 0.), ..Body::dynamic() })),
            22 => drop(world.insert(one, Joint::new(JointKind::Ball, two))),
            23 => {
                // An agent writes a value, also to things that are not there.
                let (label, foe) = (world.label(one), world.label(two));
                let _ = write(world, &format!("{label}/life/foe"), &foe);
                let _ = write(world, &format!("{label}/animator/speed"), &format!("{}", small.abs()));
                let _ = write(world, &format!("{label}/collider/friction"), &format!("{}", small.abs()));
            }
            24 => drop(attach_to_bone(world, one, two, "head")),
            25 => drop(world.insert(one, Character::default())),
            26 => drop(world.insert(one, Collider::ball(0.2 + small.abs()))),
            _ => drop(world.rename(one, "crate")),
        }
    }

    fn step(&mut self, library: &Library) {
        let Self { world, physics, mesh, tick } = self;
        *tick = tick.wrapping_add(1);
        // Rules first: they see what the last step has left.
        world.each::<(&mut Life, &Animator, Option<&Character>)>(|_, (life, animator, character)| {
            life.steps = life.steps.saturating_add(animator.has_fired("footstep").into());
            life.now = life.now.saturating_sub(character.is_some_and(|character| character.ground.is_none()).into());
        });
        for event in physics.events() {
            if let Event::Enter(touch) = event
                && let Some(life) = world.get_mut::<Life>(touch.a)
            {
                life.now = life.now.saturating_sub(1);
            }
        }
        if *tick % 200 < 100 {
            if let Some(body) = world.find("lift").and_then(|lift| world.get_mut::<Body>(lift)) {
                body.velocity = Vec3::new(0., if *tick % 100 < 50 { 1. } else { -1. }, 0.);
            }
        }
        for event in navigate(world, &*mesh, STEP) {
            if let Happened::WaitsAtLink(_) = event.happened {
                world.get_mut::<Walker>(event.entity).unwrap().cross();
            }
        }
        world.each::<(&Walker, &mut Character)>(|_, (walker, character)| {
            character.walk = Vec3::new(walker.wanted.x, 0., walker.wanted.z);
            character.jump = if *tick % 97 == 0 { 4. } else { 0. };
        });
        world.each::<(&Walker, &mut Animator)>(|_, (walker, animator)| {
            animator.set("speed", walker.wanted.length());
        });
        animate(world, library, STEP);
        physics.step(world);
        plant_feet(world, library, STEP, |entity, from, depth| {
            let hit = physics.ray(from, Vec3::DOWN, depth as f32, &Filter::all().without(entity))?;
            Some((hit.point, hit.normal))
        });
        sweep(world, *tick);
    }

    fn again(&self) -> Self {
        let (game, notes) =
            load_with::<Self>(&save(self), Reader::tolerant().give(Arc::new(types()))).expect("a save can be read");
        assert!(notes.is_empty(), "{notes:?}");
        game
    }
    fn copy(&self) -> Self {
        copy_with(self, Reader::tolerant().give(Arc::new(types()))).expect("a state can be copied").0
    }
}

fn compare(a: &Game, b: &Game, hint: &str) {
    if state_hash(a) != state_hash(b) {
        let changes = diff(&a.to_value(), &b.to_value());
        let some: Vec<String> = changes.iter().take(12).map(ToString::to_string).collect();
        panic!("{hint}: {} differences\n{}", changes.len(), some.join("\n"));
    }
}

/// `SEEDS=4..400` looks for longer.
fn seeds(usual: std::ops::Range<u64>) -> std::ops::Range<u64> {
    let given = std::env::var("SEEDS").ok();
    let range = given.as_deref().and_then(|text| text.split_once(".."));
    range.map_or(usual, |(from, to)| from.parse().unwrap()..to.parse().unwrap())
}

#[test]
fn everything_at_once_goes_on_the_same_after_a_load_or_a_copy() {
    let (scenes, library) = (scenes(), library());
    let (mut contacts, mut steps) = (0, 0);
    for seed in seeds(0..2) {
        let (mut game, mut other) = (Game::new(&scenes), Game::new(&scenes));
        let mut random = Random::new(seed);
        for tick in 0..400 {
            if random.chance(0.3) {
                let mut same = random.clone();
                game.command(&scenes, &mut random);
                other.command(&scenes, &mut same);
            }
            game.step(&library);
            other.step(&library);
            if random.chance(0.05) {
                other = if tick % 2 == 0 { other.again() } else { other.copy() };
            }
            compare(&game, &other, &format!("seed {seed}, tick {tick}"));
        }
        contacts += game.physics.contacts().len();
        steps += game.world.all::<Life>().filter(|(_, life)| life.steps > 0).count();
    }
    assert!(contacts > 0 && steps > 0, "nothing has happened");
}

/// The path of everything that an agent can see.
fn paths(value: &Value, at: &str, list: &mut Vec<String>) {
    let mut go = |key: &str, value| {
        let path = if at.is_empty() { key.to_owned() } else { format!("{at}/{key}") };
        list.push(path.clone());
        paths(value, &path, list);
    };
    match value {
        Value::Object(map) => map.iter().for_each(|(key, value)| go(key, value)),
        Value::Array(items) => items.iter().take(3).enumerate().for_each(|(i, value)| go(&i.to_string(), value)),
        _ => {}
    }
}

#[test]
fn nonsense_from_an_agent_harms_nobody() {
    let (scenes, library) = (scenes(), library());
    let nonsense = [
        "null",
        "0",
        "-1",
        "1.5",
        "1e300",
        "-1e30",
        "1e-40",
        "4294967295",
        "18446744073709551615",
        "nan",
        "inf",
        "-inf",
        "true",
        "x",
        "\"\"",
        "0v0",
        "guard-1",
        "[]",
        "{}",
        "[0,0,0]",
        "[1,2,3,4]",
        "[\"nan\",0,0]",
        "[1e30,1e30,1e30]",
        "[[1]]",
        "{\"x\":\"nan\"}",
        "{\"a\":{}}",
    ];
    let mut start = Game::new(&scenes);
    (0..90).for_each(|_| start.step(&library));
    let mut all = Vec::new();
    paths(&start.to_value(), "", &mut all);
    for seed in seeds(0..4) {
        let mut random = Random::new(seed);
        let mut game = start.clone();
        for i in 0..120 {
            let (path, text) = (random.pick(&all).unwrap(), *random.pick(&nonsense).unwrap());
            let hint = format!("seed {seed}, write {i}: {path} = {text}");
            let before = game.clone();
            if write(&mut game, path, text).is_err() {
                compare(&before, &game, &hint);
                continue;
            }
            // It can be played and saved.
            game.step(&library);
            let mut again = game.again();
            compare(&game, &again, &hint);
            game.step(&library);
            again.step(&library);
            compare(&game, &again, &hint);
        }
    }
}
