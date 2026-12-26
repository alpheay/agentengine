//! What input means. It is looked up in the picture that the player saw when they acted, so nothing has to be
//! guessed about the frame that comes, and the answer whether the interface used it is there at once.
use crate::{
    edit::{Op, Step},
    input::{Binding, Button, Device, Dir, Event, Key, Mods, Pad},
    node::{Look, Node, Role, is},
    ui::{Carry, Cue, Grab, Held, Popup, Press, Queued, Source, Told, Ui},
};
use agentengine_core::{Rect2, Vec2};

/// Seconds until a held direction repeats, and between repeats.
const REPEAT_AFTER: f64 = 0.38;
const REPEAT_EVERY: f64 = 0.075;
const DOUBLE_CLICK: f64 = 0.35;
const LONG_PRESS: f64 = 0.5;
/// How far the pointer moves before a press becomes a drag.
const DRAG_FROM: f64 = 5.;
/// Pixels for a line of the wheel.
const LINE: f32 = 56.;
/// Width of the place where a scroll bar can be grabbed.
pub(crate) const BAR: f32 = 12.;

/// Who has used an event, see [`Ui::taker`].
#[derive(Clone, Debug, PartialEq)]
pub struct Taker {
    /// Of the widget, as in the [`Tree`](crate::Tree).
    pub path: String,
    pub why: Why,
}

/// Why the interface uses an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The pointer is on it.
    Pointer,
    /// The pointer is on it, and it is disabled: nothing comes of it.
    Disabled,
    /// It is a panel, and the pointer does not reach what is behind.
    Covers,
    /// It is an open dialog, which takes everything.
    Page,
    /// It has the focus, or can get it.
    Focus,
    /// It is a text field with the focus.
    Writes,
    /// It waits for a key to bind.
    Listens,
    /// The program has asked for this key while it described the page.
    Asks,
    /// Its menu is open, and a click beside that closes it.
    Popup,
    /// It is dragged.
    Carried,
}

impl Ui {
    /// Take one event. `true` if the interface used it: then the game must not.
    ///
    /// A press and its release always go to the same side.
    pub fn input(&mut self, mut event: Event) -> bool {
        // Shift is a modifier, not another key.
        if let Event::Key { key: Key::Char(c), .. } = &mut event {
            *c = c.to_lowercase().next().unwrap_or(*c);
        }
        let source = match &event {
            Event::Button { button, down } => Some((Source::Button(*button), *down)),
            Event::Key { key, down, .. } => Some((Source::Key(*key), *down)),
            Event::Pad { button, down } => Some((Source::Pad(*button), *down)),
            _ => None,
        };
        // A key that was down before a menu opened repeats for the game, or that would miss its release.
        let repeats = matches!(event, Event::Key { repeat: true, down: true, .. });
        if repeats && !source.is_some_and(|(source, _)| self.owned.contains(&source)) {
            return false;
        }
        let used = match source {
            Some((source, false)) => {
                let owned = self.owned.contains(&source);
                self.owned.retain(|other| *other != source);
                owned
            }
            _ => repeats || self.takes(&event).is_some(),
        };
        if let (true, Some((source, true))) = (used, source)
            && !self.owned.contains(&source)
        {
            self.owned.push(source);
        }
        if event == Event::Blur {
            self.owned.clear();
        }
        if self.turning() || !self.queue.is_empty() {
            self.queue.push_back(Queued::Event(event));
        } else {
            self.route(&event);
        }
        used
    }

    /// Whether the pointer is over a widget or a panel, so that the game should ignore it.
    pub fn wants_pointer(&self) -> bool {
        self.press.is_some_and(|p| matches!(p.source, Source::Button(_)))
            || self.carry.is_some_and(|c| c.pointer)
            || self.pointer.is_some_and(|at| self.over(at).is_some())
    }
    /// Whether keys go to a menu or a text field.
    pub fn wants_keys(&self) -> bool {
        self.listens.is_some() || self.scope_is_modal() || self.scope_nodes().any(|i| self.scene.nodes[i].takes_focus())
    }

