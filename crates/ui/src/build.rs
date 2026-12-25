//! What can be asked for the next widget, and the containers.
use crate::{Icon, Tone, node::*, theme::Theme, ui::Ui};
use agentengine_core::{Color, Vec2};
use std::fmt::{Display, Write};

/// A length that is no number counts as none, so that one wrong value does not move the whole page.
pub(crate) fn plain(pixels: impl Into<f64>) -> f32 {
    let pixels = pixels.into();
    if pixels.is_finite() { pixels as f32 } else { 0. }
}

/// Ask for something before a widget: `ui.width(200).primary().button("Play")`. It counts for the next widget only.
impl Ui {
    /// The name in the path, instead of the label. State such as the focus is kept by it, so give one to a widget
    /// whose label changes or occurs twice.
    pub fn id(&mut self, name: impl Display) -> &mut Self {
        let start = self.scene.text.len() as u32;
        let mut raw = String::new();
        let _ = write!(raw, "{name}");
        crate::text::slug(&mut self.scene.text, &raw);
        self.next.name = Some(start..self.scene.text.len() as u32);
        self
    }
    /// Whatever is usual for the widget: a [`modal`](Self::modal) is 340 to 560 wide only as long as nobody says more.
    pub fn width(&mut self, width: impl Into<Length>) -> &mut Self {
        self.next.size[0] = Some(width.into());
        self
    }
    pub fn height(&mut self, height: impl Into<Length>) -> &mut Self {
        self.next.size[1] = Some(height.into());
        self
    }
    /// A share of the room that is left along the row or column, by weight.
    pub fn grow(&mut self, weight: impl Into<f64>) -> &mut Self {
        let along = usize::from(self.scene.nodes[self.parent()].layout.flow != Flow::Row);
        self.next.size[along] = Some(Length::Grow(plain(weight).max(0.)));
        self
    }
    /// All the room there is.
    pub fn fill(&mut self) -> &mut Self {
        self.next.size = [Some(Length::Grow(1.)); 2];
        self
    }
    /// A field or a choice without a label is as wide as its text then, and at least this.
    pub fn min_width(&mut self, width: impl Into<f64>) -> &mut Self {
        self.next.min[0] = Some(plain(width));
        self
    }
    pub fn max_width(&mut self, width: impl Into<f64>) -> &mut Self {
        self.next.max[0] = Some(plain(width));
        self
    }
    pub fn min_height(&mut self, height: impl Into<f64>) -> &mut Self {
        self.next.min[1] = Some(plain(height));
        self
    }
    pub fn max_height(&mut self, height: impl Into<f64>) -> &mut Self {
        self.next.max[1] = Some(plain(height));
        self
    }
    /// Room inside of all four edges.
    pub fn padding(&mut self, pixels: impl Into<f64>) -> &mut Self {
        self.next.pad = Some([plain(pixels); 4]);
        self
    }
    /// Room inside of the edges: left and right, top and bottom.
    pub fn padding_xy(&mut self, x: impl Into<f64>, y: impl Into<f64>) -> &mut Self {
        let (x, y) = (plain(x), plain(y));
        self.next.pad = Some([x, y, x, y]);
        self
    }
    /// Between the children.
    pub fn gap(&mut self, pixels: impl Into<f64>) -> &mut Self {
        self.next.gap = Some([plain(pixels); 2]);
        self
    }
    /// The children across the direction of a row or column.
    pub fn align(&mut self, align: Align) -> &mut Self {
        self.next.align = Some(align);
        self
    }
    /// The next widget across the direction of the row or column around it.
    pub fn align_self(&mut self, align: Align) -> &mut Self {
        self.next.align_self = Some(align);
        self
    }
    /// The children along the direction of a row or column.
    pub fn justify(&mut self, justify: Justify) -> &mut Self {
        self.next.justify = Some(justify);
        self
    }
    /// A row starts a new line when it is full.
    pub fn wrap(&mut self) -> &mut Self {
        self.next.wrap = true;
        self
    }
    /// Keep to an edge, a corner or the middle: of the window for what is not in a container, otherwise of the
    /// container. It takes no room from the others.
    pub fn anchor(&mut self, anchor: Anchor) -> &mut Self {
        self.next.anchor = Some(anchor);
        self
    }
    /// Move away from the place it would have, or from the edges of its anchor.
    pub fn offset(&mut self, x: impl Into<f64>, y: impl Into<f64>) -> &mut Self {
        self.next.offset = Vec2::new(plain(x), plain(y));
        self
    }
    /// Its upper left corner at this place of the window, in the units of [`size`](Self::size): for what stands over a
    /// thing of the world. An [`anchor`](Self::anchor) with an [`offset`](Self::offset) counts from the edge that the
    /// margin and the safe area of the screen leave, this counts from the corner of the window. Not in a container.
    ///
    /// ```
    /// # fn over(ui: &mut agentengine_ui::Ui, middle: agentengine_core::Vec2) -> bool {
    /// ui.at(middle.x() - 32., middle.y() - 32.).width(64).height(64);
    /// ui.hotspot("cell").clicked()
    /// # }
    /// ```
    pub fn at(&mut self, x: impl Into<f64>, y: impl Into<f64>) -> &mut Self {
        let [left, top, ..] = self.area.inset.map(f64::from);
        self.anchor(Anchor::TopLeft).offset(x.into() - left, y.into() - top)
    }

