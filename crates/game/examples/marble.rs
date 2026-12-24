//! Roll over floating tiles and take all the coins. A game in space without any file.
//!
//! `cargo run -p agentengine-game --example marble`
use agentengine_game::prelude::*;

const RADIUS: f32 = 0.4;
const SIDE: f32 = 2.;

#[derive(Clone, Reflect)]
struct Marble {
    world: World,
    random: Random,
    ball: Entity,
    coins: u32,
    taken: u32,
    lives: u32,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Reflect)]
enum Phase {
    Play,
    Won,
    Lost,
}

#[derive(Clone, Reflect)]
enum Command {
    /// Push the marble. X is right and Y is away from the camera, up to 1.
    Roll(Vec2),
    Jump,
    Again,
}

#[derive(Clone, Reflect, Component)]
struct Ball {
    velocity: Vec3,
    grounded: bool,
}

/// A piece of ground.
#[derive(Clone, Reflect, Component)]
struct Tile;

#[derive(Clone, Reflect, Component)]
struct Coin {
    /// So that they do not all turn alike.
    phase: f32,
}

impl Game for Marble {
    const NAME: &str = "marble";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Marble".into();
        let keys = &mut settings.bindings;
        keys.axis("right", ["a/d", "left/right", "pad left x"]).axis("away", ["s/w", "down/up", "pad left y"]);
        keys.action("jump", ["space", "pad south"]).action("again", ["enter", "pad start"]);
    }

    fn types(types: &mut Types) {
        types.add::<Ball>().add::<Tile>().add::<Coin>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let mut random = start.random.clone();
        let sky = world.spawn("sky");
        world.with(sky, Sky::new(Mood::Day));
        let mut coins = 0;
        // A path that turns at random and never crosses itself, because it never goes back.
        let mut at = Vec3::ZERO;
        for i in 0..24 {
            let tile = world.spawn(&format!("tile {i}"));
            let shade = if i % 2 == 0 { 0.62 } else { 0.55 };
            world.with(tile, Tile).with(tile, Transform::at(at - Vec3::UP * 0.2));
            world.with(tile, Mesh::rounded(Vec3::new(SIDE * 0.98, 0.4, SIDE * 0.98), 0.08));
            world.with(tile, Material::color(Color::rgb(shade * 0.8, shade, shade * 0.9)));
            if i > 1 && i % 2 == 0 {
                let coin = world.spawn(&format!("coin {coins}"));
                world.with(coin, Coin { phase: random.range(0., 360.) as f32 });
                world.with(coin, Transform::at(at + Vec3::UP * 0.7));
                world.with(coin, Mesh::cylinder(0.3, 0.07)).with(coin, Material::metal(Color::rgb(1., 0.78, 0.3)));
                coins += 1;
            }
            at += match random.whole(0, 2) {
                0 => Vec3::new(SIDE, 0., 0.),
                1 => Vec3::new(0., 0., -SIDE),
                _ => Vec3::new(0., random.range(-0.3, 0.3) as f32, -SIDE),
            };
        }
        let ball = world.spawn("ball");
        world.with(ball, Ball { velocity: Vec3::ZERO, grounded: false });
        world.with(ball, Transform::at(Vec3::UP * 1.5)).with(ball, Mesh::ball(RADIUS));
        world.with(ball, Material::color(Color::rgb(0.9, 0.28, 0.22)).rough(0.25).texture("checker", 0.6));
        Ok(Self { world, random, ball, coins, taken: 0, lives: 3, phase: Phase::Play })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let mut push = Vec2::ZERO;
        let mut jump = false;
        for command in step.commands {
            match command {
                Command::Roll(by) => push = by.limit_length(1.),
                Command::Jump => jump = true,
                Command::Again if self.phase != Phase::Play => {
                    // Another path with every try.
                    if let Ok(next) = Self::new(&mut step.start(self.random.bits(), None)) {
                        *self = next;
                    }
                    return;
                }
                Command::Again => {}
            }
        }
        self.roll(step, push, jump);
        self.take_coins(step);
        self.world.each::<(&mut Transform, &Coin)>(|_, (at, coin)| {
            let turn = (step.time * 120.) as f32 + coin.phase;
            *at = Transform::at(at.position).turned(Vec3::UP, turn).turned(Vec3::RIGHT, 90.);
        });
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let by = input.vector("right", "away");
        if by != Vec2::ZERO {
            send.push(Command::Roll(by));
        }
        if input.pressed("jump") {
            send.push(Command::Jump);
        }
        if input.pressed("again") {
            send.push(Command::Again);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let ball = frame.place(self.ball).origin;
        let ground = Vec3::new(ball.x, ball.y.max(-3.), ball.z);
        frame.look(ground + Vec3::new(0., 5.5, 7.5), ground + Vec3::new(0., 0., -2.), 50.);
        frame.text(&format!("{} / {}", self.taken, self.coins), Vec2::new(40., 30.), 44., Color::WHITE);
        let right = Vec2::new(frame.size.x - 40., 30.);
        frame.text_right(&"\u{25cf} ".repeat(self.lives as usize), right, 36., Color::rgb(0.9, 0.28, 0.22));
        match self.phase {
            Phase::Play => {}
            Phase::Won => frame.title("All of them!", "Enter for another path"),
            Phase::Lost => frame.title("Lost", "Enter to try again"),
        }
    }
}

