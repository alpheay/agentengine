//! Clear a yard of its guards. A flat game seen from above, with a goal for the bots of `agentengine playtest`: they
//! walk to the nearest guard, around the walls, and strike.
//!
//! `cargo run -p agentengine-game --example yard`
use agentengine_game::{Bot, Tuning, nav::Grid, prelude::*};

const YARD: [&str; 9] = [
    "................",
    ".f....#......f..",
    "......#.........",
    "..#####...###...",
    "............#...",
    "...###......#.f.",
    ".....#..........",
    ".H...#....f.....",
    "................",
];
/// How wide everybody is.
const RADIUS: f64 = 0.32;

#[derive(Reflect)]
struct Tune {
    hero: HeroTune,
    foe: FoeTune,
}
#[derive(Reflect)]
struct HeroTune {
    #[reflect(min = 0)]
    speed: f64,
    #[reflect(min = 0)]
    reach: f64,
    rest: u32,
}
#[derive(Reflect)]
struct FoeTune {
    #[reflect(min = 0)]
    speed: f64,
    #[reflect(min = 0)]
    harm: f64,
    #[reflect(min = 1)]
    wind: u32,
}
static TUNE: Tuning<Tune> = Tuning::new("examples/yard.toml", include_str!("yard.toml"));

#[derive(Clone, Reflect)]
struct Yard {
    world: World,
    grid: Grid,
}

#[derive(Clone, Reflect)]
enum Command {
    /// From -1 to 1, to the right and up.
    Walk {
        x: f64,
        y: f64,
    },
    Strike,
    Again,
}

#[derive(Clone, Reflect, Component)]
struct Hero {
    health: f64,
    /// Ticks until the next strike.
    rest: u32,
}
#[derive(Clone, Reflect, Component)]
struct Foe {
    health: u32,
    /// Ticks until its blow falls, while it swings.
    blow: Option<u32>,
}

