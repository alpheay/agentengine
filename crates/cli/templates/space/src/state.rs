//! The state of the game, what changes it, and what the player sees.
use agentengine_game::prelude::*;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub taken: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Walk during this tick: `x` to the right and `y` away from the camera, up to 1.
    Walk { x: f32, y: f32 },
    Jump,
    /// Begin again.
    Again,
}

/// Whom the player moves.
#[derive(Clone, Reflect, Component)]
pub struct Player {
    /// In metres per second.
    pub speed: f32,
    pub jump: f32,
}

/// Lies around until the player comes near.
#[derive(Clone, Reflect, Component)]
pub struct Coin {}

impl Game for State {
    const NAME: &str = "{{name}}";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "{{title}}".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).axis("ahead", ["s/w", "down/up", "pad left y"]);
        keys.action("jump", ["space", "pad south"]);
    }

    fn types(types: &mut Types) {
        types.add::<Player>().add::<Coin>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("main")?;
        Ok(Self { world, physics: Physics::new(), navigation: Navigation::default(), taken: 0 })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let (mut walk, mut jump) = (Vec2::ZERO, false);
        for command in step.commands {
            match command {
                Command::Walk { x, y } => walk = Vec2::new(*x, *y).limit_length(1.),
                Command::Jump => jump = true,
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(0, None)) {
                        *self = new;
                    }
                    return;
                }
            }
        }
        self.world.each::<(&Player, &mut Character)>(|_, (player, character)| {
            character.walk = Vec3::new(walk.x, 0., -walk.y) * f64::from(player.speed);
            if jump && character.on_ground {
                character.jump = player.jump;
                step.sound("jump", ());
            }
        });
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        self.take_coins(step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        if let Some((player, _)) = self.world.first::<Player>() {
            let at = frame.place(player).origin;
            frame.look(at + Vec3::new(0., 3.4, 6.5), at + Vec3::new(0., 1., 0.), 50.);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let coins = self.world.all::<Coin>().count();
        ui.anchor(Anchor::TopLeft).id("coins").panel(|ui| {
            ui.heading(&format!("{} of {} coins", self.taken, self.taken as usize + coins));
        });
        if coins == 0 {
            ui.anchor(Anchor::Center).width(360).id("won").panel(|ui| {
                ui.heading("You have them all");
                if ui.primary().button("Again").clicked() {
                    send.push(Command::Again);
                }
            });
        }
    }
}

impl State {
    fn take_coins(&mut self, step: &mut Step<Command>) {
        let Some((player, _)) = self.world.first::<Player>() else { return };
        let middle = self.world.global(player).origin + Vec3::UP * 0.9;
        let mut near = Vec::new();
        self.world.each::<(&mut Transform, &Coin)>(|entity, (place, _)| {
            *place = place.turned(Vec3::UP, 2.);
            if (place.position - middle).length() < 1. {
                near.push((entity, place.position));
            }
        });
        for (coin, at) in near {
            self.world.despawn(coin);
            self.taken += 1;
            step.sound("coin", at);
            step.effect(&mut self.world, "sparks", at);
            step.log(json!({"coins": self.taken}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking_ahead_takes_a_coin() -> Result<()> {
        let mut play = Play::<State>::new(1)?;
        play.axis("ahead", 1.);
        play.until(300, |game| game.taken == 1)?;
        assert!(play.shows("1 of")?);
        // Played again from its recording, it is the same to the last bit.
        play.check()
    }
}
