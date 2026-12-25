//! Three games in one, which need most of what there is: an adventure in a dark cellar, shots in bright snow, and a race.
use crate::kit::doors;
use crate::kit::hud::{Chart, Hud};
use crate::kit::pickup::{self, Usable};
use crate::kit::plan::Plan;
use crate::kit::third_person::{self, Wish};
use agentengine_game::math::real;
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub show: Show,
    pub hud: Hud,
    pub me: Own,
    pub time: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Show {
    Adventure,
    Shots,
    Race,
}

/// What a game knows of its player.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Own {
    pub health: f32,
    pub stamina: f32,
    pub coins: u32,
    pub keys: u32,
    pub shots: u32,
    pub spare: u32,
    /// Ticks until the weapon is loaded.
    pub loads: u32,
    pub heat: f32,
    pub points: f64,
    pub times: u32,
    pub lasts: f32,
    pub boss: f32,
}
const OWN: Own = Own {
    health: 100.,
    stamina: 1.,
    coins: 0,
    keys: 0,
    shots: 24,
    spare: 72,
    loads: 0,
    heat: 0.,
    points: 0.,
    times: 1,
    lasts: 0.,
    boss: 1.,
};
/// How long the weapon takes to load, in ticks.
const LOADS: u32 = 80;

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Show(Show),
    Shoot,
    Load,
    Use,
    /// Somebody hurts the player, from this side in degrees: 90 is the right one.
    Hurt(f64),
    /// Somebody says something.
    Talk,
}

impl Game for Demo {
    const NAME: &str = "hud";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Over the game".into();
        third_person::keys(&mut settings.bindings);
        let keys = &mut settings.bindings;
        keys.action("next", ["n", "pad select"]).action("fire", ["mouse left", "pad right trigger"]);
        keys.action("load", ["r", "pad north"]).action("use", ["e", "pad west"]).action("hurt", ["h", "pad down"]);
        keys.action("talk", ["t", "pad up"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let hud = Hud::default();
        let mut game = Self {
            world: start.load("ui/hud")?,
            physics: Physics::default(),
            show: Show::Adventure,
            hud,
            me: OWN,
            time: 0.,
        };
        game.chart();
        Ok(game)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        self.time += step.seconds;
        self.hud.step(step.seconds);
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Show(show) => self.go(*show, step),
                Command::Shoot => self.shoot(),
                Command::Load if self.me.loads == 0 => self.me.loads = LOADS,
                Command::Load => {}
                Command::Use => self.open(step),
                Command::Hurt(angle) => self.hurt(*angle),
                Command::Talk => {
                    let text = "The light goes down behind the hills. If we want to be at the hut before the snow comes, \
                                we should go now.";
                    self.hud.speaks("Mira", text, 0.);
                    self.hud.speaks("Oskar", "One moment.", 0.);
                }
            }
        }
        let told = third_person::step(&mut self.world, step);
        doors::step(&mut self.world, step, &self.physics);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        self.calm(step.seconds as f32);
        self.name();
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        let next = match self.show {
            Show::Adventure => Show::Shots,
            Show::Shots => Show::Race,
            Show::Race => Show::Adventure,
        };
        let all = [
            ("next", Command::Show(next)),
            ("fire", Command::Shoot),
            ("load", Command::Load),
            ("use", Command::Use),
            ("hurt", Command::Hurt(self.time * 100.)),
            ("talk", Command::Talk),
        ];
        send.extend(all.into_iter().filter(|(key, _)| input.pressed(key)).map(|(_, command)| command));
    }
    fn mouse(&self) -> Mouse {
        Mouse::Captured
    }

    fn draw(&self, frame: &mut Frame) {
        self.hud.draw(frame);
    }
}

impl Demo {
    fn place(&self) -> Vec3 {
        self.world.find("player").map_or(Vec3::ZERO, |player| self.world.global(player).origin)
    }
    /// What can be opened from here.
    fn chest(&self) -> Option<Entity> {
        doors::nearest(&self.world, self.world.find("player")?)
    }

    /// Who can be talked to from here.
    fn friend(&self) -> Option<Entity> {
        pickup::nearest(&self.world, self.world.find("player")?)
    }

