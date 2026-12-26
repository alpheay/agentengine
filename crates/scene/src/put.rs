//! One value into the file that it comes from, and nothing else in it.
use crate::build::value_at;
use crate::file::{File, Kind, Node, VALUES, short};
use crate::layers::{Layer, copy_number, layers};
use crate::look::{PLACES, otherwise, says_either};
use crate::write::{Writer, looks, merge, short_number};
use crate::{Origin, Scenes, Written};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reader, Value, closest};
use agentengine_world::{Types, World};
use std::fmt;
use toml_edit::{DocumentMut, Item};

/// Whom a value counts for that is written in one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// One entity of a scene.
    One,
    /// All copies that one table of a scene makes, with a list in `at`.
    Copies,
    /// Everything that is made from a prefab.
    Prefab,
    /// Whatever uses a shared value, such as `"$strong"`. This is its name.
    Shared(String),
}

/// A place where a value of an entity can be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    /// Such as `prefabs/wolf.toml`.
    pub file: String,
    /// What the table belongs to in this file. Empty for the prefab itself.
    pub entity: String,
    pub reach: Reach,
    /// The living entities that get the value from here.
    pub entities: Vec<String>,
    /// How many files say something with it: a prefab that three scenes use, a shared value in two.
    pub files: usize,
}

impl fmt::Display for Home {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reach {
            Reach::One => write!(f, "only `{}`", self.entity),
            Reach::Copies => write!(f, "all copies of `{}`", self.entity),
            Reach::Prefab if self.entity.is_empty() => write!(f, "every `{}`", short(&self.file)),
            Reach::Prefab => write!(f, "`{}` of every `{}`", self.entity, short(&self.file)),
            Reach::Shared(name) => write!(f, "whatever uses `${name}`"),
        }
    }
}

/// A value that was put into the text of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Put {
    pub written: Written,
    /// Where it stands now. 0 if the file does not have to say it any more, because it comes from below.
    pub line: u32,
    /// This line, and the one that has decided the value before.
    pub now: String,
    pub before: String,
}

impl Scenes {
    /// Where a value such as `wolf-2/health/most` can be written. The first is the place that it comes from, and
    /// those after it count for fewer and fewer entities. A place that all share has more than one of
    /// [`entities`](Home::entities), so somebody has to say which one is meant.
    pub fn homes(&self, world: &World, path: &str) -> Result<Vec<Home>> {
        let path = path.trim_matches('/');
        let (name, inside) = path.split_once('/').unwrap_or((path, ""));
        let entity = world.find(name).ok_or_else(|| {
            let names = world.entities().filter_map(|entity| world.name(entity));
            Fault::new(format!("there is no entity `{name}`")).fix(closest(name, names))
        })?;
        let Some(origin) = world.get::<Origin>(entity) else {
            return Err(Fault::new(format!("`{name}` comes from no file: the program has made it")));
        };
        let steps: Vec<&str> = inside.split('/').filter(|step| !step.is_empty()).collect();
        let Some((component, rest)) = steps.split_first() else {
            return Err(Fault::new(format!("`{path}` is no value of a component")).fix("name one: `hero/health/most`"));
        };
        let layers = layers(self, &origin.file, &origin.name);
        let known = |layer: &Layer<'_>| layer.node.get(component).is_some();
        let other = world.component(entity, component).and_then(|item| otherwise(item, rest));
        let decides = layers.iter().position(|layer| says_either(layer, component, rest, other.as_deref()).0.is_some());
        let Some(from) = decides.or_else(|| layers.iter().rposition(known)) else {
            return Err(Fault::new(format!("no file gives `{name}` a `{component}`: the program has")));
        };
        // Where one entity stands says nothing about the others.
        let is_place = PLACES.contains(component) && rest.first().is_none_or(|part| *part != "scale");
        let is_scene = Kind::of(&origin.file) == Some(Kind::Scene);
        let mut homes: Vec<Home> = Vec::new();
        if let (Some(constant), true) = (self.constant(&layers[from], component, rest), decides.is_some()) {
            homes.push(constant);
        }
        for layer in layers[..=from].iter().rev() {
            let Some(home) = home_of(layer) else { continue };
            let of_copies = layer.copy.is_some() && PLACES.contains(component);
            if of_copies || is_place && home.reach == Reach::Prefab && home.entity.is_empty() {
                continue;
            }
            homes.push(home);
        }
        let own = |home: &Home| home.reach == Reach::One && home.file == origin.file;
        if is_scene && !homes.iter().any(own) {
            let (file, entity) = (origin.file.clone(), origin.name.clone());
            homes.push(Home { file, entity, reach: Reach::One, entities: Vec::new(), files: 1 });
        }
        if homes.is_empty() {
            return Err(Fault::new(format!("the program says where `{name}` is, when it makes it")));
        }
        for home in &mut homes {
            self.count(world, home, name);
        }
        // Two places that count for the same are one question less.
        homes.dedup_by(|later, first| {
            later.entities == first.entities && later.files == first.files && later.reach != Reach::One
        });
        Ok(homes)
    }

