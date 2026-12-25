//! Three take turns. What a turn does is decided at once, and the queue shows it.
use crate::kit::queue::{self, Moment, Queue};
use agentengine_game::prelude::*;

const COLORS: [&str; 3] = ["green", "pink", "yellow"];
const MOST: i32 = 60;
/// How long the bar of somebody unhurt is.
const LONG: f32 = 1.18;
const FAST: f64 = 3.;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub homes: [Vec2; 3],
    pub queue: Queue<Shown>,
    /// What is left of each. The rules know it at once.
    pub life: [i32; 3],
    /// What the bars show, which is what the player has seen.
    pub seen: [i32; 3],
    pub turn: usize,
    /// Whom the green one will strike.
    pub target: usize,
    pub fast: bool,
    pub random: Random,
}

/// What the player sees of a turn, piece by piece.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Shown {
    Run { who: usize, from: Vec2, to: Vec2 },
    Strike { who: usize, whom: usize },
    Harm { whom: usize, harm: i32 },
    Fall { whom: usize },
    Cheer { who: usize },
    Again,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Choose the other one.
    Other,
    Strike,
    Fast(bool),
    Skip,
}

impl Demo {
    fn figure(&self, who: usize) -> Option<Entity> {
        self.world.find(COLORS[who])
    }
    fn others(&self, who: usize) -> impl Iterator<Item = usize> + '_ {
        (1..3).map(move |by| (who + by) % 3).filter(|other| self.life[*other] > 0)
    }

    /// The rules. Here everything happens at once, and the queue gets what there is to see.
    fn strike(&mut self, whom: usize) {
        let who = self.turn;
        let harm = self.random.whole(14, 27) as i32;
        self.life[whom] = (self.life[whom] - harm).max(0);

        let (from, side) = (self.homes[who], (self.homes[who].x - self.homes[whom].x).signum());
        let to = self.homes[whom] + Vec2::new(side * 1.05, -0.02);
        self.queue.push(Shown::Run { who, from, to }, 0.55);
        self.queue.push(Shown::Strike { who, whom }, 0.24);
        self.queue.push(Shown::Harm { whom, harm }, 0.55);
        if self.life[whom] == 0 {
            self.queue.push(Shown::Fall { whom }, 0.8);
        }
        self.queue.push(Shown::Run { who, from: to, to: from }, 0.5);
        self.queue.pause(0.2);

        let next = self.others(who).next();
        self.turn = next.unwrap_or(0);
        if next.is_none() {
            self.queue.push(Shown::Cheer { who }, 2.2);
            self.queue.push(Shown::Again, 0.);
        }
    }

    /// The picture. It is called for whatever is seen in this tick.
    fn show<C>(&mut self, step: &mut Step<C>, what: &Shown, at: Moment) {
        match *what {
            Shown::Run { who, from, to } => {
                self.play(who, if at.ends { "idle" } else { "run" });
                self.look(who, if at.ends { self.homes[who].x < 0. || who == 2 } else { to.x > from.x });
                self.put(who, from.lerp(to, queue::ease(at.share)));
            }
            Shown::Strike { who, whom } if at.begins => {
                self.look(who, self.homes[who].x < self.homes[whom].x);
                self.play(who, "strike");
                step.sound("whoosh", ());
            }
            Shown::Harm { whom, harm } => {
                if at.begins {
                    self.seen[whom] = (self.seen[whom] - harm).max(0);
                    self.play(whom, "hurt");
                    step.sound("hit", ());
                    step.shake(&mut self.world, 0.5, ());
                    let text = Text2 { text: harm.to_string(), size: 0.62, ..Text2::default() };
                    let number = self.world.spawn("number");
                    self.world.with(number, Text2 { layer: 80, outline_width: 0.07, ..text });
                }
                let Some(number) = self.world.find("number") else { return };
                let up = self.homes[whom] + Vec2::new(0., 1.75 + 0.55 * queue::ease(at.share * 2.) as f32);
                self.world.insert(number, Transform2::at(up));
                if at.ends {
                    self.world.despawn(number);
                    self.play(whom, "idle");
                }
            }
            Shown::Fall { whom } if at.begins => {
                self.play(whom, "die");
                step.sound("lose", ()).volume *= 0.5;
            }
            Shown::Cheer { who } if at.begins => {
                self.play(who, "cheer");
                step.sound("win", ());
                step.effect(&mut self.world, "confetti", self.homes[who] + Vec2::new(0., 2.4));
            }
            Shown::Again => {
                (self.life, self.seen, self.turn) = ([MOST; 3], [MOST; 3], 0);
                (0..3).for_each(|who| self.play(who, "idle"));
            }
            _ => {}
        }
    }

    /// The bars, and the arrow over the one that will be struck.
    fn signs(&mut self, tick: Tick) {
        for who in 0..3 {
            let Some(left) = self.world.find(&format!("bar-{}.left", COLORS[who])) else { continue };
            let share = self.seen[who] as f32 / MOST as f32;
            let place = Transform2::at(Vec2::new((share - 1.) * LONG / 2., 0.));
            self.world.with(left, Transform2 { scale: Vec2::new(share, 1.), ..place });
        }
        let Some(choice) = self.world.find("choice") else { return };
        let up = 1.75 + 0.1 * queue::arc((tick.0 % 40) as f64 / 40.) as f32;
        if self.life[self.target] == 0 {
            self.target = 3 - self.target;
        }
        let waits = !self.queue.is_busy();
        let place = if waits { self.homes[self.target] + Vec2::new(0., up) } else { Vec2::new(0., 9.) };
        self.world.with(choice, Transform2::at(place));
    }

    fn play(&mut self, who: usize, clip: &str) {
        let speed = if self.fast { FAST as f32 } else { 1. };
        if let Some(animation) = self.figure(who).and_then(|figure| self.world.get_mut::<SpriteAnimation>(figure)) {
            animation.speed = speed;
            animation.play(clip);
        }
    }
    fn look(&mut self, who: usize, right: bool) {
        if let Some(sprite) = self.figure(who).and_then(|figure| self.world.get_mut::<Sprite>(figure)) {
            sprite.flip_x = !right;
        }
    }
    fn put(&mut self, who: usize, at: Vec2) {
        if let Some(place) = self.figure(who).and_then(|figure| self.world.get_mut::<Transform2>(figure)) {
            place.position = at;
        }
    }
}

