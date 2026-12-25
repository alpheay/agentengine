//! Two boards. In space a player with points for steps who has to get past two others, and flat a puzzle with crates.
use crate::kit::grid::{self, Cell, History, OnGrid, Wish};
use agentengine_game::prelude::*;

/// What a turn of the player may cost, and one of the others.
const POINTS: u32 = 5;
const THEIRS: u32 = 3;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub history: History<()>,
    /// Tactics in space. Otherwise it is the puzzle.
    pub tactics: bool,
    /// The cell under the mouse.
    pub over: Option<Cell>,
    /// Ticks since it was won or lost.
    pub end: Option<(End, u32)>,
    /// The steps of the last tick.
    pub told: Vec<grid::Event>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum End {
    Won,
    Lost,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Over(Option<Cell>),
    Go(Cell),
    Undo,
}

impl Demo {
    fn hero(&self) -> Option<Entity> {
        self.world.find("hero")
    }
    fn cell(&self, who: Option<Entity>) -> Cell {
        who.and_then(|who| self.world.get::<OnGrid>(who)).and_then(|one| one.cell).unwrap_or([-1, -1])
    }
    fn named(&self, name: &str) -> Vec<Entity> {
        let all = self.world.all::<OnGrid>().map(|(who, _)| who);
        all.filter(|who| self.world.label(*who).starts_with(name)).collect()
    }

    /// Flat: every crate is on a ring.
    fn puzzle(&mut self, step: &mut Step<Command>) {
        self.told = grid::step(&mut self.world, step);
        for event in &self.told {
            let grid::Went::Moved { pushed } = &event.went else { continue };
            self.history.turn(&self.world, ());
            step.sound(if pushed.is_empty() { "step" } else { "thud" }, ()).volume = 0.5;
        }
        let crates = self.named("crate");
        let done = |who: &Entity| grid::letter(&self.world, self.cell(Some(*who))) == Some('o');
        let there: Vec<bool> = crates.iter().map(done).collect();
        for (who, there) in crates.iter().zip(&there) {
            let lid = self.world.find(&format!("{}.lid", self.world.label(*who)));
            if let Some(shape) = lid.and_then(|lid| self.world.get_mut::<Shape2>(lid)) {
                shape.fill = Color::hex(if *there { 0x8fd694ff } else { 0xe2aa6cff });
            }
        }
        if !there.is_empty() && there.iter().all(|there| *there) && self.end.is_none() && !grid::is_moving(&self.world)
        {
            self.finish(step, End::Won);
        }
    }

    /// In space: the turn of the player, and at once those of the others. The pictures follow.
    fn tactics(&mut self, step: &mut Step<Command>, to: Cell) {
        if self.turn(to) {
            step.sound("click", ());
            self.history.turn(&self.world, ());
        }
    }
    fn turn(&mut self, to: Cell) -> bool {
        let Some(hero) = self.hero() else { return false };
        let Some(path) = grid::reach(&self.world, hero, POINTS).path(to).filter(|path| !path.is_empty()) else {
            return false;
        };
        grid::walk(&mut self.world, hero, &path);
        for foe in self.named("foe") {
            let hero = self.cell(Some(hero));
            let Some(path) = grid::path(&self.world, foe, hero) else { continue };
            // As far as its points go.
            let near = grid::reach(&self.world, foe, THEIRS);
            let far = path.iter().take_while(|cell| near.cost(**cell).is_some()).count();
            grid::walk(&mut self.world, foe, &path[..far]);
            grid::look_at(&mut self.world, foe, hero);
        }
        true
    }
    fn outcome(&self) -> Option<End> {
        let hero = self.cell(self.hero());
        let near = |foe: Entity| grid::steps_between(self.cell(Some(foe)), hero) <= 1;
        if grid::letter(&self.world, hero) == Some('X') {
            return Some(End::Won);
        }
        self.named("foe").into_iter().any(near).then_some(End::Lost)
    }

    fn finish(&mut self, step: &mut Step<Command>, end: End) {
        self.end = Some((end, 0));
        let at = grid::middle(&self.world, self.cell(self.hero()));
        if end == End::Lost {
            step.sound("lose", ());
            return;
        }
        step.sound("win", ());
        if self.tactics {
            step.effect(&mut self.world, "confetti", at + Vec3::UP * 1.5);
        } else {
            step.effect(&mut self.world, "confetti", Vec2::new(at.x, at.y + 1.));
        }
    }