    /// Who else gets a value from there.
    fn count(&self, world: &World, home: &mut Home, name: &str) {
        home.files = match &home.reach {
            Reach::Shared(value) => self.files.values().filter(|file| file.used.contains(value)).count(),
            Reach::Prefab => self.files.values().filter(|file| file.prefabs().contains(&short(&home.file))).count(),
            _ => 1,
        }
        .max(1);
        let Some(node) = self.node_of(home) else {
            home.entities = vec![name.to_owned()];
            return;
        };
        for (entity, origin) in world.all::<Origin>() {
            let layers = layers(self, &origin.file, &origin.name);
            if layers.iter().any(|layer| std::ptr::eq(layer.node, node)) {
                home.entities.push(world.label(entity));
            }
        }
    }

    /// The table of an entity in its file.
    fn node_of(&self, home: &Home) -> Option<&Node> {
        let file = self.files.get(&home.file)?;
        if matches!(home.reach, Reach::Shared(_)) {
            return None;
        }
        steps(home).iter().try_fold(&file.root, |node, step| node.get(step))
    }

    /// The shared value that a line names instead of a number.
    fn constant(&self, layer: &Layer<'_>, component: &str, rest: &[&str]) -> Option<Home> {
        let mut node = layer.node.get(component)?;
        for step in rest {
            node = match node.table() {
                Some(table) => table.get(*step)?,
                None => break,
            };
        }
        let text = layer.file.text.get(node.at as usize..)?;
        let quote = text.chars().next().filter(|c| ['"', '\''].contains(c))?;
        let name = text[1..].split(quote).next()?.strip_prefix('$').filter(|name| !name.starts_with('$'))?;
        let own = layer.file.root.get("values").and_then(|values| values.get(name)).is_some();
        let file = if own { layer.file.path.clone() } else { VALUES.to_owned() };
        let reach = Reach::Shared(name.to_owned());
        Some(Home { file, entity: String::new(), reach, entities: Vec::new(), files: 1 })
    }

    /// Put a value into the text of one of its [`homes`](Self::homes): `inside` is the rest of the path, such as
    /// `health/most`. Comments, order and everything else in the file stay. Returns the scenes with this text, for the
    /// next value. Nothing is written to the disk.
    pub fn put(&self, types: &Types, home: &Home, inside: &str, value: &Value) -> Result<(Self, Put)> {
        let steps: Vec<&str> = inside.split('/').filter(|step| !step.is_empty()).collect();
        let Some((component, rest)) = steps.split_first() else {
            return Err(Fault::new("a value of a component is missing").fix("name one, such as `health/most`"));
        };
        let file = self.files.get(&home.file).ok_or_else(|| {
            Fault::new("there is no such file any more").at(&home.file, 0).fix("read the scene files again")
        })?;
        let usual = types.read(component, &Value::Null, &mut Reader::tolerant());
        let other = usual.and_then(|usual| otherwise(usual.item(), rest));
        let line_of = |scenes: &Self| scenes.line_of(home, component, rest, other.as_deref());
        let before = line_of(self).map_or_else(String::new, |(_, text)| text);
        let written = match &home.reach {
            Reach::Shared(name) => self.put_constant(file, name, rest, value)?,
            _ => self.put_component(types, file, home, component, rest, value)?,
        };
        let scenes = self.with([(home.file.clone(), Some(Ok(written.text.clone())))]);
        scenes.template_or_values(types, home)?;
        let (line, now) = line_of(&scenes).unwrap_or_default();
        Ok((scenes, Put { written, line, now, before }))
    }

