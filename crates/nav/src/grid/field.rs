//! Distances to all cells at once.
use super::search::{STEPS, STRAIGHT};
use super::{Grid, Layout, MAX_COST, middle};
use agentengine_core::{Vec2, Vec2i};

/// A step costs at most this.
const LONGEST: usize = 99 * MAX_COST as usize;
const NO_STEP: u8 = u8::MAX;

/// The number of moves for each cell, and the step that led there.
#[derive(Clone, Debug, PartialEq)]
struct Field {
    layout: Layout,
    /// Infinite where nobody gets.
    moves: Vec<f32>,
    /// An index into `STEPS`: how the search came here.
    step: Vec<u8>,
}

impl Grid {
    /// Dijkstra. With `backwards` the walkers come from everywhere to `from`, which matters because a step
    /// costs what the cell that it enters costs. It ends when all `wanted` cells are known.
    fn spread(&self, from: &[Vec2i], limit: f32, backwards: bool, wanted: Option<&[Vec2i]>, work: &mut u32) -> Field {
        let count = self.cells.len();
        let mut field = Field { layout: self.layout, moves: vec![f32::INFINITY; count], step: vec![NO_STEP; count] };
        // The root of 2 as somebody writes it has to be enough for a diagonal step.
        let limit = (f64::from(limit) * f64::from(STRAIGHT) + 0.01) as u64;
        let mut cost = vec![u64::MAX; count];
        let mut left = wanted.map_or(usize::MAX, |cells| {
            let mut places: Vec<_> = cells.iter().filter(|c| self.is_free(**c)).map(|c| self.index(*c)).collect();
            places.sort_unstable();
            places.dedup();
            // Marked until they are reached.
            places.iter().for_each(|place| field.moves[*place] = -1.);
            places.len()
        });
        // All open ways differ by less than the longest step, so one list for each cost is enough.
        let mut lists = vec![Vec::new(); LONGEST + 1];
        for cell in from.iter().filter(|cell| self.is_free(**cell)) {
            cost[self.index(*cell)] = 0;
            lists[0].push(self.index(*cell) as u32);
        }
        let mut open = lists[0].len();
        let mut now = 0u64;
        while open > 0 && left > 0 && now <= limit {
            let mut list = std::mem::take(&mut lists[now as usize % (LONGEST + 1)]);
            open -= list.len();
            for index in list.drain(..) {
                let place = index as usize;
                // It can be in two lists if a shorter way was found later.
                if cost[place] != now || field.moves[place].is_finite() && field.moves[place] >= 0. {
                    continue;
                }
                left -= usize::from(field.moves[place] < 0.);
                field.moves[place] = now as f32 / STRAIGHT as f32;
                *work += 1;
                let cell = self.at(index);
                for (number, step) in STEPS.iter().enumerate().take(self.step_count()) {
                    if !self.can_step(cell, *step) {
                        continue;
                    }
                    let next = self.index(cell + *step);
                    let entered = if backwards { place } else { next };
                    let reached = now + u64::from(self.step_cost(number)) * u64::from(self.cells[entered]);
                    if reached < cost[next] && reached <= limit {
                        cost[next] = reached;
                        field.step[next] = number as u8;
                        lists[reached as usize % (LONGEST + 1)].push(next as u32);
                        open += 1;
                    }
                }
            }
            lists[now as usize % (LONGEST + 1)] = list;
            now += 1;
        }
        field.moves.iter_mut().filter(|moves| **moves < 0.).for_each(|moves| *moves = f32::INFINITY);
        field
    }

