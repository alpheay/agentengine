//! Places for a camera in a room: the one that is found shows what was asked for, and its lines give the same picture.
use super::*;
use crate::host::Host;
use crate::inspect::outline;
use crate::picture::Shot;
use crate::prelude::*;
use crate::session::Session;
use crate::view::Sight;

/// A scene that nobody plays.
#[derive(Clone, Reflect)]
struct Set {
    world: World,
}
impl Game for Set {
    const NAME: &str = "set";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")? })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

const SIZE: [u32; 2] = [640, 360];
/// Eight metres wide and closed. Somebody stands in it, with a sword on his back, and looks along -Z.
const ROOM: &str = r##"
[entities.floor]
at = [0, -0.1, 0]
mesh.box.size = [8, 0.2, 8]
[entities.roof]
at = [0, 3.1, 0]
mesh.box.size = [8, 0.2, 8]
[entities.north]
at = [0, 1.5, -4]
mesh.box.size = [8, 3, 0.2]
[entities.south]
at = [0, 1.5, 4]
mesh.box.size = [8, 3, 0.2]
[entities.west]
at = [-4, 1.5, 0]
mesh.box.size = [0.2, 3, 8]
[entities.east]
at = [4, 1.5, 0]
mesh.box.size = [0.2, 3, 8]
[entities.hero]
at = [1, 0, 2]
animator = { model = "mannequin", graph = "person" }
[entities.sword]
parent = "hero"
at = [0, 1.2, 0.2]
mesh.box.size = [0.05, 1, 0.02]
[entities.coin]
at = [-1, 0.01, 0]
mesh.cylinder = { radius = 0.012, height = 0.002 }
"##;

fn host(more: &str) -> Host<Set> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("assets/scenes");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("main.toml"), ROOM.to_owned() + more).unwrap();
    let mut session = Session::new(1, None, folder.path().into()).unwrap();
    session.loud = true;
    Host::new(session)
}
/// The camera for this wish, and what is told of it.
fn framed(host: &mut Host<Set>, wish: Value) -> Framed {
    let sight = Sight::parse(&wish, host.session.world()).unwrap();
    host.compose(&Shot { sight, ..Shot::new(SIZE) }).unwrap().framed.unwrap()
}
/// Left, top, right and bottom of somebody in the picture, from -1 to 1 with 1 at the right and at the top.
fn seen(host: &Host<Set>, eye: &Eye, name: &str) -> [f64; 4] {
    let world = host.session.world().unwrap();
    let who = world.find(name).unwrap();
    let around = outline(&host.composer.stage, eye, SIZE, |one| belongs(world, one, who)).unwrap();
    let [w, h] = SIZE.map(f64::from);
    let [left, top, right, bottom] = around.map(f64::from);
    [left / w * 2. - 1., 1. - top / h * 2., right / w * 2. - 1., 1. - bottom / h * 2.]
}

