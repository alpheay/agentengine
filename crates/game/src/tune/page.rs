//! What is on the panel.
use super::dials::Dial;
use super::panel::Hands;
use super::rows::{self, Kind, Like, Limits, Row, join, numbers, same, short};
use super::{Change, Source, Spot, Tune};
use crate::game::Game;
use crate::host::Host;
use crate::session::Session;
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_reflect::{Reflect, Value, json};
use agentengine_scene::{Home, Origin, Reach};
use agentengine_ui::{Align, Anchor, Icon, Response, Tone, Ui};
use std::collections::BTreeMap;

/// Seconds for which the chosen entity is marked in the picture.
pub const FLASH: f64 = 1.6;
/// It begins with the next picture.
pub const NEW: f64 = f64::INFINITY;
/// A slider that rests for so long has ended its step of undo.
const REST: f64 = 0.5;
/// What stands below something that somebody asked for shall be seen too.
const ROOM: f64 = 160.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Page {
    Dials,
    Entities,
    Files,
    Changes,
}

/// Where somebody was. It is there again the next time.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Kept {
    pub page: Option<Page>,
    /// The side of the window, once somebody has chosen one.
    pub left: Option<bool>,
    pub entity: Option<String>,
    pub file: Option<String>,
    /// Which parts are open or closed, if not as usual.
    pub open: BTreeMap<String, bool>,
}

impl Kept {
    /// Open the page of a place.
    pub fn show(&mut self, spot: &Spot) {
        let mut open = |all: &str| {
            for (at, _) in all.match_indices('/') {
                self.open.insert(all[..at].into(), true);
            }
            self.open.insert(all.into(), true);
        };
        match spot {
            Spot::Entity(name, inside) => {
                if !inside.is_empty() {
                    open(inside);
                }
                (self.page, self.entity) = (Some(Page::Entities), Some(name.clone()));
            }
            Spot::File(file, inside) => {
                open(inside);
                (self.page, self.file) = (Some(Page::Files), Some(file.clone()));
            }
            Spot::State(_) => self.page = Some(Page::Changes),
        }
    }
}

#[derive(Default)]
pub struct View {
    pub kept: Kept,
    /// The side while nobody has chosen one.
    pub left_side: bool,
    /// Values that were not saved the last time.
    pub left: Vec<(String, Value)>,
    /// The page that was open before the one with the changes.
    back: Option<Page>,
    /// The next click on the picture chooses an entity.
    pub picks: bool,
    /// When an entity was chosen, by the clock of the interface.
    pub flash: Option<f64>,
    /// The mark around an entity, in units of the panel.
    pub frame: Option<(String, Rect2)>,
    /// Whom the player looks at. It is the first one in the list.
    pub main: String,
    search: String,
    fields: String,
    files: String,
    /// How wide a row is, and how far inside of other groups it begins.
    width: f64,
    inset: f64,
    /// How wide a name is, and a number.
    name: f64,
    number: f64,
    /// From where to where each slider goes. It must not move under the hand.
    ranges: BTreeMap<String, (f64, f64)>,
    /// A text that is being written.
    draft: Option<(String, String)>,
    /// The point of a curve that is dragged.
    point: Option<(String, usize)>,
    /// When a value was last changed, and whether its slider is still held.
    moved: Option<f64>,
    held: bool,
    /// Values of this frame that the game does not have yet.
    pub now: Vec<(Spot, Value)>,
    /// What came of a frame. It is done afterwards, because the description must not change what it describes.
    pub todo: Vec<Do>,
    /// What the pointer or the focus is on in this frame, and with the last one while there is nothing.
    at: Option<(Spot, String)>,
    /// The line under the pointer, and the one of the last frame, which is lit.
    over: Option<Spot>,
    lit: Option<Spot>,
    hint: Option<(Spot, String)>,
    /// What somebody asked for by its path: it is lit for a moment, and the page goes there once.
    pub wanted: Option<Spot>,
    pub goes: bool,
    /// Where the value of the hint comes from.
    origin: Option<(String, String)>,
}

/// What came of a frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Set(Spot, Value),
    Settle,
    Undo,
    Redo,
    Revert(Spot),
    Compare,
    Choose(Spot, usize),
    Save,
    Hold(bool),
    Close,
    Hands(Hands),
    Copy(String),
    Flash,
    BringBack,
    /// It is for all that are made from the same prefab.
    Every(Spot),
}

/// A dial with its value, if there is one at the moment.
pub struct DialRow {
    dial: Dial,
    /// And whether all of a prefab are meant.
    found: Option<(Spot, Row, bool)>,
    fault: String,
}

impl<G: Game> Host<G> {
    pub(super) fn dial_rows(&mut self) -> Vec<DialRow> {
        let mut found = Vec::new();
        for dial in self.tune.dials.all.clone() {
            let known = self.tune.dials.places.remove(&dial.path);
            let known = known.and_then(|(spot, every)| Some((self.tune.row(&self.session, &spot)?, spot, every)));
            let row = known.map(|(row, spot, every)| Ok((spot, row, every))).unwrap_or_else(|| {
                let (spot, every) = self.tune.find(&self.session, &dial.path)?;
                let row = self.tune.row(&self.session, &spot);
                row.map(|row| (spot.clone(), row, every)).ok_or_else(|| super::gone(&spot))
            });
            if let Ok((spot, _, every)) = &row {
                self.tune.dials.places.insert(dial.path.clone(), (spot.clone(), *every));
            }
            let fault = row.as_ref().err().map(ToString::to_string).unwrap_or_default();
            found.push(DialRow { dial, found: row.ok(), fault });
        }
        found
    }
}

/// Everything that a page shows.
pub struct Look<'a, G: Game> {
    pub tune: &'a Tune,
    pub session: &'a Session<G>,
    pub dials: &'a [DialRow],
    /// What the game has now for each change.
    pub live: &'a [Option<Value>],
    pub hands: Hands,
    pub held: bool,
    pub captures: bool,
}

const ROW: f64 = 28.;
/// What stands beside the name and the control of a value: the mark, the way back, and the gaps.
const BESIDE: f64 = 3. + 6. + 6. + 6. + 24.;
/// The changed values, wherever they are.
const CHANGED: Tone = Tone::Warn;

/// Seconds as a wave between 0 and 1, for the mark.
fn pulse(since: f64) -> f32 {
    (1. - (since / FLASH).clamp(0., 1.)) as f32
}