impl Game for Demo {
    const NAME: &str = "queue";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Three take turns".into();
        let keys = &mut settings.bindings;
        keys.action("other", ["a", "d", "left", "right", "pad left", "pad right"])
            .label("other", "Choose the other one");
        keys.action("strike", ["space", "pad south"]).label("strike", "Strike");
        keys.action("fast", ["shift", "pad right shoulder"]).label("fast", "Faster");
        keys.action("skip", ["enter", "pad east"]).label("skip", "Skip");
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("feel/queue")?;
        let home = |color| world.find(color).and_then(|one| world.get::<Transform2>(one)).map(|place| place.position);
        let homes = COLORS.map(|color| home(color).unwrap_or_default());
        let (life, seen) = ([MOST; 3], [MOST; 3]);
        Ok(Self {
            world,
            homes,
            queue: Queue::default(),
            life,
            seen,
            turn: 0,
            target: 1,
            fast: false,
            random: start.random.clone(),
        })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Other => self.target = 3 - self.target,
                Command::Strike if !self.queue.is_busy() => {
                    self.strike(self.target);
                    // The two others do not wait for the picture either.
                    while self.turn != 0 && self.others(self.turn).next().is_some() {
                        let whom = self.others(self.turn).max_by_key(|other| self.life[*other]).unwrap_or(0);
                        self.strike(whom);
                    }
                }
                Command::Strike => {}
                Command::Fast(fast) => self.fast = *fast,
                Command::Skip => self.queue.skip_all(),
            }
        }
        // Take it out, because what it shows changes the rest.
        let mut queue = std::mem::take(&mut self.queue);
        queue.speed = if self.fast { FAST } else { 1. };
        queue.play(step.seconds, |what, at| self.show(step, what, at));
        self.queue = queue;
        self.signs(step.tick);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.held("fast") != self.fast {
            send.push(Command::Fast(!self.fast));
        }
        if self.queue.is_busy() {
            // The player waits for the picture, or does not.
            send.extend(input.pressed("skip").then_some(Command::Skip));
            return;
        }
        send.extend(input.pressed("other").then_some(Command::Other));
        send.extend(input.pressed("strike").then_some(Command::Strike));
    }

    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let text = match self.queue.is_busy() {
            true => "Shift: faster    Enter: skip",
            false => "A D: choose    Space: strike",
        };
        ui.anchor(Anchor::Bottom).id("keys").panel(|ui| ui.caption(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is seen in each tick of a quarter of a second, with its share.
    fn seen(queue: &mut Queue<&'static str>, ticks: usize) -> Vec<String> {
        let mut all = Vec::new();
        for _ in 0..ticks {
            let mut now = String::new();
            queue.play(0.25, |what, at| {
                let (first, last) = (if at.begins { "+" } else { "" }, if at.ends { "." } else { "" });
                now += &format!("{first}{what}{:.0}{last} ", at.share * 100.);
            });
            all.push(now.trim().to_owned());
        }
        all
    }

    #[test]
    fn one_comes_after_the_other_and_no_time_is_lost() {
        let mut queue = Queue::default();
        queue.push("a", 0.5);
        queue.push("now", 0.);
        queue.pause(0.375);
        queue.push("b", 0.625);
        assert_eq!(seen(&mut queue, 7), ["+a50", "a100. +now100.", "", "+b20", "b60", "b100.", ""]);
        assert!(!queue.is_busy());
    }

    #[test]
    fn it_can_be_fast_stopped_and_skipped_and_everything_still_arrives() {
        let fill = |queue: &mut Queue<&'static str>| ["a", "b", "c"].iter().for_each(|what| queue.push(what, 1.));
        let mut queue = Queue::default();
        fill(&mut queue);
        queue.speed = 3.;
        assert_eq!(seen(&mut queue, 4), ["+a75", "a100. +b50", "b100. +c25", "c100."]);
        fill(&mut queue);
        queue.speed = 0.;
        assert_eq!(seen(&mut queue, 2), ["+a0", "a0"]);
        queue.speed = 1.;
        queue.skip();
        assert_eq!(seen(&mut queue, 1), ["a100. +b25"]);
        queue.skip_all();
        assert_eq!(seen(&mut queue, 2), ["b100. +c100.", ""]);
    }

    #[test]
    fn a_game_can_take_only_the_beginnings() {
        let mut queue = Queue::default();
        for (what, seconds) in [("a", 0.5), ("with a", 0.), ("b", 0.25)] {
            queue.push(what, seconds);
        }
        let mut told = Vec::new();
        for _ in 0..5 {
            let mut seconds = 0.25;
            while let Some(what) = queue.step(std::mem::take(&mut seconds)) {
                told.push(what);
            }
            told.push("|");
        }
        assert_eq!(told, ["a", "|", "with a", "b", "|", "|", "|", "|"]);
    }

    #[test]
    fn the_rules_are_done_at_once_and_skipping_changes_nothing_of_them() -> Result<()> {
        let end = |skip: bool| -> Result<[i32; 3]> {
            let mut play = Play::<Demo>::new(4)?;
            play.send(Command::Strike).step(1);
            let game = play.game();
            assert_eq!(game.seen, [MOST; 3]);
            assert!(game.life.iter().sum::<i32>() < 3 * MOST - 40 && game.queue.is_busy());
            let decided = game.life;
            // Whoever strikes too early waits.
            play.send(Command::Strike).step(1);
            assert_eq!(play.game().life, decided);
            if skip {
                play.send(Command::Skip).step(1);
            }
            play.until(1200, |game| !game.queue.is_busy())?;
            assert_eq!(play.game().seen, decided);
            play.check()?;
            Ok(decided)
        };
        assert_eq!(end(true)?, end(false)?);
        Ok(())
    }

    #[test]
    fn it_ends_with_one_and_begins_again() -> Result<()> {
        let mut play = Play::<Demo>::new(2)?;
        for _ in 0..12 {
            play.send(Command::Strike).step(1).send(Command::Skip).step(2);
            if play.game().life == [MOST; 3] {
                return play.check();
            }
        }
        panic!("nobody has won: {:?}", play.game().life);
    }
}