    /// Who uses an event that the player begins something with, and why. Ask before [`input`](Self::input) gets it. `None`
    /// if it is for the game.
    pub fn taker(&self, event: &Event) -> Option<Taker> {
        self.takes(event).map(|(i, why)| Taker { path: self.path_of(i), why })
    }
    /// The widget closest to the pointer, with how many pixels lie between them: for a click that has hit nothing.
    pub fn nearest(&self) -> Option<(String, f32)> {
        let at = self.pointer?;
        let nodes = self.scope_nodes().filter(|i| self.scene.nodes[*i].is(is::ACTIVE));
        let far = |i: usize| {
            let seen = self.scene.nodes[i].visible();
            let close = Vec2::new(
                at.x.clamp(seen.position.x, seen.end().x.max(seen.position.x)),
                at.y.clamp(seen.position.y, seen.end().y.max(seen.position.y)),
            );
            seen.has_area().then(|| (i, (at - close).length() as f32 * self.area.scale))
        };
        let (i, far) = nodes.filter_map(far).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((self.path_of(i), far))
    }

    fn takes(&self, event: &Event) -> Option<(usize, Why)> {
        let find = |id: u64| self.scene.find(id).unwrap_or(0);
        let listens = self.listens.map(|id| (find(id), Why::Listens));
        let modal = || listens.or_else(|| self.scope_is_modal().then(|| (self.scope_node(), Why::Page)));
        let menu = || {
            let first = self.scope_nodes().find(|i| self.scene.nodes[*i].takes_focus())?;
            Some((self.focus.and_then(|id| self.scene.find(id)).unwrap_or(first), Why::Focus))
        };
        let edits = || self.edited().map(|i| (i, Why::Writes));
        let asks = |asked: bool| asked.then(|| (self.scope_node(), Why::Asks));
        let carries = || self.carry.map(|carry| (find(carry.id), Why::Carried));
        let focus = |found: Option<usize>| found.map(|i| (i, Why::Focus));
        match event {
            Event::Pointer(at) => {
                let at = *at / f64::from(self.area.scale);
                let press = self.press.filter(|p| matches!(p.source, Source::Button(_)));
                press.map(|press| (find(press.id), Why::Pointer)).or_else(|| self.over(at))
            }
            Event::Button { down: true, .. } => {
                let popup = || self.popup.map(|popup| (find(popup.owner), Why::Popup));
                listens.or_else(|| self.pointer.and_then(|at| self.over(at))).or_else(popup)
            }
            Event::Wheel(_) => self.pointer.and_then(|at| self.hit_by_wheel(at)).map(|i| (i, Why::Pointer)),
            Event::Key { key, down: true, mods, .. } => {
                let writes = match key {
                    Key::Backspace | Key::Delete | Key::Home | Key::End => edits(),
                    Key::Char(_) => {
                        let plain = !mods.command || matches!(key, Key::Char('a' | 'c' | 'v' | 'x' | 'y' | 'z'));
                        edits().filter(|_| plain)
                    }
                    _ => None,
                };
                let asked = || asks(self.edited().is_none() && self.asks_keys.contains(key));
                listens.or(writes).or_else(modal).or_else(asked).or_else(|| match key {
                    Key::Escape => asks(self.asks_back).or_else(carries),
                    Key::Up | Key::Down | Key::Left | Key::Right | Key::Tab | Key::Enter | Key::Space => menu(),
                    Key::Backspace | Key::Delete => {
                        focus(self.focused_binding()).or_else(|| focus(self.focused_list()))
                    }
                    Key::Home | Key::End => focus(self.focused_list()),
                    Key::PageUp | Key::PageDown => focus(self.focused_scroll()),
                    _ => None,
                })
            }
            Event::Text(_) | Event::Compose(_) | Event::Paste(_) => edits().or_else(modal),
            Event::Pad { button, down: true } => match button {
                // The button that opened a menu should be able to close it.
                Pad::Start | Pad::Select => listens,
                _ => modal().or_else(|| match button {
                    Pad::A | Pad::Up | Pad::Down | Pad::Left | Pad::Right => menu(),
                    Pad::B => asks(self.asks_back).or_else(carries),
                    Pad::X => focus(self.focused(is::MENU).or(self.focused_binding())),
                    Pad::LeftShoulder | Pad::RightShoulder => focus(self.tabs_around()),
                    _ => None,
                }),
            },
            // The game hears that it is at rest, since it may have been moved before a menu opened.
            Event::Stick(stick) if stick.length() > 0.3 => modal().or_else(menu),
            Event::RightStick(stick) if stick.length() > 0.2 => focus(self.focused_scroll()),
            _ => None,
        }
    }

