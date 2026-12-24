//! Flat maps of square cells.
mod bits;
mod field;
mod islands;
mod reflect;
mod search;
mod shape;

pub use field::{Distances, FlowField};

use agentengine_core::{Fault, Result, Vec2, Vec2i};
use agentengine_reflect::Reflect;
use agentengine_world::Random;
use bits::Bits;
use islands::Islands;
use std::sync::OnceLock;

/// The highest cost of a cell.
pub const MAX_COST: u8 = 35;
/// The longest side of a grid, in cells.
const MAX_SIDE: i32 = 4096;

/// Where a walker can go from a cell. It never cuts a corner: a diagonal step needs both cells beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Neighbours {
    /// Up, down, left and right.
    Four,
    /// Diagonal steps too. They are as long as they look, about 1.41 moves.
    #[default]
    Eight,
    /// Diagonal steps count as one move, as in many games by turns.
    EightEqual,
}

/// How many cells there are, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    size: Vec2i,
    origin: Vec2,
    cell: f32,
}

impl Layout {
    fn contains(&self, cell: Vec2i) -> bool {
        cell.x >= 0 && cell.y >= 0 && cell.x < self.size.x && cell.y < self.size.y
    }
    fn index(&self, cell: Vec2i) -> usize {
        cell.y as usize * self.size.x as usize + cell.x as usize
    }
    fn cells(&self) -> impl Iterator<Item = Vec2i> + use<> {
        let size = self.size;
        (0..size.y).flat_map(move |y| (0..size.x).map(move |x| Vec2i::new(x, y)))
    }
    /// A point in cells, counted from the corner.
    fn inward(&self, point: Vec2) -> Vec2 {
        (point - self.origin) / f64::from(self.cell)
    }
}

/// A map of square cells, for games with tiles and for flat games. Each cell is blocked or has a cost.
///
/// Cells are `Vec2i`, from `(0, 0)` at the lower left. Points are `Vec2` in the units of the game. On the
/// ground of a game in space a cell's `y` goes forward, to -Z: see [`flat`](crate::flat).
#[derive(Clone, Debug)]
pub struct Grid {
    layout: Layout,
    neighbours: Neighbours,
    /// `None` is half a cell.
    radius: Option<f32>,
    version: u64,
    /// The cost of each cell, or 0 for a blocked one.
    cells: Vec<u8>,
    /// How many cells cost more than 1. Without any, a faster search is possible.
    rough: usize,
    /// The blocked cells.
    solid: Bits,
    /// Where the middle of a walker cannot be. Differs from `solid` when it is wider than a cell.
    rows: Bits,
    /// The same with x and y exchanged, to look along a column.
    columns: Bits,
    /// Which cells are connected. Made when somebody asks.
    islands: OnceLock<Islands>,
    /// The same for a walker without width.
    thin: OnceLock<Islands>,
}

/// The caches do not count.
impl PartialEq for Grid {
    fn eq(&self, other: &Self) -> bool {
        (self.layout, self.neighbours, self.radius, self.version)
            == (other.layout, other.neighbours, other.radius, other.version)
            && self.cells == other.cells
    }
}

impl Default for Grid {
    fn default() -> Self {
        Self::new(1, 1)
    }
}