    fn template_or_values(&self, types: &Types, home: &Home) -> Result<()> {
        if home.file != VALUES {
            return self.template(types, &home.file).map(drop);
        }
        self.files.get(VALUES).and_then(|file| file.faults.first().cloned()).map_or(Ok(()), Err)
    }

    fn put_component(
        &self,
        types: &Types,
        file: &File,
        home: &Home,
        component: &str,
        rest: &[&str],
        value: &Value,
    ) -> Result<Written> {
        let template = self.template(types, &home.file)?;
        // All copies have the same values, so the first one speaks for them.
        let copies = home.reach == Reach::Copies;
        let name = if copies { format!("{}-1", home.entity) } else { home.entity.clone() };
        let piece = template.find(&name).ok_or_else(|| {
            Fault::new(format!("there is no `{name}` any more")).at(&home.file, 0).fix("read the scene files again")
        })?;
        let mut now = piece.get(component).cloned().ok_or_else(|| {
            let known = piece.components.iter().map(|one| one.name());
            Fault::new(format!("`{name}` has no `{component}`")).at(&home.file, 0).fix(closest(component, known))
        })?;
        let mut reader = Reader::strict().give(self.later.clone());
        now.item_mut().set_at(rest, value, &mut reader);
        reader.finish()?;
        // An entity to have a label. Whoever has one kind of transform must seem to have it.
        let mut world = World::with_types(types.clone());
        let entity = world.spawn(if name.is_empty() { "root" } else { &name });
        for place in piece.components.iter().filter(|one| PLACES.contains(&one.name())) {
            world.put(entity, place);
        }
        let mut writer = Writer::new(self, &world, file.path.clone(), &file.text, [(name, entity)].into())?;
        writer.common = copies;
        writer.keeps = true;
        writer.only(entity, now)
    }

    fn put_constant(&self, file: &File, name: &str, rest: &[&str], value: &Value) -> Result<Written> {
        let node = file.root.get("values").filter(|_| file.kind != Kind::Values).unwrap_or(&file.root).get(name);
        let mut old = node.map(Node::value).unwrap_or_default();
        // A shared position, of which only one number was changed.
        let new = match rest.last().and_then(|last| value_at(&old, &[*last]).is_some().then_some(*last)) {
            Some(last) => {
                match &mut old {
                    Value::Object(map) => drop(map.insert(last.to_owned(), value.clone())),
                    Value::Array(list) => {
                        if let Some(item) = last.parse::<usize>().ok().and_then(|i| list.get_mut(i)) {
                            *item = value.clone();
                        }
                    }
                    _ => {}
                }
                old
            }
            None => as_before(&old, value),
        };
        let fault = |cause: String| Fault::new(cause).at(&file.path, 0);
        let mut doc = file.text.parse::<DocumentMut>().map_err(|e| fault(e.message().to_owned()))?;
        let table: &mut dyn toml_edit::TableLike = if file.kind == Kind::Values {
            doc.as_table_mut()
        } else {
            let values = doc.get_mut("values").and_then(Item::as_table_like_mut);
            values.ok_or_else(|| fault("the file has no `[values]` any more".into()))?
        };
        if !merge(table, name, &new, None) {
            return Err(fault(format!("{new} cannot be written in TOML")));
        }
        Ok(Written { path: file.path.clone(), text: doc.to_string(), notes: Vec::new() })
    }

