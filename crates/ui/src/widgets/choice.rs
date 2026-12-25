//! Buttons and everything of which one can be chosen.
use crate::{
    Icon, Response, Tone,
    node::*,
    ui::{Next, Told, Ui},
};
use agentengine_core::{Color, Vec2};
use agentengine_reflect::{Value, same_name};

impl Ui {
    /// An icon and a text in a widget that is open. The colours come from the widget.
    pub(crate) fn caption_parts(&mut self, next: &Next, label: &str, size: f32, heading: bool, strong: bool) {
        if let Some(icon) = next.icon {
            let side = (size * 1.2).round();
            let layout = Layout { size: [Length::Px(side); 2], ..Layout::default() };
            self.part(Look::Icon(icon, side, Tone::Plain), layout, [side; 2]);
        }
        if !label.is_empty() {
            let mut ink = self.ink(next, size, heading, strong, Tone::Plain);
            // For a button `color` is the surface.
            ink.tone = Tone::Plain;
            let range = self.scene.say(label);
            self.part(Look::Line(range, ink), Layout::default(), [0.; 2]);
        }
    }

    fn press_widget(
        &mut self,
        role: Role,
        label: &str,
        flags: u32,
        layout: Layout,
        skin: Skin,
        text: (f32, bool, bool),
    ) -> Response {
        let next = std::mem::take(&mut self.next);
        let look = Look::Skin(next.skin.unwrap_or(skin));
        let index = self.begin_with(&next, role, label, is::NAMED | is::ACTIVE | flags, layout, look);
        self.caption_parts(&next, label, text.0, text.1, text.2);
        self.end(index);
        self.respond(index)
    }