    /// Where a unit can go with so many moves, and how many it needs. `f32::INFINITY` looks at all cells.
    ///
    /// ```
    /// # use agentengine_nav::*;
    /// # use agentengine_core::Vec2i;
    /// let grid = Grid::new(20, 20).with_neighbours(Neighbours::Four);
    /// let range = grid.distances(Vec2i::new(10, 10), 5.);
    /// assert_eq!(range.moves(Vec2i::new(13, 12)), Some(5.));
    /// assert_eq!(range.moves(Vec2i::new(13, 13)), None);
    /// assert_eq!(range.cells().count(), 61);
    /// ```
    pub fn distances(&self, from: Vec2i, limit: f32) -> Distances {
        self.distances_from(&[from], limit)
    }
    /// From the nearest of several cells, for example to find the nearest shop.
    pub fn distances_from(&self, from: &[Vec2i], limit: f32) -> Distances {
        Distances(self.spread(from, limit, false, None, &mut 0))
    }
    /// The way to the nearest of these cells, from everywhere. One of these is cheaper than a path for each
    /// walker as soon as there are a few dozen. [`navigate`](crate::navigate) uses it by itself.
    pub fn flow(&self, goals: &[Vec2i]) -> FlowField {
        FlowField(self.spread(goals, f32::INFINITY, true, None, &mut 0))
    }
    /// A flow that is only known for some cells.
    pub(crate) fn flow_for(&self, goal: Vec2i, walkers: &[Vec2i], work: &mut u32) -> FlowField {
        FlowField(self.spread(&[goal], f32::INFINITY, true, Some(walkers), work))
    }
}

impl Field {
    fn moves(&self, cell: Vec2i) -> Option<f32> {
        let moves = self.layout.contains(cell).then(|| self.moves[self.layout.index(cell)]);
        moves.filter(|moves| moves.is_finite())
    }
    /// The cell from which the search came here.
    fn before(&self, cell: Vec2i) -> Option<Vec2i> {
        self.moves(cell)?;
        let step = self.step[self.layout.index(cell)];
        (step != NO_STEP).then(|| cell - STEPS[step as usize])
    }
    fn chain(&self, cell: Vec2i) -> Vec<Vec2i> {
        let first = self.moves(cell).map(|_| cell);
        std::iter::successors(first, |cell| self.before(*cell)).collect()
    }
}

/// Where a unit can go: see [`Grid::distances`].
#[derive(Clone, Debug, PartialEq)]
pub struct Distances(Field);

impl Distances {
    /// `None` if the cell is too far away.
    pub fn moves(&self, cell: Vec2i) -> Option<f32> {
        self.0.moves(cell)
    }
    /// All cells in range with their moves.
    pub fn cells(&self) -> impl Iterator<Item = (Vec2i, f32)> + '_ {
        self.0.layout.cells().filter_map(|cell| Some((cell, self.moves(cell)?)))
    }
    /// The way to a cell in range, both ends included. Empty if it is too far away.
    pub fn path(&self, to: Vec2i) -> Vec<Vec2i> {
        let mut path = self.0.chain(to);
        path.reverse();
        path
    }
}

/// The way to a goal from every cell: see [`Grid::flow`].
#[derive(Clone, Debug, PartialEq)]
pub struct FlowField(Field);

impl FlowField {
    /// How far the goal is. `None` where no way leads to it.
    pub fn moves(&self, cell: Vec2i) -> Option<f32> {
        self.0.moves(cell)
    }
    /// The next cell on the way, or `None` at the goal and where no way leads to it.
    pub fn next(&self, cell: Vec2i) -> Option<Vec2i> {
        self.0.before(cell)
    }
    /// Where a walker at this point should go: a vector of length 1, or zero. It leads through the middle of
    /// the next cell, so a walker beside the way comes back to it.
    pub fn direction(&self, point: Vec2) -> Vec2 {
        let at = self.0.layout.inward(point);
        let next = self.next(Vec2i::new(at.x.floor() as i32, at.y.floor() as i32));
        next.map_or(Vec2::ZERO, |next| (middle(next) - at).normalized())
    }
    /// All cells from here to the goal. Empty where no way leads to it.
    pub fn path(&self, from: Vec2i) -> Vec<Vec2i> {
        self.0.chain(from)
    }
}
