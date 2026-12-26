//! The interface as an agent sees it: a tree in words, actions by path, and what is wrong with the picture.
use crate::{
    focus::distance,
    input::{Binding, Button, Dir, Event, Key},
    node::*,
    paint::{contrast, tone_of},
    text::slug,
    ui::{Queued, Seek, Told, Ui},
    widgets::option_named,
};
use agentengine_core::{Color, Fault, Rect2, Result, Vec2};
use agentengine_reflect::{Reflect, Value, closest, parse};
use std::{collections::BTreeMap, fmt};

/// What an agent does with a widget. It goes the way of real input, so it works when a player could do it.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Act {
    Click,
    DoubleClick,
    RightClick,
    /// The left button goes down and stays down, for what has to be held.
    Press,
    /// And up again.
    Release,
    /// The pointer goes there.
    Hover,
    Focus,
    /// The value of a slider, toggle, field, dropdown or tabs. An option by its text or number.
    Set(Value),
    /// Write into a text field, at its cursor.
    Type(String),
    /// Enter in a text field.
    Submit,
    /// Lines of the wheel. A positive number shows what is further down.
    Scroll(f32),
    /// Drag it to the widget with this path.
    DragTo(String),
}

/// How a widget is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum State {
    Focused,
    Hovered,
    Pressed,
    /// The chosen one of several.
    Selected,
    Disabled,
    /// A part of it cannot be seen, because it is scrolled or cut off.
    Clipped,
    /// Nothing of it can be seen, because it is scrolled away.
    Hidden,
    /// Something lies over it.
    Covered,
    /// A binding field that waits for a key.
    Listening,
    Dragged,
}

/// One widget of the [`Tree`].
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Widget {
    /// Names joined by `/`. Use it with [`Ui::act`].
    pub path: String,
    pub role: Role,
    /// Its label.
    pub text: String,
    /// `null` for a widget that holds none.
    pub value: Value,
    pub state: Vec<State>,
    /// Logical pixels of the window.
    pub rect: Rect2,
}
impl Widget {
    pub fn is(&self, state: State) -> bool {
        self.state.contains(&state)
    }
}
impl fmt::Display for Widget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.path.rsplit('/').next().unwrap_or_default();
        let depth = self.path.matches('/').count();
        let role = self.role.name();
        write!(f, "{:1$}{name}", "", depth * 2)?;
        if name != role {
            write!(f, " {role}")?;
        }
        if !self.text.is_empty() {
            write!(f, " {:?}", self.text)?;
        }
        if !self.value.is_null() {
            write!(f, " = {}", self.value)?;
        }
        for state in &self.state {
            write!(f, " {}", format!("{state:?}").to_lowercase())?;
        }
        let [x, y] = self.rect.position.to_array();
        let [w, h] = self.rect.size.to_array();
        write!(f, " @{x:.0},{y:.0} {w:.0}x{h:.0}")
    }
}

