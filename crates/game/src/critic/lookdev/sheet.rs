//! The stills beside the game on one picture, with the colors of both and what was measured. For whoever judges by eye.
use super::super::sheet::Pen;
use super::colors::{self, Fit};
use super::measure::{Tones, cells, tones};
use super::{Limits, Look, Lookdev, short};
use crate::dye::shown;
use crate::picture::Pixels;
use agentengine_canvas::{Canvas, Fonts, Tessellator, rasterize};
use agentengine_core::{Color, Rect2, Result, Transform2D, Vec2};

const WIDE: u32 = 640;
/// A tall picture gets smaller, and not a sheet that nobody can look at.
const HIGH: u32 = 480;
const GAP: u32 = 8;
/// Under each picture: its colors as a bar, and a line of text.
const BAR: f32 = 18.;
const UNDER: u32 = 50;
const LINE: f32 = 24.;
const LETTERS: u16 = 16;

const GROUND: [u8; 4] = [0x18, 0x18, 0x1c, 0xff];
const INK: u32 = 0xe8e8ecff;
const GOOD: u32 = 0x6fd08cff;
const BAD: u32 = 0xff4d5eff;
/// What is black, grey or white in the bar, and what is no color of the palette.
const PLAIN: u32 = 0x707078ff;
const OTHER: u32 = 0xff30ffff;

fn rect(x: f32, y: f32, wide: f32, high: f32) -> Rect2 {
    Rect2 { position: Vec2::new(x, y), size: Vec2::new(wide, high) }
}

/// The same picture in another size. Each pixel is the mean of what it covers.
fn scaled(picture: &Pixels, [width, height]: [u32; 2]) -> Pixels {
    let from = [picture.width, picture.height].map(|side| side as usize);
    let part = |i: u32, side: u32, of: usize| {
        let start = i as usize * of / side as usize;
        start..((i as usize + 1) * of).div_ceil(side as usize).clamp(start + 1, of)
    };
    let pixels = picture.rgba.as_chunks::<4>().0;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let rows = part(y, height, from[1]);
        for x in 0..width {
            let columns = part(x, width, from[0]);
            let mut sum = [0u32; 4];
            for row in rows.clone() {
                for pixel in &pixels[row * from[0] + columns.start..row * from[0] + columns.end] {
                    let alpha = u32::from(pixel[3]);
                    (0..3).for_each(|i| sum[i] += u32::from(pixel[i]) * alpha);
                    sum[3] += alpha;
                }
            }
            let count = (rows.len() * columns.len()) as u32;
            // What was cut out shows the ground of the sheet.
            let color = |i: usize| (sum[i] + u32::from(GROUND[i]) * (255 * count - sum[3])) / (255 * count);
            rgba.extend([color(0) as u8, color(1) as u8, color(2) as u8, 255]);
        }
    }
    Pixels { width, height, rgba }
}

fn fitted(picture: &Pixels) -> [u32; 2] {
    let part = (f64::from(WIDE) / f64::from(picture.width)).min(f64::from(HIGH) / f64::from(picture.height));
    [picture.width, picture.height].map(|side| ((f64::from(side) * part).round() as u32).max(1))
}

/// How much of a picture each color of the palette has, black and grey and white, and the others.
fn shares(limits: &Limits, picture: &Pixels) -> Vec<(Color, f32)> {
    let mut palette = limits.palette();
    let cells: Vec<_> = cells(picture).into_iter().map(|(color, _)| color).collect();
    if palette.is_empty() {
        palette = colors::find(&cells).into_iter().map(|(color, _)| color).collect();
    }
    let mut counts = vec![0u32; palette.len() + 2];
    for color in &cells {
        let at = match colors::fit(&palette, *color) {
            Fit::Own(i) => i,
            Fit::Plain => palette.len(),
            Fit::Other => palette.len() + 1,
        };
        counts[at] += 1;
    }
    let inks = palette.into_iter().map(shown).chain([Color::hex(PLAIN), Color::hex(OTHER)]);
    inks.zip(counts).map(|(ink, count)| (ink, count as f32 / cells.len().max(1) as f32)).collect()
}

