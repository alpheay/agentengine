//! From files to templates: every entity with its components ready, and every mistake with its place.
use crate::file::{Data, File, Kind, Node, short};
use crate::layers::{included, is_copy_of, layers, makes_copies, means_all};
use crate::links::{Link, Target, find_links, resolve};
use crate::place::{self, Place, Places};
use crate::{Origin, Scenes};
use agentengine_core::{Fault, Quat, Transform3D, Vec2, Vec3};
use agentengine_reflect::{Component, Reader, Shape, Shapes, TypeKind, Value, closest};
use agentengine_world::{AnyComponent, Mistake, Transform, Transform2, Types};
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Words in the table of an entity that are no components.
pub(crate) const WORDS: [&str; 5] = ["prefab", "parent", "at", "remove", "parts"];
/// The same at the top of a prefab file.
pub(crate) const PREFAB_WORDS: [&str; 6] = ["extends", "values", "needs", "spawned", "remove", "parts"];
pub(crate) const SCENE_WORDS: [&str; 6] = ["include", "values", "needs", "floor", "remove", "entities"];

/// Without `floor` in the scene, an entity below this height was probably put there by mistake.
const FLOOR: f64 = -100.;

/// Two of a prefab that has two of another, and so on, are soon more than the memory can hold.
const MOST: usize = 250_000;

/// An entity to be.
#[derive(Clone, Default)]
pub(crate) struct Piece {
    /// `player` or `player.gun`. The root of a prefab has none.
    pub name: String,
    /// The piece around it.
    pub around: Option<usize>,
    /// What `parent` says, and what that is.
    pub parent: Option<(String, Target)>,
    pub prefab: Option<String>,
    /// By name.
    pub components: Vec<AnyComponent>,
    pub links: Vec<Link>,
    /// The component of the entity around it that has asked for it.
    pub made: Option<&'static str>,
    /// It is one of a list in `at`.
    listed: bool,
    /// Components with a mistake, so that later changes of them are not blamed for it.
    broken: Vec<String>,
    gone: bool,
}

impl Piece {
    pub fn get(&self, name: &str) -> Option<&AnyComponent> {
        let at = self.components.binary_search_by(|c| c.name().cmp(name)).ok()?;
        Some(&self.components[at])
    }
    fn get_mut(&mut self, name: &str) -> Option<&mut AnyComponent> {
        let at = self.components.binary_search_by(|c| c.name().cmp(name)).ok()?;
        Some(&mut self.components[at])
    }
    pub fn set(&mut self, component: AnyComponent) {
        match self.components.binary_search_by(|c| c.name().cmp(component.name())) {
            Ok(at) => self.components[at] = component,
            Err(at) => self.components.insert(at, component),
        }
    }
    fn remove(&mut self, name: &str) -> bool {
        self.links.retain(|link| link.component != name);
        let count = self.components.len();
        self.components.retain(|c| c.name() != name);
        self.components.len() < count
    }
    /// What it is attached to, as far as this template knows.
    pub fn above(&self) -> Option<usize> {
        match &self.parent {
            Some((_, Target::Piece(at))) => Some(*at),
            _ => self.around,
        }
    }
    pub fn transform(&self) -> Option<&Transform> {
        self.get(Transform::NAME)?.get()
    }
    pub fn transform2(&self) -> Option<&Transform2> {
        self.get(Transform2::NAME)?.get()
    }
    /// `None` when it has no place yet.
    fn is_flat(&self) -> Option<bool> {
        match (self.transform().is_some(), self.transform2().is_some()) {
            (true, _) => Some(false),
            (false, true) => Some(true),
            _ => None,
        }
    }
    /// Whether it has something that only a flat world shows or moves.
    fn looks_flat(&self) -> bool {
        const FLAT: [&str; 4] = ["sprite", "sprite_animation", "tilemap", "parallax"];
        self.transform().is_none()
            && self.components.iter().any(|c| c.name().ends_with('2') || FLAT.contains(&c.name()))
    }
}

/// A scene or a prefab, ready to be copied into a world.
#[derive(Clone, Default)]
pub(crate) struct Template {
    pub file: String,
    pub pieces: Vec<Piece>,
    /// Only looked into, so its order does not matter.
    pub by_name: HashMap<String, usize>,
    /// Names of entities that others have to supply.
    pub needs: BTreeSet<String>,
    pub faults: Vec<Fault>,
    pub warnings: Vec<Fault>,
    /// All files that it depends on, and itself.
    pub uses: BTreeSet<String>,
    /// How many component types there were. With more of them a fault can be gone.
    pub types: usize,
}

impl Template {
    /// Whether a component has brought this piece, or one around it.
    pub fn is_made(&self, piece: &Piece) -> bool {
        let around = |piece: &&Piece| piece.around.map(|at| &self.pieces[at]);
        std::iter::successors(Some(piece), around).any(|piece| piece.made.is_some())
    }
    pub fn find(&self, name: &str) -> Option<&Piece> {
        self.by_name.get(name).map(|at| &self.pieces[*at])
    }
    fn add(&mut self, piece: Piece) {
        if !piece.gone {
            self.by_name.insert(piece.name.clone(), self.pieces.len());
        }
        self.pieces.push(piece);
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().filter(|p| !p.gone && !p.name.is_empty()).map(|piece| piece.name.as_str())
    }
}

/// `player` and `gun` are `player.gun`. The root of a prefab has no name.
pub(crate) fn join(around: &str, name: &str) -> String {
    if around.is_empty() { name.to_owned() } else { format!("{around}.{name}") }
}

/// Where the table of an entity stands, which decides what else it can say.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// Below `[entities]`.
    Entity,
    /// Below `[parts]`.
    Part,
    /// The top of a prefab file.
    Root,
    /// What a program gives to `spawn`.
    Spawned,
}

pub(crate) struct Builder<'a> {
    pub scenes: &'a Scenes,
    pub types: &'a Types,
    pub advise: bool,
    /// The files that are being built, to notice a circle.
    pub stack: Vec<String>,
    /// It has a fault because of too many entities.
    is_full: bool,
    pub out: Template,
}

impl<'a> Builder<'a> {
    pub fn new(scenes: &'a Scenes, types: &'a Types, path: &str, stack: &[String], advise: bool) -> Self {
        let mut stack = stack.to_vec();
        stack.push(path.to_owned());
        let out = Template {
            file: path.to_owned(),
            uses: [path.to_owned()].into(),
            types: types.names().count(),
            ..Template::default()
        };
        Self { scenes, types, advise, stack, is_full: false, out }
    }

