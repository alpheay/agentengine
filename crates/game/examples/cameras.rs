//! Walk through a small town and look at it with every kind of camera. The rig does all of it; the game only says which.
//!
//! `cargo run -p agentengine-game --example cameras`: the keys 1 to 7 change the kind, B is a blast, the right mouse
//! button aims.
use agentengine_game::prelude::*;
use agentengine_game::{Solid, Turns};

#[derive(Clone, Reflect)]
struct Cameras {
    world: World,
    physics: Physics,
    player: Entity,
    camera: Entity,
}

#[derive(Clone, Reflect)]
enum Command {
    /// As the camera sees it: `y` goes away from it.
    Walk {
        x: f32,
        y: f32,
    },
    Run {
        on: bool,
    },
    Look(Gaze),
    Jump,
    Show {
        kind: RigKind,
    },
    /// The picture is so many times as large.
    Aim {
        zoom: f32,
    },
    Blast {
        at: Vec3,
    },
}

const KINDS: [(&str, RigKind, &str); 7] = [
    ("1", RigKind::Behind, "behind"),
    ("2", RigKind::Eyes, "eyes"),
    ("3", RigKind::Top, "top"),
    ("4", RigKind::Side, "side"),
    ("5", RigKind::Orbit, "orbit"),
    ("6", RigKind::Free, "free"),
    ("7", RigKind::Still, "still"),
];

impl Game for Cameras {
    const NAME: &str = "cameras";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Cameras".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).axis("ahead", ["s/w", "down/up", "pad left y"]);
        keys.action("jump", ["space", "pad south"]).action("run", ["shift", "pad left shoulder"]);
        keys.action("aim", ["mouse right", "pad left trigger"]).action("blast", ["b", "pad west"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let sky = world.spawn("sky");
        world.with(sky, Sky::new(Mood::Day));
        let mut block = |name: &str, at: [f32; 3], size: [f32; 3], color: [f64; 3]| {
            let entity = world.spawn(name);
            let [r, g, b] = color;
            world.with(entity, Transform::at(at.into())).with(entity, Solid {});
            world.with(entity, Mesh::cuboid(size[0], size[1], size[2]));
            world.with(entity, Material::color(Color::rgb(r, g, b)).texture("grid", 4.));
        };
        let (wall, stone, wood) = ([0.85, 0.77, 0.65], [0.62, 0.64, 0.68], [0.55, 0.42, 0.32]);
        block("ground", [0., -0.5, -8.], [48., 1., 48.], [0.56, 0.68, 0.5]);
        // Two houses with an alley between them.
        block("house", [5.2, 2., -8.], [6., 4., 9.], wall);
        block("shed", [-3.6, 1.5, -9.], [6., 3., 6.], [0.78, 0.5, 0.42]);
        // A gate to walk through.
        block("gate-left", [-2.9, 1.5, -18.], [4., 3., 0.4], stone);
        block("gate-right", [2.9, 1.5, -18.], [4., 3., 0.4], stone);
        block("gate-top", [0., 2.8, -18.], [1.8, 0.4, 0.4], stone);
        for i in 0..5 {
            block(&format!("post-{i}"), [-8. - 2.4 * i as f32, 1.5, -2.], [0.25, 3., 0.25], wood);
        }
        for i in 0..10 {
            let high = 0.2 * (i + 1) as f32;
            block(&format!("step-{i}"), [12., high * 0.5, -6. - 0.4 * i as f32], [3., high, 0.4], stone);
        }
        block("terrace", [12., 1., -13.8], [3., 2., 8.], stone);

        let player = world.spawn("player");
        world.with(player, Transform::default()).with(player, Character::default()).with(player, Turns::default());
        world.with(player, Animator::with_graph("mannequin", "person"));
        let camera = world.spawn("camera");
        world.with(camera, Transform::at(Vec3::new(9., 3., 6.))).with(camera, Camera::fov(60.));
        world.with(camera, Rig { ahead: 0.3, ..Rig::new(RigKind::Behind, player) });
        Ok(Self { world, physics: Physics::new(), player, camera })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        let Vec2 { x, y } = input.vector("right", "ahead");
        send.push(Command::Walk { x, y });
        send.push(Command::Run { on: input.held("run") });
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
        for (key, kind, _) in KINDS {
            if input.pressed(key) {
                send.push(Command::Show { kind });
            }
        }
        if input.pressed("aim") || input.released("aim") {
            send.push(Command::Aim { zoom: if input.held("aim") { 1.8 } else { 1. } });
        }
        if input.pressed("blast")
            && let Some(eye) = Eye::of(&self.world)
        {
            // Where the middle of the picture meets something.
            let sees = agentengine_game::physics::Filter::all().without(self.player);
            let hit = self.physics.ray(eye.place.origin, eye.ahead(), 60., &sees);
            send.extend(hit.map(|hit| Command::Blast { at: hit.point }));
        }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Walk { x, y } => {
                    let flies = self.world.get::<Rig>(self.camera).is_some_and(|rig| rig.kind == RigKind::Free);
                    let wish = if flies { Vec2::ZERO } else { Vec2::new(*x, *y).limit_length(1.) };
                    let way = View::of(&self.world).along(wish);
                    self.world.get_mut::<Character>(self.player).into_iter().for_each(|me| me.walk = way * 3.);
                }
                Command::Run { on: true } => {
                    self.world.get_mut::<Character>(self.player).into_iter().for_each(|me| me.walk *= 2.);
                }
                Command::Run { .. } => {}
                Command::Jump => {
                    let me = self.world.get_mut::<Character>(self.player).filter(|me| me.on_ground);
                    me.into_iter().for_each(|me| me.jump = 5.);
                }
                Command::Show { kind } => {
                    self.world.get_mut::<Rig>(self.camera).into_iter().for_each(|rig| rig.kind = *kind);
                }
                Command::Aim { zoom } => {
                    self.world.get_mut::<Rig>(self.camera).into_iter().for_each(|rig| rig.zoom = *zoom);
                }
                Command::Blast { at } => {
                    step.effect(&mut self.world, "explosion", *at);
                    step.sound("explosion", *at);
                    step.shake(&mut self.world, 0.9, *at);
                }
            }
        }
        step.physics(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        let now = self.world.get::<Rig>(self.camera).map(|rig| rig.kind);
        for (i, (key, kind, name)) in KINDS.into_iter().enumerate() {
            let color = if Some(kind) == now { Color::WHITE } else { Color::new(1., 1., 1., 0.5) };
            frame.text(&format!("{key} {name}"), Vec2::new(30. + 150. * i as f32, 24.), 26., color);
        }
    }
}

