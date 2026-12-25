//! Steps from cell to cell, for turn-based games and puzzles, in flat worlds and in space: who may go where and what it
//! costs, ways, boxes to push, turns that can be taken back, and pictures that slide or hop after it.
//!
//! The rules are done at once: [`go`] and [`walk`] change the `cell` of somebody, and its picture follows in [`step`].
use agentengine_game::Spot;
use agentengine_game::prelude::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Column and row. `[0, 0]` is the lower left one, as in a tile map. In space the rows go away from the viewer, to -Z.
pub type Cell = [i32; 2];

/// The board. The first one in the world counts. Its entity is at the lower left corner, so that things in a scene that
/// stand `at = { letter = "o", rows = "$map" }` are in the same cells. With a `transform` it lies in space, on the
/// ground.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Grid {
    /// One letter for a cell, the uppermost row first, in space the one that is furthest away. Nobody can go to `#` and
    /// to a space, and every other letter costs 1, if `letters` does not say otherwise.
    pub rows: String,
    /// How wide a cell is, in units.
    #[reflect(min = 0.01)]
    pub cell: f32,
    pub letters: BTreeMap<String, Ground>,
    /// Steps at a slant too, as long as both cells beside them are free.
    pub slants: bool,
    /// How much higher or lower the next cell can be for a step, in units. Without it nothing is too steep.
    #[reflect(min = 0)]
    pub climb: Option<f32>,
}

impl Default for Grid {
    fn default() -> Self {
        Self { rows: String::new(), cell: 1., letters: BTreeMap::new(), slants: false, climb: None }
    }
}

/// What a letter means.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Ground {
    /// How many points a step into it takes. 0 lets nobody in.
    pub cost: u32,
    /// How much higher it is, in units. Only in space.
    pub height: f32,
}

impl Default for Ground {
    fn default() -> Self {
        Self { cost: 1, height: 0. }
    }
}

/// Somebody or something that stands in a cell.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct OnGrid {
    /// The keys move this one.
    pub player: bool,
    /// What it wants in this tick.
    #[reflect(live)]
    pub wish: Wish,
    /// Where it is for the rules. Its picture may still be on the way. Without one it takes the cell at its place.
    pub cell: Option<Cell>,
    /// Where it looks: one cell further.
    pub looks: Cell,
    /// Nobody else can be in its cell.
    pub solid: bool,
    /// Others can push it.
    pub pushable: bool,
    /// How many things in a row it can push.
    pub pushes: u32,
    /// It is no longer there: taken, eaten or fallen. Its picture shrinks away, and comes back with an undo.
    pub gone: bool,
    /// How long its picture takes from one cell to the next.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// How high it hops on the way, in units. Its part `body` hops if it has one, so that a shadow stays on the ground.
    /// 0 slides, for boxes and for figures with a walk of their own.
    pub hop: f32,
    /// It turns to where it goes. A sprite is mirrored instead, and has to be drawn looking to the right.
    pub turns: bool,
    /// Its place in the cell, from the middle.
    pub offset: Vec3,
    /// The picture on its way.
    #[reflect(memory)]
    pub way: Way,
}

impl Default for OnGrid {
    fn default() -> Self {
        Self {
            player: false,
            wish: Wish::default(),
            cell: None,
            looks: [0, -1],
            solid: true,
            pushable: false,
            pushes: 0,
            gone: false,
            seconds: 0.17,
            hop: 0.16,
            turns: true,
            offset: Vec3::ZERO,
            way: Way::default(),
        }
    }
}

/// How the picture of somebody gets to where the rules have it already.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Way {
    /// The cells that it still goes through. The last one is its own.
    pub cells: Vec<Cell>,
    /// It does not go there by itself: it is pushed, or an undo takes it back. It does not turn then.
    pub carried: bool,
    /// Where it was at the last cell, without its hop, and where it is now.
    pub from: Vec3,
    pub at: Vec3,
    /// Seconds since then.
    pub time: f32,
    /// Something was in its way: it goes there a little and comes back. With the seconds since then.
    pub bump: Option<(Cell, f32)>,
    /// Its size, and how much of it is left.
    pub scale: Option<Vec3>,
    pub size: f32,
    pub placed: bool,
    /// For the player's keys: what was held, whether it goes up or down, and ticks until a held key counts again.
    pub held: [bool; 2],
    pub upright: bool,
    pub rest: u32,
    pub next: Option<Cell>,
}

/// What somebody wants in one tick: one step in this direction, or none. Held, it goes on step by step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// To the right and up in the picture, which is away from the viewer in space.
    pub way: Vec2,
}