    fn fault(&mut self, file: &File, at: u32, cause: impl std::fmt::Display, fix: impl Into<String>) {
        self.out.faults.push(file.fault(at, cause, fix));
    }
    fn warn(&mut self, file: &File, at: u32, cause: impl std::fmt::Display, fix: impl Into<String>) {
        self.out.warnings.push(file.fault(at, format!("{}{cause}", crate::WARNING), fix));
    }

    pub fn prefab(mut self, file: &File) -> Template {
        let root = &file.root;
        self.words(file, Role::Root);
        match root.get("extends") {
            Some(base) => self.embed(file, None, "", base),
            None => self.out.add(Piece::default()),
        }
        self.out.pieces[0].prefab = None;
        self.body(file, 0, root, Role::Root);
        self.finish(file);
        self.out
    }

    pub fn scene(mut self, file: &Arc<File>) -> Template {
        let mut order = Vec::new();
        self.includes(file, &mut Vec::new(), &mut order);
        // Which file has introduced an entity.
        let mut owners: HashMap<String, usize> = HashMap::new();
        for (i, (file, sees)) in order.iter().enumerate() {
            self.words(file, Role::Entity);
            let Some(entities) = file.root.get("entities") else { continue };
            let Some(table) = entities.table() else {
                self.fault(file, entities.key, "`entities` has to be a table by name", "write `[entities.player]`");
                continue;
            };
            for (name, node) in self.in_order(None, table) {
                let owner = owners.get(name).map(|owner| &order[*owner].0.path);
                if let Some(owner) = owner.filter(|owner| **owner != file.path && !sees.contains(*owner)) {
                    let cause = format!("`{name}` is in {owner} too");
                    self.fault(file, node.key, cause, "rename one of them, or include that file here to change it");
                    continue;
                }
                let before = self.out.pieces.len();
                self.entity(file, None, name, node);
                for piece in &self.out.pieces[before..] {
                    owners.entry(piece.name.clone()).or_insert(i);
                }
            }
        }
        for (file, _) in &order {
            for (name, at) in self.list_of_names(file, "remove") {
                if !self.remove_all(&name) {
                    let fix = closest(&name, self.out.names());
                    self.fault(file, at, format!("there is no entity `{name}` to remove"), fix);
                }
            }
        }
        self.finish(file);
        // What one of its files needs, another one has.
        let Template { needs, by_name, .. } = &mut self.out;
        needs.retain(|name| !by_name.contains_key(name));
        self.out
    }

    /// What it includes, each once and before the one that includes it.
    fn includes(&mut self, file: &Arc<File>, above: &mut Vec<String>, order: &mut Vec<(Arc<File>, BTreeSet<String>)>) {
        above.push(file.path.clone());
        let mut sees = BTreeSet::new();
        let scenes = self.scenes;
        for (said, at) in self.list_of_names(file, "include") {
            let names = included(scenes, file, &said);
            if names.is_empty() {
                self.includes_nothing(file, at, &said);
            }
            let is_pattern = said.contains('*');
            let mut in_circle = false;
            for name in names {
                let path = Kind::Scene.path(name);
                if above.contains(&path) {
                    let circle: Vec<&str> = above.iter().map(|path| short(path)).chain([name]).collect();
                    let cause = format!("scenes include each other: {}", circle.join(" > "));
                    let fix = if is_pattern {
                        format!("write the names that you mean in place of `{said}`")
                    } else {
                        "remove one of them".into()
                    };
                    // One of a whole folder is enough to see what is wrong.
                    if !std::mem::replace(&mut in_circle, is_pattern) {
                        self.fault(file, at, cause, fix);
                    }
                    continue;
                }
                let Some(other) = scenes.files.get(&path).cloned() else {
                    let fix = closest(name, scenes.names_of(Kind::Scene));
                    self.fault(file, at, format!("there is no scene `{name}`"), fix);
                    continue;
                };
                self.out.uses.insert(path.clone());
                if !order.iter().any(|(known, _)| known.path == path) {
                    self.includes(&other, above, order);
                }
                sees.extend(
                    order.iter().find(|(known, _)| known.path == path).into_iter().flat_map(|(_, s)| s.clone()),
                );
                sees.insert(path);
            }
        }
        above.pop();
        order.push((file.clone(), sees));
    }

    /// No file is there yet, or the last one is gone: that is no mistake, or nobody could begin with the folder, or take
    /// its last file away while the game runs.
    fn includes_nothing(&mut self, file: &File, at: u32, said: &str) {
        if said.contains("**") {
            let fix = "one `*` is any text without a `/`: `props/*` is one folder, `props/*/*` the folders in it";
            return self.fault(file, at, format!("`{said}` has two `*` side by side"), fix);
        }
        if !self.advise {
            return;
        }
        let known: BTreeSet<String> =
            self.scenes.scenes().filter_map(|name| Some(format!("{}/*", name.rsplit_once('/')?.0))).collect();
        let fix = match closest(said, known.iter().map(String::as_str).filter(|known| *known != said)) {
            advice if advice.starts_with("did") => advice,
            _ => format!("write a file such as {}, or take it out", Kind::Scene.path(&said.replace('*', "one"))),
        };
        self.warn(file, at, format!("`{said}` finds no other scene"), fix);
    }

    /// Check the keys at the top of a file.
    fn words(&mut self, file: &File, role: Role) {
        for (name, _) in self.list_of_names(file, "needs") {
            self.out.needs.insert(name);
        }
        if self.advise {
            let own = file.root.get("values").and_then(Node::table).into_iter().flatten();
            for (name, node) in own.filter(|(name, _)| !file.used.contains(*name)) {
                self.warn(
                    file,
                    node.key,
                    format!("the value `{name}` is not used"),
                    format!("write `\"${name}\"`, or delete it"),
                );
            }
        }
        if role == Role::Root {
            return;
        }
        for (key, node) in file.root.table().into_iter().flatten() {
            if SCENE_WORDS.contains(&key.as_str()) {
                continue;
            }
            let fix = match closest(key, SCENE_WORDS.into_iter()) {
                advice if advice.starts_with("did") => advice,
                _ if node.table().is_some() => format!("an entity is written as `[entities.{key}]`"),
                advice => advice,
            };
            self.fault(file, node.key, format!("a scene has no `{key}`"), fix);
        }
        if let Some(floor) = file.root.get("floor").filter(|floor| !floor.value().is_number()) {
            self.fault(file, floor.at, format!("expected a height, found {}", floor.shown()), "use a number of metres");
        }
    }

