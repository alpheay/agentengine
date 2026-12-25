//! Somebody walks in a circle over all grounds. The keys A and D or the arrows make them faster and slower.
use agentengine_game::Surface;
use agentengine_game::math::vec2;
use agentengine_game::prelude::*;

/// Of the circle, in metres.
const RADIUS: f64 = 6.;
const PACES: [(&str, f32); 4] = [("Stand", 0.), ("Walk", 1.7), ("Jog", 3.1), ("Run", 4.8)];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// One of [`PACES`].
    pub pace: usize,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Pace(usize),
    Jump,
    /// To the ground with this name.
    Go(String),
}

impl Game for Demo {
    const NAME: &str = "steps";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn settings(settings: &mut Settings) {
        settings.title = "Steps".into();
        let keys = &mut settings.bindings;
        keys.action("faster", ["d", "right"]).action("slower", ["a", "left"]).action("jump", ["space", "pad south"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("sound/steps")?, physics: Physics::new(), pace: 1 })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let Some(walker) = self.world.find("walker") else { return };
        let mut jump = false;
        for command in step.commands {
            match command {
                Command::Pace(pace) => self.pace = (*pace).min(PACES.len() - 1),
                Command::Jump => jump = true,
                Command::Go(name) => {
                    let ground = self.world.find(name).map(|ground| self.world.global(ground).origin);
                    if let (Some(at), Some(place)) = (ground, self.world.get_mut::<Transform>(walker)) {
                        place.position = Vec3 { y: 0.1, ..at };
                    }
                }
            }
        }
        let at = self.world.global(walker).origin;
        let out = Vec3 { y: 0., ..at };
        // Along the circle, and back to it.
        let way = Vec3::UP.cross(out).normalized() + out.normalized() * (RADIUS - out.length());
        if let Some(character) = self.world.get_mut::<Character>(walker) {
            character.walk = way.normalized() * f64::from(PACES[self.pace].1);
            if jump && character.on_ground {
                character.jump = 4.2;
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

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("faster") {
            send.push(Command::Pace(self.pace + 1));
        }
        if input.pressed("slower") {
            send.push(Command::Pace(self.pace.saturating_sub(1)));
        }
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let now = self.ground();
        for (entity, surface) in self.world.all::<Surface>() {
            // Behind the circle, so that nobody walks through the names.
            let place = frame.place(entity).origin;
            let Some(at) = frame.at(place * (7.75 / RADIUS)) else { continue };
            let is_now = now == Some(entity);
            let color = if is_now { Color::hex(0xf5b942ff) } else { Color::hex(0x10141bcc) };
            let half = f64::from(frame.text_width(&surface.0, 20.)) * 0.5 + 12.;
            frame.rounded(Rect2::new(at - vec2(half, 15.), vec2(half * 2., 30.)), 15., color);
            let ink = if is_now { Color::hex(0x10141bff) } else { Color::WHITE };
            frame.text_centered(&surface.0, at - vec2(0., 12.), 20., ink);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::BottomLeft).id("pace").column(|ui| {
            for (i, (name, _)) in PACES.iter().enumerate() {
                if ui.selected(i == self.pace).button(name).clicked() {
                    send.push(Command::Pace(i));
                }
            }
            if ui.primary().button("Jump").clicked() {
                send.push(Command::Jump);
            }
        });
    }
}

impl Demo {
    /// On what the figure stands.
    fn ground(&self) -> Option<Entity> {
        self.world.get::<Character>(self.world.find("walker")?)?.ground
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every ground is heard with its own steps.
    #[test]
    fn every_ground_has_its_own_steps() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        let grounds: Vec<String> = play.game().world.all::<Surface>().map(|(_, surface)| surface.0.clone()).collect();
        assert_eq!(grounds.len(), 13);
        for ground in grounds {
            play.send(Command::Pace(0)).send(Command::Go(ground.clone())).step(20);
            play.send(Command::Jump).step(70).send(Command::Pace(1)).step(40);
            for sound in ["step", "jump", "land"] {
                let name = format!("{sound}-{ground}");
                assert!(play.sounds().contains(&name.as_str()), "{name} is not heard in {:?}", play.sounds());
            }
        }
        play.check()
    }
}
