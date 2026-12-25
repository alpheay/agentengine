//! A file as a tree of values that know where they stand.
use agentengine_core::Fault;
use agentengine_reflect::{Value, closest};
use agentengine_sim::StateHash;
use agentengine_world::Spot;
use indexmap::IndexMap;
use std::collections::BTreeSet;
use toml::Spanned;
use toml::de::{DeInteger, DeString, DeTable, DeValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Scene,
    Prefab,
    /// `values.toml`: constants for all files.
    Values,
}

pub(crate) const VALUES: &str = "values.toml";

impl Kind {
    /// What a path below the folder of the game holds. `None` for files of others.
    pub fn of(path: &str) -> Option<Self> {
        let rest = path.strip_suffix(".toml").filter(|rest| !rest.ends_with('/'))?;
        match rest.split_once('/') {
            Some(("scenes", _)) => Some(Self::Scene),
            Some(("prefabs", _)) => Some(Self::Prefab),
            None if path == VALUES => Some(Self::Values),
            _ => None,
        }
    }
    pub fn path(self, name: &str) -> String {
        match self {
            Self::Scene => format!("scenes/{name}.toml"),
            Self::Prefab => format!("prefabs/{name}.toml"),
            Self::Values => VALUES.into(),
        }
    }
}

/// The name that other files use: `level` for `scenes/level.toml`.
pub(crate) fn short(path: &str) -> &str {
    let name = path.strip_suffix(".toml").unwrap_or(path);
    name.strip_prefix("scenes/").or_else(|| name.strip_prefix("prefabs/")).unwrap_or(name)
}

#[derive(Clone, Debug)]
pub(crate) enum Data {
    Table(IndexMap<String, Node>),
    List(Vec<Node>),
    Value(Value),
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    /// Where its key begins, or the value itself in a list. In bytes.
    pub key: u32,
    /// Where the value begins.
    pub at: u32,
    pub data: Data,
}