    fn list_of_names(&mut self, file: &File, key: &str) -> Vec<(String, u32)> {
        let Some(node) = file.root.get(key) else { return Vec::new() };
        self.names_in(file, node, key)
    }
    fn names_in(&mut self, file: &File, node: &Node, key: &str) -> Vec<(String, u32)> {
        if node.is_null() {
            return Vec::new();
        }
        // One name alone is meant as a list of it.
        let single = node.text().map(|text| vec![(text.to_owned(), node.at)]);
        let list = node.list().and_then(|list| list.iter().map(|n| Some((n.text()?.to_owned(), n.at))).collect());
        single.or(list).unwrap_or_else(|| {
            let fix = format!("write `{key} = [\"name\"]`");
            self.fault(file, node.at, format!("expected a list of names, found {}", node.shown()), fix);
            Vec::new()
        })
    }

    /// Add the pieces of a prefab under a new name.
    fn embed(&mut self, file: &File, around: Option<usize>, name: &str, prefab: &Node) {
        let start = self.out.pieces.len();
        let base = self.base(file, prefab).filter(|base| self.has_room(file, prefab.at, base.pieces.len()));
        let Some(base) = base.filter(|base| !base.pieces.is_empty()) else {
            // Whatever its changes say cannot be checked, so they are not blamed.
            let broken = self.types.names().map(str::to_owned).collect();
            self.out.add(Piece { name: name.to_owned(), around, broken, ..Piece::default() });
            return;
        };
        self.out.pieces.reserve(base.pieces.len());
        for piece in &base.pieces {
            let mut piece = piece.clone();
            piece.name = if piece.name.is_empty() { name.to_owned() } else { join(name, &piece.name) };
            piece.around = piece.around.map(|at| at + start).or(around);
            self.out.add(piece);
        }
        self.out.pieces[start].prefab = Some(short(&base.file).to_owned());
        self.out.needs.extend(base.needs.iter().cloned());
    }

    fn has_room(&mut self, file: &File, at: u32, more: usize) -> bool {
        let count = self.out.pieces.len().saturating_add(more);
        if count > MOST {
            let cause = format!("this makes {count} entities, and more than {MOST} do not fit in one file");
            self.fault(file, at, cause, "make fewer copies, or load several scenes");
            self.is_full = true;
        }
        count <= MOST
    }

    fn base(&mut self, file: &File, prefab: &Node) -> Option<Arc<Template>> {
        let Some(name) = prefab.text() else {
            if !prefab.is_null() {
                let cause = format!("expected the name of a prefab, found {}", prefab.shown());
                self.fault(file, prefab.at, cause, "write `prefab = \"crate\"` for prefabs/crate.toml");
            }
            return None;
        };
        let path = Kind::Prefab.path(name);
        if !self.scenes.files.contains_key(&path) {
            let fix = match closest(name, self.scenes.names_of(Kind::Prefab)) {
                advice if advice.is_empty() => format!("write {path}"),
                advice => advice,
            };
            self.fault(file, prefab.at, format!("there is no prefab `{name}`"), fix);
            return None;
        }
        if self.stack.contains(&path) {
            let circle: Vec<&str> = self.stack.iter().map(|path| short(path)).chain([name]).collect();
            let cause = format!("prefabs contain each other: {}", circle.join(" > "));
            self.fault(file, prefab.at, cause, "remove one of them");
            self.out.uses.insert(path);
            return None;
        }
        // Also of one that cannot be read, or this would go on without it as if nothing was wrong.
        self.out.uses.insert(path.clone());
        let base = self.scenes.template_in(self.types, &path, &self.stack)?;
        self.out.uses.extend(base.uses.iter().cloned());
        Some(base)
    }

    /// Make an entity, or change one that is there already.
    fn entity(&mut self, file: &File, around: Option<usize>, name: &str, node: &Node) {
        let role = if around.is_some() { Role::Part } else { Role::Entity };
        if node.is_null() && around.is_some() {
            let full = join(&self.out.pieces[around.unwrap_or_default()].name, name);
            if !self.remove_piece(&full) {
                self.fault(
                    file,
                    node.key,
                    format!("there is no part `{full}` to remove"),
                    closest(&full, self.out.names()),
                );
            }
            return;
        }
        if node.is_null() {
            return;
        }
        if node.table().is_none() {
            let cause = format!("expected the components of `{name}`, found {}", node.shown());
            return self.fault(file, node.at, cause, "write `{ prefab = \"crate\" }`");
        }
        let id = name.split_once('v').is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
        if name.is_empty() || id || name.contains(['.', '/', '*', '#']) {
            let fix = if name.contains('.') {
                "a part is written as `parts.gun` inside its entity"
            } else {
                "use letters and digits"
            };
            return self.fault(file, node.key, format!("`{name}` cannot be the name of an entity"), fix);
        }
        let full = around.map_or_else(|| name.to_owned(), |at| join(&self.out.pieces[at].name, name));
        if let Some(at) = self.out.by_name.get(&full).copied() {
            if let Some(prefab) = node.get("prefab") {
                let cause = format!("there is a `{full}` already{}", self.reason(&full));
                return self.fault(
                    file,
                    prefab.key,
                    cause,
                    "without `prefab` this changes that one, or take another name",
                );
            }
            self.body(file, at, node, role);
            return self.place_again(file, at, node);
        }

        // `shutter` is all of `shutter-1`, `shutter-2` and so on, which a file below has made.
        let listed = self.listed(&full);
        if means_all(node) && !listed.is_empty() {
            let has_all = |at: &usize| self.has_all(&self.out.pieces[*at], node);
            if listed.iter().all(has_all) {
                return listed.into_iter().for_each(|at| self.body(file, at, node, role));
            }
            let first = &self.out.pieces[listed[0]].name;
            let cause = format!("`{full}` is a new one beside `{first}` and the others of its list");
            self.warn(file, node.key, cause, "to change all of them, name only what each of them has");
        }

        let start = self.out.pieces.len();
        // The number of the copies decides the name of the first, so look at `at` before.
        let several = makes_copies(node);
        let first = if several { format!("{full}-1") } else { full.clone() };
        if several && self.out.by_name.contains_key(&first) {
            let cause = format!("there is a `{first}` already, which is what the first copy of `{full}` is called");
            return self.fault(file, node.key, cause, "rename one of them");
        }
        match node.get("prefab") {
            Some(prefab) => self.embed(file, around, &first, prefab),
            None => self.out.add(Piece { name: first.clone(), around, ..Piece::default() }),
        }
        self.body(file, start, node, role);
        self.is_other_meant(file, start, name, node);
        let Some(at) = node.get("at") else { return };
        // `{ line = 9, .. }` looks the same in both kinds of world, so what stands there decides.
        let likely = self.out.pieces[start..].iter().any(Piece::looks_flat);
        let read = match place::read(at, self.out.pieces[start].is_flat(), likely) {
            Ok(read) => read,
            Err(wrong) => return self.wrong_place(file, &full, wrong),
        };
        if !self.has_transform(file, at, read.flat) || self.placed_twice(file, node, read.flat) {
            return;
        }
        match read.places {
            Places::One(place) => put_at(&mut self.out.pieces[start], place, read.flat),
            Places::Many(places) => {
                let made = self.out.pieces.len() - start;
                if !self.has_room(file, at.at, made.saturating_mul(places.len().saturating_sub(1))) {
                    return;
                }
                self.out.pieces[start].listed = true;
                for (i, place) in places.iter().enumerate().skip(1) {
                    let name = format!("{full}-{}", i + 1);
                    if self.out.by_name.contains_key(&name) {
                        let cause = format!("there is a `{name}` already, which is what a copy of `{full}` is called");
                        return self.fault(file, node.key, cause, "rename one of them");
                    }
                    let shift = self.out.pieces.len() - start;
                    for from in start..start + made {
                        let mut piece = self.out.pieces[from].clone();
                        piece.name = format!("{name}{}", &piece.name[first.len()..]);
                        piece.around = piece.around.map(|at| if at >= start { at + shift } else { at });
                        self.out.add(piece);
                    }
                    put_at(&mut self.out.pieces[start + shift], *place, read.flat);
                }
                match places.first() {
                    Some(place) => put_at(&mut self.out.pieces[start], *place, read.flat),
                    None => drop(self.remove_piece(&first)),
                }
            }
        }
    }