    /// The topmost node at a point that the pointer cannot pass through.
    pub(crate) fn hit(&self, at: Vec2) -> Option<usize> {
        self.topmost(at, |node| node.is(is::SOLID | is::ACTIVE))
    }
    /// The same for the wheel, which also turns a list without a panel behind it.
    pub(crate) fn hit_by_wheel(&self, at: Vec2) -> Option<usize> {
        self.topmost(at, |node| node.is(is::SOLID | is::ACTIVE) || node.scrolls(0) || node.scrolls(1))
    }
    fn over(&self, at: Vec2) -> Option<(usize, Why)> {
        let why = |i: usize| match self.scene.nodes[i].flags {
            flags if flags & is::ACTIVE == 0 => Why::Covers,
            flags if flags & is::DISABLED != 0 => Why::Disabled,
            _ => Why::Pointer,
        };
        self.hit(at).map(|i| (i, why(i))).or_else(|| self.bar_at(at).map(|(i, _)| (i, Why::Pointer)))
    }
    fn topmost(&self, at: Vec2, takes: impl Fn(&Node) -> bool) -> Option<usize> {
        self.scene.order.iter().rev().map(|i| *i as usize).find(|i| {
            let node = &self.scene.nodes[*i];
            takes(node) && node.rect().has_point(at) && node.clip.has_point(at)
        })
    }
    fn focused(&self, flag: u32) -> Option<usize> {
        let i = self.scene.find(self.focus?)?;
        (self.scene.nodes[i].is(flag) && !self.scene.nodes[i].is(is::DISABLED)).then_some(i)
    }
    /// The text field that gets what is typed.
    pub(crate) fn edited(&self) -> Option<usize> {
        self.focused(is::EDIT)
    }
    fn focused_list(&self) -> Option<usize> {
        self.scene.find(self.focus?).and_then(|i| self.scene.around(i, is::ROW))
    }
    /// What the right stick and the page keys scroll.
    fn focused_scroll(&self) -> Option<usize> {
        let scrolls = |i: &usize| self.scene.nodes[*i].scrolls(1);
        let around = |mut i: usize| loop {
            if scrolls(&i) {
                return Some(i);
            }
            if i == 0 {
                return None;
            }
            i = self.scene.nodes[i].parent as usize;
        };
        self.focus.and_then(|id| self.scene.find(id)).and_then(around).or_else(|| self.scope_nodes().find(scrolls))
    }
    fn tabs_around(&self) -> Option<usize> {
        self.scope_nodes().find(|i| {
            let node = &self.scene.nodes[*i];
            node.is(is::TABS) && !node.is(is::DISABLED | is::PASSIVE)
        })
    }

    pub(crate) fn route(&mut self, event: &Event) {
        match event {
            Event::Pointer(at) => {
                let at = *at / f64::from(self.area.scale);
                if self.pointer.is_none_or(|before| (at - before).length() > 0.5) {
                    self.use_device(Device::Mouse);
                }
                self.pointer = Some(at);
                self.drag_to(at);
            }
            Event::PointerLeft => self.pointer = None,
            Event::Button { button, down } => self.press_button(*button, *down),
            Event::Wheel(lines) => {
                let Some(at) = self.pointer else { return };
                self.wheel(at, *lines);
            }
            Event::Key { key, down, repeat, mods } => self.key(*key, *down, *repeat, *mods),
            // The space that activated a button also arrives as text. The field that it opened must not get it.
            Event::Text(text) if text == " " && std::mem::take(&mut self.space_used) => {}
            Event::Text(text) => {
                if let Some(i) = self.edited() {
                    self.tell(self.scene.nodes[i].id, Told::Edit(Op::Insert(text.clone())));
                }
            }
            Event::Compose(text) => {
                if let Some(i) = self.edited() {
                    self.tell(self.scene.nodes[i].id, Told::Edit(Op::Compose(text.clone())));
                }
            }
            Event::Paste(text) => {
                if let Some(i) = self.edited() {
                    self.tell(self.scene.nodes[i].id, Told::Edit(Op::Insert(text.clone())));
                }
            }
            Event::Pad { button, down } => self.pad(*button, *down),
            Event::Stick(stick) => {
                self.stick_at = *stick;
                let dir = Dir::of_stick(*stick, self.stick.is_some());
                if self.stick == dir {
                    return;
                }
                self.stick = dir;
                self.let_go(Source::Stick);
                if let Some(dir) = dir {
                    self.use_device(Device::Gamepad);
                    self.hold_dir(dir, Source::Stick);
                    self.steer(dir, false);
                }
            }
            Event::RightStick(stick) => {
                self.right_stick = if stick.length() > 0.2 { *stick } else { Vec2::ZERO };
                if self.right_stick != Vec2::ZERO {
                    self.use_device(Device::Gamepad);
                }
            }
            Event::Blur => {
                self.press = None;
                self.held = None;
                self.stick = None;
                self.stick_at = Vec2::ZERO;
                self.right_stick = Vec2::ZERO;
                self.carry = self.carry.filter(|carry| !carry.pointer);
            }
        }
    }