    /// The colour of a text, bar or button, by its meaning or as a [`Color`]. A row, column, grid or panel hands it on to
    /// all texts and symbols in it that have none of their own. For what is behind them there is
    /// [`background`](Self::background).
    pub fn color(&mut self, tone: impl Into<Tone>) -> &mut Self {
        self.next.tone = tone.into();
        self
    }
    /// Behind a container.
    pub fn background(&mut self, color: Color) -> &mut Self {
        self.next.background = Some(color);
        self
    }
    /// Of the corners.
    pub fn radius(&mut self, pixels: impl Into<f64>) -> &mut Self {
        self.next.radius = Some(plain(pixels));
        self
    }
    pub fn text_size(&mut self, pixels: impl Into<f64>) -> &mut Self {
        self.next.text_size = Some(plain(pixels));
        self
    }
    /// How many letters of the next `rich` text can be seen, for one that is being said. A part of a letter is on its
    /// way. The room for all of them is there from the beginning.
    pub fn letters(&mut self, count: impl Into<f64>) -> &mut Self {
        self.next.letters = Some(count.into().max(0.) as f32);
        self
    }
    /// Text in the width of its widget.
    pub fn text_align(&mut self, align: Align) -> &mut Self {
        self.next.text_align = Some(align);
        self
    }
    /// The font of headings.
    pub fn heading_font(&mut self) -> &mut Self {
        self.next.heading = Some(true);
        self
    }
    /// The text in this container stands right on the picture of the game and gets a dark edge. A `hud` does it
    /// by itself.
    pub fn on_picture(&mut self) -> &mut Self {
        self.next.flags |= is::HUD;
        self
    }
    /// A heavier text.
    pub fn strong(&mut self) -> &mut Self {
        self.next.strong = Some(true);
        self
    }
    /// Before the label of a button, field or tab.
    pub fn icon_before(&mut self, icon: Icon) -> &mut Self {
        self.next.icon = Some(icon);
        self
    }