    /// The line of a file that says a value, with its text.
    fn line_of(&self, home: &Home, component: &str, rest: &[&str], other: Option<&[&str]>) -> Option<(u32, String)> {
        let file = self.files.get(&home.file)?;
        let at = match &home.reach {
            Reach::Shared(name) => {
                let values = file.root.get("values").filter(|_| file.kind != Kind::Values).unwrap_or(&file.root);
                values.get(name)?.key
            }
            // The place of one copy stands in the list of all.
            Reach::One => {
                let own = layers(self, &home.file, &home.entity);
                let mut own = own.iter().filter(|layer| layer.file.path == home.file);
                own.find_map(|layer| says_either(layer, component, rest, other).0)?
            }
            _ => {
                let node = self.node_of(home)?;
                says_either(&Layer { file, node, copy: None }, component, rest, other).0?
            }
        };
        let (line, _) = file.place(at);
        Some((line, file.line(line).to_owned()))
    }
}

/// The keys that lead to the table.
fn steps(home: &Home) -> Vec<&str> {
    let mut steps = Vec::new();
    for (i, part) in home.entity.split('.').filter(|part| !part.is_empty()).enumerate() {
        steps.push(if i == 0 && Kind::of(&home.file) == Some(Kind::Scene) { "entities" } else { "parts" });
        steps.push(part);
    }
    steps
}

/// The place of a layer, by names.
fn home_of(layer: &Layer<'_>) -> Option<Home> {
    fn search(node: &Node, key: &str, wanted: &Node, name: &mut Vec<String>) -> bool {
        for (own, node) in node.get(key).and_then(Node::table).into_iter().flatten() {
            name.push(own.clone());
            if std::ptr::eq(node, wanted) || search(node, "parts", wanted, name) {
                return true;
            }
            name.pop();
        }
        false
    }
    let scene = layer.file.kind == Kind::Scene;
    let mut name = Vec::new();
    if !std::ptr::eq(&layer.file.root, layer.node) {
        let key = if scene { "entities" } else { "parts" };
        search(&layer.file.root, key, layer.node, &mut name).then_some(())?;
    }
    let reach = match (layer.copy, scene) {
        (Some(_), _) => Reach::Copies,
        (None, true) => Reach::One,
        (None, false) => Reach::Prefab,
    };
    Some(Home { file: layer.file.path.clone(), entity: name.join("."), reach, entities: Vec::new(), files: 1 })
}

/// A shared value in the form that it had: a colour stays `#ff8800`, and angles stay degrees.
pub(crate) fn as_before(old: &Value, new: &Value) -> Value {
    let short = |value: &Value| value.as_f64().filter(|_| !value.is_i64() && !value.is_u64()).map(short_number);
    let numbers: Option<Vec<f32>> =
        new.as_array().map(|list| list.iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect());
    if let Some(&[x, y, z, w]) = numbers.as_deref() {
        let alike = |look: &Value| match (look, old) {
            (Value::String(_), Value::String(_)) => true,
            (Value::Array(a), Value::Array(b)) => a.len() == b.len(),
            _ => false,
        };
        if let Some(look) = looks([x, y, z, w]).into_iter().find(alike) {
            return look;
        }
    }
    match new {
        Value::Array(list) => list.iter().map(|n| short(n).unwrap_or_else(|| n.clone())).collect(),
        other => short(other).unwrap_or_else(|| other.clone()),
    }
}

/// The table that makes a copy: `wolf` for `wolf-2`.
pub(crate) fn table_of_copies(name: &str) -> Option<String> {
    let (around, last) = name.rsplit_once('.').map_or(("", name), |(around, last)| (around, last));
    let (base, _) = copy_number(last)?;
    Some(crate::build::join(around, base))
}
