//! What the player sees of a camera that follows: even on every screen, out of the walls, and the same every time.
use super::follow::advance;
use super::walls::Walls;
use super::*;
use crate::host::Host;
use crate::picture::Shot;
use crate::prelude::*;
use crate::session::Session;
use crate::view::{Eye, Sight};
use agentengine_core::math::scalar::wrapf;
use agentengine_platform::Input;
use std::time::Duration;

/// Somebody who walks through a scene and looks around.
#[derive(Clone, Reflect)]
struct Stroll {
    world: World,
    physics: Physics,
    going: Vec2,
    /// Moved by so much in every tick, whatever is there.
    slide: Vec3,
}
#[derive(Clone, Reflect)]
enum Command {
    Look(Gaze),
    Walk { x: f32, y: f32 },
    Jump,
    To(Vec3),
}
impl Game for Stroll {
    const NAME: &str = "stroll";
    type Command = Command;
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")?, physics: Physics::new(), going: Vec2::ZERO, slide: Vec3::ZERO })
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
    }
    fn step(&mut self, step: &mut Step<Command>) {
        let player = self.world.find("player").unwrap();
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Walk { x, y } => self.going = Vec2::new(*x, *y),
                Command::Jump => self.world.get_mut::<Character>(player).unwrap().jump = 5.,
                Command::To(at) => {
                    self.world.get_mut::<Transform>(player).unwrap().position = *at;
                    step.cut(player);
                }
            }
        }
        self.world.get_mut::<Transform>(player).unwrap().position += self.slide;
        let way = View::of(&self.world).along(self.going);
        self.world.get_mut::<Character>(player).unwrap().walk = way;
        step.physics(&mut self.world, &mut self.physics);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

const PLAYER: &str = r##"
[entities.player]
at = [0, 0, 0]
collider = { shape.capsule = { radius = 0.3, height = 1.8 }, offset = [0, 0.9, 0] }
character = {}
"##;
const SCREENS: [f64; 5] = [48., 60., 75., 120., 144.];
const SIZE: [u32; 2] = [1280, 720];

fn host(scene: &str) -> Host<Stroll> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("assets/scenes");
    std::fs::create_dir_all(&path).unwrap();
    // Tiles and not one large ground, as most levels have it.
    let tile = |i: i32| {
        block(&format!("ground-{i}"), [f64::from(i % 7 - 3) * 20., -0.5, f64::from(i / 7 - 3) * 20.], [20., 1., 20.])
    };
    let ground: String = (0..49).map(tile).collect();
    std::fs::write(path.join("main.toml"), format!("{ground}{PLAYER}{scene}")).unwrap();
    let mut session = Session::new(1, None, folder.path().into()).unwrap();
    session.loud = true;
    session.controls.input(&Input::Resize { width: SIZE[0], height: SIZE[1], scale: 1. });
    Host::new(session)
}
fn behind(more: &str) -> String {
    format!("[entities.camera]\ncamera = {{ fov = 60 }}\nrig = {{ target = \"player\", {more} }}\n")
}
fn place(host: &Host<Stroll>, name: &str) -> Vec3 {
    let world = &host.session.state.game.world;
    world.global(world.find(name).unwrap()).origin
}
fn rig(host: &Host<Stroll>) -> Rig {
    let world = &host.session.state.game.world;
    world.get::<Rig>(world.find("camera").unwrap()).unwrap().clone()
}
fn step(host: &mut Host<Stroll>, ticks: u32) {
    (0..ticks).for_each(|_| host.session.step());
}

/// One picture of a screen.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// In ticks, as the picture shows it.
    time: f64,
    eye: Vec3,
    yaw: f64,
    /// The feet of the player in the world, and the middle of the body on the screen, in pixels.
    player: Vec3,
    on_screen: Vec2,
}

/// Show so many seconds on a screen with so many pictures a second. The mouse turns `mouse` points a second.
fn watch(
    host: &mut Host<Stroll>,
    pictures: f64,
    seconds: f64,
    mouse: f64,
    mut play: impl FnMut(u64, &mut Host<Stroll>),
) -> Vec<Seen> {
    host.session.smooth = true;
    let mut clock = agentengine_sim::Clock::default();
    let mut all = Vec::new();
    for _ in 0..(seconds * pictures) as u32 {
        let captured = host.session.state.game.mouse() == Mouse::Captured;
        host.session.controls.capture(captured);
        let delta = Vec2::new((mouse / pictures) as f32, 0.);
        host.session.controls.input(&Input::Move { at: Vec2::ZERO, delta });
        for _ in 0..clock.advance(Duration::from_secs_f64(1. / pictures)).steps {
            play(host.session.tick.0, host);
            host.session.step();
        }
        let mut shot = Shot::new(SIZE);
        (shot.exact, shot.weight) = (false, clock.fraction());
        shot.motion = host.session.controls.unseen(shot.weight);
        let eye = host.prepare(&shot).unwrap().eye.unwrap();
        let world = &host.session.state.game.world;
        let player = host.session.places.global(world, world.find("player").unwrap(), shot.weight).origin;
        let on_screen = eye.project(player + Vec3::UP * 0.9, Vec2::new(1280., 720.)).unwrap_or(Vec2::ZERO);
        let [yaw, _] = pose::angles(eye.place.basis).map(f64::from);
        let time = host.session.tick.0 as f64 - 1. + shot.weight;
        all.push(Seen { time, eye: eye.place.origin, yaw, player, on_screen });
    }
    all
}
fn send(host: &mut Host<Stroll>, command: Command) {
    host.session.send(command);
}
/// The largest change from the value before, and the largest change of that change, for each tick of time.
fn roughest(all: &[Seen], what: impl Fn(&Seen) -> f64) -> [f64; 2] {
    let fast: Vec<f64> =
        all.windows(2).map(|two| (what(&two[1]) - what(&two[0])) / (two[1].time - two[0].time)).collect();
    let rough = fast.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0., f64::max);
    [fast.iter().fold(0., |a: f64, b| a.max(b.abs())), rough]
}

fn walls(host: &Host<Stroll>) -> Walls<'_> {
    Walls::new(&host.session.state.game.physics, &[], 0.15, host.session.state.game.world.find("player"))
}
fn block(name: &str, at: [f64; 3], size: [f64; 3]) -> String {
    format!("[entities.{name}]\nat = {at:?}\nmesh.box.size = {size:?}\nsolid = {{}}\n")
}
fn walk(x: f32, y: f32) -> Command {
    Command::Walk { x, y }
}

