//! A walk through four lands that are nothing but text. Begin with `assets/scenes/main.toml`.
use agentengine_game::land::{Decal, Mark};
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

/// The scenes, as the number keys have them.
const LANDS: [&str; 4] = ["main", "autumn", "desert", "snow"];
const HEAD: f32 = 1.6;

#[derive(Clone, Reflect)]
struct Valley {
    world: World,
    physics: Physics,
    navigation: Navigation,
    view: View,
}

#[derive(Clone, Reflect)]
enum Command {
    /// Walk during this tick, seen from the camera: `x` to the right and `y` ahead, up to 1.
    Walk {
        x: f32,
        y: f32,
    },
    /// Turn the camera, in degrees.
    Look {
        yaw: f32,
        pitch: f32,
    },
    Jump,
    /// Paint a mark where the camera points.
    Mark,
    /// Go to another land: `main`, `autumn`, `desert` or `snow`.
    Travel(String),
}

/// Whom the player moves.
#[derive(Clone, Reflect, Component)]
struct Hiker {
    /// In metres per second.
    speed: f32,
    jump: f32,
    /// Where the last footprint is, and which foot it was.
    #[reflect(default)]
    step: Vec3,
    #[reflect(default)]
    right: bool,
}

impl Game for Valley {
    const NAME: &str = "valley";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Valley".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]);
        keys.action("jump", ["space", "pad south"]).action("mark", ["mouse left", "e", "pad west"]);
        for (key, land) in ["1", "2", "3", "4"].into_iter().zip(LANDS) {
            keys.action(land, [key]);
        }
    }
    fn types(types: &mut Types) {
        types.add::<Hiker>();
    }
    fn new(start: &mut Start) -> Result<Self> {
        let view = View { arm: 4.5, pitch: -8., limits: [-60., 40.], ..View::default() };
        Ok(Self { world: start.load("main")?, physics: Physics::new(), navigation: Navigation::default(), view })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let (mut walk, mut jump) = (Vec2::ZERO, false);
        for command in step.commands {
            match command {
                Command::Walk { x, y } => walk = Vec2::new(*x, *y).limit_length(1.),
                Command::Look { yaw, pitch } => self.view.turn(*yaw, *pitch),
                Command::Jump => jump = true,
                Command::Mark => self.mark(step),
                Command::Travel(land) => {
                    if let Ok(new) = Self::new(&mut step.start(0, Some(land))) {
                        *self = new;
                    }
                    return;
                }
            }
        }
        let way = self.view.along(walk);
        self.world.each::<(&Hiker, &mut Character)>(|_, (hiker, character)| {
            character.walk = way * f64::from(hiker.speed);
            if jump && character.on_ground {
                character.jump = hiker.jump;
            }
        });
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        self.leave_prints(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn view(&self) -> Option<View> {
        Some(self.view)
    }
    fn mouse(&self) -> Mouse {
        Mouse::Captured
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if let Some([yaw, pitch]) = self.view.turned(input) {
            send.push(Command::Look { yaw, pitch });
        }
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        for (key, command) in [("jump", Command::Jump), ("mark", Command::Mark)] {
            if input.pressed(key) {
                send.push(command);
            }
        }
        let land = LANDS.into_iter().find(|land| input.pressed(land));
        send.extend(land.map(|land| Command::Travel(land.into())));
    }

    fn draw(&self, frame: &mut Frame) {
        let Some((hiker, _)) = self.world.first::<Hiker>() else { return };
        let head = frame.place(hiker).origin + Vec3::UP * f64::from(HEAD);
        frame.look_along(self.eye(head, frame.view), frame.view, 60.);
    }
}

impl Valley {
    fn others(&self) -> Filter {
        self.world.first::<Hiker>().map_or_else(Filter::all, |(hiker, _)| Filter::all().without(hiker))
    }
    /// Behind the head, and never inside a hill.
    fn eye(&self, head: Vec3, view: View) -> Vec3 {
        let way = view.eye(head) - head;
        let hit = self.physics.ray(head, way.normalized(), view.arm + 0.3, &self.others());
        let far = hit.map_or(f64::from(view.arm), |hit| (hit.point - head).length() - 0.3);
        head + way.normalized() * far.max(0.2)
    }

    /// `step.decal` takes a file of `assets/decals`, or a look of the engine.
    fn mark(&mut self, step: &mut Step<Command>) {
        let Some((hiker, _)) = self.world.first::<Hiker>() else { return };
        let head = self.world.global(hiker).origin + Vec3::UP * f64::from(HEAD);
        let eye = self.eye(head, self.view);
        if let Some(hit) = self.physics.ray(eye, self.view.ahead(), 80., &self.others()) {
            step.decal(&mut self.world, "mark", hit.point, hit.normal, 1.6);
        }
    }

    /// One foot after the other. In grass nobody sees them.
    fn leave_prints(&mut self, step: &mut Step<Command>) {
        let Some((entity, hiker)) = self.world.first::<Hiker>() else { return };
        let (at, right) = (self.world.global(entity).origin, !hiker.right);
        let gone = at - hiker.step;
        let on_ground = self.world.get::<Character>(entity).is_some_and(|character| character.on_ground);
        if !on_ground || gone.length() < 0.8 {
            return;
        }
        if let Some(hiker) = self.world.get_mut::<Hiker>(entity) {
            (hiker.step, hiker.right) = (at, right);
        }
        let Some(ground) = step.ground(&self.world, at) else { return };
        let aside = gone.cross(Vec3::UP).normalized() * if right { 0.1 } else { -0.1 };
        let print = step.decal(&mut self.world, "footprint", ground.at + aside, ground.normal, 0.26);
        // The top of a decal on the ground points north, and a foot points where it goes.
        let north = Vec3::FORWARD.signed_angle_to(gone, Vec3::UP).to_degrees() as f32;
        if let Some(place) = self.world.get_mut::<Transform>(print) {
            *place = place.turned(Vec3::UP, north);
        }
        if let Some(decal) = self.world.get_mut::<Decal>(print) {
            decal.shape = Mark::Foot { right };
        }
    }
}

fn main() {
    agentengine_game::run::<Valley>();
}