/// What has become of a step.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Went {
    /// It is there, and has pushed these.
    Moved { pushed: Vec<Entity> },
    /// Nothing has changed. `by` stands there, such as an enemy to strike, or it is a wall.
    Blocked { by: Option<Entity> },
}

/// A step that somebody wished for.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub from: Cell,
    pub to: Cell,
    pub went: Went,
}

impl Event {
    pub fn has_moved(&self) -> bool {
        matches!(self.went, Went::Moved { .. })
    }
}

pub fn types(types: &mut Types) {
    types.add::<Grid>().add::<OnGrid>();
}

/// Keys and gamepad: the axes `right` and `up`, and the action `undo`. What the game has bound already stays.
pub fn keys(keys: &mut Bindings) {
    if !keys.axes().contains_key("right") {
        keys.axis("right", ["a/d", "left/right", "pad left x", "pad left/pad right"]).label("right", "Left/Right");
    }
    if !keys.axes().contains_key("up") {
        keys.axis("up", ["s/w", "down/up", "pad left y", "pad down/pad up"]).label("up", "Down/Up");
    }
    if !keys.actions().contains_key("undo") {
        keys.action("undo", ["z", "backspace", "pad west"]).label("undo", "Undo");
    }
}

impl Wish {
    /// What the player wants. `None` if that is nothing, or if nobody in the world has `player = true`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<OnGrid>().find(|(_, one)| one.player && !one.gone)?;
        let way = Vec2::new(input.axis("right"), input.axis("up"));
        (way.length() > 0.3).then_some(Self { way })
    }
    /// Let everybody with `player = true` want this in this tick.
    pub fn give(self, world: &mut World) {
        world.each::<&mut OnGrid>(|_, one| {
            if one.player {
                one.wish = self;
            }
        });
    }
}

/// The board as it is now, for questions about more than one cell.
struct Board<'a> {
    grid: &'a Grid,
    rows: Vec<Vec<char>>,
    corner: Vec3,
    flat: bool,
    /// Who is in which cell. Of several the solid one.
    who: BTreeMap<Cell, (Entity, &'a OnGrid)>,
}

const AROUND: [Cell; 8] = [[1, 0], [0, 1], [-1, 0], [0, -1], [1, 1], [-1, 1], [-1, -1], [1, -1]];

fn add(a: Cell, b: Cell) -> Cell {
    [a[0].saturating_add(b[0]), a[1].saturating_add(b[1])]
}
/// How many steps lie between two cells, without slants.
pub fn steps_between(a: Cell, b: Cell) -> u32 {
    a[0].abs_diff(b[0]).saturating_add(a[1].abs_diff(b[1]))
}

impl<'a> Board<'a> {
    fn new(world: &'a World) -> Option<Self> {
        let (entity, grid) = world.all::<Grid>().next()?;
        let space = world.get::<Transform>(entity);
        let plane = world.get::<Transform2>(entity).map(|place| Vec3::new(place.position.x, place.position.y, 0.));
        let mut who = BTreeMap::new();
        for (entity, one) in world.all::<OnGrid>().filter(|(_, one)| !one.gone) {
            let Some(cell) = one.cell else { continue };
            if one.solid || !who.contains_key(&cell) {
                who.insert(cell, (entity, one));
            }
        }
        Some(Self {
            grid,
            rows: grid
                .rows
                .lines()
                .map(|row| row.chars().collect())
                .filter(|row: &Vec<char>| !row.is_empty())
                .collect(),
            corner: space.map(|place| place.position).or(plane).unwrap_or_default(),
            flat: space.is_none(),
            who,
        })
    }
    fn letter(&self, cell: Cell) -> Option<char> {
        let row = (self.rows.len() as i32).checked_sub(1)?.checked_sub(cell[1])?;
        self.rows.get(usize::try_from(row).ok()?)?.get(usize::try_from(cell[0]).ok()?).copied()
    }
    fn ground(&self, cell: Cell) -> Ground {
        let Some(letter) = self.letter(cell) else { return Ground { cost: 0, height: 0. } };
        let known = self.grid.letters.get(letter.encode_utf8(&mut [0; 4]) as &str).cloned();
        known.unwrap_or(Ground { cost: u32::from(!matches!(letter, '#' | ' ')), height: 0. })
    }
    /// What a step into a cell costs, if nobody is in the way.
    fn cost(&self, cell: Cell, who: Option<Entity>) -> Option<u32> {
        let cost = self.ground(cell).cost;
        let taken = self.who.get(&cell).is_some_and(|(entity, one)| one.solid && Some(*entity) != who);
        (cost > 0 && !taken).then_some(cost)
    }
    /// Whether the ground between two cells is no cliff.
    fn climbs(&self, from: Cell, to: Cell) -> bool {
        let height = |cell: Cell| self.ground(cell).height;
        self.grid.climb.is_none_or(|most| (height(to) - height(from)).abs() <= most + 1e-4)
    }
    /// A step at a slant does not cut corners.
    fn slips(&self, from: Cell, way: Cell, who: Option<Entity>) -> bool {
        let is_free = |way: Cell| self.cost(add(from, way), who).is_some();
        way[0] == 0 || way[1] == 0 || (is_free([way[0], 0]) && is_free([0, way[1]]))
    }
    fn search(&self, who: Entity, from: Cell, points: u32, goal: Option<Cell>) -> Reach {
        let ways = if self.grid.slants { &AROUND } else { &AROUND[..4] };
        search(ways, from, points, goal, |cell, next| {
            let here = if Some(next) == goal { Some(self.ground(next).cost) } else { self.cost(next, Some(who)) };
            let way = [next[0] - cell[0], next[1] - cell[1]];
            here.filter(|_| self.climbs(cell, next) && self.slips(cell, way, Some(who)))
        })
    }
    fn middle(&self, cell: Cell) -> Vec3 {
        let side = f64::from(self.grid.cell);
        let [x, y] = cell.map(|part| (f64::from(part) + 0.5) * side);
        let height = self.ground(cell).height;
        self.corner + if self.flat { Vec3::new(x as f32, y as f32, 0.) } else { Vec3::new(x as f32, height, -y as f32) }
    }
    fn cell_at(&self, place: Vec3) -> Cell {
        let off = place - self.corner;
        let up = if self.flat { off.y() } else { -off.z() };
        [off.x(), up].map(|part| (part / f64::from(self.grid.cell)).floor() as i32)
    }
}

