//! Lists of any length, tables and trees.
use crate::{
    Icon, Response, Tone,
    node::*,
    text::hash,
    ui::{Told, Ui},
};
use agentengine_core::Vec2;
use std::fmt::Display;

/// A column of a [`table`](Ui::table).
#[derive(Clone, Debug)]
pub struct Column {
    title: String,
    width: Length,
    align: Align,
    sorted: Option<Option<bool>>,
}
impl Column {
    /// As wide as the others of its kind.
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), width: Length::Grow(1.), align: Align::Start, sorted: None }
    }
    /// Pixels, or a share of the room with [`Length::Grow`].
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }
    /// The content is at the right, as numbers should be.
    pub fn right(mut self) -> Self {
        self.align = Align::End;
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    /// The header can be clicked. `Some(true)` shows that the table is sorted by it upwards, `Some(false)` downwards.
    pub fn sorted(mut self, up: Option<bool>) -> Self {
        self.sorted = Some(up);
        self
    }
}

/// What was used in a table.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TableResponse {
    /// The row that was clicked.
    pub row: Option<usize>,
    /// The column whose header was clicked.
    pub header: Option<usize>,
    /// What was done with the row, such as a double click.
    pub response: Response,
}

impl Ui {
    /// Height of the rows of the next list or table.
    pub fn row_height(&mut self, pixels: impl Into<f64>) -> &mut Self {
        self.next.row_height = Some(crate::build::plain(pixels));
        self
    }

    /// Rows of the same height that scroll. Only those that can be seen are described, so a list of a million rows
    /// costs no more than one of twenty. In paths a row is its number: `items/512/buy`.
    pub fn list(&mut self, name: impl Display, rows: usize, mut add: impl FnMut(&mut Ui, usize)) {
        self.id(name);
        self.rows(rows, 0, &mut |ui, row| {
            let layout = Layout { justify: Justify::Center, ..Layout::default() };
            let index = ui.begin_row(row, Role::Group, 0, layout, Look::None);
            add(ui, row);
            ui.end(index);
        });
    }

    fn begin_row(&mut self, row: usize, role: Role, flags: u32, layout: Layout, look: Look) -> usize {
        let height = self.scene.nodes[self.parent()].layout.gap[1];
        let layout = Layout {
            offset: Vec2::new(0., row as f32 * height),
            size: [Length::Grow(1.), Length::Px(height)],
            gap: [self.theme.space.gap; 2],
            ..layout
        };
        self.id(row);
        let index = self.begin(role, "", flags | is::ROW | is::CONTAINER, layout, look);
        self.scene.nodes[index].number = row as u64;
        index
    }

    /// The scrolling part of a list. `add` describes one row.
    fn rows(&mut self, rows: usize, flags: u32, add: &mut dyn FnMut(&mut Ui, usize)) {
        let height = self.next.row_height.unwrap_or(self.theme.space.control).max(1.);
        let layout = Layout {
            flow: Flow::Stack,
            scroll: [false, true],
            extent: (rows as f32 * height).max(1.),
            ..Layout::default()
        };
        self.next.gap = Some([0., height]);
        let index = self.begin_scroll(Role::List, layout);
        let id = self.own_id(index);
        self.scene.nodes[index].flags |= flags;
        self.scene.nodes[index].number = rows as u64;
        self.scene.nodes[index].holds = Holds::Count(rows as u32);
        // What was visible last time, and one more at each end for the focus to go to. If the layout finds that this
        // was not enough, the description runs again.
        let view = self.old.find(id).map_or(self.area.size[1], |i| self.old.nodes[i].size[1]);
        let offset = self.scene.nodes[index].offset[1].min((rows as f32 * height - view).max(0.));
        let first = ((offset / height) as usize).saturating_sub(1);
        let last = (((offset + view) / height).ceil() as usize + 1).min(rows);
        let mut ranges = Vec::with_capacity(3);
        ranges.push(first..last);
        // The focus is never lost, even if its row is scrolled away.
        let mut also = |row: usize| ranges.push(row.saturating_sub(1)..(row + 2).min(rows));
        if let Some(row) = self.focus_row(id) {
            also(row);
        }
        if let Some(seek) = self.seek.as_ref().filter(|seek| seek.list == id) {
            also(seek.row as usize);
        }
        ranges.sort_by_key(|range| range.start);
        let mut next = 0;
        for range in ranges {
            for row in range.start.max(next)..range.end {
                add(self, row);
                next = row + 1;
            }
        }
        self.end(index);
    }

    /// The row of this list that has the focus.
    fn focus_row(&self, list: u64) -> Option<usize> {
        let mut i = self.old.find(self.focus?)?;
        loop {
            i = self.old.around(i, is::ROW)?;
            let parent = self.old.nodes[i].parent as usize;
            if self.old.nodes[parent].id == list {
                return Some(self.old.nodes[i].number as usize);
            }
            i = parent;
        }
    }

    /// Whether a list shows rows that nobody has described.
    pub(crate) fn lists_need_more(&self) -> bool {
        self.scene.nodes.iter().enumerate().filter(|(_, node)| node.role == Role::List).any(|(i, node)| {
            let height = node.layout.gap[1];
            let first = (node.offset[1] / height) as u64;
            let last = (((node.offset[1] + node.size[1]) / height).ceil() as u64).min(node.number);
            let mut there = 0;
            let mut k = i + 1;
            while k < node.end as usize {
                there += u64::from((first..last).contains(&self.scene.nodes[k].number));
                k = self.scene.nodes[k].end as usize;
            }
            there < last.saturating_sub(first)
        })
    }