    /// All that is seen, in every tick.
    fn name(&mut self) {
        let (here, chest, friend) = (self.place(), self.chest(), self.friend());
        let (me, hud) = (&self.me, &mut self.hud);
        match self.show {
            Show::Adventure => {
                hud.hearts(me.health / 20., 5.);
                hud.bar("stamina", me.stamina);
                hud.count("coin", me.coins, None);
                hud.count("key", me.keys, Some(3));
                hud.map(here, 14.);
                hud.mark("goal", Vec3::new(16.5, 0., -4.5)).point();
                if let Some(chest) = chest {
                    let above = self.world.global(chest).origin + Vec3::new(0., 1.3, 0.);
                    hud.sign(above, "use", "Open");
                } else if let Some((it, own)) = friend.and_then(|it| Some((it, self.world.get::<Usable>(it)?))) {
                    let above = pickup::middle(&self.world, it) + Vec3::new(0., 0.4, 0.);
                    hud.sign(above, "use", &format!("{} {}", own.text, own.name));
                }
            }
            Show::Shots => {
                hud.bar("health", me.health / 100.).text(&format!("{:.0}", me.health));
                hud.bar("guard", me.stamina);
                hud.shots(me.shots, 24, Some(me.spare));
                let loads = (me.loads > 0).then(|| 1. - f64::from(me.loads) / f64::from(LOADS));
                hud.crosshair(0.6 + me.heat).loads(loads);
                hud.boss("The Old Bear", me.boss);
                hud.compass(here);
                hud.mark("goal", Vec3::new(20., 1.5, -40.)).point();
                hud.mark("foe", Vec3::new(-14., 1., -20.));
                hud.score(me.points);
                hud.times(me.times, me.lasts);
            }
            Show::Race => {
                let time = self.time;
                hud.starts(3. - time);
                hud.race(1 + (time / 30.) as u32, 3, 4 - (time / 12.).min(3.) as u32, 8);
                hud.clock((time - 3.).max(0.));
                hud.score(me.points);
                hud.map(here, 60.).at(Anchor::BottomRight);
                for (i, foe) in [[8., -14.], [-6., -20.], [-22., 6.]].into_iter().enumerate() {
                    let color = [0xff6a62ff, 0x6bb8ffff, 0x63d98aff][i];
                    hud.mark("pawn", Vec3::new(foe[0], 0., foe[1])).color(Color::hex(color));
                }
                if time < 12. {
                    hud.hint("jump", "Jump over the snow");
                }
            }
        }
    }

    /// The ground on the map.
    fn chart(&mut self) {
        self.hud.chart = match self.world.first::<Plan>() {
            Some((level, plan)) => Chart::rows(&plan.rows, plan.cell, self.world.global(level).origin),
            None => {
                let ways =
                    [[0., 24.], [26., 18.], [34., -8.], [14., -20.], [4., -36.], [-22., -30.], [-34., 0.], [-20., 24.]];
                Chart::way(ways.map(|[x, z]| Vec3::new(x, 0., z)), 7.)
            }
        };
    }

    fn go<C>(&mut self, show: Show, step: &mut Step<C>) {
        let scene = if show == Show::Adventure { "ui/hud" } else { "ui/hud-snow" };
        let mut world = step.start(0, None).world();
        if step.load_scene(&mut world, scene) {
            step.cut_all();
            (self.world, self.physics, self.show, self.time) = (world, Physics::default(), show, 0.);
            (self.hud, self.me) = (Hud::default(), OWN);
            self.chart();
        }
    }

    fn shoot(&mut self) {
        let me = &mut self.me;
        if me.shots == 0 || me.loads > 0 || self.show != Show::Shots {
            return;
        }
        me.shots -= 1;
        me.heat = (me.heat + 0.9).min(4.);
        if !me.shots.is_multiple_of(3) {
            me.boss = (me.boss - 0.06).max(0.);
            me.times = (me.times + u32::from(me.shots.is_multiple_of(2))).min(9);
            (me.lasts, me.points) = (1., me.points + 50. * f64::from(me.times));
            self.hud.hit(me.boss <= 0.);
        }
        if me.boss <= 0. {
            me.boss = 1.;
            self.hud.say("crown", "The Old Bear sleeps again");
        }
    }

    fn hurt(&mut self, angle: f64) {
        let Some(camera) = self.world.find("camera") else { return };
        let place = self.world.global(camera);
        let turned = place.basis.x() * real::sin(angle.to_radians()) - place.basis.z() * real::cos(angle.to_radians());
        self.me.health = (self.me.health - 18.).max(4.);
        self.hud.hurt(0.6, Some((place.origin + turned * 6.).into()));
    }

    fn open<C>(&mut self, step: &mut Step<C>) {
        if let Some(chest) = self.chest() {
            doors::touch(&mut self.world, step, chest, &[]);
            self.me.coins += 25;
            self.me.keys += 1;
            self.hud.say("coin", "25 coins");
            self.hud.say("key", "A key that is cold to the touch");
        } else if self.friend().is_some() {
            self.hud.speaks("Oskar", "The chest at the end of the hall is not locked.", 0.);
        } else {
            self.hud.say("lock", "Nothing here can be opened");
        }
    }