    /// The most important button of a page.
    pub fn primary(&mut self) -> &mut Self {
        self.next.skin = Some(Skin::Primary);
        self
    }
    /// A button that destroys something.
    pub fn danger(&mut self) -> &mut Self {
        self.next.skin = Some(Skin::Danger);
        self
    }
    /// A button without a surface.
    pub fn quiet(&mut self) -> &mut Self {
        self.next.skin = Some(Skin::Quiet);
        self
    }
    /// It is there, but cannot be used. So is everything in it.
    pub fn disabled(&mut self, disabled: bool) -> &mut Self {
        self.next.flags |= if disabled { is::DISABLED } else { 0 };
        self
    }
    pub fn enabled(&mut self, enabled: bool) -> &mut Self {
        self.disabled(!enabled)
    }
    /// Only the pointer uses it. It never takes the focus, a key or the gamepad, and neither does anything in it.
    pub fn no_focus(&mut self) -> &mut Self {
        self.next.flags |= is::PASSIVE;
        self
    }
    /// It has the focus when its page or dialog appears.
    pub fn autofocus(&mut self) -> &mut Self {
        self.next.flags |= is::FIRST;
        self
    }
    /// It is marked as the one that is chosen.
    pub fn selected(&mut self, selected: bool) -> &mut Self {
        self.next.flags |= if selected { is::SELECTED } else { 0 };
        self
    }
    /// A button that has to be held for some seconds, so that nobody presses it by accident.
    pub fn hold(&mut self, seconds: impl Into<f64>) -> &mut Self {
        self.next.hold = seconds.into() as f32;
        self
    }
    /// Whether a [`branch`](Self::branch) is open before the player has touched it.
    pub fn open(&mut self, open: bool) -> &mut Self {
        self.next.open = Some(open);
        self
    }
    /// An explanation that appears beside the pointer or the focus.
    pub fn tip(&mut self, text: impl AsRef<str>) -> &mut Self {
        self.next.tip = self.scene.say(text.as_ref());
        self
    }
    /// What an empty text field shows.
    pub fn placeholder(&mut self, text: impl AsRef<str>) -> &mut Self {
        self.next.hint = self.scene.say(text.as_ref());
        self
    }
    /// Behind the number of a slider or stepper, such as `" km"`.
    pub fn unit(&mut self, text: impl AsRef<str>) -> &mut Self {
        self.next.unit = self.scene.say(text.as_ref());
        self
    }
    /// How far a slider or stepper moves at once.
    pub fn step(&mut self, step: impl Into<f64>) -> &mut Self {
        self.next.step = Some(step.into());
        self
    }
    /// A line on the bar of the next slider, such as the value that it had before.
    pub fn mark(&mut self, value: impl Into<f64>) -> &mut Self {
        self.next.mark = Some(value.into());
        self
    }
    /// It can be dragged, and `number` tells the widget on which it is dropped what it was.
    /// On a gamepad A picks it up and A again puts it down.
    pub fn drag(&mut self, number: u64) -> &mut Self {
        self.next.number = Some(number);
        self.next.flags |= is::DRAG;
        self
    }
    /// Something can be dropped on it: see [`Response::dropped`](crate::Response::dropped).
    pub fn drop_target(&mut self) -> &mut Self {
        self.next.flags |= is::DROP;
        self
    }
}

/// Containers. Each gives back what its closure gives back.
impl Ui {
    fn contain<R>(
        &mut self,
        role: Role,
        flags: u32,
        mut layout: Layout,
        look: Look,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let mut look = look;
        if let Some(fill) = self.next.background {
            let radius = self.next.radius.unwrap_or(self.theme.radius.panel);
            look = Look::Surface(flat_surface(fill, radius));
        } else if let (Look::Surface(surface), Some(radius)) = (&mut look, self.next.radius) {
            surface.radius = radius;
        }
        let solid = if matches!(look, Look::Surface(_)) { is::SOLID } else { 0 };
        if layout.gap == [0.; 2] {
            layout.gap = [self.theme.space.gap; 2];
        }
        let index = self.begin(role, "", flags | solid | is::CONTAINER, layout, look);
        let result = add(self);
        self.end(index);
        result
    }