#[test]
fn a_lens_is_an_angle() {
    for (millimetres, degrees) in [(24., 53.13), (35., 37.85), (50., 26.99), (85., 16.07)] {
        let lens = Camera::lens(millimetres);
        assert!((lens.fov - degrees).abs() < 0.005, "{millimetres}: {}", lens.fov);
        assert_eq!(lens.millimetres(), millimetres);
    }
    let read = |text: &str| {
        let mut reader = Reader::strict();
        let value = agentengine_reflect::serde_json::from_str(text).unwrap();
        (Camera::from_value(&value, &mut reader), reader.finish().err())
    };
    assert_eq!(read(r#"{"lens": 35, "near": 0.1}"#).0, Some(Camera { near: 0.1, ..Camera::lens(35.) }));
    let both = read(r#"{"lens": 35, "fov": 38}"#).1.unwrap();
    assert!(both.cause.contains("`lens`") && both.cause.contains("`fov`"), "{both}");
}

#[test]
fn each_size_shows_as_much_as_it_says_and_the_thirds_are_kept() {
    let mut host = host("");
    let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() < 0.04, "{what}: {a} and not {b}");
    for thirds in [None, Some("left"), Some("right")] {
        let middle = thirds.map_or(0., |side| if side == "left" { -1. / 3. } else { 1. / 3. });
        let wish = |size: &str| match thirds {
            Some(side) => json!({"frame": "hero", "size": size, "thirds": side}),
            None => json!({"frame": "hero", "size": size}),
        };
        let full = framed(&mut host, wish("full"));
        let [left, top, right, bottom] = seen(&host, &full.eye, "hero");
        near(top, 0.84, "the top");
        near(bottom, -0.84, "the bottom");
        near((left + right) * 0.5, middle, "the middle");
        assert_eq!((full.told["seen"].as_f64(), full.told["lens"].as_f64()), (Some(1.), Some(35.)));

        let wide = framed(&mut host, wish("wide"));
        let [_, top, _, bottom] = seen(&host, &wide.eye, "hero");
        near((top - bottom) * 0.5, 0.3, "the height");
        // Of a person less is shown, and always all of the head.
        for (size, more) in [("close", 4.), ("medium", 1.6)] {
            let close = framed(&mut host, wish(size));
            let [_, top, _, bottom] = seen(&host, &close.eye, "hero");
            assert!((0.5..0.98).contains(&top) && bottom < 1. - more, "{size}: {top} to {bottom}");
        }
    }
    // He looks along -Z, and is seen from there, from his left or right.
    let full = framed(&mut host, json!({"frame": "hero", "thirds": "left"}));
    assert!(full.eye.place.origin.z() < 0. && full.told["from"] == "front right", "{}", full.told);
}

/// A head of 0.23 m on somebody of 1.75 m, and one that is as large as the rest of a toy.
#[test]
fn close_shows_less_than_medium_also_of_a_large_head() {
    let of = |large, hips| [FrameSize::Close, FrameSize::Medium].map(|size| below(size, large, hips));
    let [close, medium] = of(0.23, 0.68);
    assert!((0.3..0.4).contains(&close) && medium == 0.68, "{close} {medium}");
    let [close, medium] = of(1., 0.8);
    assert!((0.7..0.8).contains(&close) && medium > close * 1.2 && medium < 1.1, "{close} {medium}");
    // A helmet belongs to a head, a spear does not.
    assert_eq!([0.2, 0.8, 3.].map(|highest| crown(1., highest)), [0.5, 0.8, 1.2]);
}

/// The lines are what counts: a camera that has them gives the same picture, and the picture that was shown first is
/// taken through them too.
#[test]
fn the_lines_give_the_same_picture_bit_for_bit() {
    let shot = |sight| Shot { sight, ..Shot::new(SIZE) };
    let wishes = [
        json!({"frame": "hero", "size": "close", "thirds": "right"}),
        json!({"frame": "hero", "size": "wide", "lens": 28}),
        json!({"frame": "coin", "size": "close"}),
    ];
    for wish in wishes {
        let mut found = host("");
        let sight = Sight::parse(&wish, found.session.world()).unwrap();
        let picture = found.take(&shot(sight)).unwrap();
        let told = found.framed.take().unwrap();
        let text = told["text"].as_str().unwrap();
        let lines: String = text.lines().filter(|line| line.contains(" = {")).map(|line| format!("{line}\n")).collect();
        assert_eq!(lines.lines().count(), 2, "{text}");
        let mut pasted = host(&format!("[entities.view]\n{lines}"));
        // Through the camera by its name, and as the one of the game.
        for sight in [Sight::Entity("view".into()), Sight::Game] {
            let again = pasted.take(&shot(sight.clone())).unwrap();
            assert_eq!(again.mismatches(&picture).unwrap(), 0, "{sight:?} of {lines}");
        }
        assert_eq!(framed(&mut pasted, wish).told, told, "it finds the same again");
    }
}

#[test]
fn nothing_hides_it_and_the_camera_is_in_no_wall() {
    // A screen before him, and one at his right.
    let screens = "[entities.screen]\nat = [1, 1.5, 0.8]\nmesh.box.size = [3, 3, 0.1]\n[entities.other]\n\
                   at = [2.2, 1.5, 2]\nmesh.box.size = [0.1, 3, 3]\n";
    let mut host = host(screens);
    for (name, size) in [("hero", "close"), ("hero", "medium"), ("hero", "full"), ("coin", "close"), ("coin", "wide")] {
        let found = framed(&mut host, json!({"frame": name, "size": size}));
        let at = found.eye.place.origin;
        assert!(at.x().abs() < 3.9 && at.z().abs() < 3.9 && (0. ..3.).contains(&at.y()), "{name} {size}: {at:?}");
        assert!(found.told["seen"].as_f64().unwrap() >= SEEN, "{name} {size}: {}", found.told);
        assert!(found.told["hidden_by"].is_null() && !found.told["text"].as_str().unwrap().contains("note"));
    }
    // From 200 mm there is no room for all of him: the best is taken, and it says who is in the way and what helps.
    let far = framed(&mut host, json!({"frame": "hero", "lens": 200}));
    let text = far.told["text"].as_str().unwrap();
    assert!(far.told["hidden_by"].is_string() && text.contains("note: ") && text.contains("--lens"), "{text}");
}

#[test]
fn what_cannot_be_framed_says_why() {
    let mut host = host("[entities.nothing]\nat = [0, 1, 0]\n");
    let fault = |host: &Host<Set>, wish: Value| Sight::parse(&wish, host.session.world()).unwrap_err();
    assert!(fault(&host, json!({"frame": "heros"})).fix.contains("`hero`"));
    assert!(fault(&host, json!({"frame": "hero", "size": "closed"})).to_string().contains("close"));
    assert!(fault(&host, json!({"frame": "hero", "lense": 35})).to_string().contains("lens"));
    let sight = Sight::parse(&json!({"frame": "nothing"}), host.session.world()).unwrap();
    let Err(empty) = host.compose(&Shot { sight, ..Shot::new(SIZE) }) else { panic!("it shows nothing") };
    assert!(empty.cause.contains("`nothing`") && empty.fix.contains("mesh"), "{empty}");
}

/// A rig that is told how much to show stands as far away as it has to, with every lens and for every size of a target.
#[test]
fn a_rig_shows_as_much_of_its_target() {
    let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() < 0.08, "{what}: {a} and not {b}");
    let mut distances = Vec::new();
    for lens in [24, 50, 85] {
        for (thirds, middle) in [("", 0.), (", thirds = \"left\"", -1. / 3.)] {
            // He is twice as large as usual, in a world without walls.
            let mut host = host(&format!(
                "[entities.giant]\nat = [60, 0, 0]\ntransform.scale = [2, 2, 2]\n\
                 animator = {{ model = \"mannequin\", graph = \"person\" }}\n[entities.view]\ncamera.lens = {lens}\n\
                 rig = {{ kind = \"side\", target = \"giant\", pitch = 0, frame = {{ size = \"full\"{thirds} }} }}\n"
            ));
            host.session.step();
            let eye = host.compose(&Shot::new(SIZE)).unwrap().eye.unwrap();
            let [left, top, right, bottom] = seen(&host, &eye, "giant");
            near(top, 0.84, "the top");
            near(bottom, -0.84, "the bottom");
            near((left + right) * 0.5, middle, "the middle");
            distances.push((eye.place.origin - Vec3::new(60., 0., 0.)).length());
            // What the scene says stays as it is.
            let world = host.session.world().unwrap();
            let rig = world.get::<Rig>(world.find("view").unwrap()).unwrap();
            assert_eq!((rig.distance, rig.height, rig.side), (None, None, None));
        }
    }
    assert!(distances[0] * 3. < distances[4], "{distances:?}");
}

/// A thing that lies on its side, one that is long, and one that is both are shown as they stand in the world.
#[test]
fn a_rig_measures_its_target_as_it_stands_in_the_world() {
    let statue = "mesh.box.size = [1, 0.8, 3]\ntransform.rotation = [-90, 0, 0]";
    for (thing, turned, share) in [
        ("mesh.cylinder = { radius = 0.32, height = 0.08 }\ntransform.rotation = [90, 0, 0]", 0, 0.5),
        ("mesh.box = {}\ntransform.scale = [12, 2, 3]", 0, 0.5),
        ("mesh.box = {}\ntransform = { scale = [3, 2, 12], rotation = [0, 40, 0] }", 130, 0.5),
        (statue, 0, 0.5),
    ] {
        let mut host = host(&format!(
            "[entities.thing]\nat = [60, 5, 0]\n{thing}\n[entities.view]\ncamera.lens = 85\n\
             rig = {{ kind = \"side\", target = \"thing\", yaw = {turned}, pitch = 0, frame = \"full\" }}\n"
        ));
        host.session.step();
        let eye = host.compose(&Shot::new(SIZE)).unwrap().eye.unwrap();
        let [left, top, right, bottom] = seen(&host, &eye, "thing");
        // What is long takes as much of the width as another thing does of the height.
        let most = ((top - bottom) * 0.5).max((right - left) * 0.5);
        assert!((most - share).abs() < 0.04, "{thing}: {left} {top} {right} {bottom}");
        assert!((top + bottom).abs() < 0.04, "{thing}: from {bottom} to {top}");
    }
}

/// The first is a wheel, the second a sword in a hand, and the third is not there.
const PARTS: &str = "[entities.wheel]\nparent = \"car\"\nat = [0.8, 0.45, 1]\nmesh.box.size = [0.2, 0.9, 0.9]\n\
     [entities.blade]\nparent = \"giant\"\nat = [0.5, 1, 0]\nattached.bone = \"hand.r\"\nmesh.box.size = [0.05, 1.5, 0.05]\n\
     [entities.arrow]\nparent = \"car\"\nat = [0, 9, 0]\nhidden = {}\nmesh.box = {}\n";

#[test]
fn a_rig_stands_still_while_its_target_moves_in_itself() {
    for (target, size) in [("car", "full"), ("giant", "full"), ("giant", "close")] {
        let mut host = host(&format!(
            "[entities.car]\nat = [60, 0, 0]\nmesh.box.size = [1.8, 1, 4]\n[entities.giant]\nat = [90, 0, 0]\n\
             animator = {{ model = \"mannequin\", graph = \"person\" }}\n{PARTS}[entities.view]\ncamera = {{}}\n\
             rig = {{ kind = \"orbit\", target = \"{target}\", frame = \"{size}\" }}\n"
        ));
        let mut first = None;
        for tick in 0..60 {
            let world = &mut host.session.state.game.world;
            let [wheel, blade, view] = ["wheel", "blade", "view"].map(|name| world.find(name).unwrap());
            world.get_mut::<Transform>(wheel).unwrap().rotation =
                Quat::from_axis_angle(Vec3::RIGHT, f64::from(tick) * 0.7);
            world.get_mut::<Transform>(blade).unwrap().position = Vec3::new(0.5, 1. + tick as f32 * 0.02, 0.);
            host.session.step();
            let rig = host.session.world().unwrap().get::<Rig>(view).unwrap();
            let now = (rig.now.seen.pivot, rig.now.seen.arm);
            assert_eq!(*first.get_or_insert(now), now, "{target} {size}, tick {tick}");
        }
        assert!(first.unwrap().1 < 9., "the arrow that nobody sees counts: {first:?}");
        // What is hung on it counts from then on, and the picture goes there softly.
        let world = &mut host.session.state.game.world;
        let [arrow, view] = ["arrow", "view"].map(|name| world.find(name).unwrap());
        world.remove::<Hidden>(arrow);
        let pivots: Vec<f64> = (0..200)
            .map(|_| {
                host.session.step();
                host.session.world().unwrap().get::<Rig>(view).unwrap().now.seen.pivot.y()
            })
            .collect();
        let far = pivots[199] - first.unwrap().0.y();
        assert_eq!(far > 1., target == "car", "{far}");
        assert!(pivots.windows(2).all(|two| (two[1] - two[0]).abs() <= far.abs() * 0.1), "{pivots:?}");
        // So does another size.
        let world = &mut host.session.state.game.world;
        let who = world.find(target).unwrap();
        let before = world.get::<Rig>(view).unwrap().now.seen.arm;
        world.get_mut::<Transform>(who).unwrap().scale = Vec3::splat(2.);
        (0..200).for_each(|_| host.session.step());
        let arm = host.session.world().unwrap().get::<Rig>(view).unwrap().now.seen.arm;
        assert!((arm / before - 2.).abs() < 0.01, "{before} {arm}");
    }
}

/// `rig.hide` is for a wall that brings the eye into a head, and not for a picture of one.
#[test]
fn a_rig_shows_whom_it_comes_near_to() {
    let mut tried = 0;
    for camera in ["camera = {}", "camera.fov = 60", "camera.lens = 24", "camera.lens = 35"] {
        for (target, size) in [("hero", "close"), ("hero", "medium"), ("coin", "full"), ("sword", "close")] {
            for kind in ["behind", "orbit"] {
                let mut host = host(&format!(
                    "[entities.view]\n{camera}\nrig = {{ kind = \"{kind}\", target = \"{target}\", frame = \"{size}\", \
                     thins = 1.5 }}\n"
                ));
                let is_seen = |host: &mut Host<Set>, what: &str| {
                    let eye = host.compose(&Shot::new(SIZE)).unwrap().eye.unwrap();
                    let [thin, unseen] = [host.composer.stage.thin.is_some(), host.composer.stage.unseen.is_some()];
                    assert!(!thin && !unseen, "{what}: {target} {size} {kind} with {camera}");
                    let world = host.session.world().unwrap();
                    let who = world.find(target).unwrap();
                    let stage = &host.composer.stage;
                    let around = outline(stage, &eye, SIZE, |one| belongs(world, one, who));
                    assert!(around.is_some(), "{what}: {target} {size} {kind} with {camera}");
                };
                is_seen(&mut host, "before the first tick");
                host.session.step();
                is_seen(&mut host, "after it");
                // Nor when it goes away from there.
                let world = &mut host.session.state.game.world;
                let view = world.find("view").unwrap();
                world.get_mut::<Rig>(view).unwrap().frame.as_mut().unwrap().size = FrameSize::Wide;
                for _ in 0..40 {
                    host.session.step();
                    is_seen(&mut host, "on the way");
                }
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 32);
}

/// Whoever is followed can be gone. Then the picture stays as it was.
#[test]
fn a_rig_stays_where_it_is_when_its_target_is_gone() {
    let mut host =
        host("[entities.view]\ncamera = {}\nrig = { kind = \"side\", target = \"hero\", frame = \"close\" }\n");
    let pose = |host: &Host<Set>| {
        let world = host.session.world().unwrap();
        world.get::<Rig>(world.find("view").unwrap()).unwrap().now.seen
    };
    host.session.step();
    let before = pose(&host);
    let world = &mut host.session.state.game.world;
    let hero = world.find("hero").unwrap();
    world.despawn(hero);
    (0..60).for_each(|_| host.session.step());
    assert_eq!((pose(&host).pivot, pose(&host).arm), (before.pivot, before.arm));
}

/// The search looks at what is around its subject, wherever the last picture was taken from.
#[test]
fn a_wood_counts_from_wherever_somebody_has_looked_before() {
    let wood = "[entities.land]\nat = [0, -0.2, 0]\nterrain = { size = [600, 600], height = 0 }\n\
                [entities.wood]\nparent = \"land\"\nscatter = { plant = \"pine\", density = 6, spacing = 2 }\n\
                [entities.ranger]\nat = [220, 0, 210]\nanimator = { model = \"mannequin\", graph = \"person\" }\n";
    let wish = json!({"frame": "ranger", "size": "wide"});
    let mut host = host(wood);
    let first = framed(&mut host, wish.clone());
    // His trees are around the eye now, and then those of the other end.
    assert_eq!(framed(&mut host, wish.clone()).told, first.told);
    let far = Sight::parse(&json!({"eye": [-280, 9, -280], "target": [-200, 0, -200]}), host.session.world()).unwrap();
    host.compose(&Shot { sight: far, ..Shot::new(SIZE) }).unwrap();
    assert_eq!(framed(&mut host, wish).told, first.told);
    // It is right about what it says: the picture of that place has all of him.
    let stage = &host.composer.stage;
    let world = host.session.world().unwrap();
    let ranger = world.find("ranger").unwrap();
    let (own, others): (Vec<_>, Vec<_>) =
        stage.surfaces().into_iter().partition(|shell| belongs(world, stage.items[shell.owner].entity, ranger));
    let [own, others] = [own, others].map(|all| all.into_iter().map(Solid::new).collect::<Vec<_>>());
    assert!(others.len() > 100, "{}", others.len());
    let clear = clear(&own, &others, &first.eye, SIZE, 0.2);
    assert_eq!(Some(round(clear.seen, 2)), first.told["seen"].as_f64());
}

/// A post that hides a little of him is no reason to go somewhere else.
#[test]
fn the_first_place_that_is_good_enough_is_taken() {
    let wish = json!({"frame": "hero"});
    let free = framed(&mut host(""), wish.clone());
    let at = free.eye.place.origin.lerp(Vec3::new(1., 1.1, 2.), 0.5);
    let post = format!("[entities.post]\nat = [{}, {}, {}]\nmesh.box.size = [0.04, 0.05, 0.04]\n", at.x, at.y, at.z);
    let behind = framed(&mut host(&post), wish);
    let seen = behind.told["seen"].as_f64().unwrap();
    assert!((SEEN..0.999).contains(&seen), "{seen}");
    assert_eq!(behind.told["transform"], free.told["transform"]);
}

/// How long the search takes: `cargo test --release -p agentengine-game --lib -- --ignored --nocapture framing::tests::cost`.
#[test]
#[ignore = "it measures"]
fn cost() {
    let crates: String = (0..1000)
        .map(|i| {
            let at =
                [f64::from(i % 40) * 0.19 - 3.8, f64::from(i / 400) * 0.2 + 0.1, f64::from(i / 40 % 10) * 0.35 - 3.8];
            format!(
                "[entities.crate-{i}]\nat = {at:?}\nmesh.rounded_box = {{ size = [0.15, 0.15, 0.15], radius = 0.02 }}\n"
            )
        })
        .collect();
    let mut host = host(&crates);
    for wish in [
        json!({"frame": "hero"}),
        json!({"frame": "hero", "size": "close"}),
        json!({"frame": "coin", "size": "close"}),
        json!({"frame": "hero", "lens": 200}),
    ] {
        framed(&mut host, wish.clone());
        let mut times: Vec<_> = (0..20)
            .map(|_| {
                let start = std::time::Instant::now();
                framed(&mut host, wish.clone());
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{wish}: {:?}, at most {:?}", times[10], times[19]);
    }
}