impl Grid {
    /// All cells are open and cost 1. A cell is one unit wide, and the lower left corner is at zero.
    /// A side has 1 to 4096 cells.
    pub fn new(width: i32, height: i32) -> Self {
        let size = Vec2i::new(width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
        Self::from_cells(size, vec![1; size.x as usize * size.y as usize])
    }

    /// From text with one letter for each cell and the top row first: `#` is blocked, `.` is open, and
    /// `2` to `9` and `a` to `z` cost 2 to 35.
    ///
    /// ```
    /// # use agentengine_nav::*;
    /// let grid = Grid::parse("
    ///     ..#.
    ///     .5#.
    ///     ....
    /// ")?;
    /// # Ok::<(), agentengine_core::Fault>(())
    /// ```
    pub fn parse(text: &str) -> Result<Self> {
        let rows: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        Self::from_rows(&rows)
    }

    /// Like [`parse`](Self::parse), with the rows in a list.
    pub fn from_rows(rows: &[impl AsRef<str>]) -> Result<Self> {
        let width = rows.first().map_or(0, |row| row.as_ref().chars().count());
        if width == 0 || width.max(rows.len()) > MAX_SIDE as usize {
            let cause = format!("a grid of {width} x {} cells is not possible", rows.len());
            return Err(Fault::new(cause).fix(format!("give it 1 to {MAX_SIDE} rows and columns")));
        }
        let mut cells = Vec::with_capacity(width * rows.len());
        for (number, row) in rows.iter().enumerate().rev() {
            let row = row.as_ref();
            for (column, letter) in row.chars().enumerate() {
                let cost = match letter {
                    '#' => Some(0),
                    '.' => Some(1),
                    _ => letter.to_digit(36),
                };
                let place = || format!("row {} column {}", number + 1, column + 1);
                let cost = cost.ok_or_else(|| {
                    Fault::new(format!("{}: `{letter}` is not a cell", place()))
                        .fix("use `#` for blocked, `.` for open, and `2` to `9` or `a` to `z` for a cost of 2 to 35")
                })?;
                cells.push(cost as u8);
            }
            if row.chars().count() != width {
                let cause = format!("row {} has {} cells and row 1 has {width}", number + 1, row.chars().count());
                return Err(Fault::new(cause).fix("make all rows equally long"));
            }
        }
        Ok(Self::from_cells(Vec2i::new(width as i32, rows.len() as i32), cells))
    }

    fn from_cells(size: Vec2i, cells: Vec<u8>) -> Self {
        let mut grid = Self {
            layout: Layout { size, origin: Vec2::ZERO, cell: 1. },
            neighbours: Neighbours::default(),
            radius: None,
            version: 0,
            rough: cells.iter().filter(|cost| **cost > 1).count(),
            cells,
            solid: Bits::default(),
            rows: Bits::default(),
            columns: Bits::default(),
            islands: OnceLock::new(),
            thin: OnceLock::new(),
        };
        grid.refresh();
        grid
    }

    /// Count on from another grid whose place this one takes, so that walkers notice the change.
    pub fn after(mut self, other: &Grid) -> Self {
        self.version += other.version + 1;
        self
    }
    /// How wide a cell is.
    pub fn with_cell_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0. {
            self.layout.cell = size;
            self.refresh();
        }
        self
    }
    /// Where the lower left corner is.
    pub fn with_origin(mut self, corner: Vec2) -> Self {
        self.layout.origin = corner;
        self
    }
    pub fn with_neighbours(mut self, neighbours: Neighbours) -> Self {
        self.neighbours = neighbours;
        self
    }
    /// The radius of the widest walker, by default half a cell. Wider ones than that keep away from walls,
    /// and do not go through gaps that are too narrow. If small and large walkers live together, give the
    /// large ones a grid of their own.
    pub fn with_radius(mut self, radius: f32) -> Self {
        if radius.is_finite() && radius >= 0. {
            self.radius = Some(radius);
            self.refresh();
        }
        self
    }

    pub fn size(&self) -> Vec2i {
        self.layout.size
    }
    pub fn origin(&self) -> Vec2 {
        self.layout.origin
    }
    pub fn cell_size(&self) -> f32 {
        self.layout.cell
    }
    pub fn radius(&self) -> f32 {
        self.radius.unwrap_or(self.layout.cell / 2.)
    }
    pub fn neighbours(&self) -> Neighbours {
        self.neighbours
    }
    /// Grows with every change of a cell, so that walkers know when to look at their path again.
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn contains(&self, cell: Vec2i) -> bool {
        self.layout.contains(cell)
    }
    /// The cell at a point. It can lie outside.
    pub fn cell_at(&self, point: Vec2) -> Vec2i {
        let at = self.inward(point);
        Vec2i::new(at.x.floor() as i32, at.y.floor() as i32)
    }
    /// The middle of a cell.
    pub fn center(&self, cell: Vec2i) -> Vec2 {
        self.outward(middle(cell))
    }
    /// All cells, from the lower left, row by row.
    pub fn cells(&self) -> impl Iterator<Item = Vec2i> + use<> {
        self.layout.cells()
    }

    /// What a step into the cell costs, or 0 if it is blocked. Outside everything is blocked.
    pub fn cost(&self, cell: Vec2i) -> u8 {
        if self.contains(cell) { self.cells[self.index(cell)] } else { 0 }
    }
    pub fn is_blocked(&self, cell: Vec2i) -> bool {
        self.cost(cell) == 0
    }
    /// Whether the middle of a walker can be in the cell. For a wide one that needs more than an open cell.
    pub fn is_free(&self, cell: Vec2i) -> bool {
        !self.rows.blocked(cell.x, cell.y)
    }

    /// Block a cell. `false` if nothing changed, also when the cell is outside.
    pub fn block(&mut self, cell: Vec2i) -> bool {
        self.set_cost(cell, 0)
    }
    /// Make a cell open, with cost 1.
    pub fn open(&mut self, cell: Vec2i) -> bool {
        self.set_cost(cell, 1)
    }
    /// 0 blocks the cell, 1 is normal, and at most [`MAX_COST`] is possible. It takes well below a
    /// microsecond, so a game can change cells at any time.
    pub fn set_cost(&mut self, cell: Vec2i, cost: u8) -> bool {
        let cost = cost.min(MAX_COST);
        if !self.contains(cell) || self.cost(cell) == cost {
            return false;
        }
        let index = self.index(cell);
        let old = std::mem::replace(&mut self.cells[index], cost);
        self.version += 1;
        self.rough = self.rough + usize::from(cost > 1) - usize::from(old > 1);
        if (old == 0) != (cost == 0) {
            self.solid.set(cell.x, cell.y, cost == 0);
            self.thin.take();
            let around = self.reach();
            for (x, y) in (-around..=around).flat_map(|y| (-around..=around).map(move |x| (x, y))) {
                self.update(cell + Vec2i::new(x, y));
            }
        }
        true
    }