impl Marble {
    fn roll(&mut self, step: &mut Step<Command>, push: Vec2, jump: bool) {
        let mut tiles = Vec::new();
        self.world.each::<(&Transform, &Tile)>(|_, (tile, _)| tiles.push(tile.position));
        let (Some(mut at), Some(mut ball)) =
            (self.world.get::<Transform>(self.ball).copied(), self.world.get::<Ball>(self.ball).cloned())
        else {
            return;
        };
        let dt = step.seconds;
        let control = if ball.grounded { 14. } else { 5. };
        let push = if self.phase == Phase::Play { push } else { Vec2::ZERO };
        ball.velocity += Vec3::new(push.x, 0., -push.y) * (control * dt);
        ball.velocity.y -= (18. * dt) as f32;
        let slow = 1. - if ball.grounded { 1.2 * dt } else { 0.1 * dt };
        ball.velocity = Vec3::new(ball.velocity.x * slow as f32, ball.velocity.y, ball.velocity.z * slow as f32);
        if jump && ball.grounded {
            ball.velocity.y = 6.5;
            step.sound("jump", at.position);
        }
        at.position += ball.velocity * dt;
        // The highest tile below the ball holds it.
        let below = |tile: &&Vec3| {
            let d = at.position - **tile;
            d.x.abs() < SIDE * 0.5 && d.z.abs() < SIDE * 0.5 && d.y > 0.
        };
        let ground = tiles.iter().filter(below).map(|tile| tile.y + 0.2 + RADIUS).reduce(f32::max);
        let before = ball.grounded;
        ball.grounded = false;
        if let Some(ground) = ground
            && at.position.y <= ground
            && ball.velocity.y <= 0.
        {
            if !before && ball.velocity.y < -3. {
                step.sound("land", at.position).volume = 0.6;
            }
            at.position.y = ground;
            ball.velocity.y = 0.;
            ball.grounded = true;
        }
        // Roll without sliding.
        let axis = Vec3::UP.cross(ball.velocity);
        if axis.length() > 1e-4 {
            let turn = Quat::from_axis_angle(axis.normalized(), axis.length() * dt / f64::from(RADIUS));
            at.rotation = (turn * at.rotation).normalized();
        }
        if at.position.y < -6. {
            step.sound("lose", ()).volume = 0.7;
            step.log("fell off");
            step.cut(self.ball);
            (at.position, ball.velocity) = (Vec3::UP * 1.5, Vec3::ZERO);
            self.lives = self.lives.saturating_sub(1);
            if self.lives == 0 {
                self.phase = Phase::Lost;
            }
        }
        self.world.with(self.ball, at).with(self.ball, ball);
    }

    fn take_coins(&mut self, step: &mut Step<Command>) {
        let ball = self.world.global(self.ball).origin;
        let mut taken = Vec::new();
        self.world.each::<(&Transform, &Coin)>(|coin, (at, _)| {
            if (at.position - ball).length() < f64::from(RADIUS) + 0.35 {
                taken.push((coin, at.position));
            }
        });
        for (coin, at) in taken {
            self.world.despawn(coin);
            self.taken += 1;
            step.sound("coin", at).pitch = 1. + self.taken as f32 * 0.03;
            step.log(json!({"coins": self.taken}));
            if self.taken == self.coins {
                self.phase = Phase::Won;
                step.sound("win", ());
            }
        }
    }
}

fn main() {
    agentengine_game::run::<Marble>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_game::Play;

    #[test]
    fn rolling_away_takes_a_coin_and_falling_costs_a_life() -> Result<()> {
        let mut play = Play::<Marble>::new(1)?;
        play.step(40);
        assert_eq!(play.get("world/ball/ball/grounded")?, 1.);
        play.axis("away", 1.);
        play.until(300, |game| game.taken == 1)?;
        assert!(play.shows("1 / 11")?);
        play.until(900, |game| game.lives == 2)?;
        assert!(play.sounds().contains(&"lose"));
        play.check()
    }

    #[test]
    fn a_tap_jumps_once() -> Result<()> {
        let mut play = Play::<Marble>::new(3)?;
        play.step(40).press("jump").step(10);
        assert!(play.get("world/ball/transform/position/y")? > 1.);
        play.step(120);
        assert_eq!(play.sounds().iter().filter(|name| **name == "jump").count(), 1);
        Ok(())
    }
}