fn main() {
    agentengine_game::run::<Cameras>();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a folder in `LOOK` it draws what each kind shows on its way.
    #[test]
    fn every_kind_shows_the_player_on_the_way() -> Result<()> {
        let mut play = Play::<Cameras>::new(1)?;
        let look = std::env::var("LOOK").ok();
        let keep = |play: &mut Play<Cameras>, name: &str| -> Result<()> {
            look.iter().try_for_each(|folder| play.shot(format!("{folder}/{name}.png")))
        };
        for (key, kind, name) in KINDS {
            play.press(key).axis("ahead", 0.7).step(50);
            keep(&mut play, &format!("{name}-1"))?;
            play.step(50);
            keep(&mut play, &format!("{name}-2"))?;
            let (world, player) = (&play.game().world, play.game().player);
            let eye = Eye::of(world).unwrap();
            let at = eye.project(world.global(player).origin + Vec3::UP, Vec2::new(1600., 900.));
            let shown = at.is_some_and(|at| at.x > 0. && at.y > 0. && at.x < 1600. && at.y < 900.);
            assert!(shown || matches!(kind, RigKind::Eyes | RigKind::Free), "{name}: {at:?}");
            play.axis("ahead", 0.);
        }
        play.check()
    }

    /// Ways where a camera has a hard time: along a wall and around its corner, through the gate, up the stairs. The
    /// player is in the picture all the time.
    #[test]
    fn it_follows_through_the_town() -> Result<()> {
        let look = std::env::var("LOOK").ok();
        for (name, from, ticks) in [
            ("corner", [1.4, 0., -9.], 130),
            ("gate", [0., 0., -15.], 110),
            ("stairs", [12., 0., -4.], 130),
            ("posts", [-7., 0., -4.], 130),
        ] {
            let mut play = Play::<Cameras>::new(1)?;
            play.step(1);
            play.set("world/player/transform/position", json!(from))?;
            let (x, y) = if name == "posts" { (-1., 0.) } else { (0., 1.) };
            play.axis("right", x).axis("ahead", y);
            for tick in 0..ticks {
                if name == "corner" && (40..100).contains(&tick) {
                    play.send(Command::Look(Gaze { yaw: -1.5, ..Gaze::default() }));
                }
                play.step(1);
                if tick % 16 == 15
                    && let Some(folder) = &look
                {
                    play.shot(format!("{folder}/{name}-{:02}.png", tick / 16))?;
                }
                let (world, player) = (&play.game().world, play.game().player);
                let at = world.global(player).origin + Vec3::UP * 1.6;
                let at = Eye::of(world).unwrap().project(at, Vec2::new(1600., 900.));
                let shown = at.is_some_and(|at| at.x > 0. && at.y > 0. && at.x < 1600. && at.y < 900.);
                assert!(shown || tick < 30, "{name} after {tick} ticks: {at:?}");
            }
            let gone = play.game().world.global(play.game().player).origin - Vec3::from(from);
            assert!(gone.length() > 4., "{name}: {gone:?}");
        }
        Ok(())
    }
}