/// The letter of a cell in the rows of the board, such as for a goal or a trap.
pub fn letter(world: &World, cell: Cell) -> Option<char> {
    Board::new(world)?.letter(cell)
}
/// The middle of a cell, on its ground. In a flat world its Z is 0.
pub fn middle(world: &World, cell: Cell) -> Vec3 {
    Board::new(world).map_or(Vec3::ZERO, |board| board.middle(cell))
}
/// The cell at a place, on the board or not: `cell_at(&world, input.pointer2())`, or `input.ground(0.)?` in space.
pub fn cell_at(world: &World, place: impl Into<Spot>) -> Option<Cell> {
    let place = match place.into() {
        Spot::Space(place) => place,
        Spot::Flat(place) => Vec3::new(place.x, place.y, 0.),
    };
    Some(Board::new(world)?.cell_at(place))
}
/// Who is in a cell, first of all something solid.
pub fn at(world: &World, cell: Cell) -> Option<Entity> {
    Board::new(world)?.who.get(&cell).map(|(entity, _)| *entity)
}
/// Whether somebody could go into a cell now.
pub fn is_free(world: &World, cell: Cell) -> bool {
    Board::new(world).is_some_and(|board| board.cost(cell, None).is_some())
}
/// Show cells, such as those that can be reached: the entities `near-1`, `near-2` and so on of the scene are laid on
/// them, and the rest is put out of sight. With `mark(world, "near", [])` all are.
pub fn mark(world: &mut World, name: &str, cells: impl IntoIterator<Item = Cell>) {
    let places: Vec<Vec3> =
        Board::new(world).map_or(Vec::new(), |board| cells.into_iter().map(|cell| board.middle(cell)).collect());
    for number in 1.. {
        let Some(one) = world.find(&format!("{name}-{number}")) else { break };
        let place = places.get(number - 1);
        if let Some(space) = world.get_mut::<Transform>(one) {
            // Just above the ground, so that both can be seen.
            space.position = place.map_or(Vec3::DOWN * 1000., |place| *place + Vec3::UP * 0.02);
        } else if let Some(flat) = world.get_mut::<Transform2>(one) {
            flat.position = place.map_or(Vec2::new(0., -1000.), |place| Vec2::new(place.x, place.y));
        }
    }
}
/// Whether pictures are still on their way, of anybody. Then an enemy, or the player, may have to wait.
pub fn is_moving(world: &World) -> bool {
    world.all::<OnGrid>().any(|(_, one)| one.is_moving())
}

impl OnGrid {
    /// Its picture is not yet where it belongs.
    pub fn is_moving(&self) -> bool {
        !self.way.cells.is_empty() || self.way.bump.is_some()
    }
}

/// The cells that somebody can get to, with what each costs, from [`reach`]. Make it anew when something has moved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reach {
    from: Cell,
    /// What it costs to be there, and the cell before it.
    cells: BTreeMap<Cell, (u32, Cell)>,
}

