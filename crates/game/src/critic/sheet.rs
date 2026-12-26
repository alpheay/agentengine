//! The whole run on one picture, with a number at each place that has a flaw. The numbers are those of the report.
use super::tape::Moment;
use super::{Critique, Flaw};
use crate::frame::fonts;
use crate::game::Game;
use crate::host::Host;
use crate::picture::{Pixels, Shot};
use agentengine_canvas::{Align, Canvas, Fonts, StyleBox, Tessellator, rasterize};
use agentengine_core::{Color, Fault, Rect2, Result, Transform2D, Vec2};
use std::collections::BTreeMap;
use std::path::Path;

const COLUMNS: u32 = 3;
const CELLS: usize = 12;
const WIDE: u32 = 640;
/// Of one line of the list below, and its letters.
const LINE: f32 = 27.;
const LETTERS: u16 = 18;
const LINES: usize = 24;

const BAD: u32 = 0xff4d5eff;
const NOTE: u32 = 0xffc53dff;

/// A picture of the run: its tick, another window than that of the game, and whether the words are longer.
type Cell = (u64, Option<[u32; 2]>, bool);
fn cell_of(flaw: &Flaw) -> Cell {
    (flaw.tick, flaw.window, flaw.longer)
}

/// Which pictures are shown: first those with a flaw at a place, the worst first, then those where something happens,
/// and the rest evenly.
fn chosen(critique: &Critique) -> BTreeMap<Cell, String> {
    let [first, last] = critique.ticks;
    let mut own: BTreeMap<Cell, String> = BTreeMap::new();
    let mut all: BTreeMap<u64, String> = BTreeMap::new();
    let inside = |tick: u64| (first..=last).contains(&tick);
    let placed = critique.flaws.iter().filter(|one| one.at.is_some());
    let others = critique.flaws.iter().filter(|one| one.at.is_none() && one.is_bad());
    for flaw in placed.chain(others).filter(|one| inside(one.tick)) {
        if all.len() + own.len() >= CELLS * 2 / 3 {
            continue;
        }
        let what = match flaw.window {
            Some([w, h]) => format!("a window of {w}x{h}"),
            None if flaw.longer => "longer words".into(),
            None => {
                all.entry(flaw.tick).or_default();
                continue;
            }
        };
        // Three of them say enough about other windows.
        if own.len() < 3 || own.contains_key(&cell_of(flaw)) {
            own.insert(cell_of(flaw), what);
        }
    }
    let most = CELLS - own.len();
    for (tick, what) in critique.facts.moments.iter().filter(|(tick, _)| inside(*tick)) {
        if let Some(text) = all.get_mut(tick) {
            text.clone_from(what);
        } else if all.len() < most * 3 / 4 && all.keys().all(|old| old.abs_diff(*tick) > 20) {
            all.insert(*tick, what.clone());
        }
    }
    // Then into the longest gap.
    while all.len() < most {
        let ends: Vec<u64> = [first].into_iter().chain(all.keys().copied()).chain([last]).collect();
        let Some(gap) = ends.windows(2).max_by_key(|gap| gap[1] - gap[0]) else { break };
        if gap[1] - gap[0] < 8 {
            break;
        }
        let near = |tick: u64| all.contains_key(&tick);
        let next = match (near(gap[0]), near(gap[1])) {
            (false, _) => gap[0],
            (_, false) => gap[1],
            _ => gap[0].midpoint(gap[1]),
        };
        all.insert(next, String::new());
    }
    own.extend(all.into_iter().map(|(tick, what)| ((tick, None, false), what)));
    own
}

/// How large a window is in a cell, and where it begins there.
fn fitted(window: [u32; 2], cell: [u32; 2]) -> ([u32; 2], [u32; 2]) {
    let part = (cell[0] as f32 / window[0].max(1) as f32).min(cell[1] as f32 / window[1].max(1) as f32);
    let size = [0, 1].map(|i| ((window[i] as f32 * part).round() as u32).clamp(1, cell[i]));
    (size, [0, 1].map(|i| (cell[i] - size[i]) / 2))
}

