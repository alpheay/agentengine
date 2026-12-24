//! Break all the bricks. A flat game, drawn with the canvas, with numbers to tune in `bricks.toml`.
//!
//! `cargo run -p agentengine-game --example bricks`
use agentengine_game::{Tuning, prelude::*};

const FIELD: Vec2 = Vec2::new(16., 9.);
const BRICK: Vec2 = Vec2::new(1.3, 0.5);
const BALL: f32 = 0.18;
/// From the middle of the field down to the paddle.
const PADDLE: f32 = -3.9;
const COLORS: [u32; 5] = [0xef476fff, 0xf78c6bff, 0xffd166ff, 0x06d6a0ff, 0x118ab2ff];

#[derive(Reflect)]
struct Tune {
    #[reflect(min = 0)]
    paddle_speed: f32,
    #[reflect(min = 0.2, max = 16)]
    paddle_width: f32,
    #[reflect(min = 0)]
    ball_speed: f32,
    #[reflect(min = 0)]
    faster: f32,
}
static TUNE: Tuning<Tune> = Tuning::new("examples/bricks.toml", include_str!("bricks.toml"));

#[derive(Clone, Reflect)]
struct Bricks {
    world: World,
    random: Random,
    paddle: Entity,
    ball: Entity,
    /// Zero while the ball lies on the paddle.
    velocity: Vec2,
    sparks: Vec<Spark>,
    score: u32,
    broken: u32,
    balls: u32,
    over: Option<End>,
}

#[derive(Clone, Copy, PartialEq, Reflect)]
enum End {
    Won,
    Lost,
}

#[derive(Clone, Reflect)]
enum Command {
    /// Move the paddle, from -1 to 1.
    Move(f32),
    /// Move the paddle towards this place, from -8 to 8.
    To(f32),
    /// Shoot the ball, or begin again after the end.
    Go,
}

#[derive(Clone, Reflect, Component)]
struct Brick {
    row: u32,
}

/// A piece that flies off a brick.
#[derive(Clone, Reflect)]
struct Spark {
    at: Vec2,
    velocity: Vec2,
    row: u32,
    /// In seconds.
    left: f32,
}