impl Reach {
    /// The same for rules without a world, such as those of an opponent that thinks ahead: what the step from a cell
    /// into one beside it costs says a function, and `None` is a wall.
    ///
    /// `Reach::over(from, 5, false, |_, to| (map[to] != '#').then_some(1))`
    pub fn over(from: Cell, points: u32, slants: bool, cost: impl Fn(Cell, Cell) -> Option<u32>) -> Self {
        search(if slants { &AROUND } else { &AROUND[..4] }, from, points, None, cost)
    }
    /// All of them in a fixed order, without its own.
    pub fn cells(&self) -> impl Iterator<Item = (Cell, u32)> + '_ {
        self.cells.iter().map(|(cell, (cost, _))| (*cell, *cost)).filter(|(cell, _)| *cell != self.from)
    }
    pub fn cost(&self, cell: Cell) -> Option<u32> {
        self.cells.get(&cell).map(|(cost, _)| *cost)
    }
    /// The cells on the cheapest way there, for [`walk`]. Nothing if it is too far.
    pub fn path(&self, to: Cell) -> Option<Vec<Cell>> {
        let mut path = Vec::new();
        let mut cell = to;
        while cell != self.from {
            path.push(cell);
            cell = self.cells.get(&cell)?.1;
        }
        path.reverse();
        Some(path)
    }
}

/// Where somebody can get to with so many points. Everything solid is in the way.
pub fn reach(world: &World, who: Entity, points: u32) -> Reach {
    let from = world.get::<OnGrid>(who).and_then(|one| one.cell);
    let (Some(board), Some(from)) = (Board::new(world), from) else { return Reach::default() };
    board.search(who, from, points, None)
}

/// The cheapest way to a cell, however far. If somebody solid is there, it ends beside them, for an enemy that comes
/// nearer: `grid::path(&world, wolf, hero_cell)`.
pub fn path(world: &World, who: Entity, to: Cell) -> Option<Vec<Cell>> {
    let from = world.get::<OnGrid>(who)?.cell?;
    let board = Board::new(world)?;
    let taken = board.cost(to, Some(who)).is_none();
    // A wall is no goal, but somebody who stands on good ground is one.
    if board.ground(to).cost == 0 {
        return None;
    }
    let mut path = board.search(who, from, u32::MAX, Some(to)).path(to)?;
    if taken {
        path.pop();
    }
    Some(path)
}

/// Dijkstra. Of two ways that cost the same it finds the one with fewer turns to the side, and always the same one.
fn search(
    ways: &[Cell],
    from: Cell,
    points: u32,
    goal: Option<Cell>,
    step: impl Fn(Cell, Cell) -> Option<u32>,
) -> Reach {
    let mut cells = BTreeMap::from([(from, (0, from))]);
    let mut open = BinaryHeap::from([Reverse((0u32, 0u32, from))]);
    while let Some(Reverse((cost, _, cell))) = open.pop() {
        if cells.get(&cell).is_some_and(|(known, _)| *known < cost) {
            continue;
        }
        if Some(cell) == goal {
            break;
        }
        let before = cells.get(&cell).map_or(cell, |(_, before)| *before);
        for way in ways {
            let next = add(cell, *way);
            let Some(more) = step(cell, next) else { continue };
            let cost = cost.saturating_add(more);
            if cost > points || cells.get(&next).is_some_and(|(known, _)| *known <= cost) {
                continue;
            }
            cells.insert(next, (cost, cell));
            // Straight on first, and then what is nearer to the goal.
            let turns = u32::from(add(before, *way) != cell && before != cell);
            let far = goal.map_or(0, |goal| steps_between(next, goal));
            open.push(Reverse((cost, far.saturating_mul(2).saturating_add(turns), next)));
        }
    }
    Reach { from, cells }
}

/// One step at once, and what can be pushed goes along. The picture follows. What it costs is the matter of the game:
/// see [`cost`].
pub fn go(world: &mut World, who: Entity, way: Cell) -> Went {
    let way = way.map(i32::signum);
    let blocked = Went::Blocked { by: None };
    let Some((from, pushes)) =
        world.get::<OnGrid>(who).filter(|one| !one.gone).and_then(|one| Some((one.cell?, one.pushes)))
    else {
        return blocked;
    };
    if way == [0; 2] {
        return blocked;
    }
    if let Some(one) = world.get_mut::<OnGrid>(who) {
        one.looks = way;
    }
    let went = match Board::new(world) {
        Some(board) => push(&board, who, from, way, pushes),
        None => blocked,
    };
    if let Went::Moved { pushed } = &went {
        for each in pushed.iter().chain([&who]) {
            if let Some(one) = world.get_mut::<OnGrid>(*each)
                && let Some(cell) = one.cell
            {
                one.enter(add(cell, way), *each != who);
            }
        }
    } else if let Some(one) = world.get_mut::<OnGrid>(who) {
        one.way.bump = Some((way, 0.));
    }
    went
}

