//! The shortest way between two cells.
use super::{Grid, Neighbours};
use crate::NoPath;
use agentengine_core::Vec2i;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The length of a step in whole numbers, so that equal ways are equal on every computer.
/// 99 / 70 is the root of 2 up to a hundredth of a percent.
pub(super) const STRAIGHT: u32 = 70;
const DIAGONAL: u32 = 99;

/// The first four are straight.
pub(super) const STEPS: [Vec2i; 8] = [
    Vec2i::new(1, 0),
    Vec2i::new(0, 1),
    Vec2i::new(-1, 0),
    Vec2i::new(0, -1),
    Vec2i::new(1, 1),
    Vec2i::new(-1, 1),
    Vec2i::new(-1, -1),
    Vec2i::new(1, -1),
];

#[derive(Clone, Copy, Default)]
struct Node {
    /// The search that wrote it. All others left nothing here.
    search: u32,
    from: u32,
    cost: u64,
}

/// The memory of a search, used again by the next one on the same thread.
#[derive(Default)]
struct Search {
    number: u32,
    nodes: Vec<Node>,
    /// By the length of the whole way, then by what is left of it, then by the cell.
    open: BinaryHeap<Reverse<(u64, u64, u32)>>,
}

thread_local! {
    static SEARCH: RefCell<Search> = RefCell::default();
}

impl Search {
    fn start(&mut self, cells: usize) {
        self.number = self.number.wrapping_add(1);
        if self.nodes.len() < cells || self.number == 0 {
            (self.nodes, self.number) = (vec![Node::default(); cells.max(self.nodes.len())], 1);
        }
        self.open.clear();
    }
    /// Remember a way if it is the best one so far.
    #[inline]
    fn reach(&mut self, cell: u32, from: u32, cost: u64, left: u64) {
        let node = &mut self.nodes[cell as usize];
        if node.search != self.number || cost < node.cost {
            *node = Node { search: self.number, from, cost };
            self.open.push(Reverse((cost + left, left, cell)));
        }
    }
}

impl Grid {
    /// The shortest way between two cells, both included, with every cell on it.
    ///
    /// ```
    /// # use agentengine_nav::*;
    /// # use agentengine_core::Vec2i;
    /// let grid = Grid::parse("
    ///     .....
    ///     .###.
    ///     .....
    /// ")?;
    /// assert_eq!(grid.path(Vec2i::new(0, 1), Vec2i::new(4, 1)).unwrap().len(), 7);
    /// assert_eq!(grid.path(Vec2i::new(0, 1), Vec2i::new(2, 1)), Err(NoPath::NoGoal));
    /// # Ok::<(), agentengine_core::Fault>(())
    /// ```
    pub fn path(&self, from: Vec2i, to: Vec2i) -> Result<Vec<Vec2i>, NoPath> {
        self.counted_path(from, to, &mut 0)
    }

    /// Why there is no way, if there is none.
    pub(crate) fn check(&self, from: Vec2i, to: Vec2i) -> Result<(), NoPath> {
        if !self.is_free(from) {
            return Err(NoPath::NoStart);
        }
        if !self.is_free(to) {
            return Err(NoPath::NoGoal);
        }
        if !self.is_reachable(from, to) {
            let thin = self.thin.get_or_init(|| super::Islands::new(self.layout.size, &self.solid));
            let wide = self.reach() > 0 && thin.same(self.index(from), self.index(to));
            return Err(if wide { NoPath::TooNarrow } else { NoPath::Islands });
        }
        Ok(())
    }

    /// Like [`path`](Self::path). Adds the number of places that it looked at to `work`.
    pub(crate) fn counted_path(&self, from: Vec2i, to: Vec2i, work: &mut u32) -> Result<Vec<Vec2i>, NoPath> {
        *work += 1;
        self.check(from, to)?;
        SEARCH.with_borrow_mut(|search| {
            search.start(self.cells.len());
            search.reach(self.index(from) as u32, u32::MAX, 0, self.left(from, to));
            let goal = self.index(to) as u32;
            while let Some(Reverse((length, left, cell))) = search.open.pop() {
                if cell == goal {
                    return Ok(self.way_back(search, goal));
                }
                if length > search.nodes[cell as usize].cost + left {
                    continue; // A better way came later.
                }
                *work += 1;
                if self.rough == 0 { self.jump(search, cell, to) } else { self.walk(search, cell, to) }
            }
            Err(NoPath::Islands)
        })
    }

    pub(super) fn step_cost(&self, step: usize) -> u32 {
        if step < 4 || self.neighbours == Neighbours::EightEqual { STRAIGHT } else { DIAGONAL }
    }
    pub(super) fn step_count(&self) -> usize {
        if self.neighbours == Neighbours::Four { 4 } else { 8 }
    }
    /// Whether nothing is in the way of a single step.
    #[inline]
    pub(super) fn can_step(&self, cell: Vec2i, step: Vec2i) -> bool {
        let open = |x: i32, y: i32| !self.rows.blocked(x, y);
        let straight = step.x == 0 || step.y == 0;
        open(cell.x + step.x, cell.y + step.y)
            && (straight || open(cell.x + step.x, cell.y) && open(cell.x, cell.y + step.y))
    }