    /// The tables of entities or parts, and first those that speak of a whole list, so that one of it can differ.
    fn in_order<'n>(&self, around: Option<usize>, table: &'n IndexMap<String, Node>) -> Vec<(&'n String, &'n Node)> {
        let full = |name: &str| around.map_or_else(|| name.to_owned(), |at| join(&self.out.pieces[at].name, name));
        let (mut all, one): (Vec<_>, Vec<_>) =
            table.iter().partition(|(name, node)| means_all(node) && !self.listed(&full(name)).is_empty());
        all.extend(one);
        all
    }
    /// All of the list that is called so: `crate-1`, `crate-2` and so on for `crate`.
    fn listed(&self, name: &str) -> Vec<usize> {
        if self.out.by_name.contains_key(name) {
            return Vec::new();
        }
        let of_it = |piece: &Piece| piece.listed && !piece.gone && is_copy_of(&piece.name, name);
        (0..self.out.pieces.len()).filter(|at| of_it(&self.out.pieces[*at])).collect()
    }
    /// One, or all of a list.
    fn remove_all(&mut self, name: &str) -> bool {
        let all: Vec<String> = self.listed(name).into_iter().map(|at| self.out.pieces[at].name.clone()).collect();
        let mut any = self.remove_piece(name);
        for name in all {
            any |= self.remove_piece(&name);
        }
        any
    }
    /// Whether an entity has everything that a table names.
    fn has_all(&self, other: &Piece, node: &Node) -> bool {
        let parts = node.get("parts").and_then(Node::table).into_iter().flat_map(|parts| parts.keys());
        let mut parts = parts.map(|part| join(&other.name, part));
        let has = |key: &String| WORDS.contains(&key.as_str()) || other.get(key).is_some();
        parts.all(|part| self.out.by_name.contains_key(&part) || !self.listed(&part).is_empty())
            && node.table().is_some_and(|table| table.keys().all(has))
    }

    /// Why a name is taken, if the file does not show it plainly.
    fn reason(&self, name: &str) -> &'static str {
        let (base, _) = name.rsplit_once('-').unwrap_or_default();
        let copy = !base.is_empty() && is_copy_of(name, base) && !self.out.by_name.contains_key(base);
        if copy { ": it is one of several copies" } else { "" }
    }

    /// `at` in the table of an entity that exists moves it.
    fn place_again(&mut self, file: &File, piece: usize, node: &Node) {
        let Some(at) = node.get("at") else { return };
        let full = self.out.pieces[piece].name.clone();
        match place::read(at, self.out.pieces[piece].is_flat(), false) {
            Err(wrong) => self.wrong_place(file, &full, wrong),
            Ok(read) => match read.places {
                Places::One(place) => {
                    if self.has_transform(file, at, read.flat) && !self.placed_twice(file, node, read.flat) {
                        put_at(&mut self.out.pieces[piece], place, read.flat);
                    }
                }
                Places::Many(_) => {
                    let cause = format!("`{full}` exists already, so it has only one place");
                    self.fault(file, at.at, cause, "use `at = [x, y, z]`");
                }
            },
        }
    }
    fn wrong_place(&mut self, file: &File, name: &str, wrong: Vec<place::Wrong>) {
        for (at, cause, fix) in wrong {
            self.fault(file, at, format!("{name}/at: {cause}"), fix);
        }
    }
    fn has_transform(&mut self, file: &File, at: &Node, flat: bool) -> bool {
        let name = if flat { Transform2::NAME } else { Transform::NAME };
        let known = self.types.contains(name);
        if !known {
            let cause = format!("`at` needs the component `{name}`, which this game does not have");
            self.fault(file, at.key, cause, "add `agentengine_scene::types(&mut types)` to the game");
        }
        known
    }
    fn placed_twice(&mut self, file: &File, node: &Node, flat: bool) -> bool {
        let name = if flat { Transform2::NAME } else { Transform::NAME };
        let Some(position) = node.get(name).and_then(|transform| transform.get("position")) else { return false };
        self.fault(file, position.key, "the place is given twice, here and by `at`", "keep one of them");
        true
    }

    /// Everything that the table of one entity says.
    pub fn changes(&mut self, node: &Node) {
        let nowhere = File::parse("", Kind::Prefab, "", None);
        self.body(&nowhere, 0, node, Role::Spawned);
        self.place_again(&nowhere, 0, node);
    }

    pub fn finish_changes(&mut self) {
        self.finish(&File::parse("", Kind::Prefab, "", None));
    }

    /// A part that is new, stands nowhere and has only what one beside it has too, under a name that is almost the same:
    /// `parts.gat.parts.bars` beside a `gate` with `bars`.
    fn is_other_meant(&mut self, file: &File, at: usize, name: &str, node: &Node) {
        let (Some(around), Some(table), true) = (self.out.pieces[at].around, node.table(), self.advise) else { return };
        if !means_all(node) {
            return;
        }
        let beside = self.out.pieces[..at].iter().filter(|other| other.around == Some(around) && !other.gone);
        let known = beside.filter(|other| self.has_all(other, node));
        let known = known.map(|other| other.name.rsplit('.').next().unwrap_or(&other.name).to_owned());
        // Few mistakes are in the first letter, and a `belt` beside a `helm` is none.
        let known = known.filter(|other| other.chars().next() == name.chars().next());
        let known: Vec<String> = known.filter(|other| !are_siblings(name, other)).collect();
        let fix = closest(name, known.iter().map(String::as_str));
        if !table.is_empty() && fix.starts_with("did you mean") {
            let cause = format!("`{name}` is a new part, and has only what another one has too");
            self.warn(file, node.key, cause, fix);
        }
    }

    fn body(&mut self, file: &File, at: usize, node: &Node, role: Role) {
        let Some(table) = node.table() else {
            return self.fault(file, node.at, format!("expected components by name, found {}", node.shown()), "");
        };
        let removals = table.get("remove").map(|node| self.names_in(file, node, "remove")).unwrap_or_default();
        // Without what the prefab brings a component starts afresh, so this comes before the changes.
        let (mut fields, mut copies) = (Vec::new(), Vec::new());
        let removed = removals.clone();
        for (path, place) in removals {
            if let Some(part) = path.strip_prefix("parts.") {
                // `parts.gun.parts.sight` as in the file, or `parts.gun.sight` as in the world.
                let full = join(&self.out.pieces[at].name, &part.replace(".parts.", "."));
                if !self.remove_all(&full) {
                    copies.push((full, place));
                }
            } else if path.contains('.') {
                fields.push((path, place));
            } else if !self.out.pieces[at].remove(&path) && !self.out.pieces[at].broken.contains(&path) {
                let known: Vec<&str> = self.out.pieces[at].components.iter().map(AnyComponent::name).collect();
                let fix = if self.out.by_name.contains_key(&path) {
                    format!(
                        "this takes components away; `remove = [\"{path}\"]` at the top of the scene takes the entity"
                    )
                } else {
                    closest(&path, known.into_iter())
                };
                self.fault(file, place, format!("there is no `{path}` to remove"), fix);
            }
        }
        for (key, node) in table {
            match (key.as_str(), role) {
                ("remove" | "parts", _) | ("prefab", Role::Entity | Role::Part) => {}
                ("at", Role::Entity | Role::Part | Role::Spawned) => {}
                ("extends" | "values" | "needs", Role::Root) => {}
                ("spawned", Role::Root) if node.value().is_boolean() => {}
                ("parent", Role::Entity) => match node.text() {
                    Some(name) => {
                        self.out.pieces[at].parent = Some((name.to_owned(), Target::Outside(String::new())));
                    }
                    None => {
                        let cause = format!("expected the name of an entity, found {}", node.shown());
                        self.fault(file, node.at, cause, "write `parent = \"ship\"`");
                    }
                },
                // The caller has dealt with it.
                ("parent", Role::Spawned) => {}
                (Origin::NAME, _) => {
                    self.fault(file, node.key, "`origin` is set by the engine", "leave it out");
                }
                (_, Role::Spawned) if node.is_null() => drop(self.out.pieces[at].remove(key)),
                _ => self.component(file, at, key, node, role),
            }
        }
        for (path, place) in &fields {
            self.remove_field(file, at, path, *place);
        }
        for maker in self.types.makers() {
            let is_it = |path: &str| path.split('.').next() == Some(maker);
            if table.contains_key(maker) || removed.iter().chain(&fields).any(|(path, _)| is_it(path)) {
                self.make(file, at, maker, table.get(maker).unwrap_or(node));
            }
        }
        if let Some(parts) = table.get("parts") {
            match parts.table() {
                Some(parts) => {
                    let parts = self.in_order(Some(at), parts);
                    parts.into_iter().for_each(|(name, node)| self.entity(file, Some(at), name, node));
                }
                None => {
                    let fix = "write `parts.gun = { prefab = \"gun\" }`";
                    self.fault(file, parts.at, "`parts` has to be a table by name", fix);
                }
            }
        }
        // One of several copies that this very table makes.
        for (full, place) in copies {
            if !self.remove_piece(&full) {
                let around = full.match_indices('.').rev().map(|(i, _)| full.split_at(i));
                let part = around.into_iter().find(|(part, _)| self.out.by_name.contains_key(*part));
                let fix =
                    match part.and_then(|(part, rest)| Some((part.strip_prefix(&self.out.pieces[at].name)?, rest))) {
                        Some((part, rest)) if !part.is_empty() => {
                            let part = part.trim_start_matches('.').replace('.', ".parts.");
                            format!("what a part has is removed with `parts.{part}.remove = [\"{}\"]`", &rest[1..])
                        }
                        _ => closest(&full, self.out.names()),
                    };
                self.fault(file, place, format!("there is no part `{full}` to remove"), fix);
            }
        }
    }

    /// The parts that a component brings, in place of those that it has brought before it changed.
    fn make(&mut self, file: &File, at: usize, maker: &'static str, node: &Node) {
        let own = |piece: &Piece| piece.around == Some(at) && piece.made == Some(maker) && !piece.gone;
        let old = self.out.pieces.iter().filter(|piece| own(piece)).map(|piece| piece.name.clone());
        for name in old.collect::<Vec<_>>() {
            self.remove_piece(&name);
        }
        let Some(parts) = self.out.pieces[at].get(maker).and_then(|component| self.types.parts(component)) else {
            return;
        };
        let name = join_path(&[&self.out.pieces[at].name, maker]);
        for Mistake { spot, cause, fix } in parts.mistakes {
            let place = file.spot(node, &spot);
            self.fault(file, place, format!("{}: {cause}", join_path(&[&name, &spot.path])), fix);
        }
        // Nobody has written these, so there is no advice for them.
        let advise = std::mem::take(&mut self.advise);
        for part in parts.list {
            let (place, start) = (file.spot(node, &part.spot), self.out.pieces.len());
            self.entity(file, Some(at), &part.name, &Node::from_value(&part.table).moved(place, place));
            for piece in &mut self.out.pieces[start..] {
                piece.made = piece.made.or((piece.around == Some(at)).then_some(maker));
            }
            if self.is_full {
                break;
            }
        }
        self.advise = advise;
    }

    fn component(&mut self, file: &File, at: usize, key: &str, node: &Node, role: Role) {
        if !self.types.contains(key) {
            let fix = self.advice(key, node, role);
            let cause = match role {
                Role::Root if WORDS.contains(&key) => format!("a prefab file has no `{key}`"),
                Role::Part if key == "parent" => "a part belongs to the entity around it".into(),
                _ => format!("there is no component `{key}`"),
            };
            return self.fault(file, node.key, cause, fix);
        }
        let later = &self.scenes.later;
        let asked = later.count();
        let value = node.value();
        let mut reader = Reader::strict().give(later.clone());
        let piece = &mut self.out.pieces[at];
        if piece.broken.iter().any(|broken| broken == key) {
            return;
        }
        let had_links = piece.links.iter().any(|link| link.component == key);
        let mut before = None;
        match piece.get_mut(key) {
            Some(component) => {
                before = self.advise.then(|| component.item().to_save());
                component.item_mut().set_at(&[], &value, &mut reader);
            }
            None => match self.types.read(key, &value, &mut reader) {
                Some(component) => piece.set(component),
                None => piece.broken.push(key.to_owned()),
            },
        }
        let problems = reader.take_problems();
        if problems.is_empty() && (had_links || later.count() != asked) {
            let links = piece.get(key).map(|component| find_links(component, later)).unwrap_or_default();
            piece.links.retain(|link| link.component != key);
            piece.links.extend(links);
        }
        let name = join_path(&[&piece.name, key]);
        let after = before.is_some().then(|| piece.get(key).map(|c| c.item().to_save())).flatten();
        for problem in problems {
            // It has the name of a value that does not exist, which is told already.
            if !file.path.is_empty() && node.below(&problem.path).is_null() {
                continue;
            }
            let place = node.locate(&problem.path, problem.key.as_deref());
            let path = join_path(&[&name, &problem.path]);
            let (cause, mut fix) = match problem.cause.as_str() {
                "is missing" => (format!("{path} is missing"), "give it a value".to_owned()),
                cause => (format!("{path}: {cause}"), problem.fix),
            };
            if matches!(node.data, Data::Value(Value::Bool(false))) {
                fix = format!("to take a component away, write `remove = [\"{key}\"]`");
            }
            self.fault(file, place, cause, fix);
        }
        if let (Some(before), Some(after)) = (before, after) {
            self.idle_change(file, &name, node, &before, &after);
        }
    }

    /// Tell of changes that say what is so already.
    fn idle_change(&mut self, file: &File, name: &str, node: &Node, before: &Value, after: &Value) {
        let fields = node.table().filter(|table| !table.is_empty() && before.is_object());
        let Some(fields) = fields else {
            if before == after {
                self.warn(file, node.key, format!("{name} is {} without this too", node.shown()), "leave it out");
            }
            return;
        };
        for (field, node) in fields {
            if before.get(field).is_some_and(|old| after.get(field) == Some(old)) {
                let cause = format!("{name}/{field} is {} without this too", node.shown());
                self.warn(file, node.key, cause, "leave it out");
            }
        }
    }

    /// For a key that is no component.
    fn advice(&self, key: &str, node: &Node, role: Role) -> String {
        match (key, role) {
            ("prefab", Role::Root) => return "a prefab is based on another one with `extends = \"name\"`".into(),
            ("extends", _) => return "an entity is based on a prefab with `prefab = \"name\"`".into(),
            ("entities", Role::Root) => return "entities inside of a prefab are `[parts.name]`".into(),
            ("at" | "parent", Role::Root) => return "say it where the prefab is used".into(),
            ("parent", Role::Part) => return "leave it out, or make it an entity of the scene".into(),
            _ => {}
        }
        let words: &[&'static str] = if role == Role::Root { &PREFAB_WORDS } else { &WORDS };
        let known = self.types.names().filter(|name| *name != Origin::NAME).chain(words.iter().copied());
        let close = closest(key, known);
        if close.starts_with("did") {
            return close;
        }
        let owners = self.fields_called(key);
        if !owners.is_empty() {
            let one = format!("write `{} = {{ {key} = {} }}`", owners[0], toml_text(node));
            return format!("it is a field of {}: {one}", owners.join(" and "));
        }
        if role == Role::Root && node.table().is_some() {
            return format!("an entity inside of a prefab is `[parts.{key}]`; {close}");
        }
        format!("{close}; a new component is added in `fn types` of the game")
    }

    /// The components that have a field with this name.
    fn fields_called(&self, field: &str) -> Vec<&'static str> {
        let mut shapes = Shapes::default();
        let types = self.types.shapes(&mut shapes);
        let has = |shape: &Shape| match shape {
            Shape::Named(name) => shapes.get(name).is_some_and(|shape| match &shape.kind {
                TypeKind::Struct { fields, .. } => fields.iter().any(|f| f.name == field),
                TypeKind::Enum { .. } => false,
            }),
            _ => false,
        };
        types
            .iter()
            .filter(|(name, shape)| **name != Origin::NAME && has(shape))
            .map(|(name, _)| *name)
            .take(3)
            .collect()
    }

    /// `remove = ["target.who"]` empties an optional field, or takes a key out of a map.
    fn remove_field(&mut self, file: &File, at: usize, path: &str, place: u32) {
        let mut steps = path.split('.');
        let key = steps.next().unwrap_or_default();
        let steps: Vec<&str> = steps.collect();
        let piece = &mut self.out.pieces[at];
        if piece.broken.iter().any(|broken| broken == key) {
            return;
        }
        let known: Vec<&str> = piece.components.iter().map(AnyComponent::name).collect();
        let fix = closest(key, known.into_iter());
        let name = join_path(&[&piece.name, key]);
        let Some(component) = piece.get_mut(key) else {
            return self.fault(file, place, format!("there is no `{key}` to remove `{path}` from"), fix);
        };
        let mut reader = Reader::strict();
        let there = !steps.is_empty() && value_at(&component.item().to_save(), &steps).is_some_and(|v| !v.is_null());
        component.item_mut().set_at(&steps, &Value::Null, &mut reader);
        let links = find_links(component, &self.scenes.later);
        piece.links.retain(|link| link.component != key);
        piece.links.extend(links);
        let problems = reader.take_problems();
        if let Some(problem) = problems.first() {
            let cause = format!("{name}: `{path}` cannot be removed: {}", problem.cause);
            self.fault(file, place, cause, "only optional fields and keys of maps can");
        } else if !there && self.advise {
            self.warn(file, place, format!("{name}: `{path}` is empty without this too"), "leave it out");
        }
    }

    /// Take away an entity and what is inside of it.
    fn remove_piece(&mut self, name: &str) -> bool {
        let Some(at) = self.out.by_name.get(name).copied() else { return false };
        let mut gone = BTreeSet::from([at]);
        for i in at..self.out.pieces.len() {
            if i == at || self.out.pieces[i].around.is_some_and(|around| gone.contains(&around)) {
                gone.insert(i);
                self.out.pieces[i].gone = true;
                self.out.by_name.remove(&self.out.pieces[i].name);
            }
        }
        true
    }

    /// Put the names and references in order, and look at the whole.
    pub fn finish(&mut self, file: &File) {
        if self.out.pieces.iter().any(|piece| piece.gone) {
            let mut places = vec![None; self.out.pieces.len()];
            let left = self.out.pieces.iter().enumerate().filter(|(_, piece)| !piece.gone);
            for (kept, (i, piece)) in left.enumerate() {
                places[i] = Some(kept);
                self.out.by_name.insert(piece.name.clone(), kept);
            }
            self.out.pieces.retain(|piece| !piece.gone);
            for piece in &mut self.out.pieces {
                piece.around = piece.around.and_then(|around| places[around]);
            }
        }
        let is_scene = file.kind == Kind::Scene && !file.path.is_empty();
        let mut missing = Vec::new();
        let (by_name, later) = (&self.out.by_name, &self.scenes.later);
        for piece in &mut self.out.pieces {
            if let Some((name, target)) = &mut piece.parent {
                *target = match resolve(&piece.name, name, |name| by_name.get(name).copied()) {
                    Some(at) => Target::Piece(at),
                    None => {
                        missing.push((piece.name.clone(), "parent".to_owned(), name.clone()));
                        Target::Outside(name.clone())
                    }
                };
            }
            for link in &mut piece.links {
                let path = || join_path(&[link.component, &link.path.join("/")]);
                for (handle, target) in &mut link.targets {
                    let name = later.name(*handle).unwrap_or_default();
                    *target = match resolve(&piece.name, &name, |name| by_name.get(name).copied()) {
                        Some(at) => Target::Piece(at),
                        None => {
                            missing.push((piece.name.clone(), path(), name.clone()));
                            Target::Outside(name)
                        }
                    };
                }
            }
        }
        if is_scene {
            missing.retain(|(_, _, name)| !self.out.needs.contains(name));
            for (entity, path, name) in &missing {
                self.unknown_entity(file, entity, path, name);
            }
            self.circles(file);
            if self.advise && self.out.faults.is_empty() {
                self.look_at_places(file);
            }
        }
        if self.is_full {
            // Nobody can use it, and those that contain it would copy it again and again.
            self.out.pieces.truncate(1);
            self.out.by_name.retain(|_, at| *at == 0);
        }
    }

    /// Say that a reference leads nowhere, at the place where it was written.
    pub fn unknown_entity(&mut self, file: &File, entity: &str, path: &str, name: &str) {
        let (component, rest) = path.split_once('/').unwrap_or((path, ""));
        let own = layers(self.scenes, &file.path, entity);
        // No table speaks of a part that a component has brought, so take the one that has the component.
        let above = std::iter::successors(Some(entity), |inner| inner.rsplit_once('.').map(|(above, _)| above));
        let around = above.filter(|_| own.is_empty()).find_map(|above| {
            let layer = layers(self.scenes, &file.path, above).into_iter().next()?;
            let cause = format!("{}: there is no entity `{name}`", join_path(&[entity, path]));
            Some(layer.file.fault(layer.node.key, cause, String::new()))
        });
        let found = own.into_iter().find_map(|layer| {
            let node = layer.node.get(component)?;
            // The text itself, which can be deeper than the part that is set as a whole.
            let place = find_text(node, rest, name)?;
            Some(layer.file.fault(
                place,
                format!("{}: there is no entity `{name}`", join_path(&[entity, path])),
                String::new(),
            ))
        });
        let mut fault =
            found.or(around).unwrap_or_else(|| Fault::new(format!("there is no entity `{name}`")).at(&file.path, 0));
        let first = format!("{name}-1");
        fault.fix = if self.out.by_name.contains_key(&first) {
            format!("there are several, called `{first}`, `{name}-2` and so on")
        } else {
            let close = closest(name, self.out.names());
            let close = if close.is_empty() { close } else { format!("{close} ") };
            format!("{close}If the program or another scene makes it, add `needs = [\"{name}\"]`")
        };
        self.out.faults.push(fault);
    }

    /// `parent` must not lead back to the entity itself.
    fn circles(&mut self, file: &File) {
        // Those whose way to the top is known.
        let mut fine = vec![false; self.out.pieces.len()];
        let mut faults = Vec::new();
        for start in 0..self.out.pieces.len() {
            let mut way = Vec::new();
            let mut next = Some(start);
            while let Some(at) = next.filter(|at| !fine[*at]) {
                if way.contains(&at) {
                    let names: Vec<&str> =
                        way.iter().chain([&at]).map(|at| self.out.pieces[*at].name.as_str()).collect();
                    let name =
                        way.iter().rev().find(|at| self.out.pieces[**at].parent.is_some()).copied().unwrap_or(at);
                    let layer = layers(self.scenes, &file.path, &self.out.pieces[name].name).into_iter();
                    let node = layer.filter_map(|layer| Some((layer.file, layer.node.get("parent")?.at))).next();
                    let cause = format!("entities are attached to each other: {}", names.join(" > "));
                    faults.extend(node.map(|(file, at)| file.fault(at, cause, "remove one `parent`")));
                    break;
                }
                way.push(at);
                next = self.out.pieces[at].above();
            }
            way.into_iter().for_each(|at| fine[at] = true);
        }
        self.out.faults.append(&mut faults);
    }

    /// Entities where nobody will find them, and two in one place.
    fn look_at_places(&mut self, file: &File) {
        let floor = file.root.get("floor").and_then(|floor| floor.value().as_f64());
        let own = |piece: &Piece| match (piece.transform(), piece.transform2()) {
            (Some(transform), _) => transform.matrix(),
            (None, Some(flat)) => Transform::at(Vec3::new(flat.position.x, flat.position.y, 0.)).matrix(),
            _ => Transform3D::IDENTITY,
        };
        let height = |piece: &Piece| {
            let (mut place, mut next) = (own(piece), piece.above());
            while let Some(above) = next.map(|at| &self.out.pieces[at]) {
                (place, next) = (own(above) * place, above.above());
            }
            f64::from(place.origin.y)
        };
        // Heights of a flat game are in units of its own.
        let below = |piece: &Piece| {
            let lowest = floor.or(piece.transform().map(|_| FLOOR));
            Some(height(piece)).filter(|height| lowest.is_some_and(|lowest| *height < lowest))
        };
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut warnings = Vec::new();
        for (i, piece) in self.out.pieces.iter().enumerate() {
            // One warning is enough for all that hangs on it.
            let hangs = |piece: &Piece| piece.above().is_some_and(|at| below(&self.out.pieces[at]).is_some());
            if let Some(height) = below(piece).filter(|_| !hangs(piece)) {
                let cause = format!("`{}` is far below the world, at a height of {height}", piece.name);
                let fix = format!("correct its place, or set `floor = {}` at the top of the scene", height.floor());
                warnings.push((i, cause, fix));
            }
            if piece.around.is_some() || (piece.transform().is_none() && piece.transform2().is_none()) {
                continue;
            }
            // Copied and forgotten: the same thing at the same place.
            let looks = piece.prefab.clone().unwrap_or_else(|| {
                let others =
                    piece.components.iter().filter(|c| ![Transform::NAME, Transform2::NAME].contains(&c.name()));
                others.map(|c| format!("{}={}", c.name(), c.item().to_save())).collect::<Vec<_>>().join(",")
            });
            if looks.is_empty() {
                continue;
            }
            let text = |c: Option<&AnyComponent>| c.map(|c| c.item().to_save().to_string()).unwrap_or_default();
            let key = format!(
                "{looks}|{:?}|{}|{}",
                piece.parent.as_ref().map(|(name, _)| name),
                text(piece.get(Transform::NAME)),
                text(piece.get(Transform2::NAME))
            );
            if let Some(other) = seen.insert(key, i) {
                let cause = format!(
                    "`{}` is at the same place as `{}` and looks the same",
                    piece.name, self.out.pieces[other].name
                );
                warnings.push((i, cause, "move or delete one of them".to_owned()));
            }
        }
        for (i, cause, fix) in warnings {
            let layers = layers(self.scenes, &file.path, &self.out.pieces[i].name);
            let Some(layer) = layers.first() else { continue };
            let at = layer.node.get("at").or_else(|| layer.node.get(Transform::NAME)).map_or(layer.node.key, |n| n.key);
            let warning = layer.file.fault(at, format!("{}{cause}", crate::WARNING), fix);
            self.out.warnings.push(warning);
        }
    }
}

