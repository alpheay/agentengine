//! Rows, columns, grids and stacks. First every node learns how wide it wants to be, from the leaves up.
//! Then widths are given out from the root down. When they are known, text breaks into lines, and the same
//! two passes give the heights. So one frame is enough, and the cost grows with the number of nodes.
use crate::node::{Align, Anchor, Flow, Justify, Length, Node, Place, is};
use agentengine_core::{Rect2, Vec2};

/// The window in logical pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Area {
    pub size: [f32; 2],
    /// Left, top, right, bottom: what widgets keep free, with the margin.
    pub inset: [f32; 4],
    /// Device pixels per logical pixel. Edges are rounded to device pixels.
    pub scale: f32,
}

/// One child in the direction of its container.
#[derive(Clone, Copy, Default)]
struct Item {
    node: u32,
    basis: f32,
    least: f32,
    most: f32,
    grow: f32,
    size: f32,
    done: bool,
}

#[derive(Default)]
pub(crate) struct Solver {
    items: Vec<Item>,
    /// Widths of columns and heights of rows of all grids.
    pub tracks: Vec<f32>,
}

fn pads(node: &Node, axis: usize) -> f32 {
    node.layout.pad[axis] + node.layout.pad[axis + 2]
}
fn flows(node: &Node) -> bool {
    node.layout.place == Place::Flow
}
fn main_axis(flow: Flow) -> Option<usize> {
    match flow {
        Flow::Row => Some(0),
        Flow::Column => Some(1),
        _ => None,
    }
}
/// The limits of a node win over its content, and its minimum over its maximum.
fn limit(node: &Node, axis: usize, size: f32) -> f32 {
    size.min(node.layout.max[axis]).max(node.layout.min[axis])
}
fn alignment(parent: &Node, child: &Node, axis: usize) -> Align {
    if let Some(align) = child.layout.align_self.or(parent.layout.align) {
        return align;
    }
    match (parent.layout.flow, axis) {
        (Flow::Stack, _) => Align::Start,
        // Beside each other, single widgets look best on one line, and panels with the same height.
        (_, 1) if !child.is(is::CONTAINER) => Align::Center,
        _ if child.is(is::COMPACT) => Align::Start,
        _ => Align::Stretch,
    }
}
fn part(align: Align) -> f32 {
    match align {
        Align::Center => 0.5,
        Align::End => 1.,
        _ => 0.,
    }
}

/// Visit the direct children of `i`.
macro_rules! children {
    ($nodes:expr, $i:expr, $child:ident, $body:block) => {
        let mut $child = $i + 1;
        while $child < $nodes[$i].end as usize {
            $body
            $child = $nodes[$child].end as usize;
        }
    };
}

/// Give out `space` to items: growing ones share what is left by weight, others give way down to their least.
fn flex(items: &mut [Item], space: f32) {
    let mut left = space;
    let mut weights = 0.;
    for item in items.iter_mut() {
        item.done = item.grow <= 0.;
        item.size = if item.done { item.basis } else { item.least };
        left -= item.size;
        if !item.done {
            left += item.size;
            weights += item.grow;
        }
    }
    // Whoever cannot take its share gets its limit, and the rest is shared again.
    while weights > 0. {
        let share = left.max(0.) / weights;
        let mut settled = false;
        for low in [true, false] {
            for item in items.iter_mut().filter(|item| !item.done) {
                let size = share * item.grow;
                let bound = if low { item.least } else { item.most };
                if (low && size < bound) || (!low && size > bound) {
                    item.size = bound;
                    item.done = true;
                    left -= bound;
                    weights -= item.grow;
                    settled = true;
                }
            }
            if settled {
                break;
            }
        }
        if !settled {
            items.iter_mut().filter(|item| !item.done).for_each(|item| item.size = share * item.grow);
            break;
        }
        if items.iter().all(|item| item.done) {
            break;
        }
    }
    let over = items.iter().map(|item| item.size).sum::<f32>() - space;
    let give: f32 = items.iter().map(|item| (item.size - item.least).max(0.)).sum();
    if over > 0. && give > 0. {
        let part = (over / give).min(1.);
        items.iter_mut().for_each(|item| item.size -= (item.size - item.least).max(0.) * part);
    }
}