impl<G: Game> Look<'_, G> {
    pub fn page(&self, ui: &mut Ui, view: &mut View) {
        if view.flash == Some(NEW) {
            view.flash = Some(ui.time());
        }
        self.mark(ui, view);
        let window = ui.size();
        let width = (window.x * 0.3).clamp(304., 376.).min(window.x * 0.62);
        let low = window.y < 440.;
        let left = view.kept.left.unwrap_or(view.left_side);
        view.held = false;
        // With room for the bar at the side of long pages.
        view.width = f64::from(width) - 20. - 14.;
        let small = width < 340.;
        (view.name, view.number) = if small { (88., 50.) } else { (112., 58.) };
        view.at = None;
        view.lit = view.over.take();
        ui.anchor(if left { Anchor::TopLeft } else { Anchor::TopRight }).id("tune");
        ui.width(width).max_height(window.y - 20.).padding(10).panel(|ui| {
            self.head(ui, view, left);
            let page = view.kept.page.unwrap_or(Page::Entities);
            ui.id("values").gap(2).scroll(|ui| match page {
                Page::Dials => self.dial_page(ui, view),
                Page::Entities => self.entity_page(ui, view),
                Page::Files => self.file_page(ui, view),
                Page::Changes => self.change_page(ui, view),
            });
            if !low {
                let hint = view.at.take().or_else(|| view.hint.take());
                self.hint(ui, view, hint);
            }
            self.foot(ui, view);
            if !low {
                self.status(ui, view);
            }
        });
        if self.hands == Hands::Panel && ui.back() {
            view.todo.push(Do::Hands(Hands::Both));
        }
        // A step of undo ends when the slider is let go, or when the keys rest.
        let time = ui.time();
        if view.todo.iter().any(|one| matches!(one, Do::Set(..))) {
            view.moved = Some(time);
        }
        if view.moved.is_some_and(|moved| !view.held && time - moved > REST) {
            view.moved = None;
            view.todo.push(Do::Settle);
            self.widen(view);
        }
    }

    /// Four corners around the entity that is meant.
    fn mark(&self, ui: &mut Ui, view: &View) {
        let Some((name, rect)) = &view.frame else { return };
        let part = if view.picks { 1. } else { view.flash.map_or(0., |since| pulse(ui.time() - since)) };
        if part <= 0. {
            return;
        }
        // Water and hills go on outside of the picture.
        let window = ui.size();
        let at = (rect.position - Vec2::new(6., 6.)).max(Vec2::new(4., 4.));
        let end = (rect.end() + Vec2::new(6., 6.)).min(window - Vec2::new(4., 4.));
        let size = (end - at).max(Vec2::new(24., 24.));
        let color = Color { a: part, ..ui.theme().colors.accent };
        ui.anchor(Anchor::TopLeft).offset(at.x - 10., at.y - 10.).id("mark");
        ui.canvas(size.x, size.y, |canvas, size| {
            let long = (size.x.min(size.y) * 0.28).clamp(6., 26.);
            for (corner, x, y) in [
                (Vec2::new(1., 1.), 1., 1.),
                (Vec2::new(size.x - 1., 1.), -1., 1.),
                (Vec2::new(1., size.y - 1.), 1., -1.),
                (size - Vec2::new(1., 1.), -1., -1.),
            ] {
                let points = [corner + Vec2::new(long * x, 0.), corner, corner + Vec2::new(0., long * y)];
                canvas.draw_polyline(&points, Color { a: part * 0.6, ..Color::BLACK }, 4., true);
                canvas.draw_polyline(&points, color, 2., true);
            }
        });
        let below = (at.y + size.y - 6.).min(window.y - 40.);
        ui.anchor(Anchor::TopLeft).offset(at.x.max(10.) - 10., below).id("mark-name").on_picture();
        ui.color(color).strong().label(name);
    }

    fn head(&self, ui: &mut Ui, view: &mut View, left: bool) {
        ui.id("head").gap(4).align(Align::Center).row(|ui| {
            let mut page = view.kept.page.unwrap_or(Page::Entities);
            let small = |ui: &mut Ui| {
                ui.quiet().width(28).height(26);
            };
            for (one, name) in [(Page::Dials, "Dials"), (Page::Entities, "Entities"), (Page::Files, "Files")] {
                ui.height(28).padding_xy(9, 0);
                if page == one {
                    let color = ui.theme().colors.raised;
                    ui.selected(true).color(color);
                } else {
                    ui.quiet();
                }
                if ui.button(name).clicked() {
                    page = one;
                    view.kept.page = Some(one);
                }
            }
            ui.spacer();
            small(ui);
            let (icon, name) = if self.held { (Icon::Play, "Go on") } else { (Icon::Pause, "Pause the game") };
            if ui.id("pause").icon_button(icon, name).clicked() {
                view.todo.push(Do::Hold(!self.held));
            }
            small(ui);
            let (icon, name) = if left { (Icon::Right, "To the right side") } else { (Icon::Left, "To the left side") };
            if ui.id("side").icon_button(icon, name).clicked() {
                view.kept.left = Some(!left);
            }
            small(ui);
            if ui.icon_button(Icon::Close, "Close").clicked() {
                view.todo.push(Do::Close);
            }
        });
        if !view.left.is_empty() {
            ui.id("left").gap(4).align(Align::Center).row(|ui| {
                let count = view.left.len();
                let text =
                    if count == 1 { "1 value was not saved".into() } else { format!("{count} values were not saved") };
                ui.color(CHANGED).grow(1).caption(text);
                ui.height(26).padding_xy(8, 0).tip("They are from the last time that the game ran");
                if ui.button("Bring back").clicked() {
                    view.todo.push(Do::BringBack);
                }
                ui.quiet().height(26).padding_xy(6, 0);
                if ui.button("Forget").clicked() {
                    view.left.clear();
                }
            });
        }
    }

    /// The comment of what somebody looks at, and where it comes from.
    fn hint(&self, ui: &mut Ui, view: &mut View, hint: Option<(Spot, String)>) {
        ui.divider();
        ui.id("hint").height(52).gap(2).column(|ui| {
            let Some((spot, doc)) = &hint else {
                ui.caption("Point at a value to read what it does.");
                return;
            };
            let path = spot.to_string();
            if view.origin.as_ref().is_none_or(|(known, _)| *known != path) {
                view.origin = Some((path.clone(), self.origin(spot)));
            }
            let from = view.origin.as_ref().map_or("", |(_, from)| from);
            ui.caption(if from.is_empty() { path } else { format!("{path}   {from}") });
            if !doc.is_empty() {
                ui.text_size(12.5).max_height(34).paragraph(doc);
            }
        });
        view.hint = hint;
    }
    fn origin(&self, spot: &Spot) -> String {
        let Spot::Entity(name, inside) = spot else { return String::new() };
        let Some(world) = self.session.world() else { return String::new() };
        match self.session.base().scenes.where_from(world, &join(name, inside)) {
            Ok(source) => match source.lines.first() {
                Some((file, line, _)) => format!("assets/{file}:{line}"),
                None if source.note.is_empty() => "from the code".into(),
                None => source.note,
            },
            Err(_) => "from the code".into(),
        }
    }

    fn foot(&self, ui: &mut Ui, view: &mut View) {
        ui.divider();
        let count = self.tune.changes.len();
        let small = view.name < 100.;
        let pad = if small { 6. } else { 9. };
        ui.id("foot").gap(if small { 2. } else { 4. }).align(Align::Center).row(|ui| {
            ui.height(28).padding_xy(pad, 0).id("changes");
            let page = view.kept.page == Some(Page::Changes);
            if page {
                ui.color(ui.theme().colors.raised);
            } else {
                ui.quiet();
            }
            let text = if count == 0 { "No changes".into() } else { format!("{count} changed") };
            if ui.tip("All changes, and what was saved").button(text).clicked() {
                let back = view.back.take().unwrap_or(Page::Entities);
                view.back = view.kept.page.filter(|_| !page);
                view.kept.page = Some(if page { back } else { Page::Changes });
            }
            ui.spacer();
            for (icon, name, live, what) in [
                (Icon::Undo, "Undo", self.tune.can_undo(), Do::Undo),
                (Icon::Redo, "Do again", self.tune.can_redo(), Do::Redo),
            ] {
                ui.quiet().width(28).height(28).enabled(live);
                if ui.icon_button(icon, name).clicked() {
                    view.todo.push(what);
                    view.ranges.clear();
                }
            }
            ui.id("compare").height(28).padding_xy(pad, 0).enabled(count > 0);
            if self.tune.before {
                ui.color(ui.theme().colors.warn.lerp(Color::BLACK, 0.55));
            }
            if ui.tip("Show the game as it was, and back again (F4)").button("Before").clicked() {
                view.todo.push(Do::Compare);
            }
            // A build for players has no files to write to.
            if cfg!(feature = "packaged") {
                return;
            }
            ui.primary().height(28).padding_xy(pad + 4., 0).enabled(count > 0);
            if ui.tip("Write the changes into the files that they come from").button("Save").clicked() {
                view.todo.push(Do::Save);
            }
        });
    }

    /// Who has the mouse and the keys.
    fn status(&self, ui: &mut Ui, view: &View) {
        let text = match self.hands {
            _ if view.picks => "Click something in the picture.",
            _ if self.tune.before => "This is how it was before the changes. F4 brings them back.",
            Hands::Panel => "Keys and gamepad are here. F2 gives them back to the game.",
            Hands::Game => "The game has mouse and keys. F2 brings the mouse back.",
            Hands::Both if self.captures => "Click the picture to play. F2: keys and gamepad come here.",
            Hands::Both => "The keys go to the game. F2: they come here.",
        };
        ui.id("status").align(Align::Center).row(|ui| {
            ui.grow(1).text_size(11).caption(text);
        });
    }

    fn dial_page(&self, ui: &mut Ui, view: &mut View) {
        for fault in &self.tune.dials.faults {
            ui.color(Tone::Bad).text_size(12.5).paragraph(fault.to_string());
        }
        if !self.tune.dials.ask.is_empty() {
            let color = ui.theme().colors.raised;
            ui.id("ask").padding(8).background(color).radius(6).column(|ui| {
                ui.paragraph(&self.tune.dials.ask);
            });
            ui.space(4);
        }
        if self.dials.is_empty() && self.tune.dials.faults.is_empty() {
            ui.paragraph("Here are the few values that are worth trying out, once there is a file `dials.toml`:");
            let color = ui.theme().colors.sunken;
            ui.id("sample").padding(8).background(color).radius(6).gap(1).column(|ui| {
                for line in
                    ["[[dial]]", "name = \"Jump height\"", "path = \"hero/jumper/height\"", "min = 1", "max = 6"]
                {
                    ui.text_size(12.5).label(line);
                }
            });
            ui.color(Tone::Muted).paragraph("All other values are under Entities and Files.");
        }
        let mut group = "";
        for (i, one) in self.dials.iter().enumerate() {
            if one.dial.group != group {
                group = &one.dial.group;
                ui.space(if i == 0 { 0 } else { 8 });
                ui.id(format!("group-{i}")).color(Tone::Muted).strong().text_size(12).label(group);
            }
            match &one.found {
                Some((spot, row, every)) => {
                    let mut doc = if one.dial.hint.is_empty() { row.doc.clone() } else { one.dial.hint.clone() };
                    let unit = one.dial.unit.trim();
                    if !unit.is_empty() {
                        doc = format!("{doc} ({unit})").trim_start().to_owned();
                    }
                    let row = Row { name: one.dial.name.clone(), doc, ..row.clone() };
                    let done = view.todo.len();
                    self.row(ui, view, spot, &row, Some(&one.dial));
                    if *every && view.todo.len() > done && self.tune.change(spot).is_none() {
                        view.todo.push(Do::Every(spot.clone()));
                    }
                }
                None => {
                    ui.id(format!("missing-{i}")).height(ROW).align(Align::Center).tip(&one.fault).row(|ui| {
                        ui.space(3);
                        ui.color(Tone::Muted).width(view.name).label(&one.dial.name);
                        ui.color(Tone::Muted).grow(1).caption("not there now");
                    });
                }
            }
        }
    }

    fn entity_page(&self, ui: &mut Ui, view: &mut View) {
        let Some(world) = self.session.world() else {
            ui.paragraph("This game has no world. Its values are in the files and in the code.");
            return;
        };
        let chosen = view.kept.entity.clone().and_then(|name| Some((world.find(&name)?, name)));
        ui.id("find").gap(4).align(Align::Center).row(|ui| {
            let (text, what) = if chosen.is_some() {
                (&mut view.fields, "Find a value")
            } else {
                (&mut view.search, "Find an entity")
            };
            if chosen.is_some() {
                ui.quiet().width(30).height(28);
                if ui.id("all").icon_button(Icon::Left, "All entities").clicked() {
                    view.kept.entity = None;
                    view.fields.clear();
                    return;
                }
            }
            ui.icon_before(Icon::Search).placeholder(what).grow(1).id("search").text_field("", text);
            ui.width(30).height(26);
            if view.picks {
                ui.primary();
            }
            if ui.id("pick").icon_button(Icon::Target, "Choose one in the picture").clicked() {
                view.picks = !view.picks;
            }
        });
        let Some((entity, name)) = chosen.filter(|_| view.kept.entity.is_some()) else {
            return self.entity_list(ui, view);
        };
        let origin = world.get::<Origin>(entity);
        ui.id("name").align(Align::Center).gap(8).row(|ui| {
            ui.heading(&name);
            let from = origin.and_then(|origin| origin.prefab.clone()).filter(|prefab| *prefab != name);
            let above = name.rsplit_once('.').filter(|(above, _)| world.find(above).is_some());
            ui.grow(1).caption(match (origin, from) {
                _ if above.is_some() => format!("a part of {}", above.unwrap_or_default().0),
                (None, _) => "made by the program".into(),
                (_, Some(prefab)) => format!("a {prefab}"),
                (Some(origin), None) => origin.file.clone(),
            });
            ui.quiet().width(28).height(26);
            if ui.id("show").icon_button(Icon::Target, "Show where it is").clicked() {
                view.todo.push(Do::Flash);
            }
        });
        let mut names = world.component_names(entity);
        names.retain(|name| *name != "origin");
        // What the game has made first, and then what the engine brings along.
        let is_own = |name: &str| !crate::brief::is_known(world.types(), name);
        names.sort_by_key(|name| !is_own(name));
        // One that is made of nothing else shows what it is at once.
        let mut first = None;
        if !names.iter().copied().any(is_own) {
            let some = names.iter().copied().filter(|name| !name.starts_with("transform"));
            first = some.max_by_key(|one| (**one == *name, self.tune.rows_of(self.session, &name, one).len()));
        }
        for component in names {
            let spot = Spot::Entity(name.clone(), component.into());
            let rows = self.tune.rows_of(self.session, &name, component);
            let wanted = view.fields.trim().to_lowercase();
            let all = wanted.is_empty() || component.replace('_', " ").contains(&wanted);
            let rows = if all { rows } else { filtered(rows, &wanted) };
            if rows.is_empty() && !all {
                continue;
            }
            self.group(
                ui,
                view,
                &spot,
                &rows::spoken(component),
                "",
                &rows,
                is_own(component) || first == Some(component),
            );
        }
    }

    fn entity_list(&self, ui: &mut Ui, view: &mut View) {
        let Some(world) = self.session.world() else { return };
        let wanted = view.search.trim().to_lowercase();
        let mut any = false;
        // Whom the player looks at is what somebody tunes most.
        let is_main = |name: &str| {
            name.strip_prefix(view.main.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let mut all: Vec<_> = world.entities().map(|entity| (entity, world.label(entity))).collect();
        all.sort_by_key(|(_, name)| view.main.is_empty() || !is_main(name));
        for (entity, name) in all {
            let prefab = world.get::<Origin>(entity).and_then(|origin| origin.prefab.clone()).unwrap_or_default();
            let fits = |text: &str| text.to_lowercase().replace('_', " ").contains(&wanted);
            // Hundreds of leaves are no list for a person. Whoever looks for one finds it.
            let named = world.name(entity).is_some();
            let fits = if wanted.is_empty() {
                named
            } else {
                fits(&name) || fits(&prefab) || world.component_names(entity).into_iter().any(fits)
            };
            if !fits {
                continue;
            }
            any = true;
            let changed = self.tune.changes.iter().any(|one| matches!(&one.spot, Spot::Entity(own, _) if *own == name));
            let above = name.rsplit_once('.').filter(|(above, _)| world.find(above).is_some());
            let deep = if above.is_some() { name.matches('.').count() as f64 } else { 0. };
            ui.quiet().height(26).padding_xy(8, 0).id(&name);
            let pressed = ui.clickable(&name, |ui| {
                ui.space(deep * 12.);
                let short = above.map_or(name.as_str(), |(_, short)| short);
                if changed {
                    ui.color(CHANGED);
                }
                ui.label(short);
                ui.spacer();
                if !prefab.is_empty()
                    && prefab != name
                    && !name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-').eq(&prefab)
                {
                    ui.caption(&prefab);
                }
            });
            if pressed.clicked() {
                view.kept.entity = Some(name.clone());
                view.fields.clear();
                view.todo.push(Do::Flash);
            }
        }
        if !any {
            ui.color(Tone::Muted).paragraph("There is no entity like this.");
        }
    }

    fn file_page(&self, ui: &mut Ui, view: &mut View) {
        let mut files = self.tune.files(self.session);
        // The tables of the game first, and what belongs to a single picture last.
        files.sort_by_key(|file| {
            file.strip_prefix(super::ASSETS).map_or(0, |short| 2 - usize::from(short.contains('/')))
        });
        if files.is_empty() {
            ui.paragraph("This game has no files with values, such as tuning tables or effects.");
        }
        if files.len() > 8 {
            ui.icon_before(Icon::Search).placeholder("Find a file").id("search").text_field("", &mut view.files);
        }
        let wanted = view.files.trim().to_lowercase();
        files.retain(|file| view.kept.file.as_ref() == Some(file) || file.to_lowercase().contains(&wanted));
        for file in files {
            let chosen = view.kept.file.as_ref() == Some(&file);
            let short = file.strip_prefix(super::ASSETS).unwrap_or(&file);
            let mark = self.is_changed(&Spot::File(file.clone(), String::new()));
            let icon = if chosen { Icon::Down } else { Icon::Right };
            ui.quiet().height(ROW).padding_xy(6, 0).id(short);
            let pressed = ui.clickable(short, |ui| {
                ui.width(14).color(Tone::Muted).icon(icon);
                if mark {
                    ui.color(CHANGED);
                }
                ui.label(short);
            });
            if pressed.clicked() {
                view.kept.file = (!chosen).then(|| file.clone());
            }
            if chosen {
                let rows = self.tune.rows_of_file(self.session, &file);
                self.rows(ui, view, &Spot::File(file.clone(), String::new()), &rows);
                ui.space(6);
            }
        }
    }

    fn change_page(&self, ui: &mut Ui, view: &mut View) {
        if self.tune.changes.iter().any(Change::is_open) {
            ui.color(CHANGED).paragraph("Some values come from a place that several entities share. Say who is meant:");
        }
        if self.tune.changes.is_empty() && self.tune.saved.is_empty() {
            ui.color(Tone::Muted).paragraph("Nothing was changed yet. Nothing is written before you save.");
        }
        for (change, live) in self.tune.changes.iter().zip(self.live) {
            ui.id(&change.spot).gap(2).padding_xy(0, 4).column(|ui| {
                ui.id("line").align(Align::Center).gap(6).row(|ui| {
                    ui.grow(1).strong().tip(change.spot.to_string()).label(change.spot.to_string());
                    ui.quiet().width(26).height(24);
                    if ui.id("back").icon_button(Icon::Undo, "As before").clicked() {
                        view.todo.push(Do::Revert(change.spot.clone()));
                    }
                });
                ui.color(CHANGED).label(format!(
                    "{}  >  {}",
                    shown(change.like, &change.before),
                    shown(change.like, &change.now)
                ));
                if let Some(live) = live.as_ref().filter(|live| !self.tune.before && !same(live, &change.now)) {
                    ui.color(Tone::Muted)
                        .text_size(12)
                        .label(format!("The game has made it {} since.", shown(change.like, live)));
                }
                self.choices(ui, view, change);
                match &change.source {
                    Source::Code(why) => self.code(ui, view, change, why),
                    Source::Scene(homes) if !change.is_open() => {
                        let home = &homes[change.home.unwrap_or(0).min(homes.len() - 1)];
                        ui.caption(format!("assets/{}", home.file));
                    }
                    _ => {}
                }
                if let Some(fault) = &change.fault {
                    ui.color(Tone::Bad).text_size(12.5).paragraph(fault.to_string());
                }
            });
            ui.divider();
        }
        if !self.tune.saved.is_empty() {
            ui.space(4);
            ui.color(Tone::Good).strong().label("Saved");
        }
        for (i, one) in self.tune.saved.iter().enumerate().rev() {
            ui.id(format!("saved-{i}")).gap(1).padding_xy(0, 3).column(|ui| {
                ui.label(format!("{}  {}  >  {}", one.path, shown(one.like, &one.before), shown(one.like, &one.now)));
                let line = if one.line > 0 { format!(":{}", one.line) } else { String::new() };
                ui.caption(format!("{}{line}  {}", one.file, one.reach));
            });
        }
    }

    /// A value that only the code can say: where, and what to write there.
    fn code(&self, ui: &mut Ui, view: &mut View, change: &Change, why: &str) {
        ui.text_size(12.5).color(Tone::Muted).paragraph(format!("No file has it: {why}."));
        let Some(line) = self.tune.code(self.session, change) else { return };
        let color = ui.theme().colors.sunken;
        ui.id("code").padding(6).gap(2).background(color).radius(5).column(|ui| {
            ui.id("place").align(Align::Center).row(|ui| {
                ui.grow(1).caption(format!("{}:{}", line.file, line.line));
                let text = if line.new.is_empty() { shown(change.like, &change.now) } else { line.new.clone() };
                ui.height(24).padding_xy(8, 0);
                if ui.id("copy").tip(&text).button("Copy").clicked() {
                    view.todo.push(Do::Copy(text));
                }
            });
            ui.text_size(12.5).paragraph(if line.new.is_empty() { &line.text } else { &line.new });
        });
    }

    /// Whom a change is for, if several get the value from the same place.
    fn choices(&self, ui: &mut Ui, view: &mut View, change: &Change) {
        let homes = change.homes();
        let many = |home: &Home| home.entities.len() > 1 || matches!(home.reach, Reach::Shared(_));
        if homes.len() < 2 || !many(&homes[0]) {
            return;
        }
        ui.id("whom").gap(4).wrap().row(|ui| {
            for (i, home) in homes.iter().enumerate() {
                let count = home.entities.len();
                let plain = home.to_string().replace('`', "");
                let text = if count > 1 { format!("{plain} ({count})") } else { plain };
                ui.height(26).padding_xy(9, 0).tip(format!("assets/{}", home.file));
                if change.home == Some(i) {
                    ui.color(ui.theme().colors.accent.lerp(Color::BLACK, 0.45));
                }
                if ui.id(format!("home-{i}")).button(text).clicked() {
                    view.todo.push(Do::Choose(change.spot.clone(), i));
                }
            }
        });
    }

    fn is_changed(&self, spot: &Spot) -> bool {
        let path = spot.to_string();
        self.tune.changes.iter().any(|change| {
            let own = change.spot.to_string();
            own.strip_prefix(&path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }

    fn group(&self, ui: &mut Ui, view: &mut View, spot: &Spot, name: &str, doc: &str, rows: &[Row], usually: bool) {
        let key = spot.inside().to_owned();
        let searched = !view.fields.trim().is_empty();
        let open = searched || view.kept.open.get(&key).copied().unwrap_or(usually);
        ui.quiet().height(ROW).padding_xy(4, 0).id(format!("group-{key}"));
        if !doc.is_empty() {
            ui.tip(doc);
        }
        let changed = self.is_changed(spot);
        let pressed = ui.clickable(name, |ui| {
            if view.goes && view.wanted.as_ref() == Some(spot) {
                ui.reveal(ROOM);
            }
            ui.width(14).color(Tone::Muted).icon(if open { Icon::Down } else { Icon::Right });
            if changed {
                ui.color(CHANGED);
            }
            ui.strong().label(name);
        });
        if pressed.hovered() || pressed.focused() {
            view.at = Some((spot.clone(), doc.to_owned()));
        }
        if pressed.clicked() {
            view.kept.open.insert(key, !open);
        }
        if open {
            let above = Spot::with(spot, spot.inside());
            ui.id(format!("in-{}", spot.inside())).padding_xy(0, 0).gap(2).column(|ui| {
                self.rows(ui, view, &above, rows);
                if rows.is_empty() {
                    ui.color(Tone::Muted).caption("   It has no values.");
                }
            });
        }
    }

    fn rows(&self, ui: &mut Ui, view: &mut View, above: &Spot, rows: &[Row]) {
        for row in rows {
            let spot = above.with(&join(above.inside(), &row.path));
            match &row.kind {
                Kind::Group(inner) => {
                    // The path of a row counts from the component, not from the group around it.
                    let few = inner.len() <= 4 || rows.len() == 1;
                    let key = spot.inside().to_owned();
                    let open = !view.fields.trim().is_empty() || view.kept.open.get(&key).copied().unwrap_or(few);
                    ui.quiet().height(26).padding_xy(4. + view.inset, 0).id(format!("part-{key}"));
                    let changed = self.is_changed(&spot);
                    let pressed = ui.clickable(&row.name, |ui| {
                        if view.goes && view.wanted.as_ref() == Some(&spot) {
                            ui.reveal(ROOM);
                        }
                        ui.width(14).color(Tone::Muted).icon(if open { Icon::Down } else { Icon::Right });
                        ui.color(if changed { CHANGED } else { Tone::Muted }).strong().label(&row.name);
                    });
                    if pressed.hovered() || pressed.focused() {
                        view.at = Some((spot.clone(), row.doc.clone()));
                    }
                    if pressed.clicked() {
                        view.kept.open.insert(key.clone(), !open);
                    }
                    if open {
                        view.inset += 8.;
                        ui.id(format!("in-{key}")).gap(2).column(|ui| self.rows(ui, view, above, inner));
                        view.inset -= 8.;
                    }
                }
                _ => self.row(ui, view, &spot, row, None),
            }
        }
    }

    /// One value: a mark if it was changed, its name, what changes it, and the way back.
    fn row(&self, ui: &mut Ui, view: &mut View, spot: &Spot, row: &Row, dial: Option<&Dial>) {
        let change = self.tune.change(spot);
        // What was done in this frame is not in the game yet.
        let value = view.now.iter().rev().find(|(own, _)| own == spot).map_or(&row.value, |(_, value)| value).clone();
        let mut used = Response::default();
        let mut tall = false;
        let mut new = None;
        // Half a sentence helps nobody, so it gets a line of its own.
        let long = value.as_str().is_some_and(|text| text.chars().count() > 22);
        let wanted = view.wanted.as_ref() == Some(spot);
        let light = view.flash.filter(|_| wanted).map_or(0., |since| pulse(ui.time() - since));
        if light > 0. {
            ui.background(Color { a: light * 0.45, ..ui.theme().colors.accent }).radius(4);
        } else if view.lit.as_ref() == Some(spot) {
            ui.background(Color { a: 0.05, ..Color::WHITE }).radius(4);
        }
        let mut pointed = false;
        ui.id(spot).gap(2).column(|ui| {
            pointed = ui.pointed();
            if view.goes && wanted {
                ui.reveal(ROOM);
            }
            ui.id("line").height(ROW).align(Align::Center).gap(6).row(|ui| {
                let mark = if change.is_some() { ui.theme().colors.warn } else { Color::new(0., 0., 0., 0.) };
                ui.id("mark").width(3).height(16).background(mark).radius(2).column(|_| {});
                let mut name = view.name;
                if view.inset > 0. {
                    ui.space(view.inset);
                    name -= view.inset + 6.;
                }
                let parts = matches!(row.kind, Kind::Vector(_) | Kind::Turn);
                let wide = parts && view.kept.open.get(&spot.to_string()).copied().unwrap_or(false);
                if parts {
                    ui.quiet().height(26).padding_xy(0, 0).width(name).id("parts");
                    let pressed = ui.clickable(&row.name, |ui| {
                        if change.is_some() {
                            ui.strong();
                        }
                        ui.grow(1).label(&row.name);
                        ui.width(12).color(Tone::Muted).icon(if wide { Icon::Down } else { Icon::Right });
                    });
                    if pressed.clicked() {
                        view.kept.open.insert(spot.to_string(), !wide);
                    }
                    note(&mut used, &pressed);
                } else {
                    if change.is_some() {
                        ui.strong();
                    }
                    ui.width(name).label(&row.name);
                }
                tall = wide;
                new = self.control(ui, view, spot, row, dial, &value, change, &mut used);
                if change.is_some() {
                    ui.quiet().width(24).height(24);
                    if ui.id("back").icon_button(Icon::Undo, "As before").clicked() {
                        view.todo.push(Do::Revert(spot.clone()));
                        view.ranges.remove(&spot.to_string());
                    }
                } else {
                    ui.space(24);
                }
            });
            if tall && let Some(changed) = self.axes(ui, view, spot, row, &value, change, &mut used) {
                new = Some(changed);
            }
            if row.kind == Kind::Text
                && long
                && let Some(text) = self.text(ui, view, spot, &value, &mut used)
            {
                new = Some(text);
            }
            if row.kind == Kind::Curve
                && let Some(changed) = curve(ui, view, spot, &value, change, &mut used)
            {
                new = Some(changed);
            }
            if let Some(change) = change {
                self.choices(ui, view, change);
            }
        });
        if pointed || used.focused() && view.at.is_none() {
            view.at = Some((spot.clone(), row.doc.clone()));
            view.over = pointed.then(|| spot.clone());
        }
        if let Some(new) = new {
            view.now.push((spot.clone(), new.clone()));
            view.todo.push(Do::Set(spot.clone(), new));
        }
    }

    /// What stands at the right of a name. Returns a new value.
    fn control(
        &self,
        ui: &mut Ui,
        view: &mut View,
        spot: &Spot,
        row: &Row,
        dial: Option<&Dial>,
        value: &Value,
        change: Option<&Change>,
        used: &mut Response,
    ) -> Option<Value> {
        match &row.kind {
            Kind::Number(limits) => {
                let mut limits = *limits;
                if let Some(dial) = dial {
                    dial.limit(&mut limits);
                }
                let now = value.as_f64()?;
                let before = change.and_then(|change| change.before.as_f64());
                let new =
                    self.number(ui, view, &spot.to_string(), limits, dial.and_then(|d| d.step), now, before, used)?;
                Some(if limits.whole { json!(new.round() as i64) } else { json!(new) })
            }
            Kind::Switch => {
                let mut on = value.as_bool()?;
                ui.spacer();
                let done = ui.id("switch").width(56).toggle("", &mut on);
                note(used, &done);
                done.changed().then(|| on.into())
            }
            Kind::Choice(options) => {
                let own = match value {
                    Value::String(own) => own.as_str(),
                    value => value.as_object().and_then(|map| map.keys().next()).map_or("", String::as_str),
                };
                let mut chosen = options.iter().position(|(name, ..)| name == own).unwrap_or(0);
                let names: Vec<String> = options.iter().map(|(name, ..)| rows::spoken(name)).collect();
                let done = ui.id("choice").grow(1).dropdown("", &mut chosen, &names);
                note(used, &done);
                (done.changed() && options[chosen].0 != own).then(|| options[chosen].2.clone())
            }
            Kind::Color => {
                let mut color = rows::color(value)?;
                let done = ui.id("colour").grow(1).color_picker("", &mut color);
                note(used, &done);
                done.changed().then(|| match value {
                    Value::String(_) if color.r.max(color.g).max(color.b) <= 1. => rows::color_text(color).into(),
                    _ => json!([color.r, color.g, color.b, color.a]),
                })
            }
            Kind::Vector(_) => {
                let mut all = numbers(value)?;
                let wide = (view.width - BESIDE - view.name - 6. * (all.len() as f64 - 1.)) / all.len() as f64;
                let mut changed = false;
                for (i, n) in all.iter_mut().enumerate() {
                    let step = 10_f64.powi(-(digits(*n) as i32));
                    let done = ui.id(format!("{i}")).width(wide).step(step).number("", n, f64::MIN..=f64::MAX);
                    changed |= done.changed();
                    note(used, &done);
                }
                changed.then(|| list(&all, value))
            }
            Kind::Turn => {
                let mut angles = rows::degrees(value)?;
                let wide = (view.width - BESIDE - view.name - 12.) / 3.;
                let mut changed = false;
                for (i, n) in angles.iter_mut().enumerate() {
                    let step = 10_f64.powi(-(digits(*n) as i32).min(1));
                    let done = ui.id(format!("{i}")).width(wide).step(step).number("", n, -360. ..=360.);
                    changed |= done.changed();
                    note(used, &done);
                }
                changed.then(|| rows::turn(angles))
            }
            Kind::Text if value.as_str().is_some_and(|text| text.chars().count() > 22) => {
                ui.spacer();
                None
            }
            Kind::Text | Kind::Entity => self.text(ui, view, spot, value, used),
            Kind::Empty(usual) => {
                ui.grow(1).caption("nothing");
                ui.height(24).padding_xy(8, 0).enabled(!usual.is_null());
                let done = ui.id("give").button("Give it one");
                note(used, &done);
                done.clicked().then(|| usual.clone())
            }
            Kind::Curve => {
                ui.spacer();
                None
            }
            Kind::Group(_) | Kind::Fixed => {
                ui.grow(1).caption(shown(Like::Itself, value));
                None
            }
        }
    }

    /// A text counts when it is written, and not with every letter.
    fn text(&self, ui: &mut Ui, view: &mut View, spot: &Spot, value: &Value, used: &mut Response) -> Option<Value> {
        let path = spot.to_string();
        let mut text = match &view.draft {
            Some((own, text)) if *own == path => text.clone(),
            _ => value.as_str()?.to_owned(),
        };
        let done = ui.id("text").grow(1).text_field("", &mut text);
        note(used, &done);
        if done.focused() && !done.submitted() {
            view.draft = Some((path, text));
            return None;
        }
        if view.draft.as_ref().is_some_and(|(own, _)| *own == path) {
            view.draft = None;
        }
        (value.as_str() != Some(&text)).then(|| text.into())
    }

    /// A slider and a field for the same number.
    fn number(
        &self,
        ui: &mut Ui,
        view: &mut View,
        path: &str,
        limits: Limits,
        step: Option<f64>,
        now: f64,
        before: Option<f64>,
        used: &mut Response,
    ) -> Option<f64> {
        let usual = before.unwrap_or(now);
        let (low, high) = *view.ranges.entry(path.to_owned()).or_insert_with(|| limits.range(usual, now));
        let (low, high) = (low.min(now), high.max(now));
        let step = step.unwrap_or_else(|| rows::step(low, high, limits.whole));
        let mut new = now;
        if let Some(before) = before {
            ui.mark(before).color(CHANGED);
        }
        let slider = ui.grow(1).step(step).track("bar", &mut new, low..=high);
        note(used, &slider);
        view.held |= slider.held().is_some();
        // As many digits as somebody would write.
        let fine = 10_f64.powi(-(digits(new) as i32));
        let (min, max) = (limits.min.unwrap_or(f64::MIN), limits.max.unwrap_or(f64::MAX));
        let field = ui.id("value").width(view.number).step(fine).number("", &mut new, min.min(now)..=max.max(now));
        note(used, &field);
        (slider.changed() || field.changed()).then(|| limits.clamp(new))
    }

    /// A slider for each part of a vector or a rotation.
    fn axes(
        &self,
        ui: &mut Ui,
        view: &mut View,
        spot: &Spot,
        row: &Row,
        value: &Value,
        change: Option<&Change>,
        used: &mut Response,
    ) -> Option<Value> {
        let is_turn = row.kind == Kind::Turn;
        let parts = |value: &Value| if is_turn { rows::degrees(value).map(Vec::from) } else { numbers(value) };
        let mut all = parts(value)?;
        let before = change.and_then(|change| parts(&change.before));
        let limits =
            if is_turn { Limits { min: Some(-180.), max: Some(180.), whole: false } } else { Limits::default() };
        let mut changed = false;
        for (i, n) in all.iter_mut().enumerate() {
            let name = ["X", "Y", "Z", "W"][i.min(3)];
            ui.id(format!("axis-{i}")).height(26).align(Align::Center).gap(6).row(|ui| {
                ui.space(8);
                ui.width(view.name - 5.).color(Tone::Muted).label(name);
                let old = before.as_ref().and_then(|all| all.get(i)).copied();
                if let Some(new) = self.number(ui, view, &format!("{spot}/{i}"), limits, None, *n, old, used) {
                    (*n, changed) = (new, true);
                }
                ui.space(24);
            });
        }
        changed.then(|| if is_turn { rows::turn([all[0], all[1], all[2]]) } else { list(&all, value) })
    }

    /// A slider that was let go at its end goes further the next time.
    fn widen(&self, view: &mut View) {
        for change in &self.tune.changes {
            let path = change.spot.to_string();
            let numbers = |value: &Value| value.as_f64().map(|n| vec![n]).or_else(|| numbers(value));
            for (i, n) in numbers(&change.now).into_iter().flatten().enumerate() {
                for key in [path.clone(), format!("{path}/{i}")] {
                    if view.ranges.get(&key).is_some_and(|(low, high)| n <= *low || n >= *high) {
                        view.ranges.remove(&key);
                    }
                }
            }
        }
    }
}

/// Hover and focus of all widgets of a row together.
fn note(all: &mut Response, one: &Response) {
    *all = all.or(one);
}

/// Digits behind the point that somebody would write for it.
fn digits(n: f64) -> usize {
    short(n).split_once('.').map_or(0, |(_, digits)| digits.len()).min(4)
}

/// With whole numbers where there were whole ones.
fn list(all: &[f64], old: &Value) -> Value {
    let old = old.as_array().cloned().unwrap_or_default();
    let is_whole = !old.is_empty() && old.iter().all(|n| n.is_i64() || n.is_u64());
    all.iter().map(|n| if is_whole && n.fract() == 0. { json!(*n as i64) } else { json!(n) }).collect()
}

/// Only the rows whose name has the words, with the groups around them.
fn filtered(rows: Vec<Row>, wanted: &str) -> Vec<Row> {
    let mut kept = Vec::new();
    for mut row in rows {
        if row.name.to_lowercase().contains(wanted) || row.path.replace('_', " ").contains(wanted) {
            kept.push(row);
        } else if let Kind::Group(inner) = std::mem::replace(&mut row.kind, Kind::Fixed) {
            let inner = filtered(inner, wanted);
            if !inner.is_empty() {
                kept.push(Row { kind: Kind::Group(inner), ..row });
            }
        }
    }
    kept
}

/// Short enough for a line.
fn shown(like: Like, value: &Value) -> String {
    let text = like.told(value);
    if text.chars().count() > 44 { text.chars().take(42).chain("...".chars()).collect() } else { text }
}

/// Points that are dragged. A press beside all of them makes a new one, and out of the field it is gone.
fn curve(
    ui: &mut Ui,
    view: &mut View,
    spot: &Spot,
    value: &Value,
    change: Option<&Change>,
    used: &mut Response,
) -> Option<Value> {
    let points = |value: &Value| -> Option<Vec<[f64; 2]>> {
        value.as_array()?.iter().map(|point| Some([point.get(0)?.as_f64()?, point.get(1)?.as_f64()?])).collect()
    };
    let mut all = points(value)?;
    let path = spot.to_string();
    let highest = all.iter().map(|point| point[1]).fold(0., f64::max);
    let lowest = all.iter().map(|point| point[1]).fold(0., f64::min);
    let (low, high) = *view.ranges.entry(path.clone()).or_insert_with(|| {
        (-rows::nice(-lowest * 1.1), rows::nice(highest * 1.25).max(if lowest < 0. { 0. } else { 1e-3 }))
    });
    let old = change.and_then(|change| points(&change.before));
    let held = view.point.as_ref().filter(|(own, _)| *own == path).map(|(_, i)| *i);
    let colors = ui.theme().colors.clone();
    let place = |size: Vec2, point: &[f64; 2]| {
        let part = (point[1] - low) / (high - low).max(1e-9);
        Vec2::new(6. + point[0] as f32 * (size.x - 12.), size.y - 6. - part as f32 * (size.y - 12.))
    };
    let width = (ui.size().x * 0.3).clamp(304., 376.).min(ui.size().x * 0.62) - 52.;
    let drawn = all.clone();
    let field = ui.align_self(Align::Center).surface("curve", width, 92., |canvas, size| {
        let whole = Rect2 { position: Vec2::ZERO, size };
        canvas.draw_rect(whole, colors.sunken, true, -1., false);
        for part in 1..4 {
            let x = size.x * part as f32 / 4.;
            canvas.draw_line(Vec2::new(x, 0.), Vec2::new(x, size.y), colors.line, 1., false);
        }
        if low < 0. {
            let zero = place(size, &[0., 0.]).y;
            canvas.draw_line(Vec2::new(0., zero), Vec2::new(size.x, zero), colors.muted, 1., false);
        }
        let mut line = |points: &[[f64; 2]], color, wide| {
            let Some((first, last)) = points.first().zip(points.last()) else { return };
            // Before its first and after its last point a curve stays as it is.
            let ends = ([0., first[1]], [1., last[1]]);
            let all = [&[ends.0], points, &[ends.1]].concat();
            let all: Vec<Vec2> = all.iter().map(|point| place(size, point)).collect();
            canvas.draw_polyline(&all, color, wide, true);
        };
        if let Some(old) = &old {
            line(old, Color { a: 0.45, ..colors.text }, 1.5);
        }
        line(&drawn, colors.accent, 2.);
        for (i, point) in drawn.iter().enumerate() {
            let at = place(size, point);
            canvas.draw_circle(at, if held == Some(i) { 6. } else { 4.5 }, colors.text, true, -1., true);
            canvas.draw_circle(at, 2.5, colors.accent, true, -1., true);
        }
    });
    note(used, &field);
    let Some(at) = field.place() else {
        if field.held().is_none() && held.is_some() {
            view.point = None;
            view.ranges.remove(&path);
        }
        view.held |= field.held().is_some();
        return None;
    };
    view.held = true;
    let size = field.rect().size;
    let time = f64::from(((at.x * size.x - 6.) / (size.x - 12.).max(1.)).clamp(0., 1.));
    let part = f64::from(((size.y - 6. - at.y * size.y) / (size.y - 12.).max(1.)).clamp(0., 1.));
    let round = |n: f64, wide: f64| {
        let step = rows::step(0., wide, false);
        format!("{:.6}", (n / step).round() * step).parse::<f64>().unwrap_or(n)
    };
    let new = [round(time, 1.), round(low + part * (high - low), high - low)];
    let i = match held.filter(|i| *i < all.len()) {
        Some(i) => i,
        None => {
            let pointer = Vec2::new(at.x * size.x, at.y * size.y);
            let far = |point: &[f64; 2]| (place(size, point) - pointer).length();
            let near = (0..all.len()).min_by(|a, b| far(&all[*a]).total_cmp(&far(&all[*b])))?;
            let i = if far(&all[near]) < 14. {
                near
            } else {
                let i = all.partition_point(|point| point[0] < new[0]);
                all.insert(i, new);
                i
            };
            view.point = Some((path, i));
            i
        }
    };
    let outside = at.y < -0.35 || at.y > 1.35;
    if outside && all.len() > 2 {
        all.remove(i);
        view.point = Some((spot.to_string(), usize::MAX));
    } else if view.point.as_ref().is_some_and(|(_, i)| *i != usize::MAX) {
        let from = if i == 0 { 0. } else { all[i - 1][0] };
        let to = all.get(i + 1).map_or(1., |next| next[0]);
        all[i] = [new[0].clamp(from, to), new[1]];
    }
    let new = json!(all);
    (!same(&new, value)).then_some(new)
}