impl Node {
    pub fn empty() -> Self {
        Self { key: 0, at: 0, data: Data::Table(IndexMap::new()) }
    }
    /// Of what the program gives, without a place.
    pub fn from_value(value: &Value) -> Self {
        let data = match value {
            Value::Object(map) => Data::Table(map.iter().map(|(k, v)| (k.clone(), Self::from_value(v))).collect()),
            Value::Array(list) => Data::List(list.iter().map(Self::from_value).collect()),
            other => Data::Value(other.clone()),
        };
        Self { key: 0, at: 0, data }
    }
    pub fn table(&self) -> Option<&IndexMap<String, Self>> {
        if let Data::Table(table) = &self.data { Some(table) } else { None }
    }
    pub fn list(&self) -> Option<&[Self]> {
        if let Data::List(list) = &self.data { Some(list) } else { None }
    }
    pub fn text(&self) -> Option<&str> {
        if let Data::Value(Value::String(text)) = &self.data { Some(text) } else { None }
    }
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.table()?.get(key)
    }
    pub fn is_null(&self) -> bool {
        matches!(self.data, Data::Value(Value::Null))
    }
    pub fn value(&self) -> Value {
        match &self.data {
            Data::Table(table) => Value::Object(table.iter().map(|(key, node)| (key.clone(), node.value())).collect()),
            Data::List(list) => list.iter().map(Self::value).collect(),
            Data::Value(value) => value.clone(),
        }
    }
    /// Short, for a message.
    pub fn shown(&self) -> String {
        let mut text = self.value().to_string();
        if text.len() > 60 {
            text.truncate(text.floor_char_boundary(57));
            text += "...";
        }
        text
    }
    /// The same value at another place, where a `$name` stood.
    pub fn moved(&self, key: u32, at: u32) -> Self {
        let data = match &self.data {
            Data::Table(table) => Data::Table(table.iter().map(|(k, node)| (k.clone(), node.moved(at, at))).collect()),
            Data::List(list) => Data::List(list.iter().map(|node| node.moved(at, at)).collect()),
            Data::Value(value) => Data::Value(value.clone()),
        };
        Self { key, at, data }
    }
    fn step(&self, step: &str) -> Option<&Self> {
        match &self.data {
            Data::Table(table) => table.get(step),
            Data::List(list) => list.get(step.parse::<usize>().ok()?),
            Data::Value(_) => None,
        }
    }
    /// The last value on the way to `path`.
    pub fn below(&self, path: &str) -> &Self {
        let mut node = self;
        for step in path.split('/').filter(|step| !step.is_empty()) {
            match node.step(step) {
                Some(next) => node = next,
                None => break,
            }
        }
        node
    }
    /// The place of a problem that a `Reader` found below this value.
    pub fn locate(&self, path: &str, key: Option<&str>) -> u32 {
        let steps = path.split('/').filter(|step| !step.is_empty());
        match steps.into_iter().try_fold(self, |node, step| node.step(step)) {
            Some(node) => key.and_then(|key| node.get(key)).map_or(node.at, |wrong| wrong.key),
            None => self.below(path).key,
        }
    }
    pub fn hash(&self, hash: &mut StateHash) {
        match &self.data {
            Data::Table(table) => {
                hash.word(1 + ((table.len() as u64) << 2));
                for (key, node) in table {
                    hash.bytes(key.as_bytes());
                    node.hash(hash);
                }
            }
            Data::List(list) => {
                hash.word(2 + ((list.len() as u64) << 2));
                list.iter().for_each(|node| node.hash(hash));
            }
            // `1` and `1.0` are the same number for a file.
            Data::Value(Value::Number(number)) => {
                hash.word(3);
                hash.float(number.as_f64().unwrap_or(f64::NAN));
            }
            Data::Value(value) => {
                hash.word(0);
                hash.bytes(value.to_string().as_bytes());
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct File {
    pub path: String,
    pub kind: Kind,
    pub text: String,
    pub root: Node,
    /// Mistakes in the TOML itself, and names of values that do not exist.
    pub faults: Vec<Fault>,
    /// The values that this file uses, its own and the shared ones.
    pub used: BTreeSet<String>,
    /// It is no TOML, so nobody knows what it says.
    pub is_broken: bool,
}

impl File {
    /// `shared` is `values.toml`.
    pub fn parse(path: &str, kind: Kind, text: &str, shared: Option<&Self>) -> Self {
        let mut file = Self {
            path: path.to_owned(),
            kind,
            text: text.to_owned(),
            root: Node::empty(),
            faults: Vec::new(),
            used: BTreeSet::new(),
            is_broken: false,
        };
        let (table, errors) = DeTable::parse_recoverable(text);
        if !errors.is_empty() {
            let mut faults: Vec<(usize, Fault)> = Vec::new();
            for error in errors {
                let at = error.span().map_or(0, |span| span.start);
                let cause = error.message().trim().replace('\n', ", ");
                faults.push((at, file.fault(at as u32, cause, "correct the TOML")));
            }
            faults.sort_by_key(|(at, _)| *at);
            file.faults = faults.into_iter().map(|(_, fault)| fault).collect();
            file.is_broken = true;
            return file;
        }
        let mut convert = Convert { file: &mut file, own: Node::empty(), shared: shared.map(|shared| &shared.root) };
        let is_constant = |key: &Spanned<DeString<'_>>| kind == Kind::Values || key.get_ref() == "values";
        // Constants come first, wherever they stand in the file.
        if let Some((key, value)) = table.get_ref().iter().find(|(key, _)| kind != Kind::Values && is_constant(key)) {
            convert.own = convert.node(key.span().start, value, false);
        }
        let mut root = IndexMap::new();
        for (key, value) in table.get_ref() {
            if kind != Kind::Values && is_constant(key) {
                continue;
            }
            root.insert(key.get_ref().to_string(), convert.node(key.span().start, value, !is_constant(key)));
        }
        if kind != Kind::Values && convert.own.table().is_none_or(|own| !own.is_empty()) {
            root.insert("values".into(), convert.own);
        }
        let root = Data::Table(root);
        file.root = Node { key: 0, at: 0, data: root };
        file
    }

    /// For a file that cannot be read at all.
    pub fn unreadable(path: &str, kind: Kind, cause: String) -> Self {
        let mut file = Self::parse(path, kind, "", None);
        file.faults.push(Fault::new(cause).at(path, 0).fix("save it as UTF-8 text"));
        file.is_broken = true;
        file
    }

    /// Line and column, both from 1.
    pub fn place(&self, at: u32) -> (u32, u32) {
        let before = &self.text[..self.text.floor_char_boundary((at as usize).min(self.text.len()))];
        let line = 1 + before.bytes().filter(|byte| *byte == b'\n').count() as u32;
        let start = before.rfind('\n').map_or(0, |newline| newline + 1);
        (line, 1 + before[start..].chars().count() as u32)
    }
    /// Where the mistake of a component is that begins at `node`, down to the letter in a text of several lines.
    pub fn spot(&self, node: &Node, spot: &Spot) -> u32 {
        let place = node.locate(&spot.path, None);
        let Some((line, letter)) = spot.letter else { return place };
        let rest = |at: u32| self.text.get(at as usize..).unwrap_or_default();
        // The text itself can be one of the values.
        let constant = rest(place).strip_prefix(['"', '\'']).and_then(|text| text.strip_prefix('$'));
        let constant = constant.and_then(|text| text.split(['"', '\'']).next());
        let constant = constant.and_then(|name| self.root.get("values")?.get(name)).map(|value| value.at);
        let (start, text) = (constant.unwrap_or(place), rest(constant.unwrap_or(place)));
        let long = text.strip_prefix("\"\"\"").or_else(|| text.strip_prefix("'''"));
        let Some(mut inside) = long.or_else(|| text.strip_prefix(['"', '\''])) else { return place };
        // A line break right after the quotes does not count.
        inside =
            long.map_or(inside, |long| long.strip_prefix('\n').or_else(|| long.strip_prefix("\r\n")).unwrap_or(long));
        for _ in 0..line {
            let Some((_, below)) = inside.split_once('\n') else { return place };
            inside = below;
        }
        let line = inside.lines().next().unwrap_or_default();
        let across = line.char_indices().nth(letter).map_or(line.len(), |(at, _)| at);
        start + (text.len() - inside.len() + across) as u32
    }
    pub fn line(&self, line: u32) -> &str {
        self.text.lines().nth((line as usize).saturating_sub(1)).unwrap_or_default().trim()
    }
    /// A `Fault` has no column of its own, so the cause ends with it.
    pub fn fault(&self, at: u32, cause: impl std::fmt::Display, fix: impl Into<String>) -> Fault {
        if self.path.is_empty() {
            return Fault::new(cause.to_string()).fix(fix);
        }
        let (line, column) = self.place(at);
        Fault::new(format!("{cause} (column {column})")).at(&self.path, line).fix(fix)
    }
    /// The prefabs that its entities are based on.
    pub fn prefabs(&self) -> Vec<&str> {
        fn search<'a>(node: &'a Node, found: &mut Vec<&'a str>) {
            found.extend(["prefab", "extends"].iter().filter_map(|key| node.get(key)?.text()));
            for (_, part) in node.get("parts").and_then(Node::table).into_iter().flatten() {
                search(part, found);
            }
        }
        let mut found = Vec::new();
        search(&self.root, &mut found);
        for (_, entity) in self.root.get("entities").and_then(Node::table).into_iter().flatten() {
            search(entity, &mut found);
        }
        found
    }
}

struct Convert<'a> {
    file: &'a mut File,
    /// The `[values]` of the file.
    own: Node,
    shared: Option<&'a Node>,
}

impl Convert<'_> {
    fn table(&mut self, table: &DeTable<'_>, replace: bool) -> Data {
        let node = |(key, value): (&Spanned<DeString<'_>>, _)| {
            (key.get_ref().to_string(), self.node(key.span().start, value, replace))
        };
        Data::Table(table.iter().map(node).collect())
    }

    fn node(&mut self, key: usize, value: &Spanned<DeValue<'_>>, replace: bool) -> Node {
        let (key, at) = (key as u32, value.span().start as u32);
        let data = match value.get_ref() {
            DeValue::Table(table) => self.table(table, replace),
            DeValue::Array(list) => {
                Data::List(list.iter().map(|item| self.node(item.span().start, item, replace)).collect())
            }
            DeValue::String(text) => match text.strip_prefix('$') {
                Some(rest) if rest.starts_with('$') => Data::Value(rest.into()),
                Some(name) if replace => return self.constant(name, key, at),
                Some(_) => {
                    self.file.faults.push(self.file.fault(
                        at,
                        format!("a value cannot refer to another one, such as `{text}`"),
                        "write the value itself, or `$$` for a text that begins with `$`",
                    ));
                    Data::Value(Value::Null)
                }
                None => Data::Value(text.to_string().into()),
            },
            DeValue::Integer(number) => match whole(number) {
                Some(number) => Data::Value(number),
                None => {
                    self.file.faults.push(self.file.fault(at, format!("{number} is too large"), "use fewer digits"));
                    Data::Value(0.into())
                }
            },
            DeValue::Float(number) => {
                let text = number.as_str().replace('_', "");
                let number: f64 = text.parse().unwrap_or(f64::NAN);
                if number.is_infinite() && !text.ends_with("inf") {
                    self.file.faults.push(self.file.fault(at, format!("{text} is too large"), "use a smaller number"));
                }
                Data::Value(agentengine_reflect::Reflect::to_value(&number))
            }
            DeValue::Boolean(value) => Data::Value((*value).into()),
            DeValue::Datetime(date) => Data::Value(date.to_string().into()),
        };
        Node { key, at, data }
    }

    fn constant(&mut self, name: &str, key: u32, at: u32) -> Node {
        let found = self.own.get(name).or_else(|| self.shared.and_then(|shared| shared.get(name)));
        if let Some(node) = found {
            self.file.used.insert(name.to_owned());
            return node.moved(key, at);
        }
        let known = [Some(&self.own), self.shared];
        let known = known.into_iter().flatten().filter_map(Node::table).flat_map(|table| table.keys());
        let fix = match closest(name, known.map(String::as_str)) {
            none if none.is_empty() => {
                format!("add it to `[values]` here or to {VALUES}, or write `$$` for a text that begins with `$`")
            }
            advice => advice,
        };
        self.file.faults.push(self.file.fault(at, format!("there is no value `{name}`"), fix));
        Node { key, at, data: Data::Value(Value::Null) }
    }
}

fn whole(number: &DeInteger<'_>) -> Option<Value> {
    let (digits, radix) = (number.as_str().replace('_', ""), number.radix());
    let small = i64::from_str_radix(&digits, radix).map(Value::from);
    small.or_else(|_| u64::from_str_radix(&digits, radix).map(Value::from)).ok()
}