/// Whether a step is possible, and what it would push.
fn push(board: &Board, who: Entity, from: Cell, way: Cell, pushes: u32) -> Went {
    let mut pushed = Vec::new();
    let mut cell = add(from, way);
    if !board.slips(from, way, Some(who)) || (way[0] != 0 && way[1] != 0 && !board.grid.slants) {
        return Went::Blocked { by: None };
    }
    loop {
        if board.ground(cell).cost == 0 || !board.climbs([cell[0] - way[0], cell[1] - way[1]], cell) {
            return Went::Blocked { by: pushed.first().copied() };
        }
        match board.who.get(&cell).filter(|(_, one)| one.solid) {
            None => return Went::Moved { pushed },
            Some((entity, one)) if one.pushable && (pushed.len() as u32) < pushes => pushed.push(*entity),
            Some((entity, _)) => return Went::Blocked { by: Some(pushed.first().copied().unwrap_or(*entity)) },
        }
        cell = add(cell, way);
    }
}

/// Along a path of [`Reach::path`] or [`path`], up to the first cell that is not free. It is there at once, and the
/// picture goes through all cells. Returns what the steps have cost.
pub fn walk(world: &mut World, who: Entity, path: &[Cell]) -> u32 {
    let (mut paid, mut gone) = (0u32, 0);
    if let Some(board) = Board::new(world) {
        for cell in path {
            let Some(cost) = board.cost(*cell, Some(who)) else { break };
            (paid, gone) = (paid.saturating_add(cost), gone + 1);
        }
    }
    let Some(one) = world.get_mut::<OnGrid>(who).filter(|one| !one.gone) else { return 0 };
    for cell in &path[..gone] {
        if let Some(from) = one.cell {
            one.looks = [cell[0] - from[0], cell[1] - from[1]].map(i32::signum);
        }
        one.enter(*cell, false);
    }
    paid
}

/// The cost of the ground of a cell, or `None` if nobody can ever go there.
pub fn cost(world: &World, cell: Cell) -> Option<u32> {
    Some(Board::new(world)?.ground(cell).cost).filter(|cost| *cost > 0)
}

/// Put somebody into a cell at once, without a way.
pub fn put(world: &mut World, who: Entity, cell: Cell) {
    if let Some(one) = world.get_mut::<OnGrid>(who) {
        one.cell = Some(cell);
        (one.way.cells, one.way.bump, one.way.placed) = (Vec::new(), None, false);
    }
}

/// Let somebody look at a cell, such as at whom it strikes.
pub fn look_at(world: &mut World, who: Entity, cell: Cell) {
    if let Some(one) = world.get_mut::<OnGrid>(who)
        && let Some(from) = one.cell
        && from != cell
    {
        let [x, y] = [cell[0] - from[0], cell[1] - from[1]];
        // The nearest of eight directions.
        let far = x.abs().max(y.abs());
        one.looks = [x, y].map(|part| if part.abs() * 2 > far { part.signum() } else { 0 });
    }
}

impl OnGrid {
    fn enter(&mut self, cell: Cell, carried: bool) {
        self.cell = Some(cell);
        self.way.cells.push(cell);
        self.way.carried = carried;
        self.way.bump = None;
    }
}

const DT: f32 = Tick::DT as f32;

/// One tick: the steps that somebody wishes for, as soon as the picture of the last one has arrived, and then all
/// pictures. Before `step.physics(..)`, if there is any.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Event> {
    let mut told = Vec::new();
    if step.is_frozen(world) {
        return told;
    }
    settle(world);
    for who in world.having::<&OnGrid>() {
        let Some((from, way)) = wanted(world, who) else { continue };
        let went = go(world, who, way);
        told.push(Event { who, from, to: add(from, way), went });
    }
    pictures(world);
    told
}

/// Where somebody is, and the step that it wants in this tick.
fn wanted(world: &mut World, who: Entity) -> Option<(Cell, Cell)> {
    let slants = world.first::<Grid>().is_some_and(|(_, grid)| grid.slants);
    let one = world.get_mut::<OnGrid>(who)?;
    let way = one.wants(slants)?;
    Some((one.cell?, way))
}

/// For a game with rules of its own, in place of [`step`]: who wants to go which way in this tick. A tap is one step, a
/// key that is held goes on after a moment, and nobody wants anything before the picture has arrived. What comes of it
/// is up to the game, which says it with [`send`], [`bump`] or [`go`] and calls [`show`] at the end.
pub fn wishes<C>(world: &mut World, step: &Step<C>) -> Vec<(Entity, Cell)> {
    if step.is_frozen(world) {
        return Vec::new();
    }
    settle(world);
    let all = world.having::<&OnGrid>().into_iter();
    all.filter_map(|who| wanted(world, who).map(|(_, way)| (who, way))).collect()
}