impl Solver {
    /// Place all nodes. `lines` is called with a node and its width when text can be broken into lines, and
    /// returns the height.
    pub fn solve(&mut self, nodes: &mut [Node], area: Area, mut lines: impl FnMut(usize, &Node, f32) -> Option<f32>) {
        if nodes.is_empty() {
            return;
        }
        self.tracks.clear();
        for axis in 0..2 {
            self.fit(nodes, axis);
            nodes[0].size[axis] = area.size[axis];
            self.share(nodes, axis, area);
            if axis == 0 {
                for i in 0..nodes.len() {
                    let width = nodes[i].size[0] - pads(&nodes[i], 0);
                    if let Some(height) = lines(i, &nodes[i], width) {
                        nodes[i].own[1] = height;
                    }
                }
            }
        }
        self.place(nodes, area);
    }

    /// From the leaves up: how much each node wants, and how little it can do with.
    fn fit(&mut self, nodes: &mut [Node], axis: usize) {
        for i in (0..nodes.len()).rev() {
            let layout = nodes[i].layout;
            let pad = pads(&nodes[i], axis);
            let gap = layout.gap[axis];
            let mut natural: f32 = nodes[i].own[axis];
            let mut least = if axis == 0 { nodes[i].own_least } else { natural };
            if let Flow::Grid(columns) = layout.flow {
                let (n, l) = self.fit_grid(nodes, i, axis, columns.max(1) as usize);
                natural = natural.max(n);
                least = least.max(l);
            } else if nodes[i].end as usize > i + 1 {
                let along = main_axis(layout.flow) == Some(axis);
                let (mut sum, mut sum_least, mut count) = (0., 0., 0);
                let (mut most, mut most_least): (f32, f32) = (0., 0.);
                let mut line: f32 = 0.;
                children!(nodes, i, c, {
                    let child = &nodes[c];
                    if flows(child) {
                        let (n, l) = (child.natural[axis], child.least[axis]);
                        sum += n;
                        sum_least += l;
                        count += 1;
                        most_least = most_least.max(l);
                        if layout.wrap && axis == 1 {
                            // The widths are known, and with them the lines.
                            if child.breaks {
                                most += line + gap;
                                line = 0.;
                            }
                            line = line.max(n);
                        } else {
                            most = most.max(n);
                        }
                    }
                });
                let gaps = gap * (count as f32 - 1.).max(0.);
                let (n, l) = match (along, layout.wrap) {
                    (true, true) => (sum + gaps, most_least),
                    (true, false) => (sum + gaps, sum_least + gaps),
                    (false, true) => (most + line, most + line),
                    (false, false) => (most, most_least),
                };
                natural = natural.max(n);
                least = least.max(l);
            }
            let node = &mut nodes[i];
            if axis == 1 && layout.extent > 0. {
                natural = layout.extent;
            }
            natural += pad;
            least += pad;
            node.content[axis] = natural;
            if layout.scroll[axis] {
                least = least.min(pad + 40.);
            }
            if let Length::Px(size) = layout.size[axis] {
                natural = size;
                least = size;
            }
            node.natural[axis] = limit(node, axis, natural);
            node.least[axis] = limit(node, axis, least.min(natural));
        }
    }

    fn fit_grid(&mut self, nodes: &mut [Node], i: usize, axis: usize, columns: usize) -> (f32, f32) {
        let start = self.tracks.len();
        nodes[i].tracks[axis] = start as u32;
        let mut cell = 0;
        let mut least = 0.;
        // Of each column: its natural size, its least and its weight.
        if axis == 0 {
            self.items.clear();
            self.items.resize(columns, Item::default());
            children!(nodes, i, c, {
                if flows(&nodes[c]) {
                    let item = &mut self.items[cell % columns];
                    item.basis = item.basis.max(nodes[c].natural[0]);
                    item.least = item.least.max(nodes[c].least[0]);
                    cell += 1;
                }
            });
            self.tracks.extend(self.items.iter().map(|item| item.basis));
            least = self.items.iter().map(|item| item.least).sum();
        } else {
            children!(nodes, i, c, {
                if flows(&nodes[c]) {
                    if cell % columns == 0 {
                        self.tracks.push(0.);
                    }
                    if let Some(row) = self.tracks.last_mut() {
                        *row = row.max(nodes[c].natural[1]);
                    }
                    cell += 1;
                }
            });
        }
        let tracks = &self.tracks[start..];
        let gaps = nodes[i].layout.gap[axis] * (tracks.len() as f32 - 1.).max(0.);
        let natural = tracks.iter().sum::<f32>() + gaps;
        (natural, if axis == 0 { least + gaps } else { natural })
    }

