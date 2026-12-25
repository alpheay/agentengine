//! What a graph is told, where a figure looks, and what stops when a blow lands.
use super::*;
use crate::{Toward, Turns};
use agentengine_animation::Parameter;

const GRAPH: &str = r#"
start = "ground"
[parameters]
ahead = "told"
side = "told"
turning = "told"
rising = "told"
crouched = "told"
aim = "told"
[states.ground]
blend = "side"
blend_y = "ahead"
clips = { idle = [0, 0], walk = [0, 1.4], run = [0, 4] }
[states.strike]
clip = "wave"
once = true
then = "ground"
walk = 0
"#;
const SCENE: &str = r#"
[entities.eye]
transform = { position = [0, 3, 6], rotation = [-20, -90, 0] }
camera = {}
[entities.ground]
at = [0, -0.1, 0]
mesh.box = { size = [40, 0.2, 40] }
solid = {}
[entities.crate]
at = [3, 5, 0]
mesh.box = { size = [1, 1, 1] }
solid = {}
body = {}
[entities.hero]
at = [0, 0, 0]
animator = { model = "mannequin", graph = "fighter" }
character = { walk = [0, 0, -2] }
turns = { at = "camera", ease = 0.3 }
"#;

fn fight() -> (tempfile::TempDir, Host<Parts>) {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "animations/fighter.toml", GRAPH);
    write(folder.path(), "scenes/main.toml", SCENE);
    let host = host(folder.path());
    (folder, host)
}
fn told(host: &Host<Parts>, name: &str) -> f64 {
    let world = &host.session.state.game.world;
    match world.get::<Animator>(world.find("hero").unwrap()).unwrap().parameters[name] {
        Parameter::Number(number) => number,
        Parameter::Switch(on) => f64::from(u8::from(on)),
    }
}
fn hero<T: Component + Clone>(host: &Host<Parts>) -> T {
    let world = &host.session.state.game.world;
    world.get::<T>(world.find("hero").unwrap()).unwrap().clone()
}
fn change<T: Component>(host: &mut Host<Parts>, act: impl FnOnce(&mut T)) {
    let world = &mut host.session.state.game.world;
    let hero = world.find("hero").unwrap();
    act(world.get_mut::<T>(hero).unwrap());
}

#[test]
fn a_figure_looks_where_the_camera_looks_and_its_graph_knows_how_it_moves() {
    let (_folder, mut host) = fight();
    // It turns to the right by 90 degrees: softly, never faster than it may.
    let mut fastest: f64 = 0.;
    let mut last = 0.;
    for _ in 0..60 {
        step(&mut host, 1);
        let now = told(&host, "turning");
        assert!((now - last).abs() < 200., "from {last} to {now} degrees per second");
        last = now;
        fastest = fastest.max(now);
    }
    assert!((200.0..721.).contains(&fastest) && last.abs() < 1., "{fastest}, {last}");
    let front = hero::<Transform>(&host).forward();
    assert!((front - Vec3::RIGHT).length() < 0.01, "{front:?}");
    // It walks to the north and looks to the east.
    assert!((told(&host, "side") + 2.).abs() < 0.05 && told(&host, "ahead").abs() < 0.05);
    assert!((told(&host, "aim") + 20.).abs() < 0.1, "{}", told(&host, "aim"));
    assert_eq!(told(&host, "crouched"), 0.);
    change::<Collider>(&mut host, |collider| *collider = Collider::capsule(0.3, 1.1).at(Vec3::UP * 0.55));
    change::<Character>(&mut host, |character| character.jump = 5.);
    step(&mut host, 2);
    assert!(told(&host, "crouched") == 1. && told(&host, "rising") > 4.);

    // At a point, and at somebody who moves.
    change::<Turns>(&mut host, |turns| {
        *turns = Turns { at: Toward::Point(Vec3::new(0., 0., 90.)), ..Turns::default() }
    });
    step(&mut host, 30);
    assert!((hero::<Transform>(&host).forward() - Vec3::BACK).length() < 0.05);
    let thing = host.session.state.game.world.find("crate").unwrap();
    change::<Turns>(&mut host, |turns| turns.at = thing.into());
    step(&mut host, 30);
    let world = &host.session.state.game.world;
    let way = world.global(thing).origin - hero::<Transform>(&host).position;
    let way = Vec3::new(way.x, 0., way.z).normalized();
    assert!((hero::<Transform>(&host).forward() - way).length() < 0.05);
    assert_eq!(faults(&host), Vec::<String>::new());
}