    /// A button. `primary`, `quiet`, `danger`, `icon_before` and `hold` change it.
    ///
    /// It is known by its text. One whose text changes while it has the focus is another button, and the focus goes to its
    /// neighbour: `ui.id("next").button(text)` stays the same one.
    #[must_use]
    pub fn button(&mut self, label: impl AsRef<str>) -> Response {
        let space = &self.theme.space;
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(space.control)],
            pad: [18., 0., 18., 0.],
            gap: [9., 0.],
            justify: Justify::Center,
            align: Some(Align::Center),
            ..Layout::default()
        };
        self.press_widget(Role::Button, label.as_ref(), 0, layout, Skin::Button, (self.theme.text.body, false, true))
    }
    /// A square button that shows only an icon. `label` is its name, and appears as a tip.
    #[must_use]
    pub fn icon_button(&mut self, icon: Icon, label: impl AsRef<str>) -> Response {
        let label = label.as_ref();
        if self.next.tip.is_empty() {
            self.next.tip = self.scene.say(label);
        }
        let mut next = std::mem::take(&mut self.next);
        next.icon = Some(icon);
        let side = Length::Px(self.theme.space.control);
        let layout = Layout {
            flow: Flow::Row,
            size: [side; 2],
            justify: Justify::Center,
            align: Some(Align::Center),
            ..Layout::default()
        };
        let look = Look::Skin(next.skin.unwrap_or(Skin::Button));
        let index = self.begin_with(&next, Role::Button, label, is::NAMED | is::ACTIVE | is::COMPACT, layout, look);
        self.caption_parts(&next, "", self.theme.text.body, false, false);
        self.end(index);
        self.respond(index)
    }
    /// An entry of a menu: large on a page such as the main menu, small in a [`context_menu`](Self::context_menu),
    /// which it closes.
    #[must_use]
    pub fn menu_item(&mut self, label: impl AsRef<str>) -> Response {
        let small = self.scene.around(self.parent(), is::LAYER).is_some_and(|i| self.scene.nodes[i].role == Role::Menu);
        let (height, pad, skin, text) = if small {
            (self.theme.space.control * 0.85, 12., Skin::Item, (self.theme.text.body, false, false))
        } else {
            (self.theme.space.control * 1.2, 20., Skin::Entry, (self.theme.text.large + 3., true, true))
        };
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(height)],
            pad: [pad, 0., pad, 0.],
            gap: [10., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let response = self.press_widget(Role::MenuItem, label.as_ref(), 0, layout, skin, text);
        if small && response.clicked() {
            self.popup = None;
        }
        response
    }
    /// A line of a list that can be chosen.
    #[must_use]
    pub fn selectable(&mut self, label: impl AsRef<str>, selected: bool) -> Response {
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(self.theme.space.control * 0.9)],
            pad: [12., 0., 12., 0.],
            gap: [10., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let flags = if selected { is::SELECTED } else { 0 };
        self.press_widget(Role::Option, label.as_ref(), flags, layout, Skin::Item, (self.theme.text.body, false, false))
    }
    /// A button with anything in it, in a row. `label` is its name.
    #[must_use]
    pub fn clickable(&mut self, label: impl AsRef<str>, add: impl FnOnce(&mut Ui)) -> Response {
        let layout = Layout {
            flow: Flow::Row,
            pad: [14., 10., 14., 10.],
            gap: [self.theme.space.gap; 2],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let look = Look::Skin(self.next.skin.unwrap_or(Skin::Button));
        let flags = is::NAMED | is::ACTIVE | is::CONTAINER;
        let index = self.begin(Role::Button, label.as_ref(), flags, layout, look);
        add(self);
        self.end(index);
        self.respond(index)
    }

    /// A place on the picture of the game that can be used like a button: the cell of a board, a town on a map. It
    /// covers nothing, only the focus shows as a ring. `width`, `height`, `anchor` and `offset` say where it is, and
    /// `label` tells agents what is there.
    #[must_use]
    pub fn hotspot(&mut self, label: impl AsRef<str>) -> Response {
        let look = Look::Skin(Skin::Bare);
        let index = self.begin(Role::Button, label.as_ref(), is::NAMED | is::ACTIVE, Layout::default(), look);
        self.end(index);
        self.respond(index)
    }

    /// A line of a page with settings: the label on the left, room for the control on the right. The caller ends it.
    pub(crate) fn begin_setting(&mut self, next: &Next, role: Role, label: &str, flags: u32) -> usize {
        let bare = label.is_empty();
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(self.theme.space.control)],
            pad: if bare { [0.; 4] } else { [14., 0., 8., 0.] },
            gap: [16., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let look = if bare { Look::None } else { Look::Skin(Skin::Setting) };
        let index = self.begin_with(next, role, label, is::NAMED | is::ACTIVE | flags, layout, look);
        if !bare {
            let ink = self.ink(next, self.theme.text.body, false, false, Tone::Plain);
            let range = self.scene.say(label);
            let layout = Layout { size: [Length::Grow(1.), Length::Auto], ..Layout::default() };
            self.part(Look::Line(range, Ink { tone: Tone::Plain, ..ink }), layout, [0.; 2]);
        }
        index
    }
    /// The surface of a control beside its label, or the whole width without one.
    pub(crate) fn begin_box(&mut self, bare: bool, layout: Layout) -> usize {
        let mut node = Node { look: Look::Skin(Skin::Field), layout, flags: is::PART, ..Node::default() };
        node.layout.size[0] = if bare { Length::Grow(1.) } else { Length::Auto };
        if bare && self.scene.nodes[self.parent()].layout.min[0] > 0. {
            // It says how narrow it can be. Its text makes it wider.
            return self.push(node);
        }
        (node.own, node.own_least) = ([self.theme.space.field - node.layout.pad[0] - node.layout.pad[2], 0.], 90.);
        self.push(node)
    }

    /// On or off.
    pub fn toggle(&mut self, label: impl AsRef<str>, on: &mut bool) -> Response {
        let next = std::mem::take(&mut self.next);
        let index = self.begin_setting(&next, Role::Toggle, label.as_ref(), is::ADJUST);
        let response = self.switch(index, on);
        self.scene.nodes[index].holds = Holds::Bool(*on);
        let size = [Length::Px(46.), Length::Px(26.)];
        self.part(Look::Switch(*on), Layout { size, ..Layout::default() }, [46., 26.]);
        self.end(index);
        response
    }
    /// A box to tick.
    pub fn check(&mut self, label: impl AsRef<str>, on: &mut bool) -> Response {
        let index = self.begin_mark(Role::Check, label.as_ref());
        let response = self.switch(index, on);
        self.scene.nodes[index].holds = Holds::Bool(*on);
        self.end_mark(index, Look::Tick(*on), label.as_ref());
        response
    }
    /// One of several, of which `value` holds the chosen one.
    pub fn radio<T: PartialEq>(&mut self, label: impl AsRef<str>, value: &mut T, option: T) -> Response {
        let index = self.begin_mark(Role::Radio, label.as_ref());
        let mut response = self.state_of(index);
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            let chosen = matches!(told, Told::Click(_) | Told::Set(Value::Bool(true)));
            response.changed |= chosen && *value != option;
        }
        if response.changed {
            *value = option;
            self.scene.nodes[index].holds = Holds::Bool(true);
        } else {
            self.scene.nodes[index].holds = Holds::Bool(*value == option);
        }
        let on = self.scene.nodes[index].holds == Holds::Bool(true);
        self.end_mark(index, Look::Dot(on), label.as_ref());
        response
    }
    fn begin_mark(&mut self, role: Role, label: &str) -> usize {
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(self.theme.space.control * 0.85)],
            pad: [8., 0., 12., 0.],
            gap: [11., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        self.begin(role, label, is::NAMED | is::ACTIVE, layout, Look::Skin(Skin::Setting))
    }
    fn end_mark(&mut self, index: usize, look: Look, label: &str) {
        let size = [Length::Px(22.); 2];
        self.part(look, Layout { size, ..Layout::default() }, [22.; 2]);
        self.caption_parts(&Next::default(), label, self.theme.text.body, false, false);
        self.end(index);
    }
    fn switch(&mut self, index: usize, on: &mut bool) -> Response {
        let mut response = self.state_of(index);
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            let to = match told {
                Told::Click(_) => !*on,
                Told::Adjust(by) => by > 0,
                Told::Set(Value::Bool(to)) => to,
                _ => continue,
            };
            response.changed |= to != *on;
            *on = to;
        }
        response
    }

    /// Pages of which one is open: `match ui.tabs("pages", &mut page, &["Audio", "Video"])`. It gives back the number
    /// of the open one. The shoulder buttons of a gamepad and Control with Tab switch them too.
    pub fn tabs<S: AsRef<str>>(&mut self, name: &str, open: &mut usize, tabs: &[S]) -> usize {
        let layout = Layout { flow: Flow::Row, gap: [4., 4.], ..Layout::default() };
        let row = self.begin(Role::Tabs, name, is::NAMED | is::CONTAINER | is::TABS, layout, Look::None);
        let last = tabs.len().saturating_sub(1);
        *open = (*open).min(last);
        let id = self.own_id(row);
        while let Some(told) = self.next_told(id) {
            match told {
                Told::Adjust(by) => *open = (*open as i64 + i64::from(by)).rem_euclid(last as i64 + 1) as usize,
                Told::Set(value) => *open = option_named(&value, tabs).unwrap_or(*open),
                _ => {}
            }
        }
        let from = self.scene.options.len() as u32;
        for (i, label) in tabs.iter().enumerate() {
            let layout = Layout {
                flow: Flow::Row,
                size: [Length::Auto, Length::Px(self.theme.space.control)],
                pad: [16., 0., 16., 0.],
                gap: [8., 0.],
                align: Some(Align::Center),
                justify: Justify::Center,
                ..Layout::default()
            };
            let text = (self.theme.text.body, false, true);
            let selected = if *open == i { is::SELECTED } else { 0 };
            let label = label.as_ref();
            if self.press_widget(Role::Tab, label, selected, layout, Skin::Tab, text).clicked() {
                *open = i;
            }
            let option = self.scene.say(label);
            self.scene.options.push(option);
        }
        self.scene.nodes[row].holds = Holds::Choice { value: *open as u32, from, count: tabs.len() as u32 };
        self.end(row);
        *open
    }

    /// One of several in a small menu. Left and right change it without opening the menu.
    pub fn dropdown<S: AsRef<str>>(&mut self, label: impl AsRef<str>, chosen: &mut usize, options: &[S]) -> Response {
        let label = label.as_ref();
        let next = std::mem::take(&mut self.next);
        let index = self.begin_setting(&next, Role::Dropdown, label, is::ADJUST);
        let mut response = self.state_of(index);
        let last = options.len().saturating_sub(1);
        let before = *chosen;
        while let Some(told) = self.next_told(response.id) {
            response.note(&told);
            match told {
                Told::Click(_) if !options.is_empty() => self.open_popup(response.id, None),
                Told::Adjust(by) => *chosen = (*chosen as i64 + i64::from(by)).clamp(0, last as i64) as usize,
                Told::Set(value) => *chosen = option_named(&value, options).unwrap_or(*chosen),
                _ => {}
            }
        }
        // The menu comes first, because a choice in it shows in the field at once.
        let from = self.scene.options.len() as u32;
        for option in options {
            let option = self.scene.say(option.as_ref());
            self.scene.options.push(option);
        }
        let place = self.scene.nodes.len();
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px((self.theme.space.control - 6.).max(8.))],
            pad: [12., 0., 8., 0.],
            gap: [6., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let field = self.begin_box(label.is_empty(), layout);
        let ink = self.ink(&next, self.theme.text.body, false, false, Tone::Text);
        let text = self.scene.nodes.len();
        let grow = Layout { size: [Length::Grow(1.), Length::Auto], ..Layout::default() };
        self.part(Look::Line(0..0, Ink { tone: Tone::Text, edge: false, ..ink }), grow, [0.; 2]);
        let side = Layout { size: [Length::Px(18.); 2], ..Layout::default() };
        self.part(Look::Icon(Icon::Down, 18., Tone::Muted), side, [18.; 2]);
        self.end(field);
        debug_assert_eq!(field, place);
        if self.popup.is_some_and(|popup| popup.owner == response.id) && !self.is_disabled(index) {
            let menu = self.begin_menu(Place::Beside(field as u32), index);
            for (i, option) in options.iter().enumerate() {
                let layout = Layout {
                    flow: Flow::Row,
                    size: [Length::Auto, Length::Px(self.theme.space.control * 0.85)],
                    pad: [12., 0., 12., 0.],
                    align: Some(Align::Center),
                    ..Layout::default()
                };
                let flags = if i == *chosen { is::SELECTED | is::FIRST } else { 0 };
                let text = (self.theme.text.body, false, false);
                if self.press_widget(Role::Option, option.as_ref(), flags, layout, Skin::Item, text).clicked() {
                    *chosen = i;
                    self.popup = None;
                }
            }
            self.end(menu);
        }
        *chosen = (*chosen).min(last);
        if let Some(option) = self.scene.options.get(from as usize + *chosen).filter(|_| !options.is_empty()).cloned()
            && let Look::Line(range, _) = &mut self.scene.nodes[text].look
        {
            *range = option;
        }
        self.scene.nodes[index].holds = Holds::Choice { value: *chosen as u32, from, count: options.len() as u32 };
        self.end(index);
        response.changed = *chosen != before;
        response
    }

    /// A small menu above the page. The caller ends it.
    pub(crate) fn begin_menu(&mut self, place: Place, owner: usize) -> usize {
        let layout = Layout {
            place,
            offset: Vec2::new(0., 6.),
            pad: [6.; 4],
            gap: [2.; 2],
            scroll: [false, true],
            min: [160., 0.],
            ..Layout::default()
        };
        let mut surface = crate::build::panel_surface(&self.theme);
        surface.fill = self.theme.colors.raised;
        surface.radius = self.theme.radius.control + 4.;
        surface.kind = Kind::Popup;
        let flags = is::LAYER | is::MODAL | is::SOLID | is::CONTAINER | is::ENTERS;
        let look = Look::Surface(surface);
        // Its entries belong to the widget that opened it.
        let index = self.push(Node { role: Role::Menu, layout, look, flags, scope: owner as u32, ..Node::default() });
        let id = self.own_id(index);
        if let Some(memory) = self.memory.get(&id) {
            self.scene.nodes[index].offset = memory.offset;
        }
        index
    }

    /// A place that holds one thing or nothing, such as in an inventory. What is in it can be dragged to another
    /// slot, which then has [`dropped`](Response::dropped) with the number of this one. `icon_before` shows what
    /// belongs into it while it is empty.
    pub fn slot(&mut self, number: u64, add: impl FnOnce(&mut Ui)) -> Response {
        let side = Length::Px(64.);
        let layout = Layout { flow: Flow::Stack, size: [side; 2], align: Some(Align::Center), ..Layout::default() };
        self.next.number = Some(number);
        if self.next.name.is_none() {
            self.id(format_args!("slot-{number}"));
        }
        let flags = is::NAMED | is::ACTIVE | is::DROP | is::COMPACT | is::CONTAINER;
        let hint = self.next.icon.take();
        let index = self.begin(Role::Slot, "", flags, layout, Look::Skin(Skin::Slot));
        let id = self.own_id(index);
        add(self);
        if self.scene.nodes.len() > index + 1 {
            self.scene.nodes[index].flags |= is::DRAG;
        } else {
            if self.carry.is_some_and(|carry| carry.id == id) {
                self.carry = None;
            }
            if let Some(icon) = hint {
                let faint = Tone::Color(Color { a: 0.22, ..self.theme.colors.muted });
                let layout = Layout { place: Place::Parent(Anchor::Center), ..Layout::default() };
                self.part(Look::Icon(icon, 28., faint), layout, [28.; 2]);
            }
        }
        self.end(index);
        self.respond(index)
    }
}

/// The number of an option, from its number or its text.
pub(crate) fn option_named<S: AsRef<str>>(value: &Value, options: &[S]) -> Option<usize> {
    match value {
        Value::Number(number) => number.as_u64().map(|i| i as usize).filter(|i| *i < options.len()),
        Value::String(text) => {
            let exact = options.iter().position(|option| option.as_ref() == text);
            exact.or_else(|| options.iter().position(|option| same_name(option.as_ref(), text)))
        }
        _ => None,
    }
}
