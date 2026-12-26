//! What a picture measures: how bright it is, its colors, its light, and whether the player stands out in it.
use crate::dye::{Seen, of_light};
use crate::picture::Pixels;
use agentengine_core::Color;
use agentengine_render::{Values, look};
use std::array::from_fn;
use std::sync::LazyLock;

/// Cells in the height of a picture. Nobody tells smaller spots of color apart.
const ROWS: u32 = 240;
/// Of 255. What is as dark or as bright in all three colors has no drawing in it any more.
const BLACK: u8 = 3;
const WHITE: u8 = 252;
/// So many places along an outline tell enough of it.
const EDGES: usize = 1500;
/// Of whom fewer pixels are seen has no outline.
const SMALL: usize = 60;

static LINEAR: LazyLock<[f64; 256]> =
    LazyLock::new(|| from_fn(|i| f64::from(Color::new(i as f32 / 255., 0., 0., 1.).srgb_to_linear().r)));

fn linear([r, g, b, _]: [u8; 4]) -> [f64; 3] {
    [r, g, b].map(|v| LINEAR[usize::from(v)])
}
/// Stills can be cut out of something larger.
fn is_there([.., a]: [u8; 4]) -> bool {
    a >= 128
}
fn part(count: u64, of: u64) -> f64 {
    count as f64 / of.max(1) as f64
}

/// From 0 to 1: the mean brightness, and which part is only black and only white.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tones {
    pub brightness: f64,
    pub dark: f64,
    pub bright: f64,
}

pub fn tones(picture: &Pixels) -> Tones {
    let [mut sum, mut count, mut dark, mut bright] = [0u64; 4];
    for pixel in picture.rgba.as_chunks::<4>().0.iter().filter(|pixel| is_there(**pixel)) {
        let [r, g, b, _] = *pixel;
        sum += 2126 * u64::from(r) + 7152 * u64::from(g) + 722 * u64::from(b);
        count += 1;
        dark += u64::from(r.max(g).max(b) <= BLACK);
        bright += u64::from(r.min(g).min(b) >= WHITE);
    }
    Tones { brightness: part(sum, count * 10_000 * 255), dark: part(dark, count), bright: part(bright, count) }
}

/// The colors of a picture in small squares, and the pixel in the middle of each.
pub fn cells(picture: &Pixels) -> Vec<(Seen, usize)> {
    let [w, h] = [picture.width, picture.height].map(|side| side as usize);
    let side = picture.height.div_ceil(ROWS).max(1) as usize;
    let pixels = picture.rgba.as_chunks::<4>().0;
    let mut all = Vec::with_capacity((w / side + 1) * (h / side + 1));
    for top in (0..h).step_by(side) {
        for left in (0..w).step_by(side) {
            let (mut sum, mut count) = ([0.; 3], 0.);
            for row in top..(top + side).min(h) {
                for pixel in pixels[row * w + left..row * w + (left + side).min(w)].iter().filter(|p| is_there(**p)) {
                    let light = linear(*pixel);
                    (0..3).for_each(|i| sum[i] += light[i]);
                    count += 1.;
                }
            }
            if count > 0. {
                let middle = (top + side / 2).min(h - 1) * w + (left + side / 2).min(w - 1);
                all.push((of_light(sum.map(|v| v / count)), middle));
            }
        }
    }
    all
}

/// How many times as much light the bright places have as those in shadow: nine tenths of what is lit have less light
/// than the first, one tenth less than the second. `None` when hardly anything is lit.
pub fn key_to_fill(values: &Values) -> Option<f64> {
    let lit = values.light.iter().zip(&values.is).filter(|(_, is)| **is & (look::KNOWN | look::UNLIT) == look::KNOWN);
    let mut lit: Vec<f32> = lit.map(|([r, g, b], _)| 0.2126 * r + 0.7152 * g + 0.0722 * b).collect();
    if lit.len() * 50 < values.light.len().max(50) {
        return None;
    }
    let mut at = |tenth: usize| {
        let place = lit.len() * tenth / 10;
        f64::from(*lit.select_nth_unstable_by(place, f32::total_cmp).1)
    };
    let (key, fill) = (at(9), at(1));
    // Less than this is black on every screen.
    Some(key.max(0.002) / fill.max(0.002))
}

/// A place on the outline of somebody.
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    /// The pixel just outside.
    pub at: usize,
    pub inside: Seen,
    pub outside: Seen,
}
impl Edge {
    /// 0 is no difference at all, 1 is that of black and white.
    pub fn contrast(&self) -> f64 {
        (0..3).map(|i| (self.inside[i] - self.outside[i]).powi(2)).sum::<f64>().sqrt()
    }
}