fn put_at(piece: &mut Piece, place: Place, flat: bool) {
    let old = piece.get(if flat { Transform2::NAME } else { Transform::NAME });
    let new = placed(old, place, flat);
    piece.set(new);
}

/// The transform of an entity after `at`.
pub(crate) fn placed(transform: Option<&AnyComponent>, place: Place, flat: bool) -> AnyComponent {
    let [x, y, z] = place.position.map(|n| n as f32);
    let scale = place.scale.unwrap_or(1.) as f32;
    if flat {
        let mut transform = transform.and_then(|t| t.get::<Transform2>()).copied().unwrap_or_default();
        transform.position = Vec2::new(x, y);
        // Adding nothing would turn -0 into 0.
        if place.turn != 0. {
            transform.degrees += place.turn as f32;
        }
        transform.scale *= f64::from(scale);
        return AnyComponent::new(transform);
    }
    let mut transform = transform.and_then(|t| t.get::<Transform>()).copied().unwrap_or_default();
    transform.position = Vec3::new(x, y, z);
    if place.turn != 0. {
        transform.rotation = Quat::from_euler(Vec3::new(0., place.turn.to_radians() as f32, 0.)) * transform.rotation;
    }
    transform.scale *= f64::from(scale);
    AnyComponent::new(transform)
}

