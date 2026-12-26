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
    /// A picture over all of it.
    page: String,
}
impl Game for House {
    const NAME: &str = "house";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        let world = if start.scene.is_some() { start.load("")? } else { start.world() };
        Ok(Self { world, page: String::new() })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn draw(&self, frame: &mut crate::Frame) {
        if !self.page.is_empty() {
            let page = agentengine_canvas::Image::new(self.page.as_str(), 320, 180);
            let all = agentengine_core::Rect2::new(Vec2::ZERO, frame.size);
            frame.canvas.draw_texture_rect(&page, all, false, Color::WHITE, false);
        }
    }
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
    assert_eq!(current(root.path()).len(), 1);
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

/// A picture on its own begins a new scene when a group of equal things comes or goes. Its nodes count from the start again.
#[test]
fn a_new_shape_and_one_that_is_gone_have_their_own_light() {
    let root = tempfile::tempdir().unwrap();
    let edits: [fn(&mut World, Entity); 3] = [
        |world, own| _ = world.with(own, Mesh::cuboid(1.8, 1.4, 1.2)),
        |world, own| _ = world.with(own, Mesh::ball(0.7)),
        |world, own| _ = world.despawn(own),
    ];
    let mut host = house(root.path());
    for name in ["box", "left"] {
        for edit in edits {
            let own = entity(&host, name);
            edit(&mut host.session.state.game.world, own);
            let now = take(&mut host);
            let other = tempfile::tempdir().unwrap();
            let mut fresh = house(other.path());
            fresh.session.state.game.world = host.session.state.game.world.clone();
            assert_eq!(take(&mut fresh).mismatches(&now).unwrap(), 0, "{name}");
        }
    }
}

#[test]
fn a_second_camera_sees_nothing_twice() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    let wall = entity(&host, "back");
    // The probes do not see that it flashes.
    host.session.state.game.world.with(wall, Flash::new(Color::rgb(1., 0., 0.), 8));
    let plain = take(&mut host);
    host.session.state.game.page = "camera:eye".into();
    let through = take(&mut host);
    let far = |a: &[u8], b: &[u8]| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let others = plain.rgba.chunks(4).zip(through.rgba.chunks(4)).filter(|(a, b)| far(a, b)).count();
    assert!(others < 600, "{others} pixels");
}

#[test]
fn a_world_without_probes_has_none_of_the_one_before() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    take(&mut host);
    let own = entity(&host, "probes");
    host.session.state.game.world.remove::<Probes>(own);
    let plain = take(&mut host);
    assert!(host.painter().unwrap().probes().is_none() && host.painter().unwrap().drawn()["probes"].is_null());
    let shot = Shot { overlays: vec!["probes".to_owned()], ..Shot::new([320, 180]) };
    assert_eq!(host.take(&shot).unwrap().mismatches(&plain).unwrap(), 0);
    let faults = host.compose(&shot).unwrap().faults;
    assert!(faults.iter().any(|fault| fault.fix.contains("describe probes")), "{faults:?}");
}

#[test]
fn a_box_that_moves_is_named_and_a_lamp_far_from_it_is_not() {
    let root = tempfile::tempdir().unwrap();
    let mut host = house(root.path());
    for (name, x, wanted) in [("lamp", 60., ""), ("probes", 0., "an entity that stands still")] {
        let own = entity(&host, name);
        let mut told = String::new();
        for i in 0..6 {
            host.session.state.game.world.with(own, at(x, 1.5, i as f32 * 0.1));
            let faults = host.compose(&Shot::new([320, 180])).unwrap().faults;
            told = faults.iter().map(ToString::to_string).collect();
        }
        assert!(told.contains(wanted) && told.is_empty() == wanted.is_empty(), "{name}: {told}");
    }
}