/// While somebody walks and the mouse turns, both evenly, everything in the picture is even too.
#[test]
fn it_walks_and_turns_evenly_on_every_screen() {
    for pictures in SCREENS {
        for (kind, mouse) in
            [("behind", 0.), ("behind", -600.), ("eyes", -600.), ("orbit", 900.), ("top", 0.), ("side", 0.)]
        {
            let mut host = host(&behind(&format!("kind = \"{kind}\", bob = 0")));
            // Along the world, so that the way itself is a straight line.
            host.session.state.game.slide = Vec3::new(0.05, 0., -0.06);
            let all = watch(&mut host, pictures, 5., mouse, |_, _| {});
            let late = &all[all.len() / 2..];
            let what = format!("{kind} at {pictures} Hz, mouse {mouse}");
            if kind != "eyes" {
                let x = roughest(late, |seen| seen.on_screen.x())[1];
                let y = roughest(late, |seen| seen.on_screen.y())[1];
                assert!(x.max(y) < 0.03, "{what}: {x} and {y} pixels");
            }
            let turned = |two: &[Seen]| wrapf(two[1].yaw - two[0].yaw, -180., 180.);
            for two in late.windows(2) {
                assert!((turned(two) + mouse * 0.07 / pictures).abs() < 2e-3, "{what}: {}", turned(two));
            }
            let [fast, rough] = roughest(late, |seen| seen.eye.x());
            // On a circle it changes its direction all the time.
            let curve = if mouse == 0. { 1e-5 } else { 0.02 * fast };
            assert!(rough < curve, "{what}: the eye by {rough} of {fast}");
        }
    }
}

/// To run, to stop, to jump and to walk on stairs, on a slope and past a post.
#[test]
fn it_is_soft_where_the_player_is_not() {
    let steps: String = (0..12)
        .map(|i| {
            block(&format!("step-{i}"), [0., 0.2 * f64::from(i + 1) - 1., -4. - 0.4 * f64::from(i)], [4., 2., 0.4])
        })
        .collect();
    let slope = "[entities.slope]\nat = [0, 1.5, -8]\nmesh.wedge.size = [4, 3, 8]\nsolid = {}\n";
    let post = block("post", [0.9, 2., -4.], [0.3, 4., 0.3]);
    for (name, more) in [("flat", ""), ("stairs", &steps), ("slope", slope), ("post", &post)] {
        for kind in ["behind", "eyes"] {
            for pictures in [60., 144.] {
                let mut host = host(&(behind(&format!("kind = \"{kind}\", bob = 0")) + more));
                let mut nearest = f32::MAX;
                let all = watch(&mut host, pictures, 5., 0., |tick, host| {
                    match (tick, name) {
                        (30, _) => send(host, walk(0., if name == "slope" { 4. } else { 6. })),
                        (100, "flat") => send(host, Command::Jump),
                        (180, _) => send(host, walk(0., 0.)),
                        _ => {}
                    }
                    nearest = nearest.min(rig(host).now.arm.max(if tick < 5 { 9. } else { 0. }));
                });
                // In the first tick the player gets on the ground.
                let all = &all[10..];
                let what = format!("{name}, {kind} at {pictures} Hz");
                let high = all.iter().map(|seen| seen.player.y()).fold(0., f64::max);
                assert!(
                    high > if name == "flat" || name == "slope" {
                        0.8
                    } else if name == "stairs" {
                        2.3
                    } else {
                        0.
                    },
                    "{what}: {high}"
                );
                if kind == "behind" {
                    assert!(nearest > 3.59, "{what}: {nearest} m");
                    let x = roughest(all, |seen| seen.on_screen.x())[1];
                    assert!(x < 0.5, "{what}: {x} pixels");
                }
                let own = roughest(all, |seen| seen.player.y())[1];
                let eye = roughest(all, |seen| seen.eye.y())[1];
                // Eyes go up with a jump at once.
                let part = if kind == "behind" {
                    0.5
                } else if name == "flat" {
                    1.3
                } else {
                    0.85
                };
                assert!(eye <= own * part + 1e-3, "{what}: up by {eye}, and the player by {own}");
                // It never runs past the player, and comes to rest.
                let ahead = |seen: &Seen| seen.eye.z() - seen.player.z();
                let least = all.iter().map(ahead).fold(f64::MAX, f64::min);
                let rest = ahead(all.last().unwrap());
                assert!(least > rest - 1e-3, "{what}: {least} and then {rest}");
                assert!(roughest(&all[all.len() - 10..], |seen| seen.eye.z())[0] < 1e-3, "{what}: it stands still");
            }
        }
    }
}

/// Houses, doors and posts: the eye is never in a wall, whatever the mouse does, and jumps at no corner.
#[test]
fn walls_are_in_front_of_the_camera_and_never_around_it() {
    let house = block("house", [5.5, 2., -6.], [6., 4., 8.]);
    let door = block("left", [-3., 1.5, -4.], [5., 3., 0.3])
        + &block("right", [3., 1.5, -4.], [5., 3., 0.3])
        + &block("top", [0., 2.6, -4.], [1., 0.8, 0.3]);
    let post = block("post", [0.9, 2., -4.], [0.3, 4., 0.3]);
    let alley = block("a", [-1.2, 2., -8.], [0.4, 4., 12.]) + &block("b", [1.2, 2., -8.], [0.4, 4., 12.]);
    let behind = |more: &str| behind("kind = \"behind\"") + more;
    for (name, scene, most) in
        [("house", &house, 0.3), ("door", &door, 0.3), ("post", &post, 0.01), ("alley", &alley, 0.3)]
    {
        for speed in [2., 4., 6.] {
            let mut host = host(&behind(scene));
            let (mut last, mut jump, mut nearest) = (3.6, 0f32, 3.6f32);
            for tick in 0..500 {
                let z = place(&host, "player").z;
                match name {
                    "house" if z < -11.3 => send(&mut host, walk(speed, 0.)),
                    "post" if z < -6. => {
                        send(&mut host, walk(if tick % 120 < 60 { speed } else { -speed }, 0.));
                    }
                    _ => send(&mut host, walk(0., speed)),
                }
                host.session.step();
                let arm = rig(&host).now.arm;
                (last, jump, nearest) = (arm, jump.max((arm - last).abs()), nearest.min(arm));
            }
            assert!(jump < most, "{name} at {speed} m/s: by {jump} m in a tick");
            assert_eq!(nearest < 3., matches!(name, "house" | "door"), "{name} at {speed} m/s: {nearest} m");
        }
        // Now with a mouse that nobody can foresee, and with what it does between two ticks.
        for (pictures, mouse) in [(60., 2500.), (75., -4000.), (144., 7000.)] {
            let mut host = host(&behind(scene));
            let (mut way, mut worst) = (0, 1f64);
            for part in 0..12 {
                let turn = if part % 3 == 2 { -mouse } else { mouse };
                let all = watch(&mut host, pictures, 0.5, turn, |tick, host| {
                    way += 1;
                    let (x, y) = [(0., 5.), (3., 3.), (-4., 1.), (2., -4.)][(tick / 40 % 4) as usize];
                    send(host, walk(x, y));
                });
                let walls = walls(&host);
                for seen in all {
                    let near = walls.physics.closest(seen.eye, 0.5, &walls.filter);
                    worst = worst.min(near.map_or(1., |near| near.distance.into()));
                }
            }
            assert!(worst > 0.15 && way > 300, "{name} at {pictures} Hz: {worst} m from a wall");
        }
    }
}