    /// The player has taken this into the hands, and nothing here was meant with it: a key that only the game knows. A
    /// mouse that has moved since stays what is used.
    pub fn holds(&mut self, device: Device) {
        if (self.device == Device::Gamepad) != (device == Device::Gamepad) {
            self.use_device(device);
        }
    }

    fn use_device(&mut self, device: Device) {
        if device == Device::Mouse {
            self.focus_known &= self.device == Device::Mouse && !self.focus_visible;
            self.focus_visible = false;
        }
        self.device = device;
    }

    // The pointer.

    fn press_button(&mut self, button: Button, down: bool) {
        if let (Some(id), true) = (self.listens, down) {
            self.tell(id, Told::Bind(Binding::Mouse(button)));
            self.listens = None;
            return;
        }
        let Some(at) = self.pointer else {
            // Released outside of the window.
            if !down {
                self.press = self.press.filter(|press| press.source != Source::Button(button));
                self.carry = self.carry.filter(|carry| !carry.pointer);
            }
            return;
        };
        if down {
            self.device = Device::Mouse;
            // Who uses it knows what it is: no tip until the pointer comes back.
            self.hovered_since = f64::INFINITY;
        }
        match (button, down) {
            (Button::Left, true) => self.press_at(at),
            (Button::Left, false) => self.release_at(at),
            (Button::Right, true) => {
                if self.close_popup_outside(at) {
                    return;
                }
                if let Some(i) = self.hit(at)
                    && self.scene.nodes[i].flags & (is::ACTIVE | is::DISABLED) == is::ACTIVE
                {
                    self.set_focus(i, false);
                    self.tell(self.scene.nodes[i].id, Told::Menu);
                }
            }
            _ => {}
        }
    }

    /// A press beside an open menu closes it, and does nothing else.
    fn close_popup_outside(&mut self, at: Vec2) -> bool {
        let Some(popup) = self.popup else { return false };
        let inside = |i: usize| {
            let top = self.scene.around(i, is::LAYER).is_some_and(|layer| self.scene.nodes[layer].role == Role::Menu);
            top || self.scene.nodes[i].id == popup.owner
        };
        if self.hit(at).is_some_and(inside) {
            return false;
        }
        self.close_popup();
        true
    }
    pub(crate) fn close_popup(&mut self) {
        self.popup = None;
        self.again = true;
        self.cue(Cue::Close);
    }
    pub(crate) fn open_popup(&mut self, owner: u64, at: Option<Vec2>) {
        self.popup = Some(Popup { owner, at });
        self.cue(Cue::Open);
    }

    fn press_at(&mut self, at: Vec2) {
        if self.close_popup_outside(at) {
            return;
        }
        let press = |id, grab| Press {
            id,
            source: Source::Button(Button::Left),
            grab,
            from: at,
            since: self.now,
            spent: false,
        };
        if let Some((i, bar)) = self.bar_at(at) {
            // Beside the bar: it jumps there first.
            let held = if bar.has_point(at) { at.y - bar.position.y } else { bar.size.y * 0.5 };
            self.press = Some(press(self.scene.nodes[i].id, Grab::Bar(i, held)));
            self.drag_to(at);
            return;
        }
        let Some(i) = self.hit(at) else { return };
        let node = &self.scene.nodes[i];
        if !node.is(is::ACTIVE) {
            return;
        }
        if node.is(is::DISABLED) {
            self.cue(Cue::Refuse);
            return;
        }
        let (id, flags) = (node.id, node.flags);
        let grab = if flags & is::EDIT != 0 {
            Grab::Text
        } else if flags & is::SLIDE != 0 {
            Grab::Slide
        } else {
            Grab::Widget
        };
        self.press = Some(press(id, grab));
        if !node.is(is::PASSIVE) {
            self.set_focus(i, false);
        }
        match grab {
            Grab::Slide => self.slide(id, at),
            Grab::Text => {
                let count = self.count_click(id, at);
                if let Some(byte) = self.byte_at(i, at) {
                    let op = if count == 2 { Op::Word(byte) } else { Op::Point(byte, false) };
                    self.tell(id, Told::Edit(if count > 2 { Op::All } else { op }));
                }
            }
            _ => {}
        }
    }

