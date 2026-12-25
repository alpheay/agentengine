//! The state of the game, what changes it, and what the player sees.
use agentengine_game::prelude::*;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub taken: u32,
    pub menu: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Walk during this tick: `x` to the right and `y` away from the camera, up to 1.
    Walk {
        x: f32,
        y: f32,
    },
    /// Turn the camera by so many degrees.
    Look(Gaze),
    /// The key is down. The longer it is held, the higher the jump.
    Jump,
    /// Open the menu or close it.
    Menu(bool),
    /// Begin again.
    Again,
    Quit,
}

/// Whom the player moves.
#[derive(Clone, Reflect, Component)]
pub struct Player {
    /// In metres per second.
    pub speed: f32,
    /// How high it jumps, in metres.
    pub jump: f32,
    #[reflect(default)]
    pub held: bool,
    /// Ticks for which a press still counts, if it came a little too early.
    #[reflect(default)]
    pub wants: u32,
    /// Ticks for which it can still jump, just after an edge.
    #[reflect(default)]
    pub stood: u32,
}

/// Lies around until the player comes near.
#[derive(Clone, Reflect, Component)]
pub struct Coin {}

impl Game for State {
    const NAME: &str = "{{name}}";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "{{title}}".into();
        settings.quick_effects = true;
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).axis("ahead", ["s/w", "down/up", "pad left y"]);
        // For the camera, beside the mouse.
        keys.axis("turn", ["pad right x"]).axis("tilt", ["pad right y"]);
        keys.action("jump", ["space", "pad south"]).action("menu", ["escape", "pad start"]);
    }

    fn types(types: &mut Types) {
        types.add::<Player>().add::<Coin>();
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("main")?;
        Ok(Self { world, physics: Physics::new(), navigation: Navigation::default(), taken: 0, menu: false })
    }

    /// Compute one tick, a sixtieth of a second.
    fn step(&mut self, step: &mut Step<Command>) {
        let (mut walk, mut jump) = (Vec2::ZERO, false);
        for command in step.commands {
            match command {
                Command::Walk { x, y } => walk = Vec2::new(*x, *y).limit_length(1.),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Jump => jump = true,
                Command::Menu(open) => self.menu = *open,
                Command::Quit => step.quit(),
                Command::Again => {
                    if let Ok(new) = Self::new(&mut step.start(0, None)) {
                        *self = new;
                    }
                    return;
                }
            }
        }
        // Meanwhile nothing moves.
        if self.menu {
            step.freeze(&mut self.world, 1);
            return;
        }
        // As the camera sees it.
        let way = View::of(&self.world).along(walk);
        self.world.each::<(&mut Player, &mut Character)>(|_, (player, character)| {
            character.walk = way * f64::from(player.speed);
            player.wants = if jump && !player.held { 8 } else { player.wants.saturating_sub(1) };
            player.stood = if character.on_ground { 6 } else { player.stood.saturating_sub(1) };
            player.held = jump;
            // Twice as heavy as on the earth, or a jump would float. Heavier still on the way down and without the key.
            const WEIGHT: f32 = 2.;
            if player.wants > 0 && player.stood > 0 {
                (player.wants, player.stood) = (0, 0);
                character.jump = (2. * 9.81 * WEIGHT * player.jump).sqrt();
                character.velocity.y = character.jump;
            }
            character.gravity_scale = if jump && character.velocity.y > 0. { WEIGHT } else { 2.9 };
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
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        let walk = input.vector("right", "ahead");
        if walk != Vec2::ZERO {
            send.push(Command::Walk { x: walk.x, y: walk.y });
        }
        if input.held("jump") {
            send.push(Command::Jump);
        }
        if input.pressed("menu") {
            send.push(Command::Menu(!self.menu));
        }
    }

    /// The mouse turns the camera, but not while there is something to click.
    fn mouse(&self) -> Mouse {
        if self.menu || self.is_won() { Mouse::Visible } else { Mouse::Captured }
    }

    /// What counts, for the bots of `agentengine playtest`. The way to it they find by themselves.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.is_won());
        bot.score(self.taken);
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let coins = self.coins();
        if self.taken as usize + coins > 0 {
            ui.anchor(Anchor::TopLeft).id("coins").panel(|ui| {
                ui.heading(format!("{} of {} coins", self.taken, self.taken as usize + coins));
            });
        }
        if self.is_won() {
            ui.anchor(Anchor::Center).width(360).id("won").panel(|ui| {
                ui.heading("You have them all");
                if ui.primary().button("Again").clicked() {
                    send.push(Command::Again);
                }
            });
        }
        if self.menu {
            let mut open = true;
            ui.modal("Menu", &mut open, |ui| {
                if ui.primary().autofocus().button("Go on").clicked() {
                    ui.close();
                }
                // `Preference::ALL` has more, and `ui.keys()` is a page with the keys. The player's choice is kept.
                ui.preferences(&[Preference::Volume, Preference::Music]);
                if ui.button("Begin again").clicked() {
                    send.push(Command::Again);
                }
                if ui.button("Quit").clicked() {
                    send.push(Command::Quit);
                }
            });
            if !open {
                send.push(Command::Menu(false));
            }
        }
    }
}

impl State {
    /// How many are left.
    fn coins(&self) -> usize {
        self.world.all::<Coin>().count()
    }
    /// A level without coins is not won by that.
    fn is_won(&self) -> bool {
        self.taken > 0 && self.coins() == 0
    }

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
        // To the right of the camera is another way when it has turned.
        play.axis("ahead", 0.).send(Command::Look(Gaze { yaw: 90., ..Gaze::default() })).step(1);
        let z = play.get("world/player/transform/position/z")?;
        play.axis("right", 1.).step(30);
        assert!(play.get("world/player/transform/position/z")? < z - 1.);
        // Played again from its recording, it is the same to the last bit.
        play.check()
    }
}