/// Around the end of a wall in a narrow corridor, with a camera that turns along.
#[test]
fn it_foresees_the_end_of_a_wall() {
    let scene = block("inner", [2.2, 1.5, -6.], [0.75, 3., 9.])
        + &block("outer", [-1.4, 1.5, -6.], [0.4, 3., 14.])
        + &block("end", [2., 1.5, -13.2], [8., 3., 0.4])
        + &block("right", [5.8, 1.5, -6.], [0.4, 3., 14.]);
    let jump = |foresees: bool, speed: f32, turns: f32| {
        let mut host = host(&(behind(&format!("side = 0.6, foresees = {foresees}, yaw = 0")) + &scene));
        let (mut last, mut jump) = (3.6, 0f32);
        for _ in 0..(1800. / speed) as u32 {
            let at = place(&host, "player");
            // Close to the end of the wall, back on its other side, and the camera comes after.
            let (way, goal) = match () {
                () if at.x < 0.5 && at.z > -11.4 => (Vec3::FORWARD, 0.),
                () if at.x < 3.6 && at.z < -10. => (Vec3::RIGHT, -90.),
                _ => (Vec3::BACK, -180.),
            };
            let world = &mut host.session.state.game.world;
            let rig = active_mut(world).unwrap();
            let yaw = rig.yaw.unwrap_or(0.);
            rig.yaw = Some(yaw + (goal - yaw).clamp(-turns, turns));
            let turned = yaw.to_radians();
            let along =
                Vec2::new(way.x * turned.cos() - way.z * turned.sin(), -way.z * turned.cos() - way.x * turned.sin());
            send(&mut host, walk(along.x * speed, along.y * speed));
            host.session.step();
            let arm = self::rig(&host).now.arm;
            (last, jump) = (arm, jump.max(last - arm));
        }
        assert!(place(&host, "player").z > -4., "{:?}", place(&host, "player"));
        jump
    };
    let (before, now) = (jump(false, 4.2, 2.), jump(true, 4.2, 2.));
    assert!(before > 2. && now < 0.7, "{before} m in a tick without it, {now} with it");
}

/// Between two narrow walls, with a mouse that turns evenly: the arm gets shorter before the eye is at the wall.
#[test]
fn it_is_not_thrown_forward_between_two_walls() {
    let wall = |name: &str, x: f64| block(name, [x, 2., -12.], [0.4, 4., 62.]);
    let throw = |foresees: bool| {
        let more = format!("side = 0, foresees = {foresees}");
        let mut host = host(&(behind(&more) + &wall("left", -1.2) + &wall("right", 1.2)));
        let all = watch(&mut host, 60., 4., 1200., |_, host| {
            // Along the walls, wherever the camera looks.
            let yaw = rig(host).yaw.unwrap_or(0.).to_radians();
            send(host, walk(4. * yaw.sin(), 4. * yaw.cos()));
        });
        roughest(&all[60..], |seen| (seen.eye - seen.player).z())[1]
    };
    let (before, now) = (throw(false), throw(true));
    assert!(before > 0.12 && now < 0.05, "{before} m in a tick without it, {now} with it");
}

/// Along a stage that is lower than the shoulder: looking ahead to its side does not take the shoulder away.
#[test]
fn it_looks_ahead_over_a_low_wall() {
    let mut host =
        host(&(behind("side = 0.6, ahead = 0.12, damping = 0.08") + &block("stage", [4., 0.6, -4.], [5., 1.2, 16.])));
    let (mut last, mut jump) = (None::<Vec3>, 0f64);
    for _ in 0..150 {
        send(&mut host, walk(3., 3.));
        host.session.step();
        let (camera, _) = host.session.state.game.world.first::<Rig>().unwrap();
        let at = host.session.state.game.world.global(camera).origin;
        jump = jump.max(last.map_or(0., |last| (at - last).length()));
        last = Some(at);
    }
    assert!(place(&host, "player").z < -5. && jump < 0.15, "{:?} {jump}", place(&host, "player"));
}

/// Something thin behind the player, and an eye so low that it touches the ground: it rests, and does not go to and fro.
#[test]
fn a_low_eye_rests_behind_something_thin() {
    let trembles = |foresees: bool| {
        let post = block("post", [0.1, 1., 2.], [0.12, 2., 0.12]);
        let mut host = host(&(behind(&format!("side = 0, yaw = 0, pitch = 24, foresees = {foresees}")) + &post));
        step(&mut host, 5);
        let arms: Vec<f32> = (0..60)
            .map(|_| {
                step(&mut host, 1);
                rig(&host).now.arm
            })
            .collect();
        arms.windows(3).filter(|arms| (arms[1] - arms[0]) * (arms[2] - arms[1]) < -1e-6).count()
    };
    let (before, now) = (trembles(false), trembles(true));
    assert!(before > 5 && now < 3, "{before} times without it, {now} with it");
}