/// The first still and the game side by side, more stills below, and then the list of what was measured.
pub fn draw(all: &Lookdev, limits: &Limits, look: &Look, stills: &[Pixels], fonts: &mut Fonts) -> Result<Pixels> {
    let game = (format!("the game, tick {}", all.tick), &look.picture);
    let mut shown: Vec<(String, &Pixels)> = limits.stills.iter().cloned().zip(stills).collect();
    shown.insert(shown.len().min(1), game);
    let mine = shown.len().min(2) - 1;
    let columns = shown.len().min(2) as u32;
    let small: Vec<Pixels> = shown.iter().map(|(_, picture)| scaled(picture, fitted(picture))).collect();
    let rows: Vec<u32> = small.chunks(2).map(|row| row.iter().map(|one| one.height).max().unwrap_or(0)).collect();
    let width = GAP + columns * (WIDE + GAP);
    let pictures: u32 = GAP + rows.iter().map(|high| high + UNDER).sum::<u32>();
    let height = pictures + (all.checks.len() as f32 * LINE) as u32 + GAP * 2;
    let mut sheet = Pixels { width, height, rgba: GROUND.repeat((width * height) as usize) };
    let mut pen = Pen { canvas: Canvas::default(), fonts };
    for (i, (name, picture)) in shown.iter().enumerate() {
        let small = &small[i];
        let left = GAP + (i as u32 % 2) * (WIDE + GAP);
        let top = GAP + rows[..i / 2].iter().map(|high| high + UNDER).sum::<u32>();
        for (row, line) in small.rgba.chunks_exact(small.width as usize * 4).enumerate() {
            let at = ((top as usize + row) * width as usize + left as usize) * 4;
            sheet.rgba[at..at + line.len()].copy_from_slice(line);
        }
        let under = (top + rows[i / 2]) as f32;
        let mut x = left as f32;
        for (ink, share) in shares(limits, picture) {
            pen.canvas.draw_rect(rect(x, under + 4., share * WIDE as f32, BAR), ink, true, -1., false);
            x += share * WIDE as f32;
        }
        let Tones { brightness, dark, bright } = tones(picture);
        let numbers = [brightness, dark, bright].map(short);
        let text = format!("{name}: brightness {}, black {}, white {}", numbers[0], numbers[1], numbers[2]);
        let text = pen.cut(&text, WIDE as f32 - 8.);
        pen.write(&text, Vec2::new(left as f32, under + BAR + 21.), LETTERS, Color::hex(INK));
    }
    // Where nobody sees the player.
    if let Some(check) = all.checks.iter().find(|check| check.limit == "contrast" && !check.good) {
        let part = small[mine].width as f32 / look.picture.width.max(1) as f32;
        let left = (GAP + mine as u32 * (WIDE + GAP)) as f32;
        for (edge, _) in look.edges.iter().filter(|(edge, _)| check.least.is_some_and(|least| edge.contrast() < least))
        {
            let wide = look.picture.width.max(1) as usize;
            let [x, y] = [edge.at % wide, edge.at / wide].map(|v| v as f32 * part);
            pen.canvas.draw_rect(rect(left + x - 1., GAP as f32 + y - 1., 2., 2.), Color::hex(BAD), true, -1., false);
        }
    }
    for (i, check) in all.checks.iter().enumerate() {
        let y = (pictures + GAP) as f32 + LINE * i as f32 + 16.;
        let (word, ink) = if check.good { ("ok", GOOD) } else { ("FAIL", BAD) };
        pen.write(word, Vec2::new(GAP as f32, y), LETTERS, Color::hex(ink));
        let more = if check.what.is_empty() { String::new() } else { format!(": {}", check.what) };
        let text = format!("{} {}, wanted {}{more}", check.limit, check.number(), check.wanted());
        let text = pen.cut(&text, width as f32 - 70.);
        pen.write(&text, Vec2::new(60., y), LETTERS, Color::hex(INK));
    }
    let Pen { canvas, fonts } = pen;
    let mut tessellator = Tessellator::default();
    let geometry = tessellator.tessellate(&canvas, Transform2D::IDENTITY, Some(fonts))?;
    rasterize(geometry, width as usize, height as usize, &mut sheet.rgba, &fonts.atlases, |_| None)?;
    Ok(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_picture_has_the_same_mean_and_a_larger_one_its_own_pixels() {
        let rgba = (0..64u32).flat_map(|i| [(i * 4) as u8, 0, 255, 255]).collect();
        let picture = Pixels { width: 8, height: 8, rgba };
        let small = scaled(&picture, [2, 2]);
        assert_eq!(&small.rgba[..4], &[(13.5f32 * 4.) as u8, 0, 255, 255]);
        let large = scaled(&picture, [16, 16]);
        assert_eq!((large.rgba[4], large.rgba[8]), (0, 4));
        let cut = scaled(&Pixels { width: 1, height: 1, rgba: vec![255, 255, 255, 0] }, [1, 1]);
        assert_eq!(cut.rgba, GROUND);
    }
}