#[test]
fn a_blow_stops_who_strikes_and_a_pause_stops_the_world() {
    let (_folder, mut host) = fight();
    step(&mut host, 30);
    let speed = |host: &Host<Parts>| hero::<Character>(host).velocity.length();
    assert!(speed(&host) > 1.9);
    change::<Animator>(&mut host, |animator| _ = animator.play("strike", 0.1));
    step(&mut host, 10);
    // It stands, and what it wanted is not forgotten.
    assert!(speed(&host) < 0.1 && hero::<Character>(&host).walk.z == -2., "{}", speed(&host));
    change::<Animator>(&mut host, |animator| _ = animator.play("ground", 0.1));
    step(&mut host, 10);
    assert!(speed(&host) > 1.9);

    // One figure alone stands frozen. A blow that comes meanwhile pushes it afterwards.
    let at = hero::<Transform>(&host).position;
    change::<Animator>(&mut host, |animator| _ = animator.pause(4));
    change::<Character>(&mut host, |character| character.velocity = Vec3::new(5., 3., 0.));
    step(&mut host, 4);
    assert_eq!(hero::<Transform>(&host).position, at);
    step(&mut host, 1);
    assert!(hero::<Transform>(&host).position.x > at.x + 0.05);

    // The world: what falls hangs in the air, and goes on just as fast.
    let thing = |host: &Host<Parts>| {
        let world = &host.session.state.game.world;
        let thing = world.find("crate").unwrap();
        (world.global(thing).origin.y(), world.get::<Body>(thing).unwrap().velocity.y)
    };
    change::<Transform>(&mut host, |place| place.position = Vec3::ZERO);
    let world = &mut host.session.state.game.world;
    let falls = world.find("crate").unwrap();
    world.get_mut::<Transform>(falls).unwrap().position.y = 5.;
    step(&mut host, 10);
    let (before, animator) = (thing(&host), hero::<Animator>(&host));
    crate::freeze::begin(&mut host.session.state.game.world, 5);
    step(&mut host, 5);
    assert_eq!((thing(&host), hero::<Animator>(&host).playing), (before, animator.playing));
    step(&mut host, 1);
    assert!(thing(&host).0 < before.0 && thing(&host).1 < before.1);
    assert!(host.session.state.game.world.first::<crate::Freeze>().is_none());
    assert_eq!(faults(&host), Vec::<String>::new());
}

#[test]
fn a_name_that_nobody_tells_is_a_mistake() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "animations/fighter.toml", GRAPH.replace("rising =", "risin ="));
    write(folder.path(), "scenes/main.toml", SCENE);
    let mut host = host(folder.path());
    step(&mut host, 1);
    host.take(&with(&[])).unwrap();
    let told = faults(&host).join("\n");
    assert!(told.contains("fighter.toml:7") && told.contains("`rising`"), "{told}");
}