impl Game for Bricks {
    const NAME: &str = "bricks";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Bricks".into();
        settings.background = Color::hex(0x14162bff);
        settings.bindings.axis("move", ["a/d", "left/right", "pad left x"]);
        settings.bindings.action("go", ["space", "mouse left", "pad south"]);
        settings.tables.push(&TUNE);
    }

    fn types(types: &mut Types) {
        types.add::<Brick>();
    }

    fn scenes() -> Vec<String> {
        // To try the end without playing up to it.
        vec!["all".into(), "last".into()]
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let paddle = world.spawn("paddle");
        world.with(paddle, Transform2::at(Vec2::new(0., PADDLE)));
        let ball = world.spawn("ball");
        world.with(ball, Transform2::at(Vec2::new(0., PADDLE + 0.4)));
        for row in 0..5 {
            for column in 0..11 {
                if start.scene.as_deref() == Some("last") && (row, column) != (4, 5) {
                    continue;
                }
                let brick = world.spawn(&format!("brick {row} {column}"));
                let at = Vec2::new((column as f32 - 5.) * 1.4, 3.4 - row as f32 * 0.62);
                world.with(brick, Transform2::at(at)).with(brick, Brick { row });
            }
        }
        let random = start.random.clone();
        Ok(Self {
            world,
            random,
            paddle,
            ball,
            velocity: Vec2::ZERO,
            sparks: Vec::new(),
            score: 0,
            broken: 0,
            balls: 3,
            over: None,
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let dt = step.seconds as f32;
        let mut paddle = self.place(self.paddle);
        let most = TUNE.paddle_speed * dt;
        for command in step.commands {
            match command {
                Command::Move(by) => paddle.x += by.clamp(-1., 1.) * most,
                Command::To(x) => paddle.x += (x - paddle.x).clamp(-most, most),
                Command::Go if self.over.is_some() => {
                    if let Ok(next) = Self::new(&mut step.start(self.random.bits(), None)) {
                        *self = next;
                    }
                    return;
                }
                Command::Go if self.velocity == Vec2::ZERO => {
                    let side = self.random.range(-0.5, 0.5) as f32;
                    self.velocity = Vec2::new(side, 1.).normalized() * f64::from(TUNE.ball_speed);
                    step.sound("shoot", ()).volume = 0.5;
                }
                Command::Go => {}
            }
        }
        let reach = (FIELD.x - TUNE.paddle_width) * 0.5;
        paddle.x = paddle.x.clamp(-reach, reach);
        self.world.with(self.paddle, Transform2::at(paddle));
        self.sparks.retain_mut(|spark| {
            spark.velocity.y -= 14. * dt;
            spark.at += spark.velocity * step.seconds;
            spark.left -= dt;
            spark.left > 0.
        });
        if self.velocity == Vec2::ZERO {
            self.world.with(self.ball, Transform2::at(paddle + Vec2::new(0., 0.4)));
        } else if self.over.is_none() {
            // In small steps, so that a fast ball does not jump through a brick.
            for _ in 0..4 {
                self.fly(step, paddle, step.seconds / 4.);
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let by = input.axis("move") as f32;
        if by != 0. {
            send.push(Command::Move(by));
        } else if input.motion() != Vec2::ZERO || input.held("mouse left") {
            send.push(Command::To(input.pointer_in(Vec2::ZERO, f64::from(FIELD.y)).x));
        }
        if input.pressed("go") {
            send.push(Command::Go);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let [paddle, ball] = [self.paddle, self.ball].map(|entity| frame.place2(entity).position);
        let mut field = frame.flat(Vec2::ZERO, f64::from(FIELD.y));
        field.rect(Vec2::ZERO, FIELD, Color::hex(0x1d2040ff));
        for (entity, brick) in self.world.all::<Brick>() {
            let at = self.place(entity);
            let color = Color::hex(COLORS[brick.row as usize % COLORS.len()]);
            field.rounded(at - Vec2::new(0., 0.06), BRICK, 0.12, color.darkened(0.35));
            field.rounded(at, BRICK, 0.12, color);
        }
        for spark in &self.sparks {
            let color = Color::hex(COLORS[spark.row as usize % COLORS.len()]);
            field.circle(spark.at, 0.09 * spark.left.min(0.5) * 2., color);
        }
        field.rounded(paddle, Vec2::new(TUNE.paddle_width, 0.32), 0.16, Color::hex(0xe8eaf6ff));
        field.circle(ball, BALL * 2.2, Color::WHITE.with_alpha(0.08));
        field.circle(ball, BALL, Color::WHITE);
        frame.text(&self.score.to_string(), Vec2::new(40., 838.), 40., Color::WHITE);
        for i in 0..self.balls {
            frame.circle(Vec2::new(1560. - i as f32 * 34., 862.), 11., Color::WHITE.with_alpha(0.8));
        }
        match self.over {
            Some(End::Won) => frame.title("Clear!", &format!("{} points. Space for another round", self.score)),
            Some(End::Lost) => frame.title("Over", "Space to try again"),
            None if self.velocity == Vec2::ZERO => {
                frame.text_centered("Space to shoot", Vec2::new(800., 560.), 30., Color::WHITE.with_alpha(0.6));
            }
            None => {}
        }
    }
}

impl Bricks {
    fn place(&self, entity: Entity) -> Vec2 {
        self.world.get::<Transform2>(entity).map_or(Vec2::ZERO, |at| at.position)
    }

    fn fly(&mut self, step: &mut Step<Command>, paddle: Vec2, dt: f64) {
        let mut at = self.place(self.ball) + self.velocity * dt;
        let side = FIELD * 0.5 - Vec2::new(BALL, BALL);
        if at.x.abs() > side.x && at.x * self.velocity.x > 0. {
            self.velocity.x = -self.velocity.x;
            step.sound("blip", ()).volume = 0.4;
        }
        if at.y > side.y && self.velocity.y > 0. {
            self.velocity.y = -self.velocity.y;
            step.sound("blip", ()).volume = 0.4;
        }
        if self.velocity.y < 0. && touches(at, paddle, Vec2::new(TUNE.paddle_width, 0.32)).is_some() {
            // Where it hits decides where it goes.
            let off = ((at.x - paddle.x) / (TUNE.paddle_width * 0.5)).clamp(-1., 1.);
            self.velocity = Vec2::new(off * 1.2, 1.).normalized() * self.velocity.length();
            step.sound("blip", ()).pitch = 1.5;
        }
        let mut hit = None;
        self.world.each::<(&Transform2, &Brick)>(|entity, (place, brick)| {
            if hit.is_none()
                && let Some(normal) = touches(at, place.position, BRICK)
            {
                hit = Some((entity, place.position, brick.row, normal));
            }
        });
        if let Some((brick, place, row, normal)) = hit {
            self.break_brick(step, brick, place, row);
            let into = self.velocity.dot(normal);
            if into < 0. {
                self.velocity -= normal * (2. * into);
            }
        }
        if at.y < -FIELD.y * 0.5 - 1. {
            self.balls -= 1;
            self.velocity = Vec2::ZERO;
            step.sound(if self.balls == 0 { "lose" } else { "hurt" }, ());
            step.log(json!({"lost": "ball", "left": self.balls}));
            if self.balls == 0 {
                self.over = Some(End::Lost);
            }
            step.cut(self.ball);
            at = paddle + Vec2::new(0., 0.4);
        }
        self.world.with(self.ball, Transform2::at(at));
    }

    fn break_brick(&mut self, step: &mut Step<Command>, brick: Entity, at: Vec2, row: u32) {
        self.world.despawn(brick);
        self.broken += 1;
        self.score += 10 * (5 - row.min(4));
        let speed = self.velocity.length();
        self.velocity *= (speed + f64::from(TUNE.faster)) / speed;
        step.sound("hit", ()).pitch = 1.4 - row as f32 * 0.1;
        step.log(json!({"broken": self.broken, "score": self.score}));
        for _ in 0..10 {
            let from = at + Vec2::new(self.random.range(-0.6, 0.6) as f32, self.random.range(-0.2, 0.2) as f32);
            let velocity = self.random.direction2() * self.random.range(1., 4.);
            self.sparks.push(Spark { at: from, velocity, row, left: self.random.range(0.3, 0.8) as f32 });
        }
        if self.world.all::<Brick>().next().is_none() {
            self.over = Some(End::Won);
            step.sound("win", ());
        }
    }
}

/// Which way a ball leaves a box that it touches.
fn touches(ball: Vec2, center: Vec2, size: Vec2) -> Option<Vec2> {
    let from = ball - center;
    let half = size * 0.5;
    let nearest = Vec2::new(from.x.clamp(-half.x, half.x), from.y.clamp(-half.y, half.y));
    let away = from - nearest;
    (away.length() < f64::from(BALL)).then(|| match away.is_zero_approx() {
        true => Vec2::new(0., from.y.signum()),
        false => away.normalized(),
    })
}

fn main() {
    agentengine_game::run::<Bricks>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_game::Play;

    #[test]
    fn a_paddle_below_the_ball_clears_the_field() -> Result<()> {
        let mut play = Play::<Bricks>::scene(1, "last")?;
        play.press("go").step(1);
        for _ in 0..3000 {
            let ball = play.game().place(play.game().ball);
            play.send(Command::To(ball.x)).step(1);
            if play.game().over.is_some() {
                break;
            }
        }
        assert!(play.game().over == Some(End::Won) && play.shows("Clear!")?);
        // Again from the start, with all bricks.
        play.press("go").step(1);
        assert_eq!(play.game().world.all::<Brick>().count(), 55);
        play.check()
    }

    #[test]
    fn three_lost_balls_end_the_game() -> Result<()> {
        let mut play = Play::<Bricks>::new(2)?;
        for left in [2, 1, 0] {
            play.press("go").step(1);
            while play.game().balls > left {
                // Always where the ball is not.
                let ball = play.game().place(play.game().ball);
                play.send(Command::To(if ball.x > 0. { -8. } else { 8. })).step(1);
                assert!(play.tick() < Tick(20_000));
            }
        }
        assert!(play.shows("Space to try again")?);
        Ok(())
    }
}