/// All pictures follow, for one tick. [`step`] does it too.
pub fn show<C>(world: &mut World, step: &Step<C>) {
    if !step.is_frozen(world) {
        settle(world);
        pictures(world);
    }
}

/// Let somebody go through these cells, whatever the board says of them: the rules of the game know better. With
/// `carried` it does not go by itself, and does not turn: it is pushed, slides or falls.
pub fn send(world: &mut World, who: Entity, path: &[Cell], carried: bool) {
    let Some(one) = world.get_mut::<OnGrid>(who) else { return };
    for cell in path {
        if let Some(from) = one.cell.filter(|_| !carried) {
            one.looks = [cell[0] - from[0], cell[1] - from[1]].map(i32::signum);
        }
        one.enter(*cell, carried);
    }
}

/// Something is in the way: it looks there, goes a little and comes back.
pub fn bump(world: &mut World, who: Entity, way: Cell) {
    if let Some(one) = world.get_mut::<OnGrid>(who) {
        one.looks = way.map(i32::signum);
        one.way.bump = Some((one.looks, 0.));
    }
}

/// The parts of somebody that move their limbs, however deep they are: `robot.body.figure`.
fn figures(world: &World, who: Entity, body: Option<Entity>) -> Vec<Entity> {
    let has = |one: &Entity| world.has::<Animator>(*one);
    let near: Vec<Entity> = [Some(who), body].into_iter().flatten().filter(has).collect();
    if !near.is_empty() {
        return near;
    }
    let mut all = vec![who];
    let mut next = 0;
    while let Some(one) = all.get(next).copied() {
        all.extend(world.children(one).iter().filter(|child| !world.has::<OnGrid>(**child)));
        next += 1;
    }
    all.into_iter().find(has).into_iter().collect()
}

/// Whoever has no cell yet takes the one at its place. [`step`] does it too. Call it before a [`History`] begins.
pub fn settle(world: &mut World) {
    let new: Vec<Entity> = world.all::<OnGrid>().filter(|(_, one)| one.cell.is_none()).map(|(who, _)| who).collect();
    for who in new {
        let place = place_of(world, who);
        let offset = world.get::<OnGrid>(who).map_or(Vec3::ZERO, |one| one.offset);
        let cell = Board::new(world).map(|board| board.cell_at(place - offset));
        if let Some(one) = world.get_mut::<OnGrid>(who) {
            one.cell = cell;
        }
    }
}

fn place_of(world: &World, who: Entity) -> Vec3 {
    let plane = world.get::<Transform2>(who).map(|place| Vec3::new(place.position.x, place.position.y, 0.));
    world.get::<Transform>(who).map(|place| place.position).or(plane).unwrap_or_default()
}

impl OnGrid {
    /// The step of its wish in this tick.
    fn wants(&mut self, slants: bool) -> Option<Cell> {
        /// Ticks after its first step until a key that is still held counts again, so that a tap is one step.
        const REST: u32 = 5;
        let stick = std::mem::take(&mut self.wish).way;
        let moves = self.is_moving();
        let notes = &mut self.way;
        let held = [stick.x.abs() > 0.4, stick.y.abs() > 0.4];
        let new = [held[0] && !notes.held[0], held[1] && !notes.held[1]];
        notes.held = held;
        let sign = [stick.x, stick.y].map(|part| part.signum() as i32);
        // Of two keys the one that was pressed last counts.
        notes.upright = match (held, new) {
            ([true, true], [_, true]) => true,
            ([true, true], [true, _]) => false,
            ([true, true], _) => notes.upright,
            _ => held[1],
        };
        let way = match held {
            [false, false] => None,
            [true, true] if slants => Some(sign),
            _ if notes.upright => Some([0, sign[1]]),
            _ => Some([sign[0], 0]),
        };
        let pressed = new[0] || new[1];
        if pressed {
            // Also while the last step is still seen.
            notes.next = way;
        }
        if moves {
            return None;
        }
        if let Some(next) = notes.next.take() {
            notes.rest = REST;
            return Some(next);
        }
        if way.is_none() || notes.rest > 0 {
            notes.rest = if way.is_none() { 0 } else { notes.rest - 1 };
            return None;
        }
        way
    }
}