/// The colors on both sides of the outline of whom `own` has. `distance` is empty in a flat picture.
pub fn outline(picture: &Pixels, own: &[bool], distance: &[f32]) -> Vec<Edge> {
    let [w, h] = [picture.width, picture.height].map(|side| side as usize);
    let pixels = picture.rgba.as_chunks::<4>().0;
    if own.len() != pixels.len() || own.iter().filter(|own| **own).count() < SMALL {
        return Vec::new();
    }
    // Whoever stands before the player cuts a piece out of them, and that is no outline.
    let is_before = |other: usize, one: usize| match (distance.get(other), distance.get(one)) {
        (Some(other), Some(one)) => *other < one * 0.97,
        _ => false,
    };
    let mut pairs = Vec::new();
    for at in 0..w * h {
        let next = [(at % w + 1 < w).then_some(at + 1), (at / w + 1 < h).then_some(at + w)];
        for next in next.into_iter().flatten().filter(|next| own[*next] != own[at]) {
            let (inner, outer) = if own[at] { (at, next) } else { (next, at) };
            if !is_before(outer, inner) {
                pairs.push((inner, outer));
            }
        }
    }
    // Where two colors meet, a pixel has some of both. Such a one counts only for somebody as thin as that.
    let mixed = |at: usize| {
        let (x, y) = (at % w, at / w);
        let near = [
            (x > 0).then(|| at - 1),
            (x + 1 < w).then_some(at + 1),
            (y > 0).then(|| at - w),
            (y + 1 < h).then_some(at + w),
        ];
        near.into_iter().flatten().any(|near| own[near] != own[at])
    };
    let reach = (h / 180).max(2);
    let every = pairs.len().div_ceil(EDGES).max(1);
    let edge = |&(inner, outer): &(usize, usize)| {
        let (x, y) = (outer % w, outer / w);
        let mut sums = [([0.; 3], 0.); 2];
        for row in y.saturating_sub(reach)..=(y + reach).min(h - 1) {
            for column in x.saturating_sub(reach)..=(x + reach).min(w - 1) {
                let at = row * w + column;
                if !own[at] && is_before(at, inner) {
                    continue;
                }
                let (color, weight) = (of_light(linear(pixels[at])), if mixed(at) { 0.001 } else { 1. });
                let (sum, all) = &mut sums[usize::from(!own[at])];
                (0..3).for_each(|i| sum[i] += color[i] * weight);
                *all += weight;
            }
        }
        let [inside, outside] = sums.map(|(sum, all): ([f64; 3], f64)| sum.map(|v| v / all.max(1e-9)));
        Edge { at: outer, inside, outside }
    };
    pairs.iter().step_by(every).map(edge).collect()
}

/// What three quarters of an outline have at least. A figure may lose a leg in the shadow, and is still seen.
pub fn contrast(edges: &[Edge]) -> Option<f64> {
    let mut all: Vec<f64> = edges.iter().map(Edge::contrast).collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 4).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(size: [u32; 2], color: impl Fn(u32, u32) -> [u8; 4]) -> Pixels {
        let [width, height] = size;
        let rgba = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| color(x, y)).collect();
        Pixels { width, height, rgba }
    }

    #[test]
    fn a_picture_is_as_bright_as_its_mean_and_what_is_cut_out_does_not_count() {
        let half = |x: u32, _| if x < 50 { [255; 4] } else { [0, 0, 0, 255] };
        assert_eq!(tones(&picture([100, 40], half)), Tones { brightness: 0.5, dark: 0.5, bright: 0.5 });
        let out = |x: u32, _| if x < 50 { [128, 128, 128, 255] } else { [0; 4] };
        let cut = tones(&picture([100, 40], out));
        assert!((cut.brightness - 0.502).abs() < 0.001 && cut.dark == 0., "{cut:?}");
        assert_eq!(cells(&picture([100, 480], out)).len(), 25 * 240);
    }

    #[test]
    fn light_is_measured_only_where_something_is_lit() {
        let (known, unlit) = (look::KNOWN, look::KNOWN | look::UNLIT);
        let light = [vec![[4.; 3]; 20], vec![[1.; 3]; 20], vec![[99.; 3]; 20], vec![[0.; 3]; 20]].concat();
        let is = [vec![known; 40], vec![unlit; 20], vec![0; 20]].concat();
        let ratio = key_to_fill(&Values { light: light.clone(), is, ..Values::default() });
        assert!((ratio.unwrap() - 4.).abs() < 1e-6, "{ratio:?}");
        assert_eq!(key_to_fill(&Values { light, is: vec![0; 80], ..Values::default() }), None);
    }

    /// A grey square before a wall that is light on the left and as grey as itself on the right.
    #[test]
    fn the_contrast_is_that_along_the_outline() {
        let inside = |x: u32, y: u32| (40..80).contains(&x) && (40..80).contains(&y);
        let draw = |near: u8, far: u8| {
            // Far away from the square there is every contrast, and it helps nobody.
            picture([120, 120], move |x, y| match (inside(x, y), (30..90).contains(&x) && (30..90).contains(&y)) {
                (true, _) => [90, 90, 90, 255],
                (_, true) => [near, near, near, 255],
                _ => [far, far, far, 255],
            })
        };
        let own: Vec<bool> = (0..120 * 120).map(|at| inside(at % 120, at / 120)).collect();
        let of = |picture: &Pixels, distance: &[f32]| contrast(&outline(picture, &own, distance));
        assert!(of(&draw(90, 255), &[]).unwrap() < 0.01);
        assert!(of(&draw(240, 90), &[]).unwrap() > 0.4);
        // Somebody nearer covers a part. That edge is not the one of the square.
        let near: Vec<f32> = (0..120 * 120).map(|at| if at % 120 >= 80 { 1. } else { 5. }).collect();
        let all = outline(&draw(240, 90), &own, &[]).len();
        assert_eq!(outline(&draw(240, 90), &own, &near).len(), all * 3 / 4);
        assert!(outline(&draw(240, 90), &vec![false; 120 * 120], &[]).is_empty());
    }
}