/// Parts of a path, without those that are empty.
pub(crate) fn join_path(parts: &[&str]) -> String {
    parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join("/")
}

pub(crate) fn value_at<'v>(value: &'v Value, path: &[impl AsRef<str>]) -> Option<&'v Value> {
    path.iter().try_fold(value, |value, step| match value {
        Value::Object(map) => map.get(step.as_ref()),
        Value::Array(list) => list.get(step.as_ref().parse::<usize>().ok()?),
        _ => None,
    })
}

/// Where a text stands below a part of a value.
fn find_text(node: &Node, path: &str, text: &str) -> Option<u32> {
    fn search(node: &Node, text: &str) -> Option<u32> {
        match &node.data {
            Data::Table(table) => {
                table.iter().find_map(|(key, node)| if key == text { Some(node.key) } else { search(node, text) })
            }
            Data::List(list) => list.iter().find_map(|node| search(node, text)),
            Data::Value(value) => (value.as_str() == Some(text)).then_some(node.at),
        }
    }
    let inner = path.split('/').filter(|step| !step.is_empty()).try_fold(node, |node, step| match &node.data {
        Data::Table(table) => table.get(step),
        Data::List(list) => list.get(step.parse::<usize>().ok()?),
        Data::Value(_) => None,
    });
    search(inner.unwrap_or(node), text)
}

/// A value as a file would say it, for advice.
fn toml_text(node: &Node) -> String {
    if node.table().is_some() { "{ ... }".into() } else { node.shown() }
}

/// Whether two names tell two of a kind apart, such as `eye_l` and `eye_r`, `left-lamp` and `right-lamp`, `leg-1` and
/// `leg-2`: all words but one are the same, and that one is a side or a number.
fn are_siblings(one: &str, other: &str) -> bool {
    const SIDES: [&str; 12] =
        ["left", "right", "front", "back", "rear", "top", "bottom", "upper", "lower", "inner", "outer", "middle"];
    let words = |name: &str| name.split(['-', '_']).map(str::to_owned).collect::<Vec<_>>();
    let (one, other) = (words(one), words(other));
    let tells = |word: &str| word.len() == 1 || SIDES.contains(&word) || word.parse::<u32>().is_ok();
    let mut differ = one.iter().zip(&other).filter(|(a, b)| a != b);
    let first = differ.next().is_some_and(|(a, b)| tells(a) && tells(b));
    one.len() == other.len() && first && differ.next().is_none()
}