pub(super) struct Pen<'a> {
    pub canvas: Canvas,
    pub fonts: &'a mut Fonts,
}
impl Pen<'_> {
    pub fn wide(&mut self, text: &str, size: u16) -> f32 {
        self.fonts.get_string_size(fonts::TEXT, text, Align::Left, -1., size).map_or(0., |size| size.x)
    }
    pub fn write(&mut self, text: &str, at: Vec2, size: u16, color: Color) {
        self.canvas.draw_string(fonts::TEXT, at, text, Align::Left, -1., size, color);
    }
    /// A number in a filled circle, with its middle here.
    fn number(&mut self, number: usize, at: Vec2, color: Color) {
        let text = number.to_string();
        let half = Vec2::new(8. + 5. * text.len() as f32, 12.);
        let around = Rect2 { position: at - half, size: half * 2. };
        let style = StyleBox { fill: color, radius: [12.; 4], ..StyleBox::default() };
        self.canvas.draw_style_box(&style, around);
        let wide = self.wide(&text, 17);
        self.write(&text, at + Vec2::new(-wide * 0.5, 6.), 17, Color::hex(0x101014ff));
    }
    /// Not wider than this, with three dots for what is left out.
    pub fn cut(&mut self, text: &str, most: f32) -> String {
        if self.wide(text, LETTERS) <= most {
            return text.to_owned();
        }
        let letters: Vec<char> = text.chars().collect();
        let (mut low, mut high) = (0, letters.len());
        while low + 1 < high {
            let middle = (low + high) / 2;
            let part: String = letters[..middle].iter().collect();
            if self.wide(&(part + "..."), LETTERS) <= most { low = middle } else { high = middle }
        }
        letters[..low].iter().collect::<String>().trim_end().to_owned() + "..."
    }
}

impl<G: Game> Host<G> {
    /// Draw the run once more, with the marks, and write it into a PNG.
    pub(crate) fn critic_sheet(&mut self, critique: &Critique, file: &Path) -> Result<()> {
        let tape = self.tape.take().ok_or_else(|| Fault::new("nobody has written down what was played"))?;
        let done = self.sheet_of(critique, &tape);
        self.tape = Some(tape);
        done?.write_png(file)
    }