    /// From the root down: every node gives its room to its children.
    fn share(&mut self, nodes: &mut [Node], axis: usize, area: Area) {
        for i in 0..nodes.len() {
            if nodes[i].end as usize == i + 1 {
                continue;
            }
            let layout = nodes[i].layout;
            let whole = (nodes[i].size[axis] - pads(&nodes[i], axis)).max(0.);
            // What scrolls has all the room it wants.
            let room =
                if layout.scroll[axis] { whole.max(nodes[i].content[axis] - pads(&nodes[i], axis)) } else { whole };
            if let Flow::Grid(columns) = layout.flow {
                self.share_grid(nodes, i, axis, columns.max(1) as usize, room);
            } else if main_axis(layout.flow) == Some(axis) {
                self.share_along(nodes, i, axis, whole, room);
            } else {
                let mut line = room;
                children!(nodes, i, c, {
                    if flows(&nodes[c]) {
                        if layout.wrap && (nodes[c].breaks || c == i + 1) {
                            line = self.line_height(nodes, i, c);
                        }
                        let align = alignment(&nodes[i], &nodes[c], axis);
                        nodes[c].size[axis] = across(&nodes[c], axis, line, align);
                    }
                });
            }
            children!(nodes, i, c, {
                if !flows(&nodes[c]) {
                    nodes[c].size[axis] = floating(nodes, i, c, axis, area);
                }
            });
        }
    }

    fn line_height(&self, nodes: &[Node], parent: usize, first: usize) -> f32 {
        let mut c = first;
        let mut height: f32 = 0.;
        while c < nodes[parent].end as usize && (c == first || !nodes[c].breaks) {
            if flows(&nodes[c]) {
                height = height.max(nodes[c].natural[1]);
            }
            c = nodes[c].end as usize;
        }
        height
    }

    fn share_along(&mut self, nodes: &mut [Node], i: usize, axis: usize, whole: f32, room: f32) {
        let layout = nodes[i].layout;
        let gap = layout.gap[axis];
        self.items.clear();
        children!(nodes, i, c, {
            let child = &nodes[c];
            if flows(child) {
                let basis = match child.layout.size[axis] {
                    Length::Part(part) => limit(child, axis, whole * part),
                    _ => child.natural[axis],
                };
                let grow = if let Length::Grow(weight) = child.layout.size[axis] { weight.max(1e-3) } else { 0. };
                let least = child.least[axis].min(if grow > 0. { f32::INFINITY } else { basis });
                let most = child.layout.max[axis].max(least);
                self.items.push(Item { node: c as u32, basis, least, most, grow, ..Item::default() });
            }
        });
        let mut start = 0;
        while start < self.items.len() {
            let mut end = self.items.len();
            if layout.wrap && axis == 0 {
                let mut width = 0.;
                for k in start..self.items.len() {
                    let item = &self.items[k];
                    width += if item.grow > 0. { item.least } else { item.basis } + if k > start { gap } else { 0. };
                    if k > start && width > room + 0.01 {
                        end = k;
                        break;
                    }
                }
                for k in start..end {
                    nodes[self.items[k].node as usize].breaks = k == start && k > 0;
                }
            }
            let line = &mut self.items[start..end];
            let gaps = gap * (line.len() as f32 - 1.);
            flex(line, room - gaps);
            line.iter().for_each(|item| nodes[item.node as usize].size[axis] = item.size);
            start = end;
        }
    }