    /// What gets less and more by itself.
    fn calm(&mut self, seconds: f32) {
        let me = &mut self.me;
        me.heat = (me.heat - seconds * 5.).max(0.);
        me.lasts = (me.lasts - seconds / 3.).max(0.);
        if me.lasts <= 0. {
            me.times = 1;
        }
        if me.loads > 0 {
            me.loads -= 1;
            if me.loads == 0 {
                let given = (24 - me.shots).min(me.spare);
                (me.shots, me.spare) = (me.shots + given, me.spare - given);
            }
        }
        me.health = (me.health + seconds).min(100.);
        let runs = self.world.find("player").and_then(|player| self.world.get::<Character>(player));
        let speed = runs.map_or(0., |body| body.velocity.length() as f32);
        me.stamina = (me.stamina + seconds * if speed > 5. { -0.25 } else { 0.2 }).clamp(0., 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::hud::Place;

    /// So many ticks, in each of which the same is named.
    fn ticks(hud: &mut Hud, many: u32, name: impl Fn(&mut Hud)) {
        for _ in 0..many {
            hud.step(1. / 60.);
            name(hud);
        }
    }

    #[test]
    fn what_is_not_named_goes_away() {
        let mut hud = Hud::default();
        ticks(&mut hud, 60, |hud| {
            hud.hearts(3., 5.);
            hud.count("coin", 2, None);
        });
        assert!(hud.parts.iter().all(|part| part.seen == 1.), "{:?}", hud.parts);
        ticks(&mut hud, 60, |hud| _ = hud.hearts(3., 5.));
        let seen: Vec<(&str, f64)> = hud.parts.iter().map(|part| (part.name.as_str(), part.seen)).collect();
        assert_eq!(seen, [("heart", 1.), ("coin", 0.)]);
        // It comes back where it was, and nothing jumps because of what has changed since.
        ticks(&mut hud, 1, |hud| _ = hud.count("coin", 90, None));
        assert_eq!((hud.parts[1].shown, hud.parts[1].jump), (90., 0.));
    }

    #[test]
    fn a_bar_shows_what_was_lost() {
        let mut hud = Hud::default();
        ticks(&mut hud, 60, |hud| _ = hud.bar("health", 1.));
        ticks(&mut hud, 20, |hud| _ = hud.bar("health", 0.4));
        let bar = &hud.parts[0];
        assert!(bar.shown < 0.5 && bar.trail > 0.95 && bar.jump > 0., "{bar:?}");
        ticks(&mut hud, 120, |hud| _ = hud.bar("health", 0.4));
        let bar = &hud.parts[0];
        assert!((bar.shown - 0.4).abs() < 0.01 && (bar.trail - 0.4).abs() < 0.01 && bar.jump == 0., "{bar:?}");
    }

    #[test]
    fn points_count_up_and_messages_wait_for_each_other() {
        let mut hud = Hud::default();
        ticks(&mut hud, 30, |hud| _ = hud.score(100.));
        ticks(&mut hud, 2, |hud| _ = hud.score(400.));
        let score = &hud.parts[0];
        assert!(score.gained == 300. && score.shown > 100. && score.shown < 300., "{score:?}");
        (0..9).for_each(|i| hud.say("coin", &format!("{i}")));
        ticks(&mut hud, 60, |_| {});
        let ages: Vec<bool> = hud.messages.iter().map(|message| message.age > 0.).collect();
        assert_eq!(ages, [true, true, true, true, false, false, false, false, false]);
        ticks(&mut hud, 60 * 9, |_| {});
        assert!(hud.messages.is_empty(), "{:?}", hud.messages);
    }

    /// A level of rows is a map of the ground, in the same places as its walls.
    #[test]
    fn rows_become_a_map() {
        let chart = Chart::rows("####\n#..#\n#.##\n####", 2., Vec3::new(10., 0., 0.));
        let sides = |shape: &Vec<Vec2>| (shape[0], shape[2]);
        let grounds: Vec<(Vec2, Vec2)> = chart.grounds.iter().map(sides).collect();
        assert_eq!(grounds, [(Vec2::new(12., -6.), Vec2::new(16., -4.)), (Vec2::new(12., -4.), Vec2::new(14., -2.))]);
        let long: f64 = chart.walls.iter().map(|[from, to]| (*to - *from).length()).sum();
        assert_eq!(long, 16., "all around: {:?}", chart.walls);
    }

    /// The three shows, and that a sign has the key that is meant.
    #[test]
    fn everything_is_seen_over_a_game() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(60);
        assert!(play.shows("0 / 3")?);
        let world = &mut play.game_mut().world;
        let chest = world.all::<doors::Opens>().find(|(_, opens)| opens.by == doors::By::Hand).unwrap().0;
        let place = world.global(chest).origin;
        let player = world.find("player").unwrap();
        world.get_mut::<Transform>(player).unwrap().position = place + Vec3::new(0., 0.1, 1.2);
        play.step(40);
        assert!(play.shows("Open")?);
        play.press("use").step(30);
        assert!(play.shows("25 coins")? && play.game().me.coins == 25);
        let world = &mut play.game_mut().world;
        let place = world.global(world.find("friend").unwrap()).origin;
        world.get_mut::<Transform>(player).unwrap().position = place + Vec3::new(-1.4, 0.1, 0.);
        play.step(40);
        assert!(play.shows("Talk to Oskar")? && !play.shows("Open")?);
        play.press("use").step(30);
        assert!(play.shows("is not locked")?);

        play.send(Command::Show(Show::Shots)).step(60).press("fire").step(2);
        assert!(play.shows("The Old Bear")? && play.shows("23")? && play.game().hud.cross.hit > 0.);
        play.press("hurt").step(2);
        assert!(matches!(play.game().hud.harms[0].from, Some(Place::Space(_))));
        play.send(Command::Show(Show::Race)).step(60 * 3 + 20);
        assert!(play.shows("Go!")? && play.shows("4th")? && play.shows("Lap 1 / 3")?);
        play.check()
    }
}
