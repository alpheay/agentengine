//! A grid as text: its rows can be read and written by people and agents.
use super::{Grid, Neighbours};
use agentengine_core::{Color, Vec2, Vec3};
use agentengine_reflect::{Kind, Part, Reader, Reflect, Shape, Shapes, StateHash, Value};

mod file {
    use super::*;
    /// A map of square cells.
    #[derive(Reflect)]
    pub struct Grid {
        /// The lower left corner.
        #[reflect(default)]
        pub origin: Vec2,
        #[reflect(default = 1.0)]
        pub cell_size: f32,
        #[reflect(default)]
        pub neighbours: Neighbours,
        /// Of the widest walker. `null` is half a cell.
        #[reflect(default)]
        pub radius: Option<f32>,
        /// Counts the changes.
        #[reflect(default)]
        pub version: u64,
        /// The top row first. `#` is blocked, `.` is open, `2` to `9` and `a` to `z` cost 2 to 35.
        pub rows: Vec<String>,
    }
}

impl Grid {
    /// The rows as text, the top one first: see [`parse`](Self::parse).
    pub fn rows(&self) -> Vec<String> {
        let letter = |cost: &u8| match cost {
            0 => '#',
            1 => '.',
            _ => char::from_digit((*cost).into(), 36).unwrap_or('.'),
        };
        self.cells.chunks(self.layout.size.x as usize).rev().map(|row| row.iter().map(letter).collect()).collect()
    }
    fn file(&self) -> file::Grid {
        file::Grid {
            origin: self.layout.origin,
            cell_size: self.layout.cell,
            neighbours: self.neighbours,
            radius: self.radius,
            version: self.version,
            rows: self.rows(),
        }
    }
    fn from_file(file: file::Grid, reader: &mut Reader) -> Option<Self> {
        if !(file.cell_size.is_finite() && file.cell_size > 0.) {
            reader.within("cell_size", |r| r.problem(format!("a cell cannot be {} wide", file.cell_size), "use 1.0"));
            return None;
        }
        let grid = reader.within("rows", |reader| match Self::from_rows(&file.rows) {
            Ok(grid) => Some(grid),
            Err(fault) => {
                reader.problem(fault.cause, fault.fix);
                None
            }
        })?;
        let mut grid = grid.with_origin(file.origin).with_cell_size(file.cell_size).with_neighbours(file.neighbours);
        if let Some(radius) = file.radius {
            grid = grid.with_radius(radius);
        }
        grid.version = file.version;
        Some(grid)
    }
}

impl Reflect for Grid {
    fn part_kind(&self) -> Kind {
        Kind::Object
    }
    fn to_value(&self) -> Value {
        self.file().to_value()
    }
    fn to_save(&self) -> Value {
        self.file().to_save()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.layout.origin.hash_state(hash);
        self.layout.size.hash_state(hash);
        hash.float32(self.layout.cell);
        self.neighbours.hash_state(hash);
        self.radius.hash_state(hash);
        hash.word(self.version);
        hash.bytes(&self.cells);
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        self.file().each_part(visit)
    }
    /// For a flat game. In space a game draws [`Grid::overlay`] itself, at the height of its ground.
    fn overlay_lines(&self, overlay: &str, draw: &mut dyn FnMut(Vec3, Vec3, Color)) {
        if overlay == "nav" {
            self.overlay(0.).flat().lines.iter().for_each(|line| draw(line.from, line.to, line.color));
        }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        let (mut file, before) = (self.file(), reader.problems().len());
        file.version += 1;
        file.set_at(path, value, reader);
        if reader.problems().len() == before {
            if let Some(grid) = Self::from_file(file, reader) {
                *self = grid;
            }
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let file = file::Grid::from_value(value, reader)?;
        Self::from_file(file, reader)
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        file::Grid::describe(shapes)
    }
}