    /// Below each other, as wide as the widest.
    pub fn column<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        self.contain(Role::Group, 0, Layout::default(), Look::None, add)
    }
    /// Beside each other.
    pub fn row<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        self.contain(Role::Group, 0, Layout { flow: Flow::Row, ..Layout::default() }, Look::None, add)
    }
    /// On top of each other, the last in front.
    pub fn stack<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        self.contain(Role::Group, 0, Layout { flow: Flow::Stack, ..Layout::default() }, Look::None, add)
    }
    /// Row by row in this many columns. A column is as wide as its widest cell. Cells with `grow` share what is left.
    pub fn grid<R>(&mut self, columns: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
        let flow = Flow::Grid(columns.clamp(1, 1000) as u16);
        self.contain(Role::Group, 0, Layout { flow, ..Layout::default() }, Look::None, add)
    }
    /// A column with a surface behind it, which the pointer does not pass.
    pub fn panel<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let look = Look::Surface(panel_surface(&self.theme));
        let layout = Layout { pad: [self.theme.space.padding; 4], ..Layout::default() };
        self.contain(Role::Panel, 0, layout, look, add)
    }
    /// The size of the window, for what is shown while the game runs. Its widgets work with the pointer, but never
    /// take a key or the gamepad from the game. Text gets a dark edge. Use [`anchor`](Self::anchor) for each part in
    /// it. With an anchor of its own it is only as large as what is in it.
    pub fn hud<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        if self.next.anchor.is_none() {
            self.next.anchor = Some(Anchor::TopLeft);
            self.fill();
        }
        self.contain(Role::Group, is::PASSIVE | is::HUD, Layout::default(), Look::None, add)
    }
    /// A column that scrolls when there is not enough height. It gives way, so the rest of the page stays.
    pub fn scroll<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> R {
        let layout = Layout { scroll: [false, true], ..Layout::default() };
        let index = self.begin_scroll(Role::Scroll, layout);
        let result = add(self);
        self.end(index);
        result
    }
    pub(crate) fn begin_scroll(&mut self, role: Role, mut layout: Layout) -> usize {
        if layout.gap == [0.; 2] {
            layout.gap = [self.theme.space.gap; 2];
        }
        let own_pad = self.next.pad.is_some();
        let unscoped = if self.next.name.is_none() { is::UNSCOPED } else { 0 };
        let index = self.begin(role, "", is::NAMED | is::CONTAINER | unscoped, layout, Look::None);
        let id = self.own_id(index);
        if let Some(memory) = self.memory.get(&id) {
            self.scene.nodes[index].offset = memory.offset;
        }
        if !own_pad {
            self.scene.nodes[index].layout.pad[2] = self.bar_room(id);
        }
        index
    }
    /// A part of the path without a look or a place of its own: `ui.scope("audio", |ui| ...)`.
    pub fn scope<R>(&mut self, name: impl Display, add: impl FnOnce(&mut Ui) -> R) -> R {
        let above = self.scene.nodes[self.parent()].layout;
        let layout =
            Layout { flow: above.flow, wrap: above.wrap, gap: above.gap, align: above.align, ..Layout::default() };
        self.id(name);
        self.contain(Role::Group, 0, layout, Look::None, add)
    }

    /// Room between two widgets that pushes them apart.
    pub fn spacer(&mut self) {
        let mut layout = Layout::default();
        layout.size[usize::from(self.scene.nodes[self.parent()].layout.flow != Flow::Row)] = Length::Grow(1.);
        self.part(Look::None, layout, [0.; 2]);
    }
    /// Empty room of this size.
    pub fn space(&mut self, pixels: impl Into<f64>) {
        let size = plain(pixels);
        let row = self.scene.nodes[self.parent()].layout.flow == Flow::Row;
        self.part(Look::None, Layout::default(), if row { [size, 0.] } else { [0., size] });
    }
    /// A thin line between two parts.
    pub fn divider(&mut self) {
        let row = self.scene.nodes[self.parent()].layout.flow == Flow::Row;
        let mut layout = Layout { align_self: Some(Align::Stretch), ..Layout::default() };
        layout.size[usize::from(!row)] = Length::Px(1.);
        self.part(Look::Divider, layout, [1., 1.]);
    }
}

pub(crate) fn flat_surface(fill: Color, radius: f32) -> Surface {
    Surface { fill, border: Color::default(), width: 0., radius, shadow: 0., sheen: false, kind: Kind::Plain }
}
pub(crate) fn panel_surface(theme: &Theme) -> Surface {
    Surface {
        fill: theme.colors.surface,
        border: theme.colors.line,
        width: 1.,
        radius: theme.radius.panel,
        shadow: 26.,
        sheen: true,
        kind: Kind::Panel,
    }
}