    fn count_click(&mut self, id: u64, at: Vec2) -> u8 {
        let count = match self.last_click {
            Some((last, time, place, count))
                if last == id && self.now - time <= DOUBLE_CLICK && (at - place).length() < 8. =>
            {
                count.saturating_add(1)
            }
            _ => 1,
        };
        self.last_click = Some((id, self.now, at, count));
        count
    }

    fn release_at(&mut self, at: Vec2) {
        let press = self.press.take_if(|press| press.source == Source::Button(Button::Left));
        if let Some(carry) = self.carry.take_if(|carry| carry.pointer) {
            // What is dragged lies under the pointer, but does not take part.
            let target = self.hit(at).filter(|i| self.scene.nodes[*i].flags & (is::DROP | is::DISABLED) == is::DROP);
            match target.map(|i| self.scene.nodes[i].id) {
                Some(id) if id != carry.id => self.tell(id, Told::Drop(carry.number)),
                _ => self.cue(Cue::Refuse),
            }
            return;
        }
        let Some(press) = press else { return };
        let hit = self.hit(at).filter(|i| self.scene.nodes[*i].id == press.id);
        let Some(i) = hit.filter(|_| press.grab == Grab::Widget && !press.spent) else { return };
        if self.scene.nodes[i].hold == 0. {
            let count = self.count_click(press.id, at);
            self.click(i, count);
        }
    }

    /// A click, from any device.
    fn click(&mut self, i: usize, count: u8) {
        let node = &self.scene.nodes[i];
        let id = node.id;
        if node.role == Role::Radial {
            let Some(sector) = self.pointer.and_then(|at| crate::widgets::sector_at(node, at)) else { return };
            self.tell(id, Told::Sector(sector));
            return;
        }
        self.tell(id, Told::Click(count));
    }

    fn drag_to(&mut self, at: Vec2) {
        let Some(press) = self.press.filter(|p| p.source == Source::Button(Button::Left)) else { return };
        let Some(i) = self.scene.find(press.id) else { return };
        match press.grab {
            Grab::Slide => self.slide(press.id, at),
            Grab::Text => {
                if (at - press.from).length() > 2.
                    && let Some(byte) = self.byte_at(i, at)
                {
                    self.tell(press.id, Told::Edit(Op::Point(byte, true)));
                }
            }
            Grab::Bar(_, held) => {
                let node = &self.scene.nodes[i];
                let (track, bar) = bar_of(node);
                let free = (track.size.y - bar.size.y).max(1.);
                let part = ((at.y - held - track.position.y) / free).clamp(0., 1.);
                let offset = part * (node.content[1] - node.size[1]).max(0.);
                let memory = self.recall(press.id);
                (memory.offset[1], memory.target[1]) = (offset, offset);
                self.again = true;
            }
            Grab::Widget => {
                let node = &self.scene.nodes[i];
                if node.is(is::DRAG) && self.carry.is_none() && (at - press.from).length() > DRAG_FROM {
                    self.carry = Some(Carry { id: press.id, number: node.number, pointer: true });
                    if let Some(press) = &mut self.press {
                        press.spent = true;
                    }
                }
            }
        }
    }

    fn slide(&mut self, id: u64, at: Vec2) {
        let Some(i) = self.scene.find(id) else { return };
        if matches!(self.scene.nodes[i].look, Look::Canvas(_)) {
            let rect = self.scene.nodes[i].rect();
            let at = at - rect.position;
            return self.tell(id, Told::Place([at.x / rect.size.x.max(1.), at.y / rect.size.y.max(1.)]));
        }
        let track = self.scene.below(i).find(|k| matches!(self.scene.nodes[*k].look, Look::Track { .. }));
        let Some(track) = track.map(|k| self.scene.nodes[k].rect()) else { return };
        // The knob is as wide as this, and its middle is what counts.
        let inset = crate::paint::KNOB;
        let part = (at.x - track.position.x - inset) / (track.size.x - inset * 2.).max(1.);
        self.tell(id, Told::Slide(part.clamp(0., 1.)));
    }

    /// The node with the text of a field.
    pub(crate) fn edit_part(&self, i: usize) -> Option<usize> {
        self.scene.below(i).find(|k| matches!(self.scene.nodes[*k].look, Look::Edit { .. }))
    }
    /// Where the text of a field starts if it is not scrolled.
    pub(crate) fn edit_origin(&self, part: usize) -> Vec2 {
        let node = &self.scene.nodes[part];
        node.rect().position + Vec2::new(node.layout.pad[0], node.layout.pad[1])
    }
    fn byte_at(&self, i: usize, at: Vec2) -> Option<usize> {
        let part = self.edit_part(i)?;
        let edit = self.memory.get(&self.scene.nodes[i].id)?.edit.as_ref()?;
        Some(edit.at(at - self.edit_origin(part) + edit.scroll))
    }

