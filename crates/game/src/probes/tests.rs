//! What of a scene throws light on the rest, and what only takes it.
use super::*;
use crate::host::Host;
use crate::picture::{Pixels, Shot};
use crate::{Camera, Flash, Game, Light, Material, Mesh, Mood, Sky, Start, Step};
use agentengine_animation::Animator;
use agentengine_core::Result;
use agentengine_world::Transform;

#[derive(Clone, Reflect)]
struct House {
    world: World,
}
impl Game for House {
    const NAME: &str = "house";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.world() })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
}
fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::at(Vec3::new(x, y, z))
}
/// A closed room with a lamp and a camera in it, and a box that stands there.
fn house(root: &Path) -> Host<House> {
    let mut host = Host::new(crate::session::Session::<House>::new(1, None, root.into()).unwrap());
    let world = &mut host.session.state.game.world;
    let mut put = |name: &str, size: [f32; 3], place: Transform| {
        let one = world.spawn(name);
        world
            .with(one, Mesh::cuboid(size[0], size[1], size[2]))
            .with(one, Material::color(Color::WHITE))
            .with(one, place);
    };
    put("floor", [6.4, 0.2, 4.4], at(0., -0.1, 0.));
    put("roof", [6.4, 0.2, 4.4], at(0., 3.1, 0.));
    put("back", [6.4, 3., 0.2], at(0., 1.5, -2.1));
    put("front", [6.4, 3., 0.2], at(0., 1.5, 2.1));
    put("left", [0.2, 3., 4.], at(-3.1, 1.5, 0.));
    put("right", [0.2, 3., 4.], at(3.1, 1.5, 0.));
    put("box", [0.6, 0.6, 0.6], at(-1., 0.3, 0.));
    let [sky, eye, lamp, probes] = ["sky", "eye", "lamp", "probes"].map(|name| world.spawn(name));
    world.with(sky, Sky::new(Mood::Day));
    world.with(eye, Camera::default()).with(eye, at(2.6, 1.6, 1.6).look_at(Vec3::new(-1., 0.8, 0.)));
    world.with(lamp, Light::lamp(Color::WHITE, 2., 8.)).with(lamp, at(1., 2.5, 0.));
    world.with(probes, Probes { size: Vec3::new(6.4, 3.4, 4.4), spacing: 1. }).with(probes, at(0., 1.5, 0.));
    host
}
fn entity(host: &Host<House>, name: &str) -> Entity {
    host.session.state.game.world.find(name).unwrap()
}
fn take(host: &mut Host<House>) -> Pixels {
    host.take(&Shot::new([320, 180])).unwrap()
}
fn bakes(host: &mut Host<House>) -> u64 {
    host.painter().unwrap().probes().unwrap().bakes
}

#[test]
fn only_what_stands_still_throws_light() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    let first = take(&mut host);
    assert_eq!(bakes(&mut host), 1);
    let [eye, wall, lamp, own] = ["eye", "back", "lamp", "box"].map(|name| entity(&host, name));
    let world = &mut host.session.state.game.world;
    // A figure comes in, a wall flashes, the camera looks elsewhere and the lamp flickers.
    let one = world.spawn("person");
    world.with(one, Animator::with_graph("mannequin", "person")).with(one, at(0.6, 0., 0.));
    world.with(wall, Flash::default());
    world.with(eye, at(-2.6, 1.6, 1.6).look_at(Vec3::new(1., 0.8, 0.)));
    world.with(lamp, Light::lamp(Color::rgb(1., 0.5, 0.2), 1., 8.));
    let other = take(&mut host);
    assert!(other.mismatches(&first).unwrap() > 1000);
    assert_eq!(bakes(&mut host), 1);
    // What moves is no part of it, and what stands still is.
    let world = &mut host.session.state.game.world;
    world.with(own, Movable);
    take(&mut host);
    assert_eq!(bakes(&mut host), 2);
    for i in 0..3 {
        host.session.state.game.world.with(own, at(-1., 0.3, i as f32 * 0.3));
        take(&mut host);
    }
    assert_eq!(bakes(&mut host), 2);
    host.session.state.game.world.with(wall, Material::color(Color::rgb(0.8, 0.1, 0.1)));
    take(&mut host);
    assert_eq!(bakes(&mut host), 3);
}

#[test]
fn the_next_start_has_the_light_from_a_file_and_the_same_picture() {
    let root = tempfile::tempdir().unwrap();
    let first = take(&mut house(root.path()));
    assert_eq!(files(&below(root.path())).len(), 1);
    let mut again = house(root.path());
    assert_eq!(take(&mut again).mismatches(&first).unwrap(), 0);
    assert_eq!(bakes(&mut again), 0);
    let line = again.painter().unwrap().drawn()["probes"].as_str().unwrap().to_owned();
    assert!(line.starts_with("72 probes with the light of 2 lamps") && line.contains(".x/probes"), "{line}");
}

#[test]
fn whoever_moves_without_the_mark_is_named() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    let mut told = |name: &str, moves: bool| -> Vec<String> {
        let own = entity(&host, name);
        let mut told = Vec::new();
        for i in 0..6 {
            let world = &mut host.session.state.game.world;
            world.with(own, at(-1., 2., i as f32 * 0.1));
            if moves {
                world.with(own, Movable);
            }
            told.extend(host.compose(&Shot::new([320, 180])).unwrap().faults.iter().map(|fault| fault.to_string()));
        }
        told
    };
    for name in ["box", "lamp"] {
        let line = told(name, false).pop().unwrap_or_default();
        assert!(line.contains(&format!("`{name}` changes")) && line.contains("movable = {}"), "{name}: {line}");
        assert_eq!(told(name, true), [""; 0]);
    }
}

#[test]
fn a_box_that_does_not_fit_says_what_does() {
    let (mut world, mut faults) = (World::new(), Vec::new());
    let one = world.spawn("cellar");
    for (size, spacing, wanted) in [
        (Vec3::splat(100.), 1., "a `spacing` of 5.3 metres fits"),
        (Vec3::splat(100.), 0.001, "a `spacing` of 5.3 metres fits"),
        (Vec3::new(4., 0., 4.), 1., "`spacing` above 0"),
        (Vec3::splat(4.), 0., "`spacing` above 0"),
        (Vec3::new(f32::NAN, 1., 1.), 1., "`spacing` above 0"),
        (Vec3::new(600., 1., 1.), 1., "a wider spacing"),
    ] {
        world.with(one, Probes { size, spacing });
        let grids = wanted_of(&world, &mut faults);
        let told = faults.pop().map(|fault| fault.to_string()).unwrap_or_default();
        assert!(grids == 0 && told.contains("`cellar`") && told.contains(wanted), "{told}");
    }
    world.with(one, Probes::default());
    assert_eq!((wanted_of(&world, &mut faults), faults.len()), (1, 0));
}
fn wanted_of(world: &World, faults: &mut Vec<Fault>) -> usize {
    wanted(world, &Places::default(), 1., faults).map_or(0, |all| all.grids.len())
}

#[test]
fn the_overlay_shows_each_point_in_its_light() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    let plain = take(&mut host);
    let shot = Shot { overlays: vec!["probes".to_owned()], ..Shot::new([320, 180]) };
    let shown = host.take(&shot).unwrap();
    assert!(shown.mismatches(&plain).unwrap() > 300);
    assert_eq!(take(&mut host).mismatches(&plain).unwrap(), 0);
}