/// It comes in at once, waits a moment for a post, and goes out softly.
#[test]
fn the_arm_comes_in_at_once_and_goes_out_softly() {
    let mut host = host(
        &(behind("side = 0")
            + &block("wall", [0., 2., 40.], [6., 4., 0.4])
            + &block("post", [0., 2., -8.], [0.3, 4., 0.3])),
    );
    step(&mut host, 5);
    let arm = |host: &Host<Stroll>| rig(host).now.arm;
    assert!((arm(&host) - 3.6).abs() < 1e-4);
    // Somebody opens a wall right behind the player.
    let put = |host: &mut Host<Stroll>, name: &str, z: f32| {
        let world = &mut host.session.state.game.world;
        let wall = world.find(name).unwrap();
        world.get_mut::<Transform>(wall).unwrap().position.z = z;
    };
    put(&mut host, "wall", 2.);
    step(&mut host, 2);
    assert!((arm(&host) - 1.62).abs() < 0.1, "{}", arm(&host));
    put(&mut host, "wall", 40.);
    step(&mut host, 6);
    assert!(arm(&host) < 2.1, "{}", arm(&host));
    step(&mut host, 120);
    assert!((arm(&host) - 3.6).abs() < 1e-2, "{}", arm(&host));
    // A post hides nothing at first. Who stays behind it gets a camera on this side.
    put(&mut host, "post", 1.5);
    step(&mut host, 30);
    assert!((arm(&host) - 3.6).abs() < 1e-2, "{}", arm(&host));
    step(&mut host, 40);
    assert!((arm(&host) - 1.17).abs() < 0.1, "{}", arm(&host));
    // Nearer than `hide` nobody is drawn, but the shadow is.
    put(&mut host, "post", 0.9);
    step(&mut host, 60);
    let world = &host.session.state.game.world;
    let game = &host.session.state.game;
    assert_eq!(shown(game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().unseen, world.find("player"));
}

/// From one camera to another, to another kind and to another target: softly, and exactly there in the end.
#[test]
fn it_changes_softly() {
    let other = "[entities.other]\nat = [6, 3, -8]\ncamera = { fov = 40 }\nrig = { kind = \"top\", target = \"player\", change = 1 }\n[entities.friend]\nat = [4, 0, -3]\n";
    let scene = behind("kind = \"behind\"") + other;
    let smooth = |name: &str, change: &dyn Fn(&mut Stroll), slowest: f64| {
        for pictures in [60., 144.] {
            let mut host = host(&scene);
            let mut last = None;
            let all = watch(&mut host, pictures, 4., 0., |tick, host| {
                send(host, walk(0., 4.));
                if tick == 60 {
                    last = Some(rig(host).now.seen);
                    change(&mut host.session.state.game);
                }
            });
            let late = &all[pictures as usize / 2..];
            for axis in [Vec3::RIGHT, Vec3::UP, Vec3::new(0., 0., 1.)] {
                let [fast, rough] = roughest(late, |seen| seen.eye.dot(axis));
                assert!(fast < slowest && rough < slowest * 0.2, "{name} at {pictures} Hz: {fast} and {rough} m");
            }
            let turned =
                late.windows(2).map(|two| wrapf(two[1].yaw - two[0].yaw, -180., 180.).abs()).fold(0., f64::max);
            assert!(turned < 6., "{name}: {turned} degrees in a picture");
            // In the end it stands where it would have been without a change.
            let game = &mut host.session.state.game;
            let there = shown(game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap();
            let (entity, now) = active(&game.world).map(|(entity, rig)| (entity, rig.now.clone())).unwrap();
            assert!(now.blend.is_none());
            assert_eq!(game.world.get::<Transform>(entity).unwrap().position, there.place.origin);
        }
    };
    let camera = |game: &Stroll, name: &str| game.world.find(name).unwrap();
    let set = |game: &mut Stroll, change: &dyn Fn(&mut Rig)| {
        let camera = game.world.find("camera").unwrap();
        change(game.world.get_mut::<Rig>(camera).unwrap());
    };
    smooth("priority", &|game| game.world.get_mut::<Camera>(camera(game, "other")).unwrap().priority = 5, 0.8);
    let choose_other = |game: &mut Stroll| {
        let other = camera(game, "other");
        choose(&mut game.world, other, 2.);
    };
    smooth("choose", &choose_other, 0.5);
    smooth("eyes", &|game| set(game, &|rig| rig.kind = RigKind::Eyes), 0.5);
    smooth("side", &|game| set(game, &|rig| rig.kind = RigKind::Side), 0.7);
    let friend = |game: &mut Stroll| {
        let friend = game.world.find("friend");
        set(game, &|rig| rig.target = friend);
    };
    smooth("target", &friend, 0.7);

    // Without time it is there at once, and so it is after a cut.
    let mut host = host(&scene);
    step(&mut host, 30);
    let other = camera(&host.session.state.game, "other");
    choose(&mut host.session.state.game.world, other, 0.);
    step(&mut host, 1);
    let now = &host.session.state.game.world.get::<Rig>(other).unwrap().now;
    assert!(now.blend.is_none() && now.was == now.seen, "no picture lies between the two");
    let camera = host.session.state.game.world.find("camera").unwrap();
    choose(&mut host.session.state.game.world, camera, 0.);
    step(&mut host, 30);
    send(&mut host, Command::To(Vec3::new(50., 0., 0.)));
    step(&mut host, 1);
    let now = rig(&host).now;
    assert!(now.was == now.seen && (now.seen.pivot.x - 50.).abs() < 0.01, "{now:?}");
}

/// Two walk away from each other, somebody walks in the dead zone, and the camera of a map has its borders.
#[test]
fn a_view_from_above_knows_what_it_has_to_show() {
    let friend = "[entities.friend]\nat = [2, 0, 0]\n";
    let rig_of = |more: &str| behind(&format!("kind = \"top\", {more}")) + friend;
    let mut host = host(&rig_of("also = [\"friend\"]"));
    let size = Vec2::new(1280., 720.);
    for far in [2., 8., 30.] {
        let world = &mut host.session.state.game.world;
        let friend = world.find("friend").unwrap();
        world.get_mut::<Transform>(friend).unwrap().position = Vec3::new(far, 0., far * -0.5);
        step(&mut host, 240);
        let eye = eye(&host.session.state.game.world).unwrap();
        for name in ["player", "friend"] {
            let at = eye.project(place(&host, name), size).unwrap();
            assert!(at.x > 40. && at.y > 40. && at.x < 1240. && at.y < 680., "{far} m: {name} at {at:?}");
        }
    }
    // A small way moves nothing. A large one leaves it at the border of the field.
    let mut host = self::host(&rig_of("dead_zone = [4, 2]"));
    let x = |host: &Host<Stroll>| rig(host).now.seen.pivot.x;
    let go = |host: &mut Host<Stroll>, by: f32| {
        host.session.state.game.slide = Vec3::new(by / 60., 0., 0.);
        step(host, 60);
        host.session.state.game.slide = Vec3::ZERO;
        step(host, 90);
    };
    step(&mut host, 2);
    go(&mut host, 1.8);
    assert_eq!(x(&host), 0.);
    go(&mut host, 3.2);
    assert!((x(&host) - 3.).abs() < 0.01, "{}", x(&host));
    go(&mut host, -3.);
    assert!((x(&host) - 3.).abs() < 0.01, "{}", x(&host));
    // It looks ahead of somebody who runs, and only so far.
    let mut host = self::host(&rig_of("ahead = 0.5"));
    host.session.state.game.slide = Vec3::new(0.1, 0., 0.);
    step(&mut host, 300);
    let ahead = x(&host) - place(&host, "player").x;
    assert!((ahead - 3.).abs() < 0.06, "{ahead}");
    let mut host = self::host(&rig_of("limits = { from = [-9, 0, -9], to = [9, 0, 9] }"));
    host.session.state.game.slide = Vec3::new(0.1, 0., 0.);
    step(&mut host, 200);
    assert!((x(&host) - 9.).abs() < 0.01 && place(&host, "player").x > 20.);
}

/// Behind somebody who runs to the side there is more to see on that side, and as much as before when he runs away.
#[test]
fn behind_it_looks_ahead_to_the_sides() {
    let mut host = host(&behind("kind = \"behind\", yaw = 0, ahead = 0.3, side = 0"));
    step(&mut host, 5);
    // With a yaw of 0 the shoulder is `side` to the right of the pivot.
    let shoulder = |host: &Host<Stroll>| {
        let seen = rig(host).now.seen;
        seen.pivot + Vec3::RIGHT * f64::from(seen.side)
    };
    let away = |host: &Host<Stroll>| shoulder(host) - place(host, "player");
    for (slide, lead) in [(Vec3::RIGHT, 1.2), (Vec3::LEFT, -1.2), (Vec3::FORWARD, 0.)] {
        host.session.state.game.slide = slide * (4. / 60.);
        let mut last = shoulder(&host);
        for _ in 0..150 {
            step(&mut host, 1);
            let now = shoulder(&host);
            assert!((now - last).length() < 0.16, "{last:?} {now:?}");
            last = now;
        }
        assert!((away(&host).x - lead).abs() < 0.06, "{slide:?}: {:?}", away(&host));
    }
}

/// Whoever fights stands beside his opponent in the picture and not before him, seen from higher up, and softly so.
#[test]
fn it_shows_whom_somebody_fights() {
    let mut host = host(&(behind("kind = \"behind\", yaw = 0, side = 0") + "[entities.foe]\nat = [0, 0, -2]\n"));
    step(&mut host, 60);
    // Degrees between the two in the picture, and how far it looks down.
    let looks = |host: &Host<Stroll>| {
        let eye = place(host, "camera");
        let way = |name: &str| {
            let to = place(host, name) - eye;
            to.x.atan2(-to.z).to_degrees()
        };
        let down = (eye.y - rig(host).now.seen.pivot.y).atan2(eye.z);
        ((way("foe") - way("player")).abs(), down.to_degrees())
    };
    let (beside, down) = looks(&host);
    assert!(beside < 0.1, "{beside}");
    let world = &mut host.session.state.game.world;
    let (camera, foe) = (world.find("camera").unwrap(), world.find("foe"));
    world.get_mut::<Rig>(camera).unwrap().foe = foe;
    let mut last = place(&host, "camera");
    for _ in 0..180 {
        step(&mut host, 1);
        let now = place(&host, "camera");
        assert!((now - last).length() < 0.12, "{last:?} {now:?}");
        last = now;
    }
    let (now, lower) = looks(&host);
    assert!(now > 6. && lower > down + 5., "{now} {lower} {down}");

    // Locked on somebody behind it, it turns around to him, and to shoot he is in the middle of the picture.
    for (hold, least, most) in [(RigHold::Beside, 3., 25.), (RigHold::Middle, 0., 0.6)] {
        let world = &mut host.session.state.game.world;
        world.insert(foe.unwrap(), Transform::at(Vec3::new(2., 0., 6.)));
        let rig = world.get_mut::<Rig>(camera).unwrap();
        (rig.hold, rig.yaw) = (hold, Some(0.));
        step(&mut host, 150);
        let (eye, seen) = (place(&host, "camera"), self::rig(&host).now.seen);
        let to = place(&host, "foe") + Vec3::UP - eye;
        let off = to.angle_to(seen.rotation() * Vec3::FORWARD).to_degrees();
        assert!(off > least && off < most, "{hold:?}: {off}");
    }
}

/// With its back to a wall there is no room for the arm: the eye goes over the head instead of into it.
#[test]
fn before_a_wall_it_looks_down_from_higher_up() {
    let near = |over: &str| {
        let wall = block("wall", [0., 5., 1.2], [20., 10., 1.]);
        let mut host = host(&(behind(&format!("kind = \"behind\", yaw = 0, side = 0{over}")) + &wall));
        step(&mut host, 90);
        let (eye, seen) = (place(&host, "camera"), rig(&host).now.seen);
        assert!(eye.z < 0.7, "it is before the wall: {eye:?}");
        eye.y - seen.pivot.y
    };
    let (before, now) = (near(""), near(", over = 34"));
    assert!(now > before + 0.15, "{before} {now}");
}

/// A low roof and a wall at the shoulder take nearly all of the arm. It looks flatter then, and from less far to the side.
#[test]
fn under_a_roof_and_along_a_wall_it_stays_away() {
    let roof = block("roof", [0., 3.1, 0.], [20., 0.4, 20.]);
    // It comes nearer to the arm, the farther back.
    let wall = "[entities.wall]\nat = [0.75, 2, 3]\ntransform.rotation = [0, -14, 0]\nmesh.box.size = [0.3, 4, 8]\nsolid = {}\n";
    for (what, scene, more) in [("roof", roof.as_str(), "pitch = -30, height = 1.9"), ("wall", wall, "side = 0.7")] {
        let arm = |over: &str| {
            let mut host = host(&(behind(&format!("kind = \"behind\", yaw = 0, {more}{over}")) + scene));
            step(&mut host, 120);
            rig(&host).now.arm
        };
        let (before, now) = (arm(""), arm(", over = 40"));
        assert!(now > before * 1.4, "{what}: {before} and {now} m");
    }
}

/// `offset` and `lean` are for the code of a game: a view that goes toward the pointer, and a head that tilts.
#[test]
fn it_looks_beside_somebody_and_leans() {
    let kinds = ["kind = \"top\", pitch = -60, distance = 14", "kind = \"orbit\"", "kind = \"side\", height = 1"];
    for kind in kinds {
        let mut host = host(&behind(kind));
        step(&mut host, 5);
        let before = rig(&host).now.seen.pivot;
        active_mut(&mut host.session.state.game.world).unwrap().offset = Vec3::new(3., 0., 0.);
        let mut last = before;
        for _ in 0..150 {
            step(&mut host, 1);
            let now = rig(&host).now.seen.pivot;
            assert!((now - last).length() < 0.5, "{kind}: {last:?} {now:?}");
            last = now;
        }
        assert!((last - before - Vec3::new(3., 0., 0.)).length() < 0.02, "{kind}: {before:?} {last:?}");
    }
    let mut host = host(&behind("kind = \"eyes\", height = 1.6"));
    step(&mut host, 5);
    let side = |host: &Host<Stroll>| {
        shown(&host.session.state.game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().eye.place.basis.x()
    };
    assert!(side(&host).y.abs() < 1e-6);
    active_mut(&mut host.session.state.game.world).unwrap().lean = 5.;
    step(&mut host, 1);
    // To the right: the right side is lower.
    assert!((side(&host).y + 5f32.to_radians().sin()).abs() < 1e-3, "{:?}", side(&host));
}

/// What shakes comes from the state, gets less, and ends.
#[test]
fn it_shakes_and_kicks_and_comes_back() {
    let mut host = host(&behind("kind = \"behind\""));
    step(&mut host, 5);
    let still = shown(&host.session.state.game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().eye;
    let away = |host: &Host<Stroll>| {
        let eye = shown(&host.session.state.game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().eye;
        let turned = eye.place.basis.z().dot(still.place.basis.z()).min(1.).acos().to_degrees();
        ((eye.place.origin - still.place.origin).length(), turned, eye.lens.fov)
    };
    shake(&mut host.session.state.game.world, 1., Place::At(Vec3::new(0., 0., -500.)));
    assert_eq!(rig(&host).trauma, 0., "too far away");
    shake(&mut host.session.state.game.world, 1., Place::At(Vec3::new(0., 0., -20.)));
    let far = rig(&host).trauma;
    shake(&mut host.session.state.game.world, 1., Place::Everywhere);
    assert!(far > 0.1 && far < 0.4 && rig(&host).trauma == 1., "{far}");
    let copy = host.session.copy().unwrap();
    let mut most = (0f64, 0f64);
    let mut last = 0.;
    for _ in 0..50 {
        host.session.step();
        let (moved, turned, _) = away(&host);
        // Who does not want it sees nothing of it.
        let calm =
            shown(&host.session.state.game, &host.composer.library, 1., Vec2::ZERO, 0.).unwrap().eye.place.origin;
        assert!((calm - still.place.origin).length() < 1e-3);
        let most_at_once = if last == 0. { 0.2 } else { 0.1 };
        assert!((moved - last).abs() < most_at_once, "from {last} to {moved} in a tick");
        (last, most) = (moved, (most.0.max(moved), most.1.max(turned)));
    }
    assert!(most.0 > 0.05 && most.0 < 0.22 && most.1 > 0.8 && most.1 < 4., "{most:?}");
    assert!(rig(&host).trauma == 0. && away(&host).0 < 1e-3 && away(&host).1 < 0.02);
    // The same state shakes in the same way.
    let mut again = Host::new(copy);
    step(&mut again, 50);
    assert_eq!(again.session.hash(), host.session.hash());
    // The hands and the feet are not shaken: whoever hangs on the camera or aims by it sees nothing of it.
    let game = &mut host.session.state.game;
    active_mut(&mut game.world).unwrap().kick(3., 0.);
    active_mut(&mut game.world).unwrap().punch(0.2);
    let (mut up, mut narrow) = (0f64, 60f32);
    for _ in 0..90 {
        host.session.step();
        let (_, turned, fov) = away(&host);
        (up, narrow) = (up.max(turned), narrow.min(fov));
        assert_eq!(rig(&host).pitch, rig(&host).pitch.map(|_| -10.));
    }
    assert!((up - 3.).abs() < 0.15 && (narrow - 51.4).abs() < 0.8, "{up} degrees, {narrow}");
    assert!(away(&host).1 < 0.02 && (away(&host).2 - 60.).abs() < 1e-2);
}

/// The mouse, a stick, keys and the wheel, and what stops them.
#[test]
fn the_player_turns_it_with_whatever_there_is() {
    let mut host = host(&behind("kind = \"behind\", pitch_limits = [-30, 40], stick = 120"));
    step(&mut host, 1);
    let game = &host.session.state.game;
    assert_eq!((game.mouse(), game.view().unwrap().speed), (Mouse::Captured, 0.07));
    let yaw = |host: &Host<Stroll>| (rig(host).yaw.unwrap(), rig(host).pitch.unwrap());
    let mouse = |host: &mut Host<Stroll>, x: f32, y: f32| {
        host.session.controls.capture(true);
        host.session.controls.input(&Input::Move { at: Vec2::ZERO, delta: Vec2::new(x, y) });
        step(host, 1);
    };
    mouse(&mut host, 100., -100.);
    assert_eq!(yaw(&host), (-7., -3.));
    mouse(&mut host, 0., 9000.);
    assert_eq!(yaw(&host).1, -30.);
    mouse(&mut host, 0., -9000.);
    assert_eq!(yaw(&host).1, 40.);
    host.session.controls.input(&Input::PadAxis { axis: 2, value: 1. });
    step(&mut host, 60);
    assert!((yaw(&host).0 + 7. + 120.).abs() < 0.01, "{:?}", yaw(&host));
    host.session.controls.input(&Input::PadAxis { axis: 2, value: 0. });
    // With a zoom the hand is as calm as the picture.
    let camera = host.session.state.game.world.find("camera").unwrap();
    let change = |host: &mut Host<Stroll>, change: &dyn Fn(&mut Rig)| {
        change(host.session.state.game.world.get_mut::<Rig>(camera).unwrap());
    };
    change(&mut host, &|rig| (rig.zoom, rig.invert) = (2., true));
    step(&mut host, 60);
    let before = yaw(&host);
    mouse(&mut host, 100., 10.);
    assert!((yaw(&host).0 - before.0 + 3.5).abs() < 1e-3 && yaw(&host).1 > before.1 - 1e-3, "{before:?}");
    // The wheel brings it nearer, from above.
    change(&mut host, &|rig| (rig.kind, rig.change) = (RigKind::Top, 0.));
    step(&mut host, 60);
    assert_eq!(host.session.state.game.mouse(), Mouse::Visible);
    let far = rig(&host).now.arm;
    host.session.controls.input(&Input::Wheel { delta: Vec2::new(0., 3.), at: Vec2::ZERO });
    step(&mut host, 90);
    assert!((rig(&host).now.arm / far - 0.68).abs() < 0.01, "{} of {far}", rig(&host).now.arm);
    // A game may hold the pointer for itself.
    change(&mut host, &|rig| (rig.kind, rig.mouse) = (RigKind::Behind, 0.));
    assert_eq!(host.session.state.game.mouse(), Mouse::Visible);
}

/// Around something, behind somebody who drives, freely through the air, and from a wall.
#[test]
fn every_kind_goes_its_way() {
    let mut host = host(&behind("kind = \"orbit\", spin = 30, distance = 5"));
    step(&mut host, 121);
    assert!((rig(&host).yaw.unwrap() - 60.).abs() < 1e-2 && host.session.state.game.mouse() == Mouse::Visible);
    assert!((place(&host, "camera") - Vec3::new(0., 1., 0.)).length() - 5. < 0.02);

    let mut host = self::host(&behind("kind = \"behind\", align = 0.5"));
    host.session.state.game.slide = Vec3::new(-0.1, 0., 0.);
    step(&mut host, 300);
    let (yaw, back) = (rig(&host).yaw.unwrap(), place(&host, "camera") - place(&host, "player"));
    assert!((yaw - 90.).abs() < 1. && back.x > 3., "{yaw} {back:?}");

    let mut host = self::host(
        &behind("kind = \"free\", speed = 10").replace("[entities.camera]", "[entities.camera]\nat = [0, 5, 0]"),
    );
    step(&mut host, 1);
    assert_eq!(place(&host, "camera"), Vec3::new(0., 5., 0.));
    host.session.controls.hold("w", None).unwrap();
    step(&mut host, 90);
    let flown = place(&host, "camera");
    assert!((13. ..15.).contains(&-flown.z()) && (flown.y - 5.).abs() < 1e-3, "{flown:?}");

    let mut host =
        self::host(&behind("kind = \"still\"").replace("[entities.camera]", "[entities.camera]\nat = [5, 3, 0]"));
    host.session.state.game.slide = Vec3::new(0., 0., -0.05);
    step(&mut host, 200);
    let (from, to) = (place(&host, "camera"), place(&host, "player") + Vec3::UP);
    let ahead = eye(&host.session.state.game.world).unwrap().ahead();
    assert_eq!(from, Vec3::new(5., 3., 0.));
    assert!(ahead.dot((to - from).normalized()) > 0.999);

    // Eyes go up and down with every step, and stop where the player does.
    let mut host = self::host(&behind("kind = \"eyes\", bob = 0.04"));
    send(&mut host, walk(0., 5.));
    let mut high = [f32::MAX, f32::MIN];
    for tick in 0..240 {
        host.session.step();
        let y = shown(&host.session.state.game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().eye.place.origin.y;
        if tick > 60 {
            high = [high[0].min(y), high[1].max(y)];
        }
    }
    assert!((high[1] - high[0] - 0.08).abs() < 0.01, "{high:?}");
    send(&mut host, walk(0., 0.));
    step(&mut host, 90);
    let game = &host.session.state.game;
    assert_eq!(shown(game, &host.composer.library, 1., Vec2::ZERO, 1.).unwrap().unseen, game.world.find("player"));
    assert!((game.world.global(game.world.find("camera").unwrap()).origin.y - 1.61).abs() < 0.02);
}

/// A saved game goes on as the one that was saved, in the middle of everything.
/// Its entity still stands at the origin, because nobody has moved it.
#[test]
fn a_camera_that_is_not_seen_shows_what_it_would_see() {
    let other = "[entities.other]\ncamera = { lens = 50, priority = -1 }\n\
                 rig = { kind = \"orbit\", target = \"player\", yaw = 40, frame = \"medium\", change = 0 }\n";
    let mut host = host(&(behind("distance = 4") + other));
    step(&mut host, 60);
    let hash = host.session.hash();
    let shot = Shot { sight: Sight::Entity("other".into()), ..Shot::new(SIZE) };
    let eye = |host: &mut Host<Stroll>| host.composer.compose(&host.session, &shot, &[]).unwrap().eye.unwrap();
    let asked = eye(&mut host);
    assert!(place(&host, "other") == Vec3::ZERO && host.session.hash() == hash, "a look changes nothing");
    let world = &mut host.session.state.game.world;
    let other = world.find("other").unwrap();
    world.get_mut::<Camera>(other).unwrap().priority = 5;
    step(&mut host, 1);
    let seen = Eye::of(&host.session.state.game.world).unwrap();
    assert!(asked.place.origin.distance_to(seen.place.origin) < 0.01, "{asked:?} {seen:?}");
    assert!(asked.ahead().dot(seen.ahead()) > 0.9999, "{asked:?} {seen:?}");
    assert_eq!(eye(&mut host).place, seen.place);
}

#[test]
fn it_is_saved_and_played_again() {
    let scene =
        behind("kind = \"behind\", trauma = 1, shake_seconds = 5") + &block("house", [3.5, 2., -6.], [6., 4., 8.]);
    let play = |host: &mut Host<Stroll>, ticks: std::ops::Range<u64>| {
        for tick in ticks {
            if tick == 50 {
                active_mut(&mut host.session.state.game.world).unwrap().kind = RigKind::Orbit;
            }
            send(host, walk((tick as f32 * 0.1).sin() * 4., 3.));
            send(host, Command::Look(Gaze { yaw: 2., pitch: 0.3, ..Gaze::default() }));
            host.session.step();
        }
    };
    let mut host = host(&scene);
    play(&mut host, 0..60);
    let saved = host.session.save();
    play(&mut host, 60..200);
    let mut again = self::host(&scene);
    again.session.load(&saved).unwrap();
    assert!(rig(&again).now.blend.is_some(), "in the middle of a change");
    play(&mut again, 60..200);
    assert_eq!(again.session.hash(), host.session.hash());
    // A picture changes nothing.
    let mut watched = self::host(&scene);
    for tick in 0..200 {
        play(&mut watched, tick..tick + 1);
        let shot = Shot { exact: false, weight: 0.4, motion: Vec2::new(30., 5.), ..Shot::new(SIZE) };
        watched.prepare(&shot).unwrap();
    }
    assert_eq!(watched.session.hash(), host.session.hash());
}

/// What hangs on the camera, such as the hands of the player, stays at its place in the picture on every screen.
#[test]
fn what_hangs_on_the_camera_does_not_tremble() {
    let hands = "[entities.hands]\nparent = \"camera\"\nat = [0.3, -0.3, -0.8]\n";
    let mut host = host(&(behind("kind = \"eyes\"") + hands));
    host.session.smooth = true;
    host.session.controls.capture(true);
    for picture in 0..200 {
        host.session.controls.input(&Input::Move { at: Vec2::ZERO, delta: Vec2::new(9., 1.) });
        if picture % 5 < 3 {
            send(&mut host, walk(1., 5.));
            host.session.step();
        }
        let mut shot = Shot::new(SIZE);
        (shot.exact, shot.weight) = (false, f64::from(picture % 5) * 0.2);
        shot.motion = host.session.controls.unseen(shot.weight);
        host.prepare(&shot).unwrap();
        let world = &host.session.state.game.world;
        let hands = host.session.places.global(world, world.find("hands").unwrap(), shot.weight);
        let eye = shown(&host.session.state.game, &host.composer.library, shot.weight, shot.motion, 1.).unwrap().place;
        let seen = (eye.affine_inverse() * hands).origin;
        assert!((seen - Vec3::new(0.3, -0.3, -0.8)).length() < 1e-4, "{seen:?} in picture {picture}");
    }
}

/// A script has no window whose mouse it could move.
#[test]
fn a_script_turns_the_camera_with_the_mouse() {
    let mut host = host(&behind("kind = \"eyes\""));
    let yaw = |host: &Host<Stroll>| {
        let world = &host.session.state.game.world;
        world.all::<Rig>().next().unwrap().1.yaw
    };
    step(&mut host, 2);
    let before = yaw(&host);
    host.turn(Vec2::new(40., 0.)).unwrap();
    step(&mut host, 1);
    let after = yaw(&host);
    assert!(before != after && host.session.controls.captured(), "{before:?} {after:?}");
    step(&mut host, 1);
    assert_eq!(yaw(&host), after, "once is once");

    // The bots of `playtest` have nothing but the pointer.
    let mut host = self::host(&behind("kind = \"eyes\""));
    step(&mut host, 2);
    let before = yaw(&host);
    host.pointer(Vec2::new(300., 100.)).unwrap();
    step(&mut host, 1);
    host.pointer(Vec2::new(340., 100.)).unwrap();
    step(&mut host, 1);
    assert_ne!(yaw(&host), before);
}

/// Through the eyes of somebody one sees their shadow and not the inside of their head.
#[test]
fn a_figure_behind_the_eyes_has_only_a_shadow() {
    let sun = "[entities.sky]\nsky = { mood = \"day\" }\n[entities.player.mesh.capsule]\nradius = 0.3\nheight = 1.8\n";
    let draw = |more: &str| {
        let mut host = host(&(behind(&format!("kind = \"eyes\", pitch = -70, {more}")) + sun));
        step(&mut host, 3);
        if more.is_empty() {
            assert_eq!(host.session.problems(true).len(), 0);
        }
        let near = host.take(&Shot::new([320, 180])).unwrap();
        let world = &mut host.session.state.game.world;
        let player = world.find("player").unwrap();
        world.remove::<Mesh>(player);
        (near, host.take(&Shot::new([320, 180])).unwrap())
    };
    let (shadow, nobody) = draw("");
    let (inside, _) = draw("hide = 0");
    if let Ok(folder) = std::env::var("LOOK") {
        shadow.write_png(std::path::Path::new(&folder).join("shadow.png")).unwrap();
    }
    assert!(shadow.mismatches(&nobody).unwrap() > 500, "the shadow is on the ground");
    assert!(inside.mismatches(&shadow).unwrap() > 500);
}

/// A picture of a head is taken from near, and a wall brings the eye into one.
#[test]
fn with_a_frame_only_a_wall_hides_the_player() {
    let body =
        "[entities.body]\nparent = \"player\"\nat = [0, 0.9, 0]\nmesh.capsule = { radius = 0.3, height = 1.8 }\n";
    // Behind him is a wall, and not at the other place.
    let wall = block("wall", [0., 1.5, 0.55], [9., 3., 0.3]);
    let mut host = host(&(behind("frame = \"close\", change = 0") + body + &wall));
    let unseen = |host: &Host<Stroll>, weight: f64| {
        let library = &host.session.base().library;
        shown(&host.session.state.game, library, weight, Vec2::ZERO, 1.).unwrap().unseen.is_some()
    };
    step(&mut host, 3);
    assert!(unseen(&host, 1.) && rig(&host).now.seen.arm > 0.1, "{:?}", rig(&host).now);
    host.session.send(Command::To(Vec3::new(0., 0., 20.)));
    for _ in 0..60 {
        step(&mut host, 1);
        assert!(!unseen(&host, 1.) && !unseen(&host, 0.5), "{:?}", rig(&host).now);
    }
}

/// Where the pointer is in the world, for a game that is seen from above.
#[test]
fn the_pointer_finds_its_place_in_the_world() {
    let mut host = host(&(behind("kind = \"top\"") + &block("house", [4., 1., -3.], [2., 2., 2.])));
    step(&mut host, 2);
    let eye = Eye::of(&host.session.state.game.world).unwrap();
    let size = host.session.controls.size;
    let point = |host: &mut Host<Stroll>, at: Vec3| {
        let at = eye.project(at, size).unwrap() / host.session.controls.scale;
        host.session.controls.input(&Input::Move { at, delta: Vec2::ZERO });
    };
    let goal = Vec3::new(-3., 0., 2.);
    point(&mut host, goal);
    let physics = host.session.state.game.physics.clone();
    assert!((host.session.controls.ground(0.).unwrap() - goal).length() < 1e-2);
    assert!((host.session.controls.hit(&physics).unwrap().point - goal).length() < 1e-2);
    point(&mut host, Vec3::new(4., 2., -3.));
    let hit = host.session.controls.hit(&physics).unwrap();
    assert_eq!(Some(hit.entity), host.session.state.game.world.find("house"));
    // Nobody finds the ground in the sky.
    assert_eq!(Eye::looking(Vec3::UP, Vec3::new(0., 5., -9.), Camera::default()).ground(size * 0.5, size, 0.), None);
}

/// The one line that is missing is told.
#[test]
fn a_rig_that_follows_nobody_says_so() {
    let mut host =
        host("[entities.a]\nrig = {}\n[entities.b]\ncamera = {}\nrig = { target = \"player\", also = [\"a\"] }\n");
    step(&mut host, 60);
    let told: Vec<_> = host.session.log(Tick(0)).into_iter().map(|(_, event)| event["text"].to_string()).collect();
    for part in ["`a` has a `rig` and no `camera`", "`a` has no `target`", "`b` does not frame `also`"] {
        assert!(told.iter().any(|told| told.contains(part)), "{part}: {told:?}");
    }
}

/// How long a tick of the rig takes in a town, and a picture: `cargo test --release -- --ignored --nocapture cost`.
#[test]
#[ignore = "it measures"]
fn cost() {
    let town: String = (0..400)
        .map(|i| {
            block(&format!("house-{i}"), [f64::from(i % 20) * 4. - 38., 2., f64::from(i / 20) * 4. - 38.], [2., 4., 2.])
        })
        .collect();
    let mut host = host(&(behind("kind = \"behind\"") + &town));
    step(&mut host, 2);
    let (mut ticks, mut pictures, mut most) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    for tick in 0..1200 {
        send(&mut host, walk(if tick % 200 < 100 { 4. } else { -4. }, 2.));
        send(&mut host, Command::Look(Gaze { yaw: 1.5, ..Gaze::default() }));
        host.session.step();
        let game = &host.session.state.game;
        let camera = game.world.find("camera").unwrap();
        let start = std::time::Instant::now();
        std::hint::black_box(advance(&game.world, Some(&game.physics), &host.composer.library, camera, &[]));
        (ticks, most) = (ticks + start.elapsed(), most.max(start.elapsed()));
        let start = std::time::Instant::now();
        std::hint::black_box(shown(game, &host.composer.library, 0.5, Vec2::new(3., 0.), 1.));
        pictures += start.elapsed();
    }
    println!("{:?} for a tick, at most {most:?}, and {:?} for a picture", ticks / 1200, pictures / 1200);
}