    fn sheet_of(&mut self, critique: &Critique, tape: &super::Tape<G>) -> Result<Pixels> {
        let wanted = chosen(critique);
        let [w, h] = critique.size.map(|side| side.max(1) as f32);
        // A tall window gets smaller cells and not a sheet that nobody can look at.
        let wide = if h > w { WIDE / 2 } else { WIDE };
        let size = [wide, (wide as f32 * h / w).round().max(1.) as u32];
        let (mut shown, mut cells): (Vec<Cell>, Vec<Pixels>) = (Vec::new(), Vec::new());
        self.size = critique.size;
        self.replay(tape, &mut |host: &mut Self, moment: Moment| {
            for cell in wanted.keys().filter(|one| one.0 == moment.tick) {
                if shown.contains(cell) {
                    continue;
                }
                let window = cell.1.unwrap_or(critique.size);
                let (part, from) = fitted(window, size);
                (host.size, host.menu.longer) = (window, cell.2);
                let picture = host.take(&Shot::new(part));
                (host.size, host.menu.longer) = (critique.size, false);
                let picture = picture?;
                let mut whole =
                    Pixels { width: size[0], height: size[1], rgba: vec![0; (size[0] * size[1] * 4) as usize] };
                for (row, line) in picture.rgba.chunks_exact(part[0] as usize * 4).enumerate() {
                    let at = (((from[1] as usize + row) * size[0] as usize) + from[0] as usize) * 4;
                    whole.rgba[at..at + line.len()].copy_from_slice(line);
                }
                shown.push(*cell);
                cells.push(whole);
            }
            Ok(shown.len() < wanted.len())
        })?;
        let columns = if h > w { COLUMNS * 2 } else { COLUMNS };
        let mut sheet = Pixels::contact_sheet(&cells, columns)?;
        let mut pen = Pen { canvas: Canvas::default(), fonts: self.composer.fonts()? };
        let corner = |cell: usize| {
            let (column, row) = (cell as u32 % columns, cell as u32 / columns);
            Vec2::new((column * size[0]) as f32, (row * size[1]) as f32)
        };
        let ink = |bad: bool| Color::hex(if bad { BAD } else { NOTE });
        let mut without = vec![0.; shown.len()];
        // The worst lies on top.
        for (i, flaw) in critique.flaws.iter().enumerate().rev() {
            let Some(cell) = shown.iter().position(|cell| *cell == cell_of(flaw)) else { continue };
            let from = corner(cell);
            let color = ink(flaw.is_bad());
            let Some([x, y, wide, high]) = flaw.at else {
                // It belongs to the moment and to no place.
                let at = from + Vec2::new(size[0] as f32 - 20. - without[cell], 18.);
                without[cell] += 34.;
                pen.number(i + 1, at, color);
                continue;
            };
            let window = flaw.window.unwrap_or(critique.size);
            let (own, first) = fitted(window, size);
            let part = Vec2::splat(own[0] as f32 / window[0].max(1) as f32);
            let first = Vec2::new(first[0] as f32, first[1] as f32);
            let place = Rect2 {
                position: first + Vec2::new(x as f32, y as f32) * part - Vec2::splat(3.),
                size: Vec2::new(wide as f32, high as f32) * part + Vec2::splat(6.),
            };
            // What is outside is shown at the edge.
            let edge = Vec2::new(size[0] as f32, size[1] as f32);
            let start = place.position.max(Vec2::splat(1.)).min(edge - Vec2::splat(12.));
            let end = place.end().min(edge - Vec2::splat(1.)).max(start + Vec2::splat(10.));
            let rect = Rect2 { position: from + start, size: end - start };
            pen.canvas.draw_rect(rect, Color::hex(0x000000b0), false, 5., false);
            pen.canvas.draw_rect(rect, color, false, 2.5, false);
            let above = if start.y > 26. { start.y - 12. } else { (end.y + 13.).min(edge.y - 13.) };
            pen.number(i + 1, from + Vec2::new((start.x + 13.).min(edge.x - 20.), above), color);
        }
        for (cell, one) in shown.iter().enumerate() {
            let (what, tick) = (&wanted[one], one.0);
            let text = if what.is_empty() { format!("tick {tick}") } else { format!("tick {tick}: {what}") };
            let at = corner(cell) + Vec2::new(0., size[1] as f32 - 26.);
            let wide = pen.wide(&text, 16) + 16.;
            pen.canvas.draw_rect(
                Rect2 { position: at, size: Vec2::new(wide, 26.) },
                Color::hex(0x101014d0),
                true,
                -1.,
                false,
            );
            pen.write(&text, at + Vec2::new(8., 18.), 16, Color::WHITE);
            // A thin line between the pictures.
            let edges = Rect2 { position: corner(cell), size: Vec2::new(size[0] as f32, size[1] as f32) };
            pen.canvas.draw_rect(edges, Color::hex(0x101014ff), false, 2., false);
        }
        let top = sheet.height as f32 + 14.;
        let rows = critique.flaws.len().clamp(1, LINES);
        let edge = sheet.width as f32;
        for (i, flaw) in critique.flaws.iter().take(LINES).enumerate() {
            let middle = top + LINE * (i as f32 + 0.5);
            pen.number(i + 1, Vec2::new(28., middle), ink(flaw.is_bad()));
            let when = if shown.contains(&cell_of(flaw)) { format!(" (tick {})", flaw.tick) } else { String::new() };
            let text = pen.cut(&format!("{}{when}: {}", flaw.about.name(), flaw.what), edge - 90.);
            pen.write(&text, Vec2::new(60., middle + 6.), LETTERS, Color::hex(0xe8e8ecff));
        }
        if critique.flaws.is_empty() {
            pen.write("nothing was found", Vec2::new(20., top + 20.), LETTERS, Color::hex(0xe8e8ecff));
        }
        let more = critique.flaws.len().saturating_sub(LINES);
        let mut high = (LINE * rows as f32 + 28.) as u32;
        if more > 0 {
            let at = Vec2::new(60., top + LINE * rows as f32 + 20.);
            pen.write(&format!("and {more} more in the report"), at, LETTERS, Color::hex(0xb0b0b8ff));
            high += LINE as u32;
        }
        let Pen { canvas, fonts } = pen;
        sheet.rgba.extend([0x18, 0x18, 0x1c, 0xff].repeat((high * sheet.width) as usize));
        sheet.height += high;
        // Cells that stay empty.
        for pixel in sheet.rgba.as_chunks_mut::<4>().0 {
            if pixel[3] == 0 {
                *pixel = [0x18, 0x18, 0x1c, 0xff];
            }
        }
        let mut tessellator = Tessellator::default();
        let geometry = tessellator.tessellate(&canvas, Transform2D::IDENTITY, Some(fonts))?;
        let (width, height) = (sheet.width as usize, sheet.height as usize);
        rasterize(geometry, width, height, &mut sheet.rgba, &fonts.atlases, |_| None)?;
        Ok(sheet)
    }
}
