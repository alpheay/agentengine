//! The game that shows any demo scene with everything on that a scene file can use.
use agentengine_game::math::{rect2, vec2, vec3};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Stage {
    pub world: World,
    pub physics: Physics,
    pub physics2: Physics2,
    pub navigation: Navigation,
    pub navigation2: Navigation2,
    /// The scene, which is the name of a piece.
    pub scene: String,
    /// Whoever flies through a scene without a camera is here.
    pub flight: Option<Flight>,
    /// Somebody turns the pages, and wants to know what this is.
    pub names: bool,
}

#[derive(Clone, Reflect)]
pub struct Flight {
    pub at: Vec3,
    pub view: View,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Fly through a scene without a camera: metres to the right, up and ahead, and degrees to the left and up. `from`
    /// is where the picture was taken from until now.
    Fly { by: Vec3, turn: Vec2, from: Vec3 },
    /// The same in a flat scene: so far to the right and up, and so much higher.
    Pan { by: Vec2, height: f32 },
    /// Show the scene that comes so many places later.
    Turn(i32),
    /// Begin this scene again.
    Again,
}

impl Game for Stage {
    const NAME: &str = "kits";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Kits".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "pad left x"]).axis("ahead", ["s/w", "pad left y"]).axis("up", ["q/e"]);
        keys.axis("turn", ["left/right", "pad right x"]).axis("tilt", ["down/up", "pad right y"]);
        keys.action("drag", ["mouse right"]).action("fast", ["shift"]);
        keys.action("next", ["page down", "tab"]).action("previous", ["page up"]).action("again", ["r"]);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let first = start.files().scenes().next().map(str::to_owned);
        let scene = start.scene.clone().or(first);
        let world = match &scene {
            Some(scene) => start.load(scene)?,
            None => start.world(),
        };
        let mut stage = Self {
            world,
            physics: Physics::new(),
            physics2: Physics2::new(),
            navigation: Navigation::default(),
            navigation2: Navigation2::default(),
            scene: scene.unwrap_or_default(),
            flight: None,
            names: false,
        };
        if stage.is_flat() {
            stage.camera2();
        }
        Ok(stage)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Fly { by, turn, from } => self.fly(*by, *turn, *from),
                Command::Pan { by, height } => self.pan(*by, *height),
                Command::Again => return self.show(step, 0),
                Command::Turn(places) => {
                    self.show(step, *places);
                    self.names = true;
                    return;
                }
            }
        }
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.navigate2(&mut self.world, &mut self.navigation2);
        step.physics(&mut self.world, &mut self.physics);
        step.physics2(&mut self.world, &mut self.physics2);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let places = i32::from(input.pressed("next")) - i32::from(input.pressed("previous"));
        if places != 0 {
            send.push(Command::Turn(places));
        }
        if input.pressed("again") {
            send.push(Command::Again);
        }
        let speed = if input.held("fast") { 12. } else { 4. } / 60.;
        let walk = input.vector("right", "ahead") * speed;
        if self.is_flat() {
            let height = -input.wheel().y - input.axis("up") * 0.1;
            if walk != Vec2::ZERO || height != 0. {
                send.push(Command::Pan { by: walk, height });
            }
            return;
        }
        let mut turn = Vec2::new(-input.axis("turn"), input.axis("tilt")) * 1.5;
        if input.held("drag") {
            turn -= input.motion() * 0.2;
        }
        let by = vec3(walk.x(), f64::from(input.axis("up")) * speed, walk.y() + f64::from(input.wheel().y) * 0.5);
        let still = by == Vec3::ZERO && turn == Vec2::ZERO;
        if !still
            && self.world.first::<Camera>().is_none()
            && let Some((from, _)) = input.ray()
        {
            send.push(Command::Fly { by, turn, from });
        }
    }

    fn draw(&self, frame: &mut Frame) {
        if let Some(flight) = &self.flight {
            // As wide as the picture was until now.
            frame.look_along(flight.at, flight.view, 32.);
        }
        if self.names {
            let (at, width) = (vec2(40., frame.size.y() - 60.), f64::from(frame.text_width(&self.scene, 24.)));
            let back = rect2(at.x() - 16., at.y() - 9., width + 32., 44.);
            frame.rounded(back, 10., Color::hex(0x10141bff).with_alpha(0.7));
            frame.text(&self.scene, at, 24., Color::WHITE);
        }
    }
}

impl Stage {
    fn is_flat(&self) -> bool {
        self.world.first::<Transform>().is_none() && self.world.first::<Transform2>().is_some()
    }

    fn show(&mut self, step: &mut Step<Command>, places: i32) {
        let mut start = step.start(0, None);
        let names: Vec<String> = start.files().scenes().map(str::to_owned).collect();
        let now = names.iter().position(|name| *name == self.scene).unwrap_or(0);
        if names.is_empty() {
            return;
        }
        start.scene = Some(names[(now as i32 + places).rem_euclid(names.len() as i32) as usize].clone());
        match Self::new(&mut start) {
            Ok(new) => *self = Self { names: self.names, ..new },
            Err(fault) => step.log(fault.to_string()),
        }
    }

    fn fly(&mut self, by: Vec3, turn: Vec2, from: Vec3) {
        // The engine shows a scene without a camera from this side, see `iso` in `SIDES`.
        let flight = self
            .flight
            .get_or_insert_with(|| Flight { at: from, view: View { yaw: 36.87, pitch: -26.38, ..View::default() } });
        flight.view.turn(turn.x, turn.y);
        flight.at += flight.view.rotation() * vec3(by.x(), by.y(), -by.z());
    }

    /// A flat scene without a camera gets one that shows all of it.
    fn camera2(&mut self) -> Entity {
        if let Some((camera, _)) = self.world.first::<Camera2>() {
            return camera;
        }
        let mut places = self.world.all::<Transform2>().map(|(_, place)| place.position);
        let first = places.next().unwrap_or(Vec2::ZERO);
        let (low, high) = places.fold((first, first), |(low, high), at| (low.min(at), high.max(at)));
        let size = high - low;
        let height = (size.y().max(size.x() * 9. / 16.) + 4.) as f32;
        let camera = self.world.spawn("camera");
        self.world.insert(camera, Transform2 { position: (low + high) * 0.5, ..Transform2::default() });
        self.world.insert(camera, Camera2 { height, ..Camera2::default() });
        camera
    }

    fn pan(&mut self, by: Vec2, height: f32) {
        let camera = self.camera2();
        let mut much = 1.;
        if let Some(camera) = self.world.get_mut::<Camera2>(camera) {
            camera.height = (camera.height * (1. + height * 0.1)).clamp(2., 200.);
            much = f64::from(camera.height) / 10.;
        }
        if let Some(place) = self.world.get_mut::<Transform2>(camera) {
            place.position += by * much;
        }
    }
}