#[test]
fn players_get_the_light_of_what_is_there_now() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("assets/scenes");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, probes) in [("cellar", "{ spacing = 1 }"), ("mill", "{ spacing = 2 }"), ("field", "")] {
        let own = if probes.is_empty() { String::new() } else { format!("probes = {probes}\n") };
        std::fs::write(folder.join(format!("{name}.toml")), format!("[entities.light]\n{own}")).unwrap();
    }
    let base = Base::open::<House>(root.path()).unwrap();
    let lit = scenes(&base);
    let without_light = || -> Vec<&str> {
        let files = current(root.path());
        lit.iter().filter(|(_, boxes)| !has_light(boxes, &files)).map(|(scene, _)| scene.as_str()).collect()
    };
    assert_eq!(without_light(), ["cellar", "mill"]);

    let store = Kept::new(root.path());
    let grid = |spacing| ProbeGrid { center: Vec3::ZERO, size: Probes::default().size, spacing };
    let boxes = |spacing| render::Probes { grids: vec![grid(spacing)], layers: LAYER, above: 1.14, below: 0.3 }.name();
    let (cellar, mill) = (boxes(1.), boxes(2.));
    // So many seconds ago.
    let touch = |file: &Path, ago: u64| {
        let file = std::fs::File::options().create(true).append(true).open(file).unwrap();
        file.set_modified(SystemTime::now() - std::time::Duration::from_secs(ago)).unwrap();
    };
    let edit = |name: &str, ago| touch(&root.path().join("assets").join(name), ago);
    let used = |name: &str, ago| {
        store.save(name, b"light");
        touch(&store.file(name).unwrap(), ago);
    };
    let names = || -> Vec<String> {
        current(root.path()).iter().map(|file| file.file_stem().unwrap().to_string_lossy().into_owned()).collect()
    };
    ["cellar", "mill", "field"].iter().for_each(|name| edit(&format!("scenes/{name}.toml"), 5000));
    // The house in the cellar was built in many steps. That does not push the other one out.
    used(&format!("{mill}-1"), 9000);
    (0..30).for_each(|i| used(&format!("{cellar}-{i}"), 8000 - i));
    assert_eq!(files(&below(root.path())).len(), 5);
    assert_eq!(names(), [format!("{cellar}-29"), format!("{mill}-1")]);
    assert_eq!(without_light(), [""; 0]);
    // The door is open and shut, after the last edit.
    used(&format!("{cellar}-shut"), 4000);
    used(&format!("{cellar}-open"), 3900);
    let both = [format!("{cellar}-open"), format!("{cellar}-shut"), format!("{mill}-1")];
    assert_eq!(names(), both);
    // What nobody sees does not make them old.
    ["icon.png", "step.ogg", ".DS_Store"].iter().for_each(|name| edit(name, 3000));
    assert_eq!(names(), both);
    // Three doors have eight ways to be open or shut.
    (0..8).for_each(|i| used(&format!("{cellar}-door{i}"), 2000 - i));
    assert_eq!(names().iter().filter(|name| name.contains("door")).count(), 8);
    // Before the next edit there is a limit too, and it is not the other scene that goes.
    (0..60).for_each(|i| used(&format!("{cellar}-wall{i}"), 1000 - i));
    assert!(files(&below(root.path())).len() == FILES && names().contains(&format!("{mill}-1")));
    edit("wall.png", 500);
    used(&format!("{cellar}-new"), 100);
    assert_eq!(files(&below(root.path())).len(), SAME + 1);
    assert_eq!(names(), [format!("{cellar}-new"), format!("{mill}-1")]);
}

/// Somebody has changed the code since the last picture, so that light is of other walls.
#[test]
fn an_export_has_the_light_of_the_walls_that_are_there() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("assets/scenes")).unwrap();
    let cellar = "[entities.light]\nprobes = { spacing = 4 }\n[entities.wall]\nmesh.box.size = [4, 3, 0.2]\n\
                  material.color = \"red\"\n[entities.eye]\nat = [0, 1, 5]\ncamera = {}\n";
    std::fs::write(root.path().join("assets/scenes/cellar.toml"), cellar).unwrap();
    let lit = scenes(&Base::open::<House>(root.path()).unwrap());
    let old = format!("{}-old", lit[0].1);
    Kept::new(root.path()).save(&old, b"light");
    std::thread::sleep(std::time::Duration::from_millis(20));
    let lost = ("nowhere".to_owned(), String::new());
    let undrawn = crate::export::light::<House>(root.path(), vec![lost, lit[0].clone()]);
    assert!(undrawn.len() == 1 && undrawn[0].0 == "nowhere", "{undrawn:?}");
    let newest = &current(root.path())[0];
    assert!(boxes_of(newest) == lit[0].1 && newest.file_stem().unwrap().to_string_lossy() != old, "{newest:?}");
}