    fn share_grid(&mut self, nodes: &mut [Node], i: usize, axis: usize, columns: usize, room: f32) {
        let start = nodes[i].tracks[axis] as usize;
        let gap = nodes[i].layout.gap[axis];
        if axis == 0 {
            self.items.clear();
            self.items.extend((0..columns).map(|k| Item {
                basis: self.tracks[start + k],
                most: f32::INFINITY,
                ..Item::default()
            }));
            let mut cell = 0;
            children!(nodes, i, c, {
                if flows(&nodes[c]) {
                    let item = &mut self.items[cell % columns];
                    item.least = item.least.max(nodes[c].least[0]);
                    if let Length::Grow(weight) = nodes[c].layout.size[0] {
                        item.grow = item.grow.max(weight);
                    }
                    cell += 1;
                }
            });
            flex(&mut self.items, room - gap * (columns as f32 - 1.));
            for (k, item) in self.items.iter().enumerate() {
                self.tracks[start + k] = item.size;
            }
        }
        let mut cell = 0;
        children!(nodes, i, c, {
            if flows(&nodes[c]) {
                let track = self.tracks[start + if axis == 0 { cell % columns } else { cell / columns }];
                let align = alignment(&nodes[i], &nodes[c], axis);
                nodes[c].size[axis] = across(&nodes[c], axis, track, align);
                cell += 1;
            }
        });
    }

    /// Positions and clips. It can be called again after `offset` of a node has changed.
    pub fn place(&self, nodes: &mut [Node], area: Area) {
        let window = Rect2 { position: Vec2::ZERO, size: area.size.into() };
        nodes[0].position = [0.; 2];
        nodes[0].clip = window;
        let snap = |v: f32| (v * area.scale).round() / area.scale;
        for i in 0..nodes.len() {
            // The parent has given a position, but not yet a whole one.
            let (at, size) = (nodes[i].position, nodes[i].size);
            for axis in 0..2 {
                nodes[i].position[axis] = snap(at[axis]);
                nodes[i].size[axis] = snap(at[axis] + size[axis]) - nodes[i].position[axis];
            }
            if nodes[i].end as usize == i + 1 {
                continue;
            }
            let layout = nodes[i].layout;
            for axis in 0..2 {
                let most = (nodes[i].content[axis] - size[axis]).max(0.);
                nodes[i].offset[axis] = if layout.scroll[axis] { nodes[i].offset[axis].clamp(0., most) } else { 0. };
            }
            let inside = if layout.scroll[0] || layout.scroll[1] {
                nodes[i].clip.intersection(nodes[i].rect())
            } else {
                nodes[i].clip
            };
            let origin: [f32; 2] = std::array::from_fn(|axis| at[axis] + layout.pad[axis] - nodes[i].offset[axis]);
            let room: [f32; 2] = std::array::from_fn(|axis| size[axis] - pads(&nodes[i], axis));
            self.place_children(nodes, i, origin, room);
            children!(nodes, i, c, {
                nodes[c].clip = inside;
                if !flows(&nodes[c]) {
                    place_floating(nodes, i, c, area);
                    if nodes[c].is(is::LAYER) {
                        nodes[c].clip = window;
                    }
                }
            });
        }
    }