    fn bar_at(&self, at: Vec2) -> Option<(usize, Rect2)> {
        let hit = self.hit_by_wheel(at)?;
        // The innermost scroll area at the point, if nothing lies over it.
        let found = self.scene.order.iter().rev().map(|i| *i as usize).find(|i| {
            let node = &self.scene.nodes[*i];
            node.scrolls(1) && node.visible().has_point(at)
        })?;
        let node = &self.scene.nodes[found];
        let (_, bar) = bar_of(node);
        let on_bar = at.x >= node.rect().end().x - BAR;
        let inside = |mut i: usize| loop {
            if i == found {
                return true;
            }
            if i == 0 {
                return false;
            }
            i = self.scene.nodes[i].parent as usize;
        };
        (on_bar && inside(hit)).then_some((found, bar))
    }

    fn wheel(&mut self, at: Vec2, lines: Vec2) {
        let Some(mut i) = self.hit_by_wheel(at) else { return };
        // The innermost area that can still move in this direction.
        loop {
            let node = &self.scene.nodes[i];
            let (id, parent, last) = (node.id, node.parent as usize, i == 0 || node.is(is::LAYER));
            let (scrolls, content, size) = ([node.scrolls(0), node.scrolls(1)], node.content, node.size);
            for axis in 0..2 {
                let most = content[axis] - size[axis];
                if !scrolls[axis] || lines[axis] == 0. {
                    continue;
                }
                let memory = self.recall(id);
                let target = (memory.target[axis] - lines[axis] * LINE).clamp(0., most);
                if (target - memory.target[axis]).abs() > 0.01 {
                    memory.target[axis] = target;
                    return;
                }
            }
            if last {
                return;
            }
            i = parent;
        }
    }

    // Keys and gamepad.

    fn key(&mut self, key: Key, down: bool, repeat: bool, mods: Mods) {
        if !down {
            self.let_go(Source::Key(key));
            return;
        }
        self.space_used = false;
        if let Some(id) = self.listens {
            if !repeat {
                self.listens = None;
                self.again = true;
                if key != Key::Escape {
                    self.tell(id, Told::Bind(Binding::Key(key)));
                }
            }
            return;
        }
        let editing = self.edited();
        if let Some(i) = editing
            && let Some(op) = edit_key(key, mods, self.scene.nodes[i].is(is::MULTILINE))
        {
            let id = self.scene.nodes[i].id;
            let leaves = match op {
                Op::Move(step @ (Step::Up | Step::Down), false) => {
                    let edit = self.memory.get(&id).and_then(|m| m.edit.as_ref());
                    !edit.is_some_and(|edit| edit.has_row(step == Step::Down))
                }
                _ => false,
            };
            if !leaves {
                self.device = Device::Keyboard;
                self.focus_visible = true;
                self.tell(id, Told::Edit(op));
                return;
            }
        }
        // Text repeats as the system does it. Everything else repeats at the pace of `hold`.
        if repeat {
            return;
        }
        if editing.is_none() && self.popup.is_none() && self.asks_keys.contains(&key) {
            // To no widget: 0 is `back`, 1 the page.
            return self.tell(2, Told::Key(key));
        }
        if let Some(dir) = Dir::of_key(key) {
            self.use_device(Device::Keyboard);
            self.hold_dir(dir, Source::Key(key));
            return self.steer(dir, false);
        }
        match key {
            Key::Tab => {
                self.use_device(Device::Keyboard);
                if mods.command { self.turn_tab(!mods.shift) } else { self.tab(!mods.shift) }
            }
            Key::Enter if editing.is_some() => {
                if let Some(i) = editing {
                    self.tell(self.scene.nodes[i].id, Told::Submit);
                }
            }
            Key::Enter => self.accept(Source::Key(key), Device::Keyboard),
            Key::Space if editing.is_none() => {
                self.space_used = true;
                self.accept(Source::Key(key), Device::Keyboard);
            }
            Key::Escape => self.go_back(),
            Key::PageUp | Key::PageDown => self.page(key == Key::PageDown),
            Key::Home | Key::End => self.far_row(key == Key::End),
            Key::Backspace | Key::Delete => {
                if let Some(i) = self.focused_binding() {
                    self.tell(self.scene.nodes[i].id, Told::Bind(Binding::None));
                }
            }
            _ => {}
        }
    }
    /// The field for a key that has the focus.
    fn focused_binding(&self) -> Option<usize> {
        self.focused(is::ACTIVE).filter(|i| self.scene.nodes[*i].role == Role::Binding)
    }