    /// Set the cost of all cells at once, from the lower left, row by row: see [`cells`](Self::cells). What is missing at
    /// the end stays as it is. `false` if nothing changed. It is fast for few changes, and for many ones too.
    pub fn set_costs(&mut self, costs: &[u8]) -> bool {
        let pairs = self.cells.iter().zip(costs).enumerate();
        let changes: Vec<usize> =
            pairs.filter(|(_, (old, new))| **old != (**new).min(MAX_COST)).map(|(index, _)| index).collect();
        if changes.len() * 100 < self.cells.len() {
            changes.iter().for_each(|index| {
                self.set_cost(self.at(*index as u32), costs[*index]);
            });
        } else {
            changes.iter().for_each(|index| self.cells[*index] = costs[*index].min(MAX_COST));
            self.rough = self.cells.iter().filter(|cost| **cost > 1).count();
            self.version += 1;
            self.refresh();
        }
        !changes.is_empty()
    }

    fn index(&self, cell: Vec2i) -> usize {
        self.layout.index(cell)
    }
    fn at(&self, index: u32) -> Vec2i {
        Vec2i::new((index % self.layout.size.x as u32) as i32, (index / self.layout.size.x as u32) as i32)
    }
    fn inward(&self, point: Vec2) -> Vec2 {
        self.layout.inward(point)
    }
    fn outward(&self, point: Vec2) -> Vec2 {
        self.layout.origin + point * f64::from(self.layout.cell)
    }

    /// How many cells away a wall can matter to a walker in the middle of a cell.
    fn reach(&self) -> i32 {
        ((self.radius() / self.layout.cell - 0.501).ceil() as i32).clamp(0, MAX_SIDE)
    }
    /// Whether a walker in the middle of a cell touches no blocked cell.
    fn fits(&self, cell: Vec2i) -> bool {
        let (around, radius) = (self.reach(), self.radius() / self.layout.cell - 0.001);
        // From the middle to the nearest edge of a cell so many cells away.
        let gap = |cells: i32| (cells.abs() as f32 - 0.5).max(0.);
        (-around..=around).all(|y| {
            (-around..=around).all(|x| {
                let far = gap(x) * gap(x) + gap(y) * gap(y) >= radius * radius && (x, y) != (0, 0);
                far || !self.solid.blocked(cell.x + x, cell.y + y)
            })
        })
    }
    /// Look at a cell again after a change beside it.
    fn update(&mut self, cell: Vec2i) {
        if !self.contains(cell) {
            return;
        }
        let blocked = !self.fits(cell);
        if blocked == self.rows.blocked(cell.x, cell.y) {
            return;
        }
        self.rows.set(cell.x, cell.y, blocked);
        self.columns.set(cell.y, cell.x, blocked);
        if let Some(mut islands) = self.islands.take() {
            if islands.change(self.layout.size, &self.rows, cell) {
                let _ = self.islands.set(islands);
            }
        }
    }
    /// Look at all cells again.
    fn refresh(&mut self) {
        self.solid = Bits::new(self.layout.size.x, self.layout.size.y);
        for cell in self.cells() {
            self.solid.set(cell.x, cell.y, self.is_blocked(cell));
        }
        (self.rows, self.columns) = (self.solid.clone(), Bits::new(self.layout.size.y, self.layout.size.x));
        for cell in self.cells() {
            let blocked = if self.reach() == 0 { self.is_blocked(cell) } else { !self.fits(cell) };
            self.rows.set(cell.x, cell.y, blocked);
            self.columns.set(cell.y, cell.x, blocked);
        }
        self.islands.take();
        self.thin.take();
    }

    fn islands(&self) -> &Islands {
        self.islands.get_or_init(|| Islands::new(self.layout.size, &self.rows))
    }
    /// Whether there is a way between two cells. After the first question it is answered at once.
    pub fn is_reachable(&self, from: Vec2i, to: Vec2i) -> bool {
        self.is_free(from) && self.is_free(to) && self.islands().same(self.index(from), self.index(to))
    }

    /// Any cell that can be reached from here and whose middle is not farther away than `within`.
    pub fn random_cell(&self, from: Vec2i, within: f32, random: &mut Random) -> Option<Vec2i> {
        let cells = (within / self.layout.cell).clamp(0., 2. * MAX_SIDE as f32) as i32;
        let (low, high) =
            ((from - Vec2i::splat(cells)).maxi(0), (from + Vec2i::splat(cells)).min(self.layout.size - Vec2i::ONE));
        let near = |cell: &Vec2i| (*cell - from).length() * f64::from(self.layout.cell) <= f64::from(within);
        let all = (low.y..=high.y).flat_map(|y| (low.x..=high.x).map(move |x| Vec2i::new(x, y)));
        let all: Vec<_> = all.filter(near).filter(|cell| self.is_reachable(from, *cell)).collect();
        random.pick(&all).copied()
    }
}

fn middle(cell: Vec2i) -> Vec2 {
    Vec2::new(cell.x as f32 + 0.5, cell.y as f32 + 0.5)
}