/// All pictures follow what the rules have done.
fn pictures(world: &mut World) {
    let mut all: Vec<(Entity, OnGrid)> = world.all::<OnGrid>().map(|(who, one)| (who, one.clone())).collect();
    let Some(board) = Board::new(world) else { return };
    let flat = board.flat;
    let shown: Vec<Shown> = all.iter_mut().map(|(_, one)| one.follow(&board)).collect();
    for ((who, mut one), shown) in all.into_iter().zip(shown) {
        // A part that hops leaves its shadow on the ground.
        let body = world.find(&format!("{}.body", world.label(who)));
        if flat {
            one.show_flat(world, who, body, &shown);
        } else {
            one.show_in_space(world, who, body, &shown);
        }
        // Whoever is pushed or taken back goes backward or to the side, and its legs too.
        let speed = shown.moves.length() as f32;
        let turned = world.get::<Transform>(who).filter(|_| one.way.carried).map(|place| place.rotation);
        let along = |way: Vec3| turned.map(|turned| shown.moves.dot(turned * way) as f32);
        let (ahead, side) = (along(Vec3::FORWARD).unwrap_or(speed), along(Vec3::RIGHT).unwrap_or(0.));
        for figure in figures(world, who, body) {
            if let Some(animator) = world.get_mut::<Animator>(figure) {
                // A graph can do with fewer of them: a cow goes to no side.
                for (name, value) in [("speed", speed), ("ahead", ahead), ("side", side)] {
                    if animator.parameters.contains_key(name) {
                        animator.set(name, value);
                    }
                }
                if animator.parameters.contains_key("grounded") {
                    animator.set("grounded", true);
                }
            }
        }
        world.insert(who, one);
    }
}

/// How somebody is seen in this tick.
struct Shown {
    at: Vec3,
    hop: f32,
    /// Units per second.
    moves: Vec3,
    /// Where it goes, or else where it looks.
    looks: Cell,
}

impl OnGrid {
    /// Go on with the picture.
    fn follow(&mut self, board: &Board) -> Shown {
        /// How long a bump and shrinking away take.
        const BUMP: f32 = 0.16;
        const SHRINKS: f32 = 0.2;
        let Some(cell) = self.cell else {
            return Shown { at: self.way.at, hop: 0., moves: Vec3::ZERO, looks: self.looks };
        };
        let offset = self.offset;
        let middle = |cell: Cell| board.middle(cell) + offset;
        let way = &mut self.way;
        let left = if self.gone { 0. } else { 1. };
        if !way.placed {
            // At the start and after `put`.
            (way.placed, way.size) = (true, left);
            (way.from, way.at) = (middle(cell), middle(cell));
            way.cells.clear();
        }
        way.size += (left - way.size).clamp(-DT / SHRINKS, DT / SHRINKS);
        // Whatever has changed the cell in another way, such as an undo.
        if way.cells.last().map_or(way.from != middle(cell), |last| *last != cell) {
            (way.cells, way.from, way.time, way.carried) = (vec![cell], way.at, 0., true);
        }
        let before = way.at;
        let (mut hop, mut at, mut looks) = (0., way.from, self.looks);
        if !way.cells.is_empty() {
            way.time += DT;
        }
        while let Some(next) = way.cells.first() {
            let to = middle(*next);
            // A long way, back to an earlier turn, does not take long.
            let far = (way.from.distance_to(to) / f64::from(board.grid.cell)).clamp(0.5, 2.) as f32;
            let seconds = self.seconds * far;
            if way.time < seconds {
                let share = way.time / seconds;
                at = way.from.lerp(to, share.into());
                // Up a step it has to get over the edge.
                let step = (to.y() - way.from.y()).abs() as f32 * if board.flat { 0. } else { 0.5 };
                hop = 4. * share * (1. - share) * (self.hop + step);
                // Round a corner it looks ahead, and only at the end to where it has to look.
                let here = board.cell_at(way.from - offset);
                if !way.carried && here != *next {
                    looks = [next[0] - here[0], next[1] - here[1]].map(i32::signum);
                }
                break;
            }
            way.time -= seconds;
            way.cells.remove(0);
            (way.from, at) = (to, to);
        }
        if way.cells.is_empty() {
            way.time = 0.;
        }
        if let Some((side, time)) = way.bump.filter(|_| way.cells.is_empty()) {
            let time = time + DT;
            let share = (time / BUMP).min(1.);
            let far = 4. * share * (1. - share) * 0.16;
            let to = middle(add(cell, side));
            at = at + (Vec3::new(to.x, at.y, to.z) - at) * f64::from(far);
            if board.flat {
                at.y += (to.y - at.y) * far;
            }
            way.bump = (share < 1.).then_some((side, time));
        }
        way.at = at;
        Shown { at, hop, moves: (at - before) / f64::from(DT), looks }
    }