    /// The length of a way without obstacles.
    fn left(&self, from: Vec2i, to: Vec2i) -> u64 {
        let way = (to - from).abs();
        let (short, long) = (way.x.min(way.y) as u64, way.x.max(way.y) as u64);
        let (straight, diagonal) = (u64::from(STRAIGHT), u64::from(DIAGONAL));
        match self.neighbours {
            Neighbours::Four => (short + long) * straight,
            Neighbours::Eight => (long - short) * straight + short * diagonal,
            Neighbours::EightEqual => long * straight,
        }
    }

    /// A*: look at every neighbour.
    fn walk(&self, search: &mut Search, index: u32, goal: Vec2i) {
        let (cell, cost) = (self.at(index), search.nodes[index as usize].cost);
        for (number, step) in STEPS.iter().enumerate().take(self.step_count()) {
            if self.can_step(cell, *step) {
                let next = cell + *step;
                let place = self.index(next);
                let more = u64::from(self.step_cost(number)) * u64::from(self.cells[place]);
                search.reach(place as u32, index, cost + more, self.left(next, goal));
            }
        }
    }

    /// Jump point search, when all cells cost the same. Of all equally long ways it looks only at the one
    /// that goes diagonally first, so a straight line needs no look at its sides until a wall ends there.
    /// With four neighbours, steps along the columns take the part of the diagonal ones.
    fn jump(&self, search: &mut Search, index: u32, goal: Vec2i) {
        let cell = self.at(index);
        let from = search.nodes[index as usize].from;
        let mut go = |step: Vec2i| {
            if let Some(next) = self.land(cell, step, goal) {
                let cost = search.nodes[index as usize].cost + self.left(cell, next);
                search.reach(self.index(next) as u32, index, cost, self.left(next, goal));
            }
        };
        if from == u32::MAX {
            return STEPS.into_iter().take(self.step_count()).for_each(go);
        }
        let four = self.neighbours == Neighbours::Four;
        let came = (cell - self.at(from)).sign();
        go(came);
        if came.x != 0 && came.y != 0 {
            go(Vec2i::new(came.x, 0));
            go(Vec2i::new(0, came.y));
        } else if four && came.x == 0 {
            go(Vec2i::RIGHT);
            go(Vec2i::LEFT);
        } else {
            // Turn only where a wall that was in the way has just ended.
            for side in [Vec2i::new(came.y, came.x), Vec2i::new(-came.y, -came.x)] {
                let (before, beside) = (cell - came + side, cell + side);
                if self.rows.blocked(before.x, before.y) && !self.rows.blocked(beside.x, beside.y) {
                    go(side);
                    if !four {
                        go(came + side);
                    }
                }
            }
        }
    }

    /// Where a way in this direction has to turn, or the goal.
    fn land(&self, cell: Vec2i, step: Vec2i, goal: Vec2i) -> Option<Vec2i> {
        if step.y == 0 {
            let x = straight(&self.rows, cell.x, cell.y, step.x, goal.x, goal.y)?;
            return Some(Vec2i::new(x, cell.y));
        }
        if step.x == 0 && self.neighbours != Neighbours::Four {
            let y = straight(&self.columns, cell.y, cell.x, step.y, goal.y, goal.x)?;
            return Some(Vec2i::new(cell.x, y));
        }
        let turns: [Vec2i; 2] =
            if step.x == 0 { [Vec2i::RIGHT, Vec2i::LEFT] } else { [Vec2i::new(step.x, 0), Vec2i::new(0, step.y)] };
        let mut cell = cell;
        while self.can_step(cell, step) {
            cell += step;
            if cell == goal || turns.iter().any(|turn| self.land(cell, *turn, goal).is_some()) {
                return Some(cell);
            }
        }
        None
    }

    fn way_back(&self, search: &Search, goal: u32) -> Vec<Vec2i> {
        let mut path = vec![self.at(goal)];
        let mut index = goal;
        while search.nodes[index as usize].from != u32::MAX {
            index = search.nodes[index as usize].from;
            let (to, mut cell) = (self.at(index), path[path.len() - 1]);
            // Fill in what a jump has left out.
            while cell != to {
                cell += (to - cell).sign();
                path.push(cell);
            }
        }
        path.reverse();
        path
    }
}

/// Along a row of `bits`, or along a column when the axes are exchanged.
#[inline]
fn straight(bits: &super::Bits, at: i32, row: i32, step: i32, goal: i32, goal_row: i32) -> Option<i32> {
    let stop = if step > 0 { bits.stop_after(at, row) } else { bits.stop_before(at, row) };
    let passed = if step > 0 { at < goal && goal <= stop } else { stop <= goal && goal < at };
    if row == goal_row && passed && !bits.blocked(goal, row) {
        return Some(goal);
    }
    (!bits.blocked(stop, row)).then_some(stop)
}
