//! What lies above the page: dialogs, menus, tips and messages.
use crate::{
    Device, Icon, Response, Tone,
    build::flat_surface,
    node::*,
    ui::{Cue, Toast, Told, Ui},
};
use agentengine_core::{Color, Vec2};

impl Ui {
    /// A dialog, as long as `open` is true. Escape and B close it, and [`close`](Self::close) does from inside.
    /// The page below cannot be used meanwhile, and gets its focus back afterwards.
    pub fn modal<R>(&mut self, title: impl AsRef<str>, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let next = std::mem::take(&mut self.next);
        if !*open {
            return None;
        }
        let title = title.as_ref();
        let cover = Layout {
            place: Place::Cover,
            align: Some(Align::Center),
            justify: Justify::Center,
            pad: self.area.inset,
            ..Layout::default()
        };
        let scrim = flat_surface(self.theme.colors.scrim, 0.);
        let flags = is::NAMED | is::LAYER | is::MODAL | is::SOLID | is::CONTAINER | is::ENTERS;
        let mut own = crate::ui::Next { name: next.name.clone(), ..Default::default() };
        if own.name.is_none() && title.is_empty() {
            own.name = Some(self.scene.say("dialog"));
        }
        let layer = self.begin_with(&own, Role::Dialog, title, flags, cover, Look::Surface(scrim));
        let id = self.own_id(layer);
        if self.scene.nodes[layer].id != self.scope && self.old.find(id).is_none() {
            self.cue(Cue::Open);
        }
        let layout = Layout {
            pad: [self.theme.space.padding + 4.; 4],
            gap: [self.theme.space.gap + 4.; 2],
            min: [340., 0.],
            max: [560., f32::INFINITY],
            ..Layout::default()
        };
        let surface = Look::Surface(crate::build::panel_surface(&self.theme));
        let own = crate::ui::Next { name: None, ..next };
        let panel = self.begin_with(&own, Role::Group, "", is::SOLID | is::CONTAINER, layout, surface);
        if !title.is_empty() {
            if self.theme.pictures.title.is_there() {
                // Over the upper edge of the panel, and a little room for what hangs down.
                let up = f64::from(self.theme.space.padding) + 20.;
                self.anchor(Anchor::Top).offset(0., -up);
                self.banner(title);
                self.space(4);
            } else {
                self.heading(title);
            }
        }
        let outer = std::mem::take(&mut self.closes);
        let result = add(self);
        self.end(panel);
        self.end(layer);
        let mut close = std::mem::replace(&mut self.closes, outer);
        while let Some(told) = self.next_told(id) {
            close |= told == Told::Close;
        }
        if close {
            *open = false;
            self.again = true;
        }
        Some(result)
    }
    /// Close the dialog or menu around this call.
    pub fn close(&mut self) {
        self.closes = true;
        self.popup = None;
    }
    /// Whether Escape or B was pressed and no dialog or menu wanted it: `if ui.button("Back").clicked() || ui.back()`.
    /// While a page asks for it, the game does not get these buttons.
    pub fn back(&mut self) -> bool {
        self.asks_back = true;
        self.next_told(0).is_some()
    }

    /// Whether this key was pressed, wherever the focus is, but not while somebody types or a menu is open. Good for the
    /// key that has opened a page and closes it too. While a page asks for it, nothing else gets it.
    pub fn pressed_key(&mut self, key: crate::Key) -> bool {
        self.asks_keys.push(key);
        let at = self.told.iter().position(|(_, told)| matches!(told, Told::Key(own) if *own == key));
        at.map(|at| self.told.remove(at)).is_some()
    }

    /// A small menu for a widget: the right button, X on a gamepad or a long press opens it. Fill it with
    /// [`menu_item`](Self::menu_item).
    pub fn context_menu(&mut self, response: &Response, add: impl FnOnce(&mut Ui)) {
        let Some(owner) = self.scene.nodes.iter().rposition(|node| node.id == response.id) else { return };
        self.scene.nodes[owner].flags |= is::MENU;
        if response.menu && !self.is_disabled(owner) {
            let at = self.pointer.filter(|_| self.device == Device::Mouse);
            self.open_popup(response.id, at.map(|at| at + Vec2::new(2., 2.)));
        }
        let Some(popup) = self.popup.filter(|popup| popup.owner == response.id) else { return };
        let place = popup.at.map_or(Place::Beside(owner as u32), Place::Point);
        let menu = self.begin_menu(place, owner);
        let outer = std::mem::take(&mut self.closes);
        add(self);
        self.end(menu);
        self.closes = outer;
    }