    fn show_flat(&mut self, world: &mut World, who: Entity, body: Option<Entity>, shown: &Shown) {
        let up = if body.is_some() { 0. } else { shown.hop };
        if let Some(place) = world.get_mut::<Transform2>(who) {
            place.position = Vec2::new(shown.at.x, shown.at.y + up);
            if let Some(size) = self.size(Vec3::new(place.scale.x, place.scale.y, 1.)) {
                place.scale = Vec2::new(size.x, size.y);
            }
        }
        if let Some(place) = body.and_then(|body| world.get_mut::<Transform2>(body)) {
            place.position.y = shown.hop;
        }
        let sprite = [body, Some(who)].into_iter().flatten().find(|part| world.has::<Sprite>(*part));
        if let Some(sprite) = sprite.and_then(|part| world.get_mut::<Sprite>(part))
            && self.turns
            && shown.looks[0] != 0
        {
            sprite.flip_x = shown.looks[0] < 0;
        }
    }
    /// How large it is now, if it shrinks or grows. It remembers the size that the scene has given it.
    fn size(&mut self, now: Vec3) -> Option<Vec3> {
        let whole = if self.way.size < 1. { *self.way.scale.get_or_insert(now) } else { self.way.scale.take()? };
        Some(whole * f64::from(self.way.size.max(0.001)))
    }

    fn show_in_space(&mut self, world: &mut World, who: Entity, body: Option<Entity>, shown: &Shown) {
        let up = if body.is_some() { 0. } else { shown.hop };
        if let Some(place) = body.and_then(|body| world.get_mut::<Transform>(body)) {
            place.position.y = shown.hop;
        }
        let Some(place) = world.get_mut::<Transform>(who) else { return };
        place.position = shown.at + Vec3::UP * f64::from(up);
        if self.turns && shown.looks != [0; 2] {
            let [x, y] = shown.looks;
            let to = Transform::default().look_at(Vec3::new(x as f32, 0., -y as f32)).rotation;
            place.rotation = place.rotation.slerp(to, 0.3);
        }
        if let Some(size) = self.size(place.scale) {
            place.scale = size;
        }
    }
}

/// The turns of a game, to take them back. Keep it in the state, call [`turn`](Self::turn) after each whole turn, and
/// [`undo`](Self::undo) when the player wants it. It remembers where everybody on the board is, where they look and who
/// is gone, and with each turn a `value` of the game, such as its points: `History::new(&world, ())` has none.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct History<T> {
    /// How everybody was after the last turn.
    now: Vec<Stand>,
    /// For each turn those it has changed, as they were before.
    turns: Vec<Vec<Stand>>,
    /// At the start and after each turn.
    values: Vec<T>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self { now: Vec::new(), turns: Vec::new(), values: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
struct Stand {
    who: Entity,
    cell: Option<Cell>,
    looks: Cell,
    gone: bool,
}

impl<T: Clone> History<T> {
    /// At the start of a level. `value` is what the game wants back when it is undone.
    pub fn new(world: &World, value: T) -> Self {
        Self { now: Self::stands(world), turns: Vec::new(), values: vec![value] }
    }
    fn stands(world: &World) -> Vec<Stand> {
        let stand = |(who, one): (Entity, &OnGrid)| Stand { who, cell: one.cell, looks: one.looks, gone: one.gone };
        world.all::<OnGrid>().map(stand).collect()
    }

    /// A turn is over, with all that everybody has done in it.
    pub fn turn(&mut self, world: &World, value: T) {
        let now = Self::stands(world);
        let old = std::mem::replace(&mut self.now, now);
        let new = |was: &Stand| self.now.iter().find(|stand| stand.who == was.who) != Some(was);
        self.turns.push(old.into_iter().filter(new).collect());
        self.values.push(value);
    }

    /// Back to how it was before the last turn. Returns the value from then, or `None` at the start.
    pub fn undo(&mut self, world: &mut World) -> Option<T> {
        let before = self.turns.pop()?;
        self.set(world, &before);
        self.values.pop();
        self.values.last().cloned()
    }
    /// Back to the start of the level.
    pub fn restart(&mut self, world: &mut World) -> Option<T> {
        let mut first = None;
        while let Some(value) = self.undo(world) {
            first = Some(value);
        }
        first
    }
    /// How many turns there were.
    pub fn count(&self) -> usize {
        self.turns.len()
    }

    fn set(&mut self, world: &mut World, stands: &[Stand]) {
        for stand in stands {
            if let Some(one) = world.get_mut::<OnGrid>(stand.who) {
                (one.cell, one.looks, one.gone) = (stand.cell, stand.looks, stand.gone);
                (one.way.next, one.way.bump) = (None, None);
            }
        }
        self.now = Self::stands(world);
    }
}