    /// The cells that can be reached, and the way to the one under the mouse.
    fn marks(&mut self) {
        let Some(hero) = self.hero() else { return };
        let (mut near, mut way) = (Vec::new(), Vec::new());
        if self.end.is_none() && !grid::is_moving(&self.world) {
            let reach = grid::reach(&self.world, hero, POINTS);
            way = self.over.and_then(|over| reach.path(over)).unwrap_or_default();
            near = reach.cells().map(|(cell, _)| cell).filter(|cell| !way.contains(cell)).collect();
        }
        grid::mark(&mut self.world, "near", near);
        grid::mark(&mut self.world, "way", way);
    }
}

impl Game for Demo {
    const NAME: &str = "grid";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Step by step".into();
        grid::keys(&mut settings.bindings);
        settings.bindings.action("go", ["mouse left"]).label("go", "Go there");
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let scene = start.scene.clone().unwrap_or_else(|| "move/grid".into());
        let mut world = if scene == "empty" { start.world() } else { start.load(&scene)? };
        grid::settle(&mut world);
        let history = History::new(&world, ());
        Ok(Self { world, history, tactics: scene == "move/grid", over: None, end: None, told: Vec::new() })
    }
    fn scenes() -> Vec<String> {
        vec!["move/grid".into(), "move/grid-boxes".into(), "empty".into()]
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) if self.end.is_none() => wish.give(&mut self.world),
                Command::Over(cell) => self.over = *cell,
                Command::Go(cell) if self.end.is_none() && !grid::is_moving(&self.world) => self.tactics(step, *cell),
                Command::Undo => {
                    if self.history.undo(&mut self.world).is_some() {
                        step.sound("blip", ());
                        self.end = None;
                    }
                }
                Command::Move(_) | Command::Go(_) => {}
            }
        }
        if !self.tactics {
            self.puzzle(step);
        } else {
            grid::step(&mut self.world, step);
            if self.end.is_none()
                && !grid::is_moving(&self.world)
                && let Some(end) = self.outcome()
            {
                self.finish(step, end);
            }
            self.marks();
        }
        if let Some((_, ticks)) = &mut self.end {
            *ticks += 1;
            if *ticks == 150 {
                self.history.restart(&mut self.world);
                self.end = None;
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(input.pressed("undo").then_some(Command::Undo));
        if !self.tactics {
            send.extend(Wish::read(&self.world, input).map(Command::Move));
            return;
        }
        let Some(at) = input.ground(0.) else { return };
        let over = grid::cell_at(&self.world, at);
        if over != self.over {
            send.push(Command::Over(over));
        }
        send.extend(over.filter(|_| input.pressed("go")).map(Command::Go));
    }

    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let text = match (self.end, self.tactics) {
            (Some((End::Won, _)), _) => "Well done",
            (Some((End::Lost, _)), _) => "Caught. Z takes the turn back",
            (None, true) => "Click a bright cell. Get to the flag before you are caught. Z: undo",
            (None, false) => "Push every crate onto a ring. Z: undo",
        };
        ui.anchor(Anchor::Bottom).id("keys").panel(|ui| ui.caption(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::grid::{Event, Grid, Ground, Reach, Went};
    use std::collections::BTreeSet;

    const ROWS: &str = "\
        .....\n\
        .#ww.\n\
        .#..#\n\
        .....";

    /// A flat board of 5 to 4 cells, and what the test adds.
    fn flat(add: impl FnOnce(&mut World)) -> Result<Play<Demo>> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        let board = world.spawn("board");
        let letters = [("w".to_owned(), Ground { cost: 3, height: 0.5 })].into();
        world.with(board, Grid { rows: ROWS.into(), letters, ..Grid::default() });
        add(world);
        grid::settle(world);
        play.step(1);
        Ok(play)
    }
    fn put(world: &mut World, name: &str, cell: Cell, one: OnGrid) -> Entity {
        let who = world.spawn(name);
        world.with(who, Transform2::default()).with(who, OnGrid { cell: Some(cell), ..one });
        who
    }
    fn hero(world: &mut World, cell: Cell) -> Entity {
        put(world, "hero", cell, OnGrid { player: true, pushes: 1, ..OnGrid::default() })
    }
    fn cell(play: &Play<Demo>, name: &str) -> Cell {
        play.game().cell(play.game().world.find(name))
    }
    fn at(play: &Play<Demo>, name: &str) -> Vec2 {
        let world = &play.game().world;
        world.get::<Transform2>(world.find(name).unwrap()).unwrap().position
    }
    fn near(a: Vec2, b: Vec2) {
        assert!(a.distance_to(b) < 1e-4, "{a:?} is not {b:?}");
    }
    fn hold(play: &mut Play<Demo>, x: f32, y: f32, ticks: u64) {
        for _ in 0..ticks {
            play.send(Command::Move(Wish { way: Vec2::new(x, y) })).step(1);
        }
    }

    #[test]
    fn it_reaches_what_its_points_pay_for() -> Result<()> {
        let play = flat(|world| {
            hero(world, [0, 0]);
            put(world, "wolf", [3, 0], OnGrid::default());
        })?;
        let world = &play.game().world;
        let hero = world.find("hero").unwrap();
        let reach = grid::reach(world, hero, 6);
        let cost = |cell| reach.cost(cell);
        assert_eq!([cost([2, 0]), cost([2, 1]), cost([3, 1])], [Some(2), Some(3), Some(4)]);
        // High grass is dear, and nobody is in a wall, on the wolf or beside the board.
        assert_eq!(
            [cost([2, 2]), cost([2, 3]), cost([1, 1]), cost([3, 0]), cost([-1, 0])],
            [Some(6), Some(5), None, None, None]
        );
        assert_eq!(cost([3, 2]), None);
        assert_eq!(reach.path([2, 1]).unwrap(), [[1, 0], [2, 0], [2, 1]]);
        assert!(reach.path([3, 2]).is_none() && reach.path([0, 0]).unwrap().is_empty());
        assert_eq!(reach.cells().count(), 11);
        Ok(())
    }

    /// The hill `w` is half a unit high.
    #[test]
    fn a_step_can_be_too_high() -> Result<()> {
        for (climb, enters) in [(None, true), (Some(0.5), true), (Some(0.4), false)] {
            let mut play = flat(|world| {
                hero(world, [2, 0]);
                world.each::<&mut Grid>(|_, grid| grid.climb = climb);
            })?;
            let world = &mut play.game_mut().world;
            let hero = world.find("hero").unwrap();
            let reach = grid::reach(world, hero, 20);
            assert_eq!(reach.cost([2, 2]).is_some(), enters, "{climb:?}");
            assert_eq!(grid::path(world, hero, [3, 2]).is_some(), enters);
            grid::put(world, hero, [2, 1]);
            assert_eq!(matches!(grid::go(world, hero, [0, 1]), Went::Moved { .. }), enters);
        }
        // The same rules without a world.
        let reach = Reach::over([0, 0], 2, false, |_, to| (to[0] >= 0 && to != [1, 0]).then_some(1));
        assert_eq!((reach.cost([0, 2]), reach.cost([1, 1]), reach.cost([1, 0])), (Some(2), Some(2), None));
        Ok(())
    }

    #[test]
    fn a_way_to_somebody_ends_beside_them() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
            put(world, "wolf", [4, 3], OnGrid::default());
        })?;
        let world = &mut play.game_mut().world;
        let (hero, wolf) = (world.find("hero").unwrap(), world.find("wolf").unwrap());
        let path = grid::path(world, wolf, [0, 0]).unwrap();
        // Around by the free cells, which is as long but costs less.
        assert_eq!(path, [[3, 3], [2, 3], [1, 3], [0, 3], [0, 2], [0, 1]]);
        assert_eq!(grid::walk(world, wolf, &path), 6);
        assert_eq!(world.get::<OnGrid>(wolf).unwrap().looks, [0, -1]);
        assert_eq!((grid::at(world, [0, 1]), grid::path(world, hero, [1, 1])), (Some(wolf), None));
        Ok(())
    }

    #[test]
    fn it_pushes_one_crate_and_not_two() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
            for (name, x) in [("a", 1), ("b", 3)] {
                put(world, name, [x, 0], OnGrid { pushable: true, ..OnGrid::default() });
            }
        })?;
        let world = &mut play.game_mut().world;
        let (hero, a, b) = (world.find("hero").unwrap(), world.find("a").unwrap(), world.find("b").unwrap());
        assert_eq!(grid::go(world, hero, [1, 0]), Went::Moved { pushed: vec![a] });
        assert_eq!(grid::go(world, hero, [1, 0]), Went::Blocked { by: Some(a) });
        world.get_mut::<OnGrid>(hero).unwrap().pushes = 2;
        assert_eq!(grid::go(world, hero, [1, 0]), Went::Moved { pushed: vec![a, b] });
        // The second one is at the edge now.
        assert_eq!(grid::go(world, hero, [1, 0]), Went::Blocked { by: Some(a) });
        assert_eq!(grid::go(world, hero, [0, 1]), Went::Moved { pushed: vec![] });
        assert_eq!([hero, a, b].map(|who| world.get::<OnGrid>(who).unwrap().cell.unwrap()), [[2, 1], [3, 0], [4, 0]]);
        Ok(())
    }

    #[test]
    fn slants_do_not_cut_corners() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
        })?;
        let world = &mut play.game_mut().world;
        let hero = world.find("hero").unwrap();
        assert_eq!(grid::go(world, hero, [1, 1]), Went::Blocked { by: None });
        world.each::<&mut Grid>(|_, grid| grid.slants = true);
        let reach = grid::reach(world, hero, 3);
        assert_eq!((reach.cost([3, 1]), reach.cost([1, 1])), (Some(3), None));
        assert_eq!(reach.path([3, 1]).unwrap().len(), 3);
        grid::put(world, hero, [1, 0]);
        // Past the wall above it.
        assert_eq!(grid::go(world, hero, [1, 1]), Went::Blocked { by: None });
        grid::put(world, hero, [2, 0]);
        assert_eq!(grid::go(world, hero, [1, 1]), Went::Moved { pushed: vec![] });
        Ok(())
    }

    #[test]
    fn a_tap_is_one_step_and_a_held_key_goes_on() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
        })?;
        hold(&mut play, 1., 0., 3);
        play.step(30);
        assert_eq!(cell(&play, "hero"), [1, 0]);
        // Two quick taps are two steps, although the first is still seen.
        hold(&mut play, 1., 0., 2);
        play.step(2);
        hold(&mut play, 1., 0., 2);
        play.step(30);
        assert_eq!(cell(&play, "hero"), [3, 0]);
        // Held it goes to the edge, and at last another key counts.
        hold(&mut play, -1., 0., 60);
        assert_eq!(cell(&play, "hero"), [0, 0]);
        hold(&mut play, -1., 1., 60);
        assert_eq!(cell(&play, "hero"), [0, 3]);
        Ok(())
    }

    #[test]
    fn the_picture_follows_evenly_and_hops() -> Result<()> {
        let mut play = flat(|world| {
            let hero = hero(world, [0, 0]);
            world.get_mut::<OnGrid>(hero).unwrap().offset = Vec3::new(0., -0.3, 0.);
        })?;
        near(at(&play, "hero"), Vec2::new(0.5, 0.2));
        let who = play.game().world.find("hero").unwrap();
        grid::walk(&mut play.game_mut().world, who, &[[1, 0], [2, 0]]);
        assert_eq!(cell(&play, "hero"), [2, 0]);
        let (mut last, mut top, mut ticks) = (at(&play, "hero"), 0f32, 0);
        while grid::is_moving(&play.game().world) {
            play.step(1);
            let now = at(&play, "hero");
            assert!(now.x >= last.x && now.x - last.x < 0.11, "{last:?} {now:?}");
            (last, top, ticks) = (now, top.max(now.y), ticks + 1);
        }
        assert!((0.34..0.37).contains(&top) && (20..23).contains(&ticks), "{top} {ticks}");
        near(at(&play, "hero"), Vec2::new(2.5, 0.2));
        // Against a wall it bumps, and is back where it was.
        grid::go(&mut play.game_mut().world, who, [0, -1]);
        play.step(5);
        assert!(at(&play, "hero").y < 0.12);
        play.step(20);
        near(at(&play, "hero"), Vec2::new(2.5, 0.2));
        Ok(())
    }

    #[test]
    fn whole_turns_come_back() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
            put(world, "coin", [2, 0], OnGrid { solid: false, ..OnGrid::default() });
        })?;
        let world = &mut play.game_mut().world;
        let (hero, coin) = (world.find("hero").unwrap(), world.find("coin").unwrap());
        let mut history = History::new(world, 0);
        grid::walk(world, hero, &[[1, 0], [2, 0]]);
        world.get_mut::<OnGrid>(coin).unwrap().gone = true;
        history.turn(world, 5);
        grid::walk(world, hero, &[[3, 0]]);
        history.turn(world, 6);
        play.step(60);
        let size = |play: &Play<Demo>| play.game().world.get::<Transform2>(coin).unwrap().scale.x;
        assert!(size(&play) < 0.01);
        let world = &mut play.game_mut().world;
        assert_eq!((history.undo(world), history.undo(world), history.undo(world)), (Some(5), Some(0), None));
        assert!(world.get::<OnGrid>(hero).unwrap().cell == Some([0, 0]) && !world.get::<OnGrid>(coin).unwrap().gone);
        play.step(60);
        assert!(at(&play, "hero") == Vec2::new(0.5, 0.5) && size(&play) == 1.);
        let world = &mut play.game_mut().world;
        for x in 1..4 {
            grid::walk(world, hero, &[[x, 0]]);
            history.turn(world, x);
        }
        assert_eq!((history.count(), history.restart(world), history.count()), (3, Some(0), 0));
        Ok(())
    }

    #[test]
    fn in_space_it_stands_on_hills_and_turns() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        let board = world.spawn("board");
        let letters = [("h".to_owned(), Ground { cost: 2, height: 0.5 })].into();
        world.with(board, Grid { rows: "h.\n..".into(), cell: 1.5, letters, slants: false, climb: None });
        world.with(board, Transform::at(Vec3::new(10., 1., 0.)));
        let one = world.spawn("one");
        // It takes the cell at its place.
        world.with(one, Transform::at(Vec3::new(10.4, 1., -0.4))).with(one, OnGrid::default());
        play.step(2);
        let place = |play: &Play<Demo>| *play.game().world.get::<Transform>(one).unwrap();
        assert_eq!(place(&play).position, Vec3::new(10.75, 1., -0.75));
        let world = &mut play.game_mut().world;
        assert_eq!(grid::go(world, one, [0, 1]), Went::Moved { pushed: vec![] });
        play.step(40);
        assert_eq!(place(&play).position, Vec3::new(10.75, 1.5, -2.25));
        assert_eq!(grid::cell_at(&play.game().world, Vec3::new(11.6, 1., -0.1)), Some([1, 0]));
        grid::go(&mut play.game_mut().world, one, [1, 0]);
        play.step(40);
        let looks = |play: &Play<Demo>| place(play).rotation * Vec3::FORWARD;
        assert!(looks(&play).x() > 0.999, "{:?}", looks(&play));
        // Down and to the left: on the way it looks to where it goes, and at the end to where the rules say.
        let world = &mut play.game_mut().world;
        world.get_mut::<OnGrid>(one).unwrap().seconds = 0.3;
        assert_eq!(grid::walk(world, one, &[[1, 0], [0, 0]]), 2);
        grid::look_at(world, one, [0, 1]);
        play.step(15);
        assert!(looks(&play).z() > 0.95, "{:?}", looks(&play));
        play.step(18);
        assert!(looks(&play).x() < -0.95, "{:?}", looks(&play));
        play.step(30);
        assert!(looks(&play).z() < -0.99, "{:?}", looks(&play));
        Ok(())
    }

    /// For a game whose rules know better than the board. The figure is a part of a part here.
    #[test]
    fn whoever_is_sent_goes_through_walls_and_moves_its_legs() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "empty")?;
        let world = &mut play.game_mut().world;
        let board = world.spawn("board");
        world.with(board, Grid { rows: "###".into(), ..Grid::default() }).with(board, Transform::default());
        let [one, body, figure] = ["one", "one.body", "one.body.figure"].map(|name| world.spawn(name));
        for part in [one, body, figure] {
            world.insert(part, Transform::default());
        }
        world.attach(body, Some(one))?;
        world.attach(figure, Some(body))?;
        world.with(one, OnGrid { cell: Some([0, 0]), ..OnGrid::default() });
        let parameters = [("speed".to_owned(), 0f32.into())].into();
        world.with(figure, Animator { parameters, ..Animator::default() });
        play.step(1);
        let world = &mut play.game_mut().world;
        assert_eq!(grid::go(world, one, [1, 0]), Went::Blocked { by: None });
        grid::send(world, one, &[[1, 0], [2, 0]], false);
        play.step(5);
        assert!(play.get("world/one.body.figure/animator/parameters/speed")? > 1.);
        play.step(60);
        assert_eq!((cell(&play, "one"), play.get("world/one.body.figure/animator/parameters/speed")?), ([2, 0], 0.));
        Ok(())
    }

    #[test]
    fn the_puzzle_can_be_solved_and_undone() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/grid-boxes")?;
        play.step(5);
        let start = cell(&play, "hero");
        for key in "uururrrdddlluuddrruululdllurldddrrr".chars() {
            let (x, y) = match key {
                'l' => (-1., 0.),
                'r' => (1., 0.),
                'u' => (0., 1.),
                _ => (0., -1.),
            };
            assert!(play.game().end.is_none());
            hold(&mut play, x, y, 1);
            play.step(12);
        }
        play.until(60, |game| game.end.is_some())?;
        assert_eq!(play.game().end.map(|(end, _)| end), Some(End::Won));
        assert_eq!(play.game().history.count(), 35);
        // It begins again.
        play.step(170);
        assert!(play.game().end.is_none() && cell(&play, "hero") == start);
        Ok(())
    }

    /// Every turn from every position, until one gets to the flag.
    fn turns_to_win(game: &mut Demo) -> Option<usize> {
        let all: Vec<Entity> = game.hero().into_iter().chain(game.named("foe")).collect();
        let stand = |game: &Demo| all.iter().map(|who| game.cell(Some(*who))).collect::<Vec<Cell>>();
        let put = |game: &mut Demo, cells: &[Cell]| {
            all.iter().zip(cells).for_each(|(who, cell)| grid::put(&mut game.world, *who, *cell));
        };
        let mut open = vec![stand(game)];
        let mut seen = BTreeSet::new();
        for turn in 1..9 {
            for cells in std::mem::take(&mut open) {
                put(game, &cells);
                let reach = grid::reach(&game.world, all[0], POINTS);
                for (to, _) in reach.cells() {
                    put(game, &cells);
                    game.turn(to);
                    match game.outcome() {
                        Some(End::Won) => return Some(turn),
                        None if seen.insert(stand(game)) => open.push(stand(game)),
                        _ => {}
                    }
                }
            }
        }
        None
    }

    #[test]
    fn the_flag_can_be_reached_and_a_turn_taken_back() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "move/grid")?;
        play.step(2);
        let turns = turns_to_win(play.game_mut());
        assert!(turns.is_some_and(|turns| (3..6).contains(&turns)), "{turns:?}");

        let mut play = Play::<Demo>::scene(1, "move/grid")?;
        play.step(2);
        let start = cell(&play, "hero");
        play.send(Command::Go([5, 1])).step(1);
        assert_eq!(cell(&play, "hero"), [5, 1]);
        play.until(200, |game| game.end.is_some())?;
        assert_eq!(play.game().end.map(|(end, _)| end), Some(End::Lost));
        play.send(Command::Undo).step(80);
        assert!(cell(&play, "hero") == start && play.game().end.is_none());
        Ok(())
    }

    #[test]
    fn a_wish_tells_what_has_become_of_it() -> Result<()> {
        let mut play = flat(|world| {
            hero(world, [0, 0]);
            put(world, "wolf", [1, 0], OnGrid::default());
        })?;
        let world = &play.game().world;
        let (hero, wolf) = (world.find("hero").unwrap(), world.find("wolf"));
        hold(&mut play, 1., 0., 1);
        let mut told = play.game().told.clone();
        hold(&mut play, 0., 1., 30);
        told.extend(play.game().told.clone());
        let to = |event: &Event| (event.who, event.to, event.went.clone(), event.has_moved());
        let blocked = (hero, [1, 0], Went::Blocked { by: wolf }, false);
        assert_eq!(told.iter().map(to).collect::<Vec<_>>(), [blocked]);
        Ok(())
    }
}