    fn pad(&mut self, button: Pad, down: bool) {
        if !down {
            self.let_go(Source::Pad(button));
            return;
        }
        if let Some(id) = self.listens {
            self.listens = None;
            self.tell(id, Told::Bind(Binding::Pad(button)));
            return;
        }
        if let Some(dir) = Dir::of_pad(button) {
            self.use_device(Device::Gamepad);
            self.hold_dir(dir, Source::Pad(button));
            return self.steer(dir, false);
        }
        match button {
            Pad::A => self.accept(Source::Pad(button), Device::Gamepad),
            Pad::B => {
                self.use_device(Device::Gamepad);
                self.go_back();
            }
            Pad::X => {
                if let Some(i) = self.focused(is::MENU).or(self.focused_binding()) {
                    self.use_device(Device::Gamepad);
                    self.tell(self.scene.nodes[i].id, Told::Menu);
                }
            }
            Pad::LeftShoulder | Pad::RightShoulder => {
                self.use_device(Device::Gamepad);
                self.turn_tab(button == Pad::RightShoulder);
            }
            _ => {}
        }
    }

    fn turn_tab(&mut self, forward: bool) {
        if let Some(i) = self.tabs_around() {
            self.tell(self.scene.nodes[i].id, Told::Adjust(if forward { 1 } else { -1 }));
        }
    }

    fn hold_dir(&mut self, dir: Dir, source: Source) {
        self.held = Some(Held { dir, source, next: self.now + REPEAT_AFTER });
    }
    fn let_go(&mut self, source: Source) {
        self.held = self.held.filter(|held| held.source != source);
        self.press = self.press.filter(|press| press.source != source);
    }

    fn accept(&mut self, source: Source, device: Device) {
        self.use_device(device);
        let Some(i) = self.focus.and_then(|id| self.scene.find(id)) else { return };
        if !self.show_focus() {
            return;
        }
        let node = &self.scene.nodes[i];
        let id = node.id;
        if node.is(is::DISABLED) {
            return self.cue(Cue::Refuse);
        }
        if let Some(carry) = self.carry {
            self.carry = None;
            if id == carry.id {
                // Twice on the same thing is what two clicks are.
                self.tell(id, Told::Click(2));
            } else if node.is(is::DROP) {
                self.tell(id, Told::Drop(carry.number));
            }
            return;
        }
        self.press = Some(Press { id, source, grab: Grab::Widget, from: Vec2::ZERO, since: self.now, spent: false });
        self.focused_since = f64::INFINITY;
        if node.is(is::DRAG) {
            self.carry = Some(Carry { id, number: node.number, pointer: false });
            self.cue(Cue::Click);
        } else if node.hold == 0. {
            // The middle of a radial menu is not a choice, so keys take what is chosen.
            match (&node.look, node.role) {
                (Look::Radial { chosen: Some(chosen), .. }, Role::Radial) => {
                    let chosen = *chosen;
                    self.tell(id, Told::Sector(chosen));
                }
                _ => self.tell(id, Told::Click(1)),
            }
        }
    }

    /// Escape or B: out of what was opened last.
    fn go_back(&mut self) {
        if self.carry.take().is_some() {
            self.cue(Cue::Close);
        } else if self.popup.is_some() {
            self.close_popup();
        } else if self.scope_is_modal() {
            self.tell(self.scope, Told::Close);
        } else if self.asks_back {
            self.tell(0, Told::Close);
        }
    }

    // Time.