impl Game for Yard {
    const NAME: &str = "yard";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Yard".into();
        settings.background = Color::hex(0x1b2119ff);
        settings.bindings.axis("right", ["a/d", "left/right", "pad left x"]);
        settings.bindings.axis("up", ["s/w", "down/up", "pad left y"]);
        settings.bindings.action("strike", ["space", "mouse left", "pad south"]);
        settings.tables.push(&TUNE);
    }
    fn types(types: &mut Types) {
        types.add::<Hero>().add::<Foe>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        for (y, row) in YARD.iter().rev().enumerate() {
            for (x, letter) in row.chars().enumerate() {
                let at = Transform2::at(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                if letter == 'H' {
                    let hero = world.spawn("hero");
                    world.with(hero, at).with(hero, Hero { health: 100., rest: 0 });
                } else if letter == 'f' {
                    let foe = world.spawn("foe");
                    world.with(foe, at).with(foe, Foe { health: 2, blow: None });
                }
            }
        }
        Ok(Self { world, grid: Grid::from_rows(&YARD.map(|row| row.replace(['H', 'f'], ".")))? })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let Some((entity, mut hero, mut at)) = self.hero() else { return };
        if step.commands.iter().any(|command| matches!(command, Command::Again)) && (self.is_won() || self.is_lost()) {
            if let Ok(next) = Self::new(&mut step.start(0, None)) {
                *self = next;
            }
            return;
        }
        if self.is_won() || self.is_lost() {
            return;
        }
        hero.rest = hero.rest.saturating_sub(1);
        let mut strikes = false;
        for command in step.commands {
            match command {
                Command::Walk { x, y } => {
                    let way = Vec2::new(*x as f32, *y as f32).limit_length(1.);
                    at = self.walk(at, way * (TUNE.hero.speed * step.seconds));
                }
                Command::Strike if hero.rest == 0 => (strikes, hero.rest) = (true, TUNE.hero.rest),
                _ => {}
            }
        }
        if strikes {
            step.sound("whoosh", at);
        }
        for foe in self.world.having::<&Foe>() {
            let (Some(place), Some(own)) = (self.place(foe), self.world.get::<Foe>(foe)) else { continue };
            let (mut place, mut own) = (place, own.clone());
            let far = place.distance_to(at);
            if strikes && far < TUNE.hero.reach {
                own.health -= 1;
                // A hit stops its blow and throws it back.
                own.blow = None;
                place = self.walk(place, (place - at).normalized() * 0.8);
                step.sound("hit", place);
                step.effect(&mut self.world, "sparks", place);
            }
            if own.health == 0 {
                self.world.despawn(foe);
                continue;
            }
            own.blow = match own.blow {
                Some(1) => {
                    if far < 1.3 {
                        hero.health = (hero.health - TUNE.foe.harm).max(0.);
                        step.sound("hurt", at);
                    }
                    None
                }
                Some(left) => Some(left - 1),
                None if far < 1. => Some(TUNE.foe.wind),
                None => {
                    if let Some(next) = self.way(place, at).get(1) {
                        let way = (*next - place).limit_length(1.);
                        place = self.walk(place, way.normalized() * (TUNE.foe.speed * step.seconds));
                    }
                    None
                }
            };
            self.world.with(foe, Transform2::at(place)).with(foe, own);
        }
        self.world.with(entity, Transform2::at(at)).with(entity, hero);
        if self.is_won() {
            step.sound("win", ());
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        let way = input.vector("right", "up");
        if way != Vec2::ZERO {
            send.push(Command::Walk { x: way.x(), y: way.y() });
        }
        if input.pressed("strike") {
            send.push(if self.is_won() || self.is_lost() { Command::Again } else { Command::Strike });
        }
    }

    // This is all that the bots know about the game. The first three lines are enough for a report, with the rest they
    // play as it is meant.
    fn playtest(&self, bot: &mut Bot) {
        bot.won(self.is_won());
        bot.lost(self.is_lost());
        bot.value("health", self.hero().map_or(0., |(_, hero, _)| hero.health));
        let Some((entity, foe)) = bot.nearest::<Foe>(&self.world) else { return };
        if bot.distance(foe) < TUNE.hero.reach {
            bot.press("strike");
        }
        let swings = self.world.get::<Foe>(entity).is_some_and(|foe| foe.blow.is_some());
        let waits = self.hero().is_some_and(|(_, hero, _)| hero.rest > 0);
        // Looking for a way costs time, so only when somebody is about to act.
        bot.plan(|bot| {
            let Some(at) = bot.at() else { return };
            if swings && waits {
                bot.go(at + (at - foe));
            } else {
                bot.follow(self.way(Vec2::new(at.x, at.y), Vec2::new(foe.x, foe.y)));
            }
        });
    }

    fn draw(&self, frame: &mut Frame) {
        let mut yard = frame.flat(Vec2::new(8., 4.5), 10.);
        for cell in self.grid.cells() {
            let wall = self.grid.is_blocked(cell);
            let color = if wall { 0x6d6a5cff } else { 0x2c3828ff };
            yard.rect(self.grid.center(cell), Vec2::splat(if wall { 1. } else { 0.96 }), Color::hex(color));
        }
        let foes: Vec<(Vec2, Foe)> =
            self.world.all::<Foe>().filter_map(|(entity, foe)| Some((self.place(entity)?, foe.clone()))).collect();
        for (at, foe) in foes {
            let near = foe.blow.map_or(0., |left| 1. - left as f32 / TUNE.foe.wind as f32);
            yard.circle(at, RADIUS as f32, Color::hex(if foe.health > 1 { 0xc8553dff } else { 0x8f4a3cff }));
            yard.ring(at, RADIUS as f32 + near * 0.7, 0.05, Color::hex(0xffd166ff).with_alpha(near.into()));
        }
        let Some((_, hero, at)) = self.hero() else { return };
        yard.circle(at, RADIUS as f32, Color::hex(0x8ecae6ff));
        if hero.rest + 6 > TUNE.hero.rest {
            yard.ring(at, TUNE.hero.reach as f32 - 0.2, 0.08, Color::WHITE.with_alpha(0.6));
        }
        frame.text(&format!("Health {:.0}", hero.health), Vec2::new(24., 16.), 30., Color::WHITE);
        if self.is_won() || self.is_lost() {
            frame.title(if self.is_won() { "The yard is yours" } else { "Fallen" }, "Space for another try");
        }
    }
}

impl Yard {
    fn is_won(&self) -> bool {
        self.world.all::<Foe>().next().is_none()
    }
    fn is_lost(&self) -> bool {
        self.hero().is_none_or(|(_, hero, _)| hero.health <= 0.)
    }
    fn hero(&self) -> Option<(Entity, Hero, Vec2)> {
        let (entity, hero) = self.world.first::<Hero>()?;
        Some((entity, hero.clone(), self.place(entity)?))
    }
    fn place(&self, entity: Entity) -> Option<Vec2> {
        self.world.get::<Transform2>(entity).map(|place| place.position)
    }
    /// The corners of the way around the walls, with both ends.
    fn way(&self, from: Vec2, to: Vec2) -> Vec<Vec2> {
        let cells = self.grid.path(self.grid.cell_at(from), self.grid.cell_at(to)).unwrap_or_default();
        let mut way: Vec<Vec2> = self.grid.smooth(&cells).into_iter().map(|cell| self.grid.center(cell)).collect();
        if let [first, .., last] = way.as_mut_slice() {
            (*first, *last) = (from, to);
        }
        way
    }
    /// Along a wall, not into it.
    fn walk(&self, at: Vec2, by: Vec2) -> Vec2 {
        let fits = |at: Vec2| {
            let corners = [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)];
            corners.iter().all(|(x, y)| !self.grid.is_blocked(self.grid.cell_at(at + Vec2::new(*x, *y) * RADIUS)))
        };
        let mut at = at;
        for by in [Vec2::new(by.x, 0.), Vec2::new(0., by.y)] {
            if fits(at + by) {
                at += by;
            }
        }
        at
    }
}

fn main() {
    agentengine_game::run::<Yard>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_game::Play;

    #[test]
    fn who_strikes_in_time_wins_and_who_stands_still_falls() -> Result<()> {
        let mut play = Play::<Yard>::new(1)?;
        play.until(60 * 60, |game| game.is_lost())?;
        assert!(play.shows("Fallen")?);
        play.press("strike").step(2);
        assert!(!play.game().is_lost());
        // Whoever strikes all the time lets nobody finish a blow.
        while !play.game().is_won() && play.tick() < Tick(60 * 60) {
            play.send(Command::Strike).step(1);
        }
        assert!(play.game().is_won(), "{:?}", play.game().hero().map(|(_, hero, _)| hero.health));
        play.check()
    }
}