/// Every widget of the last frame, in the order of the description. `to_string` gives short indented text.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Tree(pub Vec<Widget>);
impl Tree {
    pub fn get(&self, path: &str) -> Option<&Widget> {
        self.0.iter().find(|widget| widget.path == path)
    }
}
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|widget| writeln!(f, "{widget}"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum ProblemKind {
    /// Text without enough room.
    Cut,
    /// Something is larger than what it is in.
    Overflow,
    Overlap,
    OffScreen,
    Contrast,
    SmallTarget,
    Duplicate,
    Nameless,
    /// The focus cannot get there.
    Unreachable,
    /// The program has asked for the focus there, but it could not go.
    Unfocused,
}

/// What an agent would otherwise only notice in a picture.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Problem {
    pub kind: ProblemKind,
    pub path: String,
    pub cause: String,
    pub fix: String,
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` {} (fix: {})", self.path, self.cause, self.fix)
    }
}

/// The name of something without one: `Score: 120` is `score`, whatever the number is.
fn name_of(node: &Node, label: &str) -> String {
    let mut name = String::new();
    let end = label.find(|c: char| c == ':' || c.is_ascii_digit()).unwrap_or(label.len());
    let words: Vec<&str> = label[..end].split_whitespace().take(4).collect();
    slug(&mut name, &words.join(" "));
    if name.is_empty() { node.role.name().to_owned() } else { name }
}

impl Ui {
    fn is_shown(&self, i: usize) -> bool {
        let node = &self.scene.nodes[i];
        if i == 0 || node.is(is::PART) {
            return false;
        }
        node.is(is::NAMED)
            || !matches!(node.role, Role::Group | Role::Panel | Role::Menu)
                && (!node.label.is_empty() || node.role == Role::Canvas)
    }

    /// The path of every widget, in the order of the description. No two are the same.
    fn paths(&self) -> Vec<(String, usize)> {
        let nodes = &self.scene.nodes;
        let shown: Vec<usize> = (0..nodes.len()).filter(|i| self.is_shown(*i)).collect();
        let mut paths = vec![String::new(); nodes.len()];
        // What can be used keeps its name. A text beside it that says the same gets a number.
        let mut taken: BTreeMap<String, u32> = BTreeMap::new();
        for named in [true, false] {
            for i in shown.iter().copied().filter(|i| nodes[*i].is(is::NAMED) == named) {
                let node = &nodes[i];
                let above = &paths[node.scope as usize];
                let mut path = if above.is_empty() { String::new() } else { format!("{above}/") };
                if named {
                    path += self.scene.read(&node.name);
                    taken.insert(path.clone(), 1);
                } else {
                    path += &name_of(node, self.scene.read(&node.label));
                    let base = path.clone();
                    while let Some(count) = taken.get(&path) {
                        let next = taken[&base].max(*count) + 1;
                        taken.insert(base.clone(), next);
                        path = format!("{base}-{next}");
                    }
                    taken.insert(path.clone(), 1);
                }
                paths[i] = path;
            }
        }
        shown.into_iter().map(|i| (std::mem::take(&mut paths[i]), i)).collect()
    }

    pub(crate) fn path_of(&self, i: usize) -> String {
        let paths = self.paths();
        let mut i = i;
        loop {
            if let Some((path, _)) = paths.iter().find(|(_, node)| *node == i) {
                return path.clone();
            }
            if i == 0 {
                return "the window".to_owned();
            }
            i = self.scene.nodes[i].parent as usize;
        }
    }

    /// Where a dialog really is: its layer covers the window.
    fn shown_rect(&self, i: usize) -> Rect2 {
        let node = &self.scene.nodes[i];
        if node.layout.place == Place::Cover && node.end as usize > i + 1 {
            return self.scene.nodes[i + 1].rect();
        }
        node.rect()
    }

    fn value_of(&self, i: usize) -> Value {
        let node = &self.scene.nodes[i];
        match node.holds {
            // What stands in it, for `Space` says more than how a program writes it.
            Holds::Nothing if node.role == Role::Binding => {
                let mut lines = self.scene.below(i).filter_map(|k| match &self.scene.nodes[k].look {
                    Look::Line(text, _) => Some(self.scene.read(text)),
                    _ => None,
                });
                lines.next_back().into()
            }
            Holds::Nothing => Value::Null,
            Holds::Bool(on) => on.into(),
            Holds::Number { value, whole: true, .. } => (value as i64).into(),
            // As short as a person would write it.
            Holds::Number { value, .. } => ((value * 1e6).round() / 1e6).into(),
            Holds::Choice { value, from, count } => match self.scene.options.get((from + value) as usize) {
                Some(option) if value < count => self.scene.read(option).into(),
                _ => Value::Null,
            },
            Holds::Text => {
                let field = self.edit_part(i).map(|part| &self.scene.nodes[part].look);
                if let Some(Look::Edit { text, .. }) = field { self.scene.read(text).into() } else { Value::Null }
            }
            Holds::Count(rows) => rows.into(),
            Holds::Color(color) => crate::widgets::color_text(color).into(),
        }
    }

    fn states_of(&self, i: usize) -> Vec<State> {
        let node = &self.scene.nodes[i];
        let mut states = Vec::new();
        let mut add = |on: bool, state: State| {
            if on {
                states.push(state)
            }
        };
        let id = Some(node.id);
        add(self.focus == id, State::Focused);
        add(self.hovered == id, State::Hovered);
        add(self.press.map(|press| press.id) == id, State::Pressed);
        add(node.is(is::SELECTED), State::Selected);
        add(node.is(is::DISABLED), State::Disabled);
        add(node.is(is::LISTENS), State::Listening);
        add(self.carry.map(|carry| carry.id) == id, State::Dragged);
        let (rect, seen) = (node.rect(), node.visible());
        let hidden = rect.has_area() && !seen.has_area();
        add(hidden, State::Hidden);
        add(!hidden && (seen.size.x + 1. < rect.size.x || seen.size.y + 1. < rect.size.y), State::Clipped);
        add(!hidden && node.is(is::ACTIVE) && self.reach(i).is_err(), State::Covered);
        states
    }

    /// Every widget of the last frame.
    pub fn tree(&self) -> Tree {
        let widgets = self.paths().into_iter().map(|(path, i)| Widget {
            path,
            role: self.scene.nodes[i].role,
            text: self.scene.read(&self.scene.nodes[i].label).to_owned(),
            value: self.value_of(i),
            state: self.states_of(i),
            rect: self.shown_rect(i),
        });
        Tree(widgets.collect())
    }
    /// One widget of the last frame.
    pub fn get(&self, path: &str) -> Result<Widget> {
        let (path, i) = self.resolve(path)?.map_err(|row| row.fault(path))?;
        Ok(Widget {
            path,
            role: self.scene.nodes[i].role,
            text: self.scene.read(&self.scene.nodes[i].label).to_owned(),
            value: self.value_of(i),
            state: self.states_of(i),
            rect: self.shown_rect(i),
        })
    }

    /// The node at a path. The start of the path can be left out if the rest is unique. A row of a list that is
    /// scrolled away is not described, but it exists.
    pub(crate) fn resolve(&self, wanted: &str) -> Result<std::result::Result<(String, usize), HiddenRow>> {
        let names: Vec<String> = wanted
            .trim_matches('/')
            .split('/')
            .map(|name| {
                let mut out = String::new();
                slug(&mut out, name);
                out
            })
            .collect();
        let path = names.join("/");
        let paths = self.paths();
        if let Some(found) = paths.iter().find(|(known, _)| *known == path) {
            return Ok(Ok(found.clone()));
        }
        for k in (1..names.len()).rev() {
            let list = names[..k].join("/");
            // The rows of a table are in a list of their own, called `rows`.
            let list = paths.iter().map(|(_, i)| *i).zip(&paths).find(|(i, (known, _))| {
                self.scene.nodes[*i].role == Role::List && (*known == list || known.ends_with(&format!("/{list}")))
            });
            if let (Some((i, (known, _))), Ok(row)) = (list, names[k].parse::<u64>()) {
                let node = &self.scene.nodes[i];
                if row >= node.number {
                    return Err(Fault::new(format!("`{known}` has no row {row}, only {}", node.number))
                        .fix(format!("use 0 to {}", node.number.saturating_sub(1))));
                }
                let there = self.scene.below(i).any(|k| {
                    let row_node = &self.scene.nodes[k];
                    row_node.is(is::ROW) && row_node.number == row && row_node.parent as usize == i
                });
                if !there {
                    return Ok(Err(HiddenRow { list: node.id, row }));
                }
            }
        }
        let ends: Vec<_> = paths.iter().filter(|(known, _)| known.ends_with(&format!("/{path}"))).collect();
        match ends[..] {
            [found] => return Ok(Ok(found.clone())),
            [_, _, ..] => {
                let all: Vec<&str> = ends.iter().map(|(path, _)| path.as_str()).collect();
                return Err(Fault::new(format!("`{wanted}` fits {} widgets", ends.len()))
                    .fix(format!("use one of: {}", all.join(", "))));
            }
            [] => {}
        }
        let known = || paths.iter().map(|(path, _)| path.as_str());
        // The right name at another place, or a slip in the last name, which is easier to see among those beside it.
        let name = names.last().map_or("", String::as_str);
        let same: Vec<&str> = known().filter(|known| known.rsplit('/').next() == Some(name)).take(5).collect();
        if !same.is_empty() {
            return Err(Fault::new(format!("there is no widget `{wanted}`")).fix(format!("use {}", same.join(" or "))));
        }
        let beside: Vec<&str> = match path.rsplit_once('/') {
            Some((above, _)) => {
                known().filter(|known| known.rsplit_once('/').is_some_and(|(a, _)| a == above)).collect()
            }
            None => Vec::new(),
        };
        let fix = if beside.is_empty() { closest(&path, known()) } else { closest(&path, beside.into_iter()) };
        Err(Fault::new(format!("there is no widget `{wanted}`")).fix(fix))
    }

    /// A point at which a click gets to a node, or the node that is in the way.
    fn reach(&self, i: usize) -> std::result::Result<Vec2, usize> {
        let seen = self.scene.nodes[i].visible();
        let mut cover = i;
        for (x, y) in [(0.5, 0.5), (0.1, 0.5), (0.9, 0.5), (0.5, 0.15), (0.5, 0.85)] {
            let at = seen.position + seen.size * Vec2::new(x, y);
            match self.hit(at) {
                Some(hit) if hit == i => return Ok(at),
                Some(hit) if cover == i => cover = hit,
                _ => {}
            }
        }
        Err(cover)
    }

    /// Do to a widget what a player would do. The next frame tells the program. A refusal says why a player could not
    /// do it either.
    pub fn act(&mut self, path: &str, act: Act) -> Result<()> {
        let found = self.resolve(path)?;
        // Everything lies somewhere else once the list has gone to a row that was asked for before.
        if self.seek.is_some() || self.queue.iter().any(|queued| matches!(queued, Queued::Act(..))) {
            self.queue.push_back(Queued::Act(path.to_owned(), act));
            return Ok(());
        }
        let (path, i) = match found {
            Ok(found) => found,
            Err(row) => {
                // It happens in the next frame, when the row is there. Until then nobody can know more.
                self.seek = Some(Seek { list: row.list, row: row.row, act: Some((path.to_owned(), act)), tries: 0 });
                self.again = true;
                return Ok(());
            }
        };
        if act == Act::Release {
            self.input(Event::Button { button: Button::Left, down: false });
            return Ok(());
        }
        // A player would scroll to it first.
        let node = &self.scene.nodes[i];
        let (rect, seen) = (node.rect(), node.visible());
        if seen.size.x + 1. < rect.size.x || seen.size.y + 1. < rect.size.y {
            self.scroll_to(i, 0., true);
            self.rearrange();
        }
        let node = &self.scene.nodes[i];
        if !node.visible().has_area() {
            return Err(Fault::new(format!(
                "`{path}` cannot be seen: it is outside of the window or of what it is in"
            ))
            .fix("look at `problems` for what is too large"));
        }
        if let Act::Scroll(lines) = act {
            let at = node.visible().get_center();
            let hit = self.hit_by_wheel(at);
            if let Some(cover) = hit
                && !self.scene.below(i).contains(&cover)
                && !self.scene.below(cover).contains(&i)
            {
                return Err(self.covered(&path, i, cover));
            }
            let out = |i: &usize| {
                let node = &self.scene.nodes[*i];
                (*i != 0 && !node.is(is::LAYER)).then_some(node.parent as usize)
            };
            if !std::iter::successors(hit, out).any(|i| self.scene.nodes[i].scrolls(1)) {
                return Err(
                    Fault::new(format!("there is nothing to scroll in `{path}`")).fix("all of it is there already")
                );
            }
            self.point(at);
            self.input(Event::Wheel(Vec2::new(0., -lines)));
            return Ok(());
        }
        if node.is(is::DISABLED) && act != Act::Hover {
            return Err(Fault::new(format!("`{path}` is disabled")).fix("do first what enables it"));
        }
        if !node.is(is::ACTIVE) && !(node.role == Role::Tabs && matches!(act, Act::Set(_))) && act != Act::Hover {
            let inside: Vec<String> = self
                .paths()
                .into_iter()
                .filter(|(_, k)| *k > i && self.scene.below(i).contains(k) && self.scene.nodes[*k].is(is::ACTIVE))
                .map(|(path, _)| path)
                .collect();
            let fix = if inside.is_empty() {
                "act on a button, field or other control".into()
            } else {
                format!("act on something in it: {}", inside.join(", "))
            };
            return Err(Fault::new(format!("`{path}` only shows something: it is a {}", node.role.name())).fix(fix));
        }
        let at = if node.is(is::ACTIVE) {
            self.reach(i).map_err(|cover| self.covered(&path, i, cover))?
        } else {
            node.visible().get_center()
        };
        let id = node.id;
        match act {
            Act::Click => match crate::widgets::chosen_at(node) {
                // Something else may be chosen by then.
                Some(_) if self.turning() || !self.queue.is_empty() => self.queue.push_back(Queued::Act(path, act)),
                // The middle of a radial menu is not a choice.
                chosen => self.click_at(chosen.unwrap_or(at), Button::Left),
            },
            Act::DoubleClick => {
                self.click_at(at, Button::Left);
                self.click_at(at, Button::Left);
            }
            Act::RightClick => self.click_at(at, Button::Right),
            Act::Press => {
                self.point(at);
                self.input(Event::Button { button: Button::Left, down: true });
            }
            Act::Hover => self.point(at),
            Act::Focus => {
                if !node.takes_focus() {
                    return Err(Fault::new(format!("`{path}` never takes the focus, because it is part of a HUD"))
                        .fix("click it, or describe it outside of `hud`"));
                }
                self.device = crate::Device::Keyboard;
                self.set_focus(i, true);
            }
            Act::Set(value) => {
                let value = self.checked(&path, i, value)?;
                if self.turning() || !self.queue.is_empty() {
                    self.queue.push_back(Queued::Told(id, Told::Set(value)));
                } else {
                    self.set_focus(i, false);
                    self.tell(id, Told::Set(value));
                }
            }
            Act::Type(_) | Act::Submit if !node.is(is::EDIT) => {
                return Err(Fault::new(format!("nothing can be written into `{path}`: it is a {}", node.role.name()))
                    .fix("use a text field"));
            }
            Act::Type(text) => {
                self.set_focus(i, true);
                self.input(Event::Text(text));
            }
            Act::Submit => {
                self.set_focus(i, true);
                self.input(Event::key(Key::Enter));
                self.input(Event::key_up(Key::Enter));
            }
            Act::DragTo(target) => {
                let (target, to) = self.resolve(&target)?.map_err(|row| row.fault(&target))?;
                if !node.is(is::DRAG) {
                    return Err(Fault::new(format!("`{path}` cannot be dragged"))
                        .fix("it is empty, or the program does not call `drag` for it"));
                }
                if !self.scene.nodes[to].is(is::DROP) {
                    return Err(Fault::new(format!("nothing can be dropped on `{target}`")).fix("use a slot"));
                }
                let end = self.reach(to).map_err(|cover| self.covered(&target, to, cover))?;
                self.point(at);
                self.input(Event::Button { button: Button::Left, down: true });
                self.point(at.lerp(end, 0.5));
                self.point(end);
                self.input(Event::Button { button: Button::Left, down: false });
            }
            Act::Scroll(_) | Act::Release => {}
        }
        Ok(())
    }

    /// An act that had to wait, before everything that came later.
    pub(crate) fn act_in_turn(&mut self, path: &str, act: Act) {
        let later = std::mem::take(&mut self.queue);
        if let Err(fault) = self.act(path, act) {
            self.refused.push(fault);
        }
        self.queue.extend(later);
    }

    fn covered(&self, path: &str, i: usize, cover: usize) -> Fault {
        if cover == i {
            return Fault::new(format!("`{path}` has no place that can be clicked")).fix("give it more room");
        }
        let layer = self.scene.around(cover, is::LAYER);
        let same = layer == self.scene.around(i, is::LAYER);
        let top = if same { cover } else { layer.unwrap_or(cover) };
        let (what, name) = (self.scene.nodes[top].role.name(), self.path_of(top));
        let fix = if same { "move one of them" } else { "close it first, or act on something in it" };
        Fault::new(format!("`{path}` is covered by the {what} `{name}`")).fix(fix)
    }

    fn point(&mut self, at: Vec2) {
        self.input(Event::Pointer(at * f64::from(self.area.scale)));
    }
    fn click_at(&mut self, at: Vec2, button: Button) {
        self.point(at);
        self.input(Event::Button { button, down: true });
        self.input(Event::Button { button, down: false });
    }

    /// Whether a widget can take a value, and which one is meant.
    fn checked(&self, path: &str, i: usize, value: Value) -> Result<Value> {
        let node = &self.scene.nodes[i];
        let wrong = |what: String| Fault::new(format!("`{path}` cannot be {value}")).fix(what);
        // `"0.5"` from a command line is a number.
        let plain = match &value {
            Value::String(text) if node.holds != Holds::Text => text.parse::<Value>().unwrap_or_else(|_| value.clone()),
            other => other.clone(),
        };
        match node.holds {
            _ if node.role == Role::Binding => {
                parse::<Binding>(&value).map(|_| value.clone()).map_err(|e| wrong(format!("{e}")))
            }
            Holds::Bool(_) => plain.is_boolean().then_some(plain).ok_or_else(|| wrong("use true or false".into())),
            Holds::Number { min, max, whole, .. } => {
                let kind = if whole { "a whole number" } else { "a number" };
                let fits = |n: &f64| *n >= min && *n <= max && (!whole || n.fract() == 0.);
                let good = plain.as_f64().filter(fits).is_some();
                good.then_some(plain).ok_or_else(|| wrong(format!("use {kind} from {min} to {max}")))
            }
            Holds::Choice { from, count, .. } => {
                let options: Vec<&str> =
                    (from..from + count).map(|k| self.scene.read(&self.scene.options[k as usize])).collect();
                let found = option_named(&value, &options).or_else(|| option_named(&plain, &options));
                found
                    .map(Value::from)
                    .ok_or_else(|| wrong(closest(value.as_str().unwrap_or_default(), options.into_iter())))
            }
            Holds::Text => match value {
                Value::String(_) => Ok(value),
                Value::Number(number) => Ok(number.to_string().into()),
                _ => Err(wrong("use a text".into())),
            },
            Holds::Color(_) => crate::widgets::color_of(&value)
                .is_some()
                .then(|| value.clone())
                .ok_or_else(|| wrong("use a colour such as \"#ff8800\" or [1, 0.5, 0, 1]".into())),
            Holds::Nothing | Holds::Count(_) => {
                Err(Fault::new(format!("`{path}` has no value: it is a {}", node.role.name())).fix("use `click`"))
            }
        }
    }

    /// What is wrong with the last picture, the worst first. An empty list does not mean that it is beautiful.
    pub fn problems(&self) -> Vec<Problem> {
        let mut list = Vec::new();
        let paths = self.paths();
        let path = |i: usize| {
            let mut i = i;
            loop {
                if let Some((path, _)) = paths.iter().find(|(_, node)| *node == i) {
                    return path.clone();
                }
                if i == 0 {
                    return "the window".to_owned();
                }
                i = self.scene.nodes[i].parent as usize;
            }
        };
        let mut add = |kind: ProblemKind, i: usize, cause: String, fix: &str| {
            list.push(Problem { kind, path: path(i), cause, fix: fix.to_owned() });
        };
        let nodes = &self.scene.nodes;
        for (i, node) in nodes.iter().enumerate() {
            if node.is(is::DOUBLE) {
                let cause = "has a name that was already taken, so its state can jump to another widget".to_owned();
                add(ProblemKind::Duplicate, i, cause, "give each its own name with `id`, or use `scope`");
            }
            if node.is(is::ACTIVE) && node.label.is_empty() && self.scene.read(&node.name) == node.role.name() {
                let cause = format!("is a {} without a label", node.role.name());
                add(ProblemKind::Nameless, i, cause, "give it a label, or a name with `id`");
            }
        }
        for (i, need) in &self.cuts {
            let node = &nodes[*i as usize];
            let text = match &node.look {
                Look::Line(text, _) => self.scene.read(text),
                _ => "",
            };
            let cause = format!("is cut off: {text:?} needs {need:.0} pixels and has {:.0}", node.size[0]);
            add(ProblemKind::Cut, *i as usize, cause, "give it more width, or use `paragraph` for text that may break");
        }
        self.find_misplaced(&mut add);
        self.find_overlaps(&mut add);
        self.find_faint(&mut add);
        for (i, node) in nodes.iter().enumerate() {
            let small = node.size[0].min(node.size[1]);
            if node.is(is::ACTIVE) && node.visible().has_area() && small < SMALLEST_TARGET {
                let cause = format!("is only {:.0}x{:.0} pixels", node.size[0], node.size[1]);
                add(ProblemKind::SmallTarget, i, cause, "make it at least 24 pixels wide and high");
            }
        }
        self.find_unreachable(&mut add);
        if let Some((ask, fault)) = self.ask.as_ref().and_then(|ask| Some((ask, ask.fault.clone()?))) {
            let cause = format!("does not get the focus that the program asked for: {}", fault.cause);
            list.push(Problem { kind: ProblemKind::Unfocused, path: ask.path.clone(), cause, fix: fault.fix });
        }
        list
    }

    /// What is seen and has to be read or used.
    fn matters(&self, i: usize) -> bool {
        let node = &self.scene.nodes[i];
        node.is(is::ACTIVE)
            || matches!(node.look, Look::Line(..) | Look::Paragraph(..) | Look::Rich(..) | Look::Bar { .. })
    }
    /// The part of a node that its text really takes.
    fn inked_rect(&self, i: usize) -> Rect2 {
        let node = &self.scene.nodes[i];
        let mut rect = node.rect();
        if let Look::Line(_, ink) = &node.look {
            let free = (rect.size.x - node.own[0]).max(0.);
            rect.position.x += match ink.align {
                Align::Center => free * 0.5,
                Align::End => free,
                _ => 0.,
            };
            rect.size.x -= free;
        }
        rect
    }

    fn find_misplaced(&self, add: &mut dyn FnMut(ProblemKind, usize, String, &str)) {
        let nodes = &self.scene.nodes;
        let window = Rect2 { position: Vec2::ZERO, size: self.area.size.into() };
        let mut told: Vec<usize> = Vec::new();
        for i in (1..nodes.len()).filter(|i| self.matters(*i) || nodes[*i].role == Role::Panel) {
            let node = &nodes[i];
            let rect = self.inked_rect(i);
            if told.iter().any(|above| self.scene.below(*above).contains(&i)) {
                continue;
            }
            if rect.size.x < 1. || rect.size.y < 1. {
                add(ProblemKind::Overflow, i, "has no room at all".into(), "give what it is in more room, or scroll");
                told.push(i);
                continue;
            }
            // The next surface around it, unless it scrolls.
            let mut k = i;
            let mut home = None;
            let scrolls = loop {
                if k == 0 || nodes[k].is(is::LAYER) {
                    break false;
                }
                k = nodes[k].parent as usize;
                let above = &nodes[k];
                if above.layout.scroll[0] || above.layout.scroll[1] {
                    break true;
                }
                if home.is_none() && (matches!(above.look, Look::Surface(_)) || above.is(is::ACTIVE)) {
                    home = Some(k);
                }
            };
            let beyond = |home: Rect2| {
                let (a, b) = (rect.position - home.position, home.end() - rect.end());
                (-a.x).max(-a.y).max(-b.x).max(-b.y)
            };
            if let Some(home) = home
                && beyond(nodes[home].rect()) > 1.5
                && node.layout.place == Place::Flow
            {
                let cause =
                    format!("sticks out of `{}` by {:.0} pixels", self.path_of(home), beyond(nodes[home].rect()));
                add(ProblemKind::Overflow, i, cause, "make what it is in larger, or put it into `scroll`");
                told.push(i);
            } else if !scrolls && beyond(window) > 1.5 {
                let cause = format!("is outside of the window by {:.0} pixels", beyond(window));
                add(ProblemKind::OffScreen, i, cause, "use `scroll`, `wrap` or an `anchor` at an edge");
                told.push(i);
            }
        }
    }

    fn find_overlaps(&self, add: &mut dyn FnMut(ProblemKind, usize, String, &str)) {
        let nodes = &self.scene.nodes;
        let around = |i: usize| self.scene.around(nodes[i].parent as usize, is::ACTIVE);
        // The parts of a widget belong together.
        let mut list: Vec<(usize, Rect2)> = (1..nodes.len())
            .filter(|i| self.matters(*i) && (around(*i).is_none() || nodes[*i].is(is::ACTIVE)))
            .map(|i| (i, self.inked_rect(i).intersection(nodes[i].clip)))
            .filter(|(_, rect)| rect.has_area())
            .collect();
        list.sort_by(|a, b| a.1.position.x.total_cmp(&b.1.position.x).then(a.0.cmp(&b.0)));
        for (k, (i, rect)) in list.iter().enumerate() {
            for (j, other) in list[k + 1..].iter().take_while(|(_, other)| other.position.x < rect.end().x - 1.5) {
                let common = rect.intersection(*other);
                let inside = |a: usize, b: usize| self.scene.below(a).contains(&b);
                if common.size.x <= 1.5
                    || common.size.y <= 1.5
                    || inside(*i, *j)
                    || inside(*j, *i)
                    || self.scene.around(*i, is::LAYER) != self.scene.around(*j, is::LAYER)
                {
                    continue;
                }
                let (a, b) = (*i.min(j), *i.max(j));
                // A `hotspot` draws nothing: a text below it can be read, and a click there is meant for it.
                let is_glass = |i: usize| matches!(nodes[i].look, Look::Skin(Skin::Bare));
                if is_glass(b) && !nodes[a].is(is::ACTIVE) || is_glass(a) && !nodes[b].is(is::ACTIVE) {
                    continue;
                }
                let cause = format!("lies over `{}`", self.path_of(a));
                add(ProblemKind::Overlap, b, cause, "put both into one row or column, or move an `anchor`");
            }
        }
    }

    fn find_faint(&self, add: &mut dyn FnMut(ProblemKind, usize, String, &str)) {
        // Nobody knows what the game draws below. It is one mistake, however many texts stand there.
        let mut bare: Vec<usize> = Vec::new();
        for (i, node) in self.scene.nodes.iter().enumerate() {
            let runs: Vec<(Color, Ink)> = match &node.look {
                Look::Line(_, ink) | Look::Paragraph(_, ink) => vec![(self.inks[i], *ink)],
                Look::Rich(runs, ..) => self.scene.runs[runs.start as usize..runs.end as usize]
                    .iter()
                    .filter(|run| !run.key)
                    .map(|run| (tone_of(&self.theme, &run.ink, self.inks[i]), run.ink))
                    .collect(),
                _ => continue,
            };
            if node.is(is::DISABLED) || !node.visible().has_area() {
                continue;
            }
            // Nobody has said what colour the ribbon of the theme has, and here is no picture to look at.
            let below = &self.scene.nodes[node.parent as usize].look;
            if matches!(below, Look::Surface(one) if one.kind == Kind::Title)
                && self.theme.pictures.title.color.is_none()
            {
                continue;
            }
            let mut grounds = self.ground[i];
            if let Look::Radial { .. } = self.scene.nodes[node.parent as usize].look {
                // Each option has its own surface.
                let colors = &self.theme.colors;
                let chosen = self.inks[i] == colors.on_accent;
                grounds = grounds.map(|under| under.blend(if chosen { colors.accent } else { colors.surface }));
            }
            for (color, ink) in runs {
                let large = ink.size >= 24 || (ink.strong && ink.size >= 18);
                let needed = if large || ink.edge { 3. } else { 4.5 };
                // Whatever is behind: the picture of a game can be dark or light.
                let worst = grounds
                    .iter()
                    .map(|ground| {
                        let ground = if ink.edge { ground.blend(Color::new(0., 0., 0., 0.62)) } else { *ground };
                        contrast(ground.blend(color), ground)
                    })
                    .fold(f64::INFINITY, f64::min);
                let [dark, bright] = grounds.map(|ground| ground.srgb_to_linear().get_luminance());
                if worst < needed && bright - dark > 0.2 {
                    bare.push(i);
                    break;
                }
                if worst < needed {
                    let cause = format!("is hard to read: its contrast is {worst:.1} and should be {needed}");
                    add(ProblemKind::Contrast, i, cause, "use another colour, or put it on a `panel`");
                    break;
                }
            }
        }
        if let [first, others @ ..] = &bare[..] {
            let and = if others.is_empty() { String::new() } else { format!(", like {} other texts,", others.len()) };
            let cause = format!("stands{and} right on the picture of the game, which can be as bright as the text");
            add(ProblemKind::Contrast, *first, cause, "put it on a `panel`, or call `on_picture` for its container");
        }
    }

    /// Everything that can be clicked should also be in reach of a gamepad.
    fn find_unreachable(&self, add: &mut dyn FnMut(ProblemKind, usize, String, &str)) {
        let nodes = &self.scene.nodes;
        let all: Vec<usize> = self.scope_nodes().filter(|i| nodes[*i].takes_focus()).collect();
        if all.is_empty() {
            if self.scope_is_modal() {
                let cause = "has nothing that can have the focus".to_owned();
                add(ProblemKind::Unreachable, self.scope_node(), cause, "give it a button that closes it");
            }
            return;
        }
        let start = self.focus.and_then(|id| self.scene.find(id)).filter(|i| all.contains(i)).unwrap_or(all[0]);
        let mut seen = vec![start];
        let mut next = 0;
        while next < seen.len() {
            let from = seen[next];
            next += 1;
            // Sideways changes the value of some, so only up and down leave them.
            let ways = if nodes[from].is(is::ADJUST) { &[Dir::Up, Dir::Down][..] } else { &Dir::ALL[..] };
            let beside = ways.iter().filter_map(|dir| self.neighbour(from, *dir, true));
            // From the first and last row of a list one gets out of it, also when nobody has described them.
            let list = self.scene.around(from, is::ROW).map(|row| nodes[row].parent as usize);
            let out = list.into_iter().flat_map(|list| {
                let outside = all.iter().filter(move |i| !self.scene.below(list).contains(i));
                let far = move |i: usize, dir: Dir| distance(nodes[list].rect(), nodes[i].visible(), dir);
                [Dir::Up, Dir::Down].into_iter().filter_map(move |dir| {
                    let list = outside.clone().filter_map(|i| Some((*i, far(*i, dir)?)));
                    list.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
                })
            });
            let new: Vec<usize> = beside.chain(out).collect();
            for to in new {
                if !seen.contains(&to) {
                    seen.push(to);
                }
            }
        }
        // A tab can be reached with the shoulder buttons too.
        for i in all.into_iter().filter(|i| !seen.contains(i) && nodes[*i].role != Role::Tab) {
            let cause = "cannot be reached with the arrow keys or a gamepad".to_owned();
            add(ProblemKind::Unreachable, i, cause, "place it straight below or beside another widget");
        }
    }
}

const SMALLEST_TARGET: f32 = 24.;

/// A row of a list that is not described, because it is scrolled away.
pub(crate) struct HiddenRow {
    pub list: u64,
    pub row: u64,
}
impl HiddenRow {
    fn fault(self, path: &str) -> Fault {
        Fault::new(format!("`{path}` is in row {}, which is scrolled away", self.row))
            .fix("scroll there first, for example with `act` and `Act::Hover`, and run a frame")
    }
}