    /// What happens without input: repeats, long presses, scrolling.
    pub(crate) fn pass_time(&mut self) {
        // After a long pause only the last few count.
        for _ in 0..4 {
            let Some(held) = self.held.as_mut().filter(|held| held.next <= self.now) else { break };
            let dir = held.dir;
            held.next = (held.next + REPEAT_EVERY).max(self.now - 3. * REPEAT_EVERY);
            if self.turning() || !self.queue.is_empty() {
                self.queue.push_back(Queued::Repeat(dir));
            } else {
                self.steer(dir, true);
            }
        }
        if let Some(press) = self.press.filter(|press| !press.spent)
            && let Some(i) = self.scene.find(press.id)
        {
            let node = &self.scene.nodes[i];
            let (hold, has_menu) = (f64::from(node.hold), node.is(is::MENU));
            let long = if hold > 0. { hold } else { LONG_PRESS };
            let still =
                !matches!(press.source, Source::Button(_)) || self.pointer.and_then(|at| self.hit(at)) == Some(i);
            if press.grab == Grab::Widget && self.now - press.since >= long && still {
                if let Some(press) = &mut self.press {
                    press.spent = true;
                }
                if hold > 0. {
                    self.tell(press.id, Told::Click(1));
                } else {
                    self.tell(press.id, Told::Long);
                    if has_menu {
                        self.tell(press.id, Told::Menu);
                    }
                }
            }
        }
        if self.right_stick != Vec2::ZERO
            && let Some(i) = self.focused_scroll()
        {
            let node = &self.scene.nodes[i];
            let (id, most) = (node.id, node.content[1] - node.size[1]);
            let by = self.right_stick.y * 1400. * self.step;
            let memory = self.recall(id);
            memory.target[1] = (memory.target[1] + by).clamp(0., most.max(0.));
        }
        // Offsets run to their target, three quarters of the way in every 60 ms.
        let part =
            if self.theme.motion.change > 0. { 1. - agentengine_core::math::real::expf(-self.step * 23.) } else { 1. };
        for i in 0..self.scene.nodes.len() {
            let node = &self.scene.nodes[i];
            if node.layout.scroll[0] || node.layout.scroll[1] {
                let id = node.id;
                let memory = self.memory.entry(id).or_default();
                for axis in 0..2 {
                    let way = memory.target[axis] - memory.offset[axis];
                    memory.offset[axis] =
                        if way.abs() < 0.5 { memory.target[axis] } else { memory.offset[axis] + way * part };
                }
            }
        }
    }
}

/// The track of a scroll bar and the bar itself.
pub(crate) fn bar_of(node: &Node) -> (Rect2, Rect2) {
    let rect = node.rect();
    let track = Rect2 {
        position: Vec2::new(rect.end().x - 7., rect.position.y + 2.),
        size: Vec2::new(5., (rect.size.y - 4.).max(1.)),
    };
    let most = (node.content[1] - node.size[1]).max(0.001);
    let length = (track.size.y * node.size[1] / node.content[1].max(1.)).max(28.).min(track.size.y);
    let at = (track.size.y - length) * (node.offset[1] / most).clamp(0., 1.);
    let bar = Rect2 { position: track.position + Vec2::new(0., at), size: Vec2::new(track.size.x, length) };
    (track, bar)
}

/// What a key does in a text. `None` for keys that are not for editing.
fn edit_key(key: Key, mods: Mods, multiline: bool) -> Option<Op> {
    let select = mods.shift;
    let mac = cfg!(target_os = "macos");
    // Words: Option on a Mac, Control elsewhere.
    let word = mods.alt || (mods.command && !mac);
    let line = mods.command && mac;
    Some(match key {
        Key::Left if word => Op::Move(Step::WordLeft, select),
        Key::Right if word => Op::Move(Step::WordRight, select),
        Key::Left if line => Op::Move(Step::LineStart, select),
        Key::Right if line => Op::Move(Step::LineEnd, select),
        Key::Left => Op::Move(Step::Left, select),
        Key::Right => Op::Move(Step::Right, select),
        Key::Up if multiline => Op::Move(if line { Step::Top } else { Step::Up }, select),
        Key::Down if multiline => Op::Move(if line { Step::Bottom } else { Step::Down }, select),
        Key::Home => Op::Move(if mods.command { Step::Top } else { Step::LineStart }, select),
        Key::End => Op::Move(if mods.command { Step::Bottom } else { Step::LineEnd }, select),
        Key::Backspace if line => Op::Remove(Step::LineStart),
        Key::Backspace => Op::Remove(if word { Step::WordLeft } else { Step::Left }),
        Key::Delete => Op::Remove(if word { Step::WordRight } else { Step::Right }),
        Key::Enter if multiline && !mods.command => Op::Insert("\n".into()),
        Key::Char('a') if mods.command => Op::All,
        Key::Char('c') if mods.command => Op::Copy,
        Key::Char('x') if mods.command => Op::Cut,
        Key::Char('z') if mods.command => {
            if mods.shift {
                Op::Redo
            } else {
                Op::Undo
            }
        }
        Key::Char('y') if mods.command => Op::Redo,
        _ => return None,
    })
}
