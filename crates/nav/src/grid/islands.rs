//! Which cells are connected, so that a search never looks for a way that does not exist.
use super::bits::Bits;
use agentengine_core::Vec2i;

/// A diagonal step needs both cells beside it, so steps to the side alone decide what is connected.
const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Around a cell. Neighbours in the list are beside each other.
const RING: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

#[derive(Clone, Debug)]
pub(crate) struct Islands {
    /// For each cell the number of its island, or 0.
    label: Vec<u32>,
    /// Islands that have grown together: the number of a part of the same one, up to one that has itself.
    parent: Vec<u32>,
}

impl Islands {
    pub fn new(size: Vec2i, blocked: &Bits) -> Self {
        let mut islands = Self { label: vec![0; size.x as usize * size.y as usize], parent: vec![0] };
        for y in 0..size.y {
            for x in 0..size.x {
                if !blocked.blocked(x, y) {
                    islands.join(size, blocked, Vec2i::new(x, y), &[(-1, 0), (0, -1)]);
                }
            }
        }
        // Afterwards one look is enough.
        for island in 1..islands.parent.len() {
            islands.parent[island] = islands.root(island as u32);
        }
        islands
    }

    fn root(&self, mut island: u32) -> u32 {
        while self.parent[island as usize] != island {
            island = self.parent[island as usize];
        }
        island
    }
    pub fn same(&self, a: usize, b: usize) -> bool {
        self.root(self.label[a]) == self.root(self.label[b])
    }

    /// Add an open cell to the island beside it, or connect several.
    fn join(&mut self, size: Vec2i, blocked: &Bits, cell: Vec2i, sides: &[(i32, i32)]) {
        let mut own = 0;
        for (x, y) in sides.iter().map(|(x, y)| (cell.x + x, cell.y + y)) {
            if blocked.blocked(x, y) {
                continue;
            }
            let other = self.root(self.label[y as usize * size.x as usize + x as usize]);
            if own == 0 {
                own = other;
            } else if other != own {
                let (low, high) = (own.min(other), own.max(other));
                self.parent[high as usize] = low;
                own = low;
            }
        }
        if own == 0 {
            own = self.parent.len() as u32;
            self.parent.push(own);
        }
        self.label[cell.y as usize * size.x as usize + cell.x as usize] = own;
    }

    /// A cell has just been opened or blocked. `false` if only a new look at everything can tell what is
    /// connected now, because the cell may have been the only bridge.
    pub fn change(&mut self, size: Vec2i, blocked: &Bits, cell: Vec2i) -> bool {
        if !blocked.blocked(cell.x, cell.y) {
            // A game that opens cells for hours would collect numbers without end.
            if self.parent.len() > self.label.len() + 1000 {
                return false;
            }
            self.join(size, blocked, cell, &SIDES);
            return true;
        }
        self.label[cell.y as usize * size.x as usize + cell.x as usize] = 0;
        // Pieces of the ring that touch the cell with a side. With one at most, the ring still connects them.
        let open = |i: usize| !blocked.blocked(cell.x + RING[i % 8].0, cell.y + RING[i % 8].1);
        let start = (0..8).find(|i| !open(*i)).unwrap_or(0);
        let (mut pieces, mut counted) = (0, false);
        for i in start + 1..start + 8 {
            if !open(i) {
                counted = false;
            } else if i % 2 == 0 && !counted {
                (pieces, counted) = (pieces + 1, true);
            }
        }
        pieces <= 1
    }
}
