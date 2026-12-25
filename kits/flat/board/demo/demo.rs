//! A small game for one against the computer: throw two dice, walk as far as they say, and take more gold than the other.
use crate::kit::board::{self, Cell, Event, Piece};
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub random: Random,
    pub phase: Phase,
    /// Whose turn it is: 0 is the player.
    pub turn: usize,
    pub gold: [u32; 2],
    /// How far the dice let somebody walk.
    pub points: u32,
    pub over: Option<Cell>,
    /// Ticks until the computer does the next thing, or until it begins anew.
    pub wait: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Phase {
    Throw,
    Rolls,
    Choose,
    Walks,
    Over,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Throw,
    Over(Option<Cell>),
    Go(Cell),
}

const PLAYERS: [&str; 2] = ["blue", "red"];
const DICE: [&str; 2] = ["die-1", "die-2"];

impl Demo {
    fn who(&self) -> Entity {
        self.world.find(PLAYERS[self.turn]).expect("both are in the scene")
    }
    fn coins(&self) -> Vec<(Entity, Cell)> {
        let all = self.world.all::<Piece>().filter(|(who, _)| self.world.label(*who).starts_with("coin"));
        all.filter_map(|(who, piece)| Some((who, piece.cell?))).collect()
    }

    fn throw(&mut self, step: &mut Step<Command>) {
        step.sound("board/dice", ());
        self.points = 0;
        for (number, name) in DICE.into_iter().enumerate() {
            let Some(die) = self.world.find(name) else { continue };
            let side = number as f32;
            let to = Vec2::new(12.5 + side * 1.35, 1.7 + self.random.range(0., 1.6) as f32);
            let from = Vec2::new(9.8 + side, -1.4 + side * 0.4);
            self.points += board::throw(&mut self.world, &mut self.random, die, from, to);
        }
        self.phase = Phase::Rolls;
    }
    fn go(&mut self, to: Cell) {
        let who = self.who();
        let path = board::reach(&self.world, who, self.points).path(to).filter(|path| !path.is_empty());
        if let Some(path) = path {
            board::go(&mut self.world, who, &path);
            self.phase = Phase::Walks;
        }
    }
    /// The computer takes the nearest gold, or walks towards it as far as it can.
    fn think(&mut self, step: &mut Step<Command>) {
        match self.phase {
            Phase::Throw => self.throw(step),
            Phase::Choose => {
                let who = self.who();
                let all = board::reach(&self.world, who, u32::MAX);
                let goal = self.coins().into_iter().filter_map(|(_, cell)| Some((all.cost(cell)?, cell))).min();
                let near = |cell: &Cell| all.cost(*cell).is_some_and(|cost| cost <= self.points);
                let path = goal.and_then(|(_, cell)| all.path(cell)).unwrap_or_default();
                match path.iter().rev().find(|cell| near(cell)) {
                    Some(cell) => self.go(*cell),
                    None => self.next(),
                }
            }
            _ => {}
        }
    }
    fn next(&mut self) {
        self.turn = 1 - self.turn;
        self.phase = if self.coins().is_empty() { Phase::Over } else { Phase::Throw };
        self.wait = if self.phase == Phase::Over { 240 } else { 40 };
    }

    fn told(&mut self, step: &mut Step<Command>, event: Event) {
        match event {
            Event::Landed { who, cell, last } => {
                step.sound("step-wood", ()).volume = 0.7;
                let taken: Vec<Entity> =
                    self.coins().into_iter().filter(|(_, at)| *at == cell).map(|(coin, _)| coin).collect();
                let number = usize::from(self.world.label(who) == PLAYERS[1]);
                let above = board::middle(&self.world, cell) + Vec2::new(0., 0.3);
                for coin in taken {
                    self.world.despawn(coin);
                    self.gold[number] += 1;
                    step.sound("coin", ());
                    step.effect(&mut self.world, "sparks", above);
                }
                if last {
                    self.next();
                }
            }
            Event::Knocked { force, .. } => step.sound("thud", ()).volume = force * 0.6,
            Event::Rolled { .. } => {
                if !board::is_moving(&self.world) {
                    (self.phase, self.wait) = (Phase::Choose, 30);
                }
            }
        }
    }