    fn place_children(&self, nodes: &mut [Node], i: usize, origin: [f32; 2], room: [f32; 2]) {
        let layout = nodes[i].layout;
        match layout.flow {
            Flow::Stack => {
                children!(nodes, i, c, {
                    for axis in 0..2 {
                        let free = room[axis] - nodes[c].size[axis];
                        let align = part(alignment(&nodes[i], &nodes[c], axis));
                        nodes[c].position[axis] = origin[axis] + free * align + nodes[c].layout.offset[axis];
                    }
                });
            }
            Flow::Grid(columns) => {
                let columns = columns.max(1) as usize;
                let (mut x, mut y) = (0., 0.);
                let mut cell = 0;
                children!(nodes, i, c, {
                    if flows(&nodes[c]) {
                        let (column, row) = (cell % columns, cell / columns);
                        if column == 0 && row > 0 {
                            x = 0.;
                            y += self.tracks[nodes[i].tracks[1] as usize + row - 1] + layout.gap[1];
                        }
                        let track = [
                            self.tracks[nodes[i].tracks[0] as usize + column],
                            self.tracks[nodes[i].tracks[1] as usize + row],
                        ];
                        for (axis, start) in [x, y].into_iter().enumerate() {
                            let align = part(alignment(&nodes[i], &nodes[c], axis));
                            let free = track[axis] - nodes[c].size[axis];
                            nodes[c].position[axis] =
                                origin[axis] + start + free * align + nodes[c].layout.offset[axis];
                        }
                        x += track[0] + layout.gap[0];
                        cell += 1;
                    }
                });
            }
            Flow::Row | Flow::Column => {
                let axis = usize::from(layout.flow == Flow::Column);
                let gap = layout.gap[axis];
                let mut c = i + 1;
                let mut cross = origin[1 - axis];
                while c < nodes[i].end as usize {
                    // One line, which is everything if nothing wraps.
                    let (first, mut used, mut count, mut depth) = (c, 0., 0, room[1 - axis]);
                    while c < nodes[i].end as usize && (c == first || !nodes[c].breaks) {
                        if flows(&nodes[c]) {
                            used += nodes[c].size[axis];
                            count += 1;
                        }
                        c = nodes[c].end as usize;
                    }
                    if layout.wrap {
                        depth = self.line_height(nodes, i, first);
                    }
                    let gaps = count as f32 - 1.;
                    let free = (room[axis] - used - gap * gaps.max(0.)).max(0.);
                    let (mut at, between) = match layout.justify {
                        Justify::Start => (0., 0.),
                        Justify::Center => (free * 0.5, 0.),
                        Justify::End => (free, 0.),
                        Justify::Between => (0., if gaps > 0. { free / gaps } else { 0. }),
                        Justify::Around => (free / (count.max(1) as f32 * 2.), free / count.max(1) as f32),
                    };
                    let mut k = first;
                    while k < c {
                        if flows(&nodes[k]) {
                            let align = part(alignment(&nodes[i], &nodes[k], 1 - axis));
                            let size = nodes[k].size;
                            nodes[k].position[axis] = origin[axis] + at + nodes[k].layout.offset[axis];
                            nodes[k].position[1 - axis] =
                                cross + (depth - size[1 - axis]) * align + nodes[k].layout.offset[1 - axis];
                            at += size[axis] + gap + between;
                        }
                        k = nodes[k].end as usize;
                    }
                    cross += depth + layout.gap[1 - axis];
                }
            }
        }
    }
}

/// The size of a child across its container, in a cell or in a stack.
fn across(child: &Node, axis: usize, room: f32, align: Align) -> f32 {
    let size = match child.layout.size[axis] {
        Length::Px(size) => size,
        Length::Part(part) => room * part,
        Length::Grow(_) => room.max(child.least[axis]),
        Length::Auto if align == Align::Stretch => room.max(child.least[axis]),
        Length::Auto => child.natural[axis].min(room).max(child.least[axis]),
    };
    limit(child, axis, size)
}

/// The room for a child outside of the flow: the parent, or the window without its edges.
fn room_for(nodes: &[Node], parent: usize, child: usize, area: Area) -> Rect2 {
    let safe = Rect2 {
        position: Vec2::new(area.inset[0], area.inset[1]),
        size: Vec2::new(
            (area.size[0] - area.inset[0] - area.inset[2]).max(0.),
            (area.size[1] - area.inset[1] - area.inset[3]).max(0.),
        ),
    };
    match nodes[child].layout.place {
        Place::Cover => Rect2 { position: Vec2::ZERO, size: area.size.into() },
        Place::Parent(_) if parent > 0 => nodes[parent].rect(),
        _ => safe,
    }
}

fn floating(nodes: &[Node], parent: usize, child: usize, axis: usize, area: Area) -> f32 {
    let node = &nodes[child];
    let room = room_for(nodes, parent, child, area).size[axis];
    let size = match (node.layout.place, node.layout.size[axis]) {
        (Place::Cover, _) => return room,
        (_, Length::Px(size)) => size,
        (_, Length::Part(part)) => room * part,
        (_, Length::Grow(_)) => room,
        (Place::Beside(target), Length::Auto) if axis == 0 => {
            node.natural[0].max(nodes[target as usize].size[0].min(room)).min(room)
        }
        // A menu never hides more than a good part of the page.
        (Place::Beside(_) | Place::Point(_), Length::Auto) => node.natural[axis].min(room * 0.6),
        // Room that an offset takes away from the far side is gone.
        (_, Length::Auto) => node.natural[axis].min(room - node.layout.offset[axis].abs()).max(node.least[axis]),
    };
    limit(node, axis, size)
}