    /// Rows with columns and a header. `cell` describes one cell: `|ui, row, column|`. A click on a row gives its number.
    pub fn table(
        &mut self,
        name: impl Display,
        columns: &[Column],
        rows: usize,
        selected: Option<usize>,
        mut cell: impl FnMut(&mut Ui, usize, usize),
    ) -> TableResponse {
        let mut result = TableResponse::default();
        self.id(name);
        let row_height = self.next.row_height.take();
        let table = self.begin(Role::Table, "", is::NAMED | is::CONTAINER, Layout::default(), Look::None);
        self.scene.nodes[table].layout.gap = [4.; 2];
        let gap = 12.;
        let line = |right: f32| Layout {
            flow: Flow::Row,
            align: Some(Align::Center),
            pad: [12., 0., right, 0.],
            ..Layout::default()
        };
        let room = self.bar_room(hash(self.own_id(table), b"rows"));
        let header =
            self.begin(Role::Group, "", is::CONTAINER, Layout { gap: [gap; 2], ..line(12. + room) }, Look::None);
        for (i, column) in columns.iter().enumerate() {
            let layout = Layout {
                flow: Flow::Row,
                size: [column.width, Length::Px(self.theme.space.control * 0.75)],
                gap: [4., 0.],
                align: Some(Align::Center),
                justify: justify(column.align),
                ..Layout::default()
            };
            let live = if column.sorted.is_some() { is::ACTIVE | is::NAMED } else { 0 };
            let skin = if live != 0 { Look::Skin(Skin::Header) } else { Look::None };
            let index = self.begin(Role::Header, &column.title, live, layout, skin);
            let ink = self.ink(&Default::default(), self.theme.text.caption, false, true, Tone::Muted);
            let range = self.scene.say(&column.title);
            self.part(Look::Line(range, ink), Layout::default(), [0.; 2]);
            if let Some(Some(up)) = column.sorted {
                let side = Layout { size: [Length::Px(14.); 2], ..Layout::default() };
                self.part(Look::Icon(if up { Icon::Up } else { Icon::Down }, 14., Tone::Accent), side, [14.; 2]);
            }
            self.end(index);
            if live != 0 && self.respond(index).clicked() {
                result.header = Some(i);
            }
        }
        self.end(header);
        self.divider();
        self.next.row_height = Some(row_height.unwrap_or(self.theme.space.control * 0.9));
        self.id("rows");
        self.rows(rows, 0, &mut |ui, row| {
            let chosen = if selected == Some(row) { is::SELECTED } else { 0 };
            let flags = is::ACTIVE | chosen;
            let index = ui.begin_row(row, Role::Row, flags, line(12.), Look::Skin(Skin::Item));
            ui.scene.nodes[index].layout.gap = [gap; 2];
            for (i, column) in columns.iter().enumerate() {
                let layout = Layout {
                    flow: Flow::Row,
                    size: [column.width, Length::Auto],
                    align: Some(Align::Center),
                    justify: justify(column.align),
                    gap: [8., 0.],
                    ..Layout::default()
                };
                let place = ui.begin(Role::Group, "", is::CONTAINER, layout, Look::None);
                cell(ui, row, i);
                ui.end(place);
            }
            ui.end(index);
            let response = ui.respond(index);
            if response.clicked() || response.right_clicked() {
                result.response = response;
                result.row = Some(row);
            }
        });
        self.end(table);
        result
    }

    /// A part of a tree: a line that opens and closes what is in it. Left and right do it too.
    pub fn branch(&mut self, label: impl AsRef<str>, add: impl FnOnce(&mut Ui)) -> Response {
        let next = std::mem::take(&mut self.next);
        let label = label.as_ref();
        let layout = Layout {
            flow: Flow::Row,
            size: [Length::Auto, Length::Px(self.theme.space.control * 0.85)],
            pad: [8., 0., 12., 0.],
            gap: [8., 0.],
            align: Some(Align::Center),
            ..Layout::default()
        };
        let flags = is::NAMED | is::ACTIVE | is::OPEN;
        let index = self.begin_with(&next, Role::Branch, label, flags, layout, Look::Skin(Skin::Item));
        let mut response = self.state_of(index);
        let id = response.id;
        let mut open = self.recall(id).open.unwrap_or(next.open.unwrap_or(false));
        while let Some(told) = self.next_told(id) {
            response.note(&told);
            let to = match told {
                Told::Click(_) => !open,
                Told::Adjust(by) => by > 0,
                Told::Set(value) => value.as_bool().unwrap_or(open),
                _ => continue,
            };
            response.changed |= to != open;
            open = to;
            self.recall(id).open = Some(to);
        }
        self.scene.nodes[index].flags |= if open { is::UNFOLDED } else { 0 };
        self.scene.nodes[index].holds = Holds::Bool(open);
        let side = Layout { size: [Length::Px(16.); 2], ..Layout::default() };
        self.part(Look::Icon(if open { Icon::Down } else { Icon::Right }, 16., Tone::Muted), side, [16.; 2]);
        self.caption_parts(&next, label, self.theme.text.body, false, false);
        self.end(index);
        if open {
            let layout = Layout { pad: [22., 0., 0., 0.], gap: [2.; 2], ..Layout::default() };
            let node = Node { layout, flags: is::CONTAINER, scope: index as u32, ..Node::default() };
            let inside = self.push(node);
            add(self);
            self.end(inside);
        }
        response
    }
}

fn justify(align: Align) -> Justify {
    match align {
        Align::End => Justify::End,
        Align::Center => Justify::Center,
        _ => Justify::Start,
    }
}