    /// What can be reached, and the way to the cell under the pointer.
    fn marks(&mut self) {
        let (mut near, mut way) = (Vec::new(), Vec::new());
        if self.phase == Phase::Choose {
            let reach = board::reach(&self.world, self.who(), self.points);
            way = self.over.and_then(|over| reach.path(over)).filter(|_| self.turn == 0).unwrap_or_default();
            near = reach.cells().filter(|cell| !way.contains(cell)).collect();
        }
        let tint = Color::hex(if self.turn == 0 { 0xffffffd0 } else { 0xffb0a0d0 });
        board::mark(&mut self.world, "near", "ring", tint, near);
        board::mark(&mut self.world, "way", "mark", Color::hex(0xffe066ff), way);
    }
}

impl Game for Demo {
    const NAME: &str = "board";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Gold of the island".into();
        settings.bindings.action("throw", ["space", "pad south"]).label("throw", "Throw the dice");
        settings.bindings.action("go", ["mouse left"]).label("go", "Go there");
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("flat/board")?;
        board::settle(&mut world);
        let random = start.random.clone();
        Ok(Self { world, random, phase: Phase::Throw, turn: 0, gold: [0; 2], points: 7, over: None, wait: 0 })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Throw if self.phase == Phase::Throw && self.turn == 0 => self.throw(step),
                Command::Over(cell) => self.over = *cell,
                Command::Go(cell) if self.phase == Phase::Choose && self.turn == 0 => self.go(*cell),
                _ => {}
            }
        }
        for event in board::step(&mut self.world, step) {
            self.told(step, event);
        }
        self.wait = self.wait.saturating_sub(1);
        if self.wait == 0 && self.phase == Phase::Over {
            *self = Self::new(&mut step.start(self.random.bits(), None)).expect("it could be loaded before");
        } else if self.wait == 0 && self.turn == 1 {
            self.think(step);
        }
        self.marks();
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(input.pressed("throw").then_some(Command::Throw));
        let over = board::cell_at(&self.world, input.pointer2());
        if over != self.over {
            send.push(Command::Over(over));
        }
        if input.pressed("go") {
            send.push(match over {
                Some(cell) if self.phase == Phase::Choose => Command::Go(cell),
                _ => Command::Throw,
            });
        }
    }

    fn draw(&self, frame: &mut Frame) {
        let size = frame.size;
        for (number, (name, tint)) in [("You", 0x3f8ef0ff), ("Red", 0xf0543eff)].into_iter().enumerate() {
            let at = Vec2::new(24., 22. + 58. * number as f32);
            let is_on = self.turn == number && self.phase != Phase::Over;
            frame.rounded(
                Rect2::new(at, Vec2::new(176., 48.)),
                10.,
                Color::hex(if is_on { 0x0b201ff0 } else { 0x0b201f80 }),
            );
            frame.rounded(Rect2::new(at + Vec2::new(12., 14.), Vec2::new(20., 20.)), 10., Color::hex(tint));
            frame.text(name, at + Vec2::new(44., 13.), 22., Color::WHITE);
            frame.text_right(&self.gold[number].to_string(), at + Vec2::new(158., 11.), 26., Color::hex(0xffd75eff));
        }
        let text = match (self.phase, self.turn) {
            (Phase::Over, _) if self.gold[0] > self.gold[1] => "The gold is yours!",
            (Phase::Over, _) => "Red has more gold",
            (Phase::Throw, 0) => "Click or press Space to throw the dice",
            (Phase::Choose, 0) => "Choose where to go",
            (_, 0) => return,
            _ => "Red moves",
        };
        let wide = frame.text_width(text, 22.) + 48.;
        let at = Vec2::new((size.x - wide) * 0.5, size.y - 58.);
        frame.rounded(Rect2::new(at, Vec2::new(wide, 42.)), 21., Color::hex(0x0b201fd0));
        frame.text_centered(text, at + Vec2::new(wide * 0.5, 9.), 22., Color::hex(0xf4efe0ff));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::board::{Board, Form};

    /// Three rows of hexagons with a lake and a hole.
    fn play(form: Form) -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::new(1)?;
        let world = &mut play.game_mut().world;
        for tile in board::cells(world).into_iter().filter_map(|cell| board::tile(world, cell)).collect::<Vec<_>>() {
            world.despawn(tile);
        }
        let entity = world.find("board").unwrap();
        world.insert(entity, Board { rows: "gggg\ngwg.\ngfgg".into(), form, cell: 2., ..Board::default() });
        for who in world.having::<&Piece>() {
            if !PLAYERS.contains(&world.label(who).as_str()) {
                world.despawn(who);
            }
        }
        for (name, cell) in [("blue", [0, 0]), ("red", [3, 2])] {
            let who = world.find(name).unwrap();
            world.get_mut::<Piece>(who).unwrap().cell = Some(cell);
        }
        play.step(1);
        Ok(play)
    }

    #[test]
    fn a_place_in_a_cell_is_in_that_cell_and_its_neighbours_are_one_step_away() -> Result<()> {
        for form in [Form::Hexagons, Form::Squares] {
            let play = play(form)?;
            let world = &play.game().world;
            let cells = board::cells(world);
            assert_eq!(cells.len(), 11);
            for cell in &cells {
                let middle = board::middle(world, *cell);
                for off in [Vec2::ZERO, Vec2::new(0.8, 0.3), Vec2::new(-0.8, -0.3), Vec2::new(0.1, 0.85)] {
                    assert_eq!(board::cell_at(world, middle + off), Some(*cell), "{form:?} {off:?}");
                }
                for near in board::around(world, *cell) {
                    assert_eq!(board::distance(form, *cell, near), 1);
                    assert!(board::around(world, near).contains(cell));
                }
            }
            assert_eq!(board::cell_at(world, board::middle(world, [3, 1])), None);
            assert_eq!(board::distance(form, [0, 0], [3, 2]), if form == Form::Squares { 5 } else { 4 });
        }
        Ok(())
    }

    #[test]
    fn a_piece_reaches_what_its_points_pay_for_and_hops_there() -> Result<()> {
        let mut play = play(Form::Hexagons)?;
        let world = &mut play.game_mut().world;
        let blue = world.find("blue").unwrap();
        let near = board::reach(world, blue, 2);
        // The forest is dear, and nobody walks on water.
        assert_eq!(near.cells().collect::<Vec<_>>(), [[0, 1], [0, 2], [1, 0], [1, 2]]);
        let all = board::reach(world, blue, u32::MAX);
        assert_eq!((all.cost([1, 1]), all.cost([3, 1]), all.cost([3, 2])), (None, None, None));
        let path = all.path([2, 2]).unwrap();
        assert_eq!(path, [[0, 1], [1, 2], [2, 2]]);
        board::go(world, blue, &path);
        assert_eq!(world.get::<Piece>(blue).unwrap().cell, Some([2, 2]));
        assert!(board::is_moving(world));
        play.step(60);
        let world = &play.game().world;
        assert!(!board::is_moving(world));
        let piece = world.get::<Piece>(blue).unwrap();
        let at = world.get::<Transform2>(blue).unwrap().position;
        assert!(at.distance_to(board::middle(world, [2, 2]) + piece.spot) < 1e-3);
        play.check()
    }

    #[test]
    fn a_cell_changes_its_land() -> Result<()> {
        let mut play = play(Form::Hexagons)?;
        let world = &mut play.game_mut().world;
        board::change(world, [1, 1], 'g');
        board::change(world, [0, 0], ' ');
        assert_eq!((board::letter(world, [1, 1]), board::letter(world, [0, 0])), (Some('g'), None));
        assert!(board::tile(world, [1, 1]).is_some() && board::tile(world, [0, 0]).is_none());
        play.check()
    }

    #[test]
    fn dice_come_to_rest_with_the_number_that_the_rules_know() -> Result<()> {
        let mut play = Play::<Demo>::new(3)?;
        play.send(Command::Throw).step(1);
        let points = play.game().points;
        play.step(70);
        let world = &play.game().world;
        let mut sum = 0;
        for name in DICE {
            let die = world.find(name).unwrap();
            let value = world.get::<board::Die>(die).unwrap().value;
            let pips = world.get::<Sprite>(world.find(&format!("{name}.pips")).unwrap()).unwrap();
            assert_eq!(pips.frame, format!("{value}-19").as_str().into());
            sum += value;
        }
        assert_eq!((sum, play.game().phase), (points, Phase::Choose));
        play.check()
    }

    #[test]
    fn the_game_goes_on_to_its_end() -> Result<()> {
        let mut play = Play::<Demo>::new(5)?;
        for _ in 0..400 {
            let game = play.game();
            let command = match game.phase {
                Phase::Throw if game.turn == 0 => Some(Command::Throw),
                Phase::Choose if game.turn == 0 => {
                    board::reach(&game.world, game.who(), game.points).cells().last().map(Command::Go)
                }
                Phase::Over => break,
                _ => None,
            };
            if let Some(command) = command {
                play.send(command);
            }
            play.step(20);
        }
        assert_eq!((play.game().phase, play.game().gold.iter().sum::<u32>()), (Phase::Over, 7));
        play.check()
    }
}