    /// More than a [`tip`](Self::tip): a small panel beside a widget while it is under the pointer or in the focus.
    pub fn tooltip(&mut self, response: &Response, add: impl FnOnce(&mut Ui)) {
        if self.tip_of() != Some(response.id) {
            return;
        }
        let Some(owner) = self.scene.nodes.iter().rposition(|node| node.id == response.id) else { return };
        let index = self.begin_tip(owner);
        add(self);
        self.end(index);
    }
    fn begin_tip(&mut self, owner: usize) -> usize {
        let layout = Layout {
            place: Place::Beside(owner as u32),
            offset: Vec2::new(0., 8.),
            pad: [12., 8., 12., 9.],
            gap: [4.; 2],
            max: [320., f32::INFINITY],
            ..Layout::default()
        };
        let mut surface = crate::build::panel_surface(&self.theme);
        surface.fill = Color { a: 1., ..self.theme.colors.raised };
        surface.radius = self.theme.radius.control;
        surface.shadow = 14.;
        surface.kind = Kind::Popup;
        let flags = is::LAYER | is::CONTAINER | is::ENTERS;
        let look = Look::Surface(surface);
        self.push(Node { role: Role::Tooltip, layout, look, flags, scope: owner as u32, ..Node::default() })
    }
    /// The widget that shows its explanation now.
    fn tip_of(&self) -> Option<u64> {
        if self.press.is_some() || self.carry.is_some() || self.popup.is_some() {
            return None;
        }
        let (id, since) = match self.device {
            Device::Mouse => (self.hovered?, self.hovered_since),
            _ if self.focus_visible => (self.focus?, self.focused_since),
            _ => return None,
        };
        (self.now - since >= f64::from(self.theme.motion.tooltip)).then_some(id)
    }
    pub(crate) fn describe_tip(&mut self) {
        let Some(id) = self.tip_of() else { return };
        let Some(owner) = self.scene.nodes.iter().rposition(|node| node.id == id) else { return };
        let tip = self.scene.nodes[owner].tip.clone();
        if tip.is_empty() {
            return;
        }
        let index = self.begin_tip(owner);
        self.scene.nodes[index].label = tip.clone();
        let ink = self.ink(&Default::default(), self.theme.text.caption + 1., false, false, Tone::Text);
        self.part(Look::Paragraph(tip, Ink { edge: false, ..ink }), Layout::default(), [0.; 2]);
        self.end(index);
    }

    /// A message that goes away by itself. Call it once, when something happens. `color` and `icon_before` count.
    pub fn toast(&mut self, text: impl Into<String>) {
        let next = std::mem::take(&mut self.next);
        let text = text.into();
        // The same message again only stays longer.
        self.toasts.retain(|toast| toast.text != text);
        self.toasts.push(Toast { text, tone: next.tone, icon: next.icon, since: self.now });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }
    pub(crate) fn describe_toasts(&mut self) {
        if self.toasts.is_empty() {
            return;
        }
        let layout =
            Layout { place: Place::Screen(Anchor::Top), gap: [8.; 2], align: Some(Align::Center), ..Layout::default() };
        let node = Node { role: Role::Toast, layout, flags: is::LAYER | is::CONTAINER, ..Node::default() };
        let stack = self.push(node);
        let toasts = std::mem::take(&mut self.toasts);
        for toast in &toasts {
            let layout = Layout {
                flow: Flow::Row,
                pad: [16., 10., 18., 10.],
                gap: [10., 0.],
                align: Some(Align::Center),
                max: [520., f32::INFINITY],
                ..Layout::default()
            };
            let mut surface = crate::build::panel_surface(&self.theme);
            surface.fill = Color { a: 0.97, ..self.theme.colors.raised };
            surface.radius = self.theme.radius.control + 2.;
            surface.kind = Kind::Popup;
            let next = crate::ui::Next { name: Some(self.scene.say("toast")), ..Default::default() };
            let look = Look::Surface(surface);
            let index = self.begin_with(&next, Role::Toast, &toast.text, is::ENTERS, layout, look);
            let icon = toast.icon.or(match toast.tone {
                Tone::Good => Some(Icon::Check),
                Tone::Bad | Tone::Warn => Some(Icon::Warning),
                _ => None,
            });
            if let Some(icon) = icon {
                let side = Layout { size: [Length::Px(20.); 2], ..Layout::default() };
                self.part(Look::Icon(icon, 20., toast.tone), side, [20.; 2]);
            }
            let ink = self.ink(&Default::default(), self.theme.text.body, false, false, Tone::Text);
            let range = self.scene.say(&toast.text);
            self.part(Look::Paragraph(range, Ink { edge: false, ..ink }), Layout::default(), [0.; 2]);
            self.end(index);
        }
        self.toasts = toasts;
        self.end(stack);
    }
}
