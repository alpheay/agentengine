//! A mesh as state. It is saved as what it was built from, and built again when it is read. That gives the same
//! mesh, because a mesh depends on nothing else.
use super::piece::Grid;
use super::{Link, NavMesh, NavSettings, Piece, plan};
use agentengine_core::{Color, Vec3};
use agentengine_reflect::{Kind, Map, Part, Reader, Reflect, Shape, Shapes, StateHash, Value, lend, lent};
use std::collections::BTreeMap;

mod file {
    use super::*;
    /// What a mesh is built from.
    #[derive(Reflect)]
    pub struct NavMesh {
        #[reflect(default)]
        pub settings: NavSettings,
        #[reflect(default, memory)]
        pub pieces: BTreeMap<String, Piece>,
        /// Of the pieces that are ground from heights.
        #[reflect(default, memory)]
        pub grounds: BTreeMap<String, Grid>,
        #[reflect(default)]
        pub links: BTreeMap<String, Link>,
        #[reflect(default, memory)]
        pub version: u64,
    }
}

/// A piece without its triangles, which nobody wants to read.
#[derive(Reflect)]
struct PieceView {
    triangles: usize,
    area: String,
    from: Vec3,
    to: Vec3,
}

/// What an agent sees of a mesh.
#[derive(Reflect)]
struct View {
    settings: NavSettings,
    pieces: BTreeMap<String, PieceView>,
    links: BTreeMap<String, Link>,
    version: u64,
    #[reflect(transient)]
    tiles: usize,
    #[reflect(transient)]
    polygons: usize,
    /// Parts that nothing connects, the largest first, in square metres.
    #[reflect(transient)]
    islands: Vec<f32>,
}

impl NavMesh {
    fn view(&self) -> View {
        let piece = |piece: &Piece| {
            let (from, to) = piece.bounds().unwrap_or_default();
            PieceView { triangles: piece.triangle_count(), area: piece.area.clone(), from, to }
        };
        let mut sizes: BTreeMap<u32, f32> = BTreeMap::new();
        for (poly, island) in self.island.iter().enumerate().filter(|(_, island)| **island != 0) {
            let (tile, local) = self.split(poly as u32);
            *sizes.entry(*island).or_default() += self.tiles[tile].polys[local].size;
        }
        let mut islands: Vec<f32> = sizes.into_values().collect();
        islands.sort_by(|a, b| b.total_cmp(a));
        View {
            settings: self.settings.clone(),
            pieces: self.pieces.iter().map(|(name, p)| (name.clone(), piece(p))).collect(),
            links: self.links.clone(),
            version: self.version,
            tiles: self.tiles.len(),
            polygons: self.polygon_count(),
            islands,
        }
    }

    fn from_file(mut file: file::NavMesh, reader: &mut Reader) -> Option<Self> {
        for (name, grid) in file.grounds {
            file.pieces.entry(name).or_default().grid = Some(grid);
        }
        let made = plan(&file.settings).and_then(|plan| {
            let mut mesh = Self { plan, settings: file.settings, ..Self::default() };
            mesh.put_all(file.pieces.into_iter().map(|(name, piece)| (name, Some(piece))))?;
            // Also those that hang in the air, because their ground can come back.
            mesh.links = file.links;
            mesh.version = file.version;
            mesh.finish();
            Ok(mesh)
        });
        made.map_err(|fault| reader.problem(fault.cause, fault.fix)).ok()
    }
}

impl Reflect for NavMesh {
    fn part_kind(&self) -> Kind {
        Kind::Object
    }
    fn to_save(&self) -> Value {
        if let Some(value) = lend(self) {
            return value;
        }
        let mut parts: Vec<(&str, Value)> = vec![
            ("settings", self.settings.to_save()),
            ("pieces", self.pieces.to_save()),
            ("links", self.links.to_save()),
            ("version", self.version.into()),
        ];
        let grounds =
            self.pieces.iter().filter_map(|(name, piece)| Some((name.clone(), piece.grid.as_ref()?.to_save())));
        let grounds: Map<_, _> = grounds.collect();
        if !grounds.is_empty() {
            parts.push(("grounds", grounds.into()));
        }
        Value::Object(parts.into_iter().map(|(name, value)| (name.to_owned(), value)).collect::<Map<_, _>>())
    }
    /// Computed once after each change, so it costs nothing to ask for it in every tick.
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.hash);
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        self.view().each_part(visit);
    }
    fn overlay_lines(&self, overlay: &str, draw: &mut dyn FnMut(Vec3, Vec3, Color)) {
        if overlay == "nav" {
            self.overlay().lines.iter().for_each(|line| draw(line.from, line.to, line.color));
        }
    }
    /// Links and the costs of areas can be changed by path. For the rest there are methods.
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        let before = reader.problems().len();
        match path {
            [] => {
                // What the value does not name stays as it is.
                let mut whole = self.to_save();
                match (&mut whole, value) {
                    (Value::Object(whole), Value::Object(named)) => whole.extend(named.clone()),
                    _ => return reader.expected("the parts of a mesh by name", value),
                }
                if let Some(mesh) = Self::from_value(&whole, reader).filter(|_| reader.problems().len() == before) {
                    *self = mesh;
                }
            }
            ["links", rest @ ..] => {
                let mut links = self.links.clone();
                reader.within("links", |reader| links.set_at(rest, value, reader));
                if reader.problems().len() == before {
                    self.links = links;
                    self.version += 1;
                    self.finish();
                }
            }
            ["settings", "areas", area] => {
                let cost = reader.within("settings/areas", |reader| reader.within(area, |r| f32::from_value(value, r)));
                if let Some(cost) = cost {
                    self.set_area_cost(area, cost);
                }
            }
            _ => reader.problem(
                "this part of a mesh can only be seen",
                "change `links/...` or `settings/areas/...`, or let the game call `put` and `remove`",
            ),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if let Some(mesh) = lent(value) {
            return Some(mesh);
        }
        let file = file::NavMesh::from_value(value, reader)?;
        Self::from_file(file, reader)
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::default())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        file::NavMesh::describe(shapes)
    }
}