fn place_floating(nodes: &mut [Node], parent: usize, child: usize, area: Area) {
    let room = room_for(nodes, parent, child, area);
    let layout = nodes[child].layout;
    let size = nodes[child].size;
    let anchored = |anchor: Anchor| -> [f32; 2] {
        let part = anchor.part();
        std::array::from_fn(|axis| {
            // An offset leads away from the edge that the anchor names.
            let offset = if part[axis] == 1. { -layout.offset[axis] } else { layout.offset[axis] };
            room.position[axis] + (room.size[axis] - size[axis]) * part[axis] + offset
        })
    };
    let end = room.end();
    let into = |at: f32, axis: usize| at.min(end[axis] - size[axis]).max(room.position[axis]);
    nodes[child].position = match layout.place {
        Place::Flow => return,
        Place::Cover => [0.; 2],
        Place::Parent(anchor) | Place::Screen(anchor) => anchored(anchor),
        Place::Point(at) => {
            // To the other side of the pointer if there is no room.
            let y = if at.y + size[1] > end.y && at.y - size[1] >= room.position.y { at.y - size[1] } else { at.y };
            [into(at.x, 0), into(y, 1)]
        }
        Place::Beside(target) => {
            let target = nodes[target as usize].rect();
            let gap = layout.offset.y;
            let below = target.end().y + gap;
            let above = target.position.y - gap - size[1];
            let y = if below + size[1] > end.y && above >= room.position.y { above } else { below };
            let x = target.position.x + (target.size.x - size[0]) * part(layout.align_self.unwrap_or_default());
            [into(x, 0), into(y, 1)]
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree from `(depth, layout, own size)`.
    fn tree(list: &[(usize, Layout, [f32; 2])]) -> Vec<Node> {
        let mut nodes: Vec<Node> = list
            .iter()
            .map(|(_, layout, own)| Node { layout: *layout, own: *own, own_least: own[0], ..Node::default() })
            .collect();
        for i in 0..list.len() {
            let end = (i + 1..list.len()).find(|&k| list[k].0 <= list[i].0).unwrap_or(list.len());
            nodes[i].end = end as u32;
            if end > i + 1 {
                nodes[i].flags |= is::CONTAINER;
            }
        }
        nodes
    }
    use crate::node::Layout;
    fn solve(nodes: &mut [Node], width: f32, height: f32) -> Vec<[f32; 4]> {
        let area = Area { size: [width, height], inset: [0.; 4], scale: 1. };
        Solver::default().solve(nodes, area, |_, _, _| None);
        nodes.iter().map(|n| [n.position[0], n.position[1], n.size[0], n.size[1]]).collect()
    }
    fn row() -> Layout {
        Layout { flow: Flow::Row, ..Layout::default() }
    }
    fn sized(width: Length, height: Length) -> Layout {
        Layout { size: [width, height], ..Layout::default() }
    }

    #[test]
    fn growing_children_share_by_weight_and_respect_limits() {
        let root = Layout { gap: [10., 0.], pad: [5., 5., 5., 5.], ..row() };
        let capped = Layout { max: [40., f32::INFINITY], ..sized(Length::Grow(1.), Length::Auto) };
        let mut nodes = tree(&[
            (0, root, [0.; 2]),
            (1, sized(Length::Grow(1.), Length::Auto), [0., 20.]),
            (1, sized(Length::Grow(3.), Length::Auto), [0., 20.]),
            (1, capped, [0., 20.]),
            (1, sized(Length::Px(50.), Length::Auto), [0., 20.]),
        ]);
        let at = solve(&mut nodes, 330., 60.);
        // 330 - 10 - 30 - 50 = 240, of which the capped one takes 40.
        assert_eq!(at[1], [5., 20., 50., 20.]);
        assert_eq!(at[2], [65., 20., 150., 20.]);
        assert_eq!(at[3], [225., 20., 40., 20.]);
        assert_eq!(at[4], [275., 20., 50., 20.]);
    }

    #[test]
    fn others_give_way_only_down_to_their_least() {
        let mut nodes =
            tree(&[(0, row(), [0.; 2]), (1, Layout::default(), [100., 9.]), (1, Layout::default(), [100., 9.])]);
        nodes[1].own_least = 20.;
        nodes[2].own_least = 90.;
        let at = solve(&mut nodes, 155., 20.);
        assert_eq!((at[1][2], at[2][2]), (60., 95.));
        let at = solve(&mut nodes, 60., 20.);
        assert_eq!((at[1][2], at[2][2]), (20., 90.), "it overflows, and `problems` tells of it");
    }

    #[test]
    fn a_wrapping_row_is_as_high_as_its_lines() {
        let wrap = Layout { wrap: true, gap: [10., 5.], ..row() };
        let list: Vec<_> = [(0, Layout::default(), [0.; 2]), (1, wrap, [0.; 2])]
            .into_iter()
            .chain((0..5).map(|_| (2, Layout::default(), [40., 20.])))
            .chain([(1, Layout::default(), [10., 10.])])
            .collect();
        let at = solve(&mut tree(&list), 150., 300.);
        assert_eq!(at[1][3], 45.);
        assert_eq!(at[5], [0., 25., 40., 20.]);
        assert_eq!(at[7][1], 45., "what follows is under all lines");
    }

    #[test]
    fn a_grid_has_columns_as_wide_as_their_widest_cell() {
        let grid = Layout { flow: Flow::Grid(2), gap: [10., 5.], ..Layout::default() };
        let mut nodes = tree(&[
            (0, grid, [0.; 2]),
            (1, Layout::default(), [30., 10.]),
            (1, sized(Length::Grow(1.), Length::Auto), [5., 20.]),
            (1, Layout::default(), [50., 10.]),
            (1, Layout::default(), [5., 10.]),
        ]);
        let at = solve(&mut nodes, 200., 100.);
        assert_eq!(at[1], [0., 5., 50., 10.]);
        assert_eq!(at[2], [60., 0., 140., 20.]);
        assert_eq!(at[4], [60., 25., 140., 10.]);
    }

    #[test]
    fn scrolling_content_keeps_its_size_and_its_offset_stays_inside() {
        let scroll = Layout { scroll: [false, true], ..sized(Length::Px(50.), Length::Px(30.)) };
        let mut nodes =
            tree(&[(0, Layout::default(), [0.; 2]), (1, scroll, [0.; 2]), (2, Layout::default(), [10., 80.])]);
        nodes[1].offset = [0., 500.];
        let at = solve(&mut nodes, 100., 100.);
        assert_eq!(nodes[1].offset[1], 50.);
        assert_eq!(at[2], [0., -50., 50., 80.]);
        assert_eq!(nodes[2].visible().size.y, 30.);
    }

    #[test]
    fn anchors_keep_to_the_safe_edges_and_menus_turn_around() {
        let corner =
            Layout { place: Place::Parent(Anchor::BottomRight), offset: Vec2::new(3., 4.), ..Layout::default() };
        let menu = Layout { place: Place::Beside(1), offset: Vec2::new(0., 2.), ..Layout::default() };
        let mut nodes = tree(&[(0, Layout::default(), [0.; 2]), (1, corner, [20., 10.]), (1, menu, [5., 30.])]);
        let area = Area { size: [200., 100.], inset: [8., 8., 8., 8.], scale: 1. };
        Solver::default().solve(&mut nodes, area, |_, _, _| None);
        assert_eq!(nodes[1].position, [200. - 8. - 20. - 3., 100. - 8. - 10. - 4.]);
        assert_eq!(nodes[2].position, [169., 78. - 2. - 30.], "above, because there is no room below");
        assert_eq!(nodes[2].size[0], 20., "as wide as what it belongs to");
    }

    #[test]
    fn edges_are_whole_device_pixels_without_gaps() {
        let thirds = sized(Length::Grow(1.), Length::Px(10.));
        let mut nodes = tree(&[(0, row(), [0.; 2]), (1, thirds, [0.; 2]), (1, thirds, [0.; 2]), (1, thirds, [0.; 2])]);
        let area = Area { size: [100., 10.], inset: [0.; 4], scale: 1.5 };
        Solver::default().solve(&mut nodes, area, |_, _, _| None);
        for pair in nodes[1..].windows(2) {
            assert_eq!(pair[0].position[0] + pair[0].size[0], pair[1].position[0]);
            assert!((pair[1].position[0] * 1.5).fract().abs() < 1e-4);
        }
    }
}