#[test]
fn a_look_changes_colors_and_a_flash_goes_by_itself() {
    let scene = "[entities.eye]\nat = [0, 1, 4]\ncamera = {}\n[entities.hero]\nat = [-0.6, 0, 0]\n\
        animator = { model = \"mannequin\" }\nLOOK\n[entities.other]\nat = [0.8, 0, 0]\nmesh.model.file = \"mannequin\"\n";
    let plain = |host: &mut Host<Parts>| host.take(&with(&[])).unwrap();
    let count = |picture: &Pixels, is: fn([i32; 3]) -> bool| {
        picture.rgba.as_chunks::<4>().0.iter().filter(|[r, g, b, _]| is([*r, *g, *b].map(i32::from))).count()
    };
    let red = |[r, g, b]: [i32; 3]| r > 100 && g < r / 2 && b < r / 2;
    let white = |[r, g, b]: [i32; 3]| r.min(g).min(b) > 252;
    let names: Vec<String> =
        agentengine_animation::mannequin().materials.iter().map(|material| material.name.clone()).collect();

    let (_folder, mut host) = game(&scene.replace("LOOK", ""));
    step(&mut host, 1);
    let before = plain(&mut host);
    assert!(count(&before, red) < 20 && count(&before, white) < 20);

    let (_folder, mut host) = game(&scene.replace("LOOK", &format!("look.colors = {{ {} = \"#d01010\" }}", names[0])));
    step(&mut host, 1);
    let dyed = plain(&mut host);
    keep(&dyed, "look");
    assert!(count(&dyed, red) > 300, "{}", count(&dyed, red));

    // Both shine, a figure and a model that stands still.
    let world = &mut host.session.state.game.world;
    for name in ["hero", "other"] {
        let entity = world.find(name).unwrap();
        world.insert(entity, crate::Flash::new(Color::WHITE, 4));
    }
    step(&mut host, 1);
    let shines = plain(&mut host);
    keep(&shines, "look-flash");
    assert!(count(&shines, white) > 1500 && count(&shines, red) < 20, "{}", count(&shines, white));
    step(&mut host, 5);
    assert_eq!(differ(&plain(&mut host), &dyed), 0);

    // A wrong name is told with the right one.
    let wrong = format!("look.colors = {{ {}x = \"red\" }}", names[0]);
    let (_folder, mut host) = game(&scene.replace("LOOK", &wrong));
    step(&mut host, 1);
    plain(&mut host);
    plain(&mut host);
    let told = faults(&host).join("\n");
    assert!(told.contains("no material") && told.contains(&format!("`{}`", names[0])), "{told}");
}

#[test]
fn a_strike_leaves_a_streak_in_the_air_that_goes_by_itself() {
    let sword = "parts.sword = { mesh.box.size = [0.05, 0.05, 0.05], attached.bone = 'hand.r', TRAIL }\n";
    let scene = SCENE.replace("[0, 3, 6], rotation = [-20, -90, 0]", "[0, 1.5, 3], rotation = [0, 0, 0]");
    let scene = |trail: &str| {
        let scene = scene.replace("turns = { at = \"camera\", ease = 0.3 }", &sword.replace("TRAIL", trail));
        scene.replace("walk = [0, 0, -2]", "")
    };
    let strike = |trail: &str, ticks: u32| {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "animations/fighter.toml", GRAPH);
        write(folder.path(), "scenes/main.toml", scene(trail));
        let mut host = host(folder.path());
        step(&mut host, 30);
        change::<Animator>(&mut host, |animator| _ = animator.play("strike", 0.1));
        step(&mut host, ticks);
        let picture = host.take(&with(&[])).unwrap();
        keep(&picture, &format!("trail-{ticks}"));
        assert_eq!(faults(&host), Vec::<String>::new());
        (picture, host.session.hash())
    };
    let trail = "trail = { to = [0, 0.8, 0], speed = 1 }";
    let (without, with, glowing) =
        (strike("", 14), strike(trail, 14), strike(&trail.replace("1 }", "1, glow = true }"), 14));
    assert!(differ(&without.0, &with.0) > 100, "{}", differ(&without.0, &with.0));
    assert!(differ(&with.0, &glowing.0) > 40);
    assert_eq!(strike(trail, 14), with);
    let slow = strike(&trail.replace("speed = 1", "speed = 40"), 14);
    assert_eq!(differ(&without.0, &slow.0), 0);
    // It waits for the wave to end, and then for the air.
    assert_eq!(differ(&strike("", 200).0, &strike(trail, 200).0), 0);
}
