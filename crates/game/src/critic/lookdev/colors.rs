//! Colors as people see them and call them, and how much of a picture each of them has.
use crate::dye::{Seen, seen, shown};
use agentengine_core::Color;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// What people say when they point at a color. The first four have none.
const NAMES: [(&str, u32); 39] = [
    ("black", 0x0c0c0cff),
    ("dark-grey", 0x4a4a4aff),
    ("grey", 0x8c8c8cff),
    ("white", 0xf6f6f6ff),
    ("red", 0xd02a2aff),
    ("maroon", 0x6a1c20ff),
    ("rust", 0xa8482aff),
    ("coral", 0xf07a62ff),
    ("terracotta", 0xc06c4cff),
    ("brick", 0x8c5048ff),
    ("orange", 0xee8a2aff),
    ("amber", 0xf6b62cff),
    ("gold", 0xc89a34ff),
    ("yellow", 0xf4e23cff),
    ("cream", 0xf5e8c4ff),
    ("sand", 0xd8bf8cff),
    ("tan", 0xb08e66ff),
    ("brown", 0x74502fff),
    ("dark-brown", 0x3c2a1cff),
    ("olive", 0x84822cff),
    ("lime", 0xa4d63aff),
    ("green", 0x4a9a40ff),
    ("dark-green", 0x24452aff),
    ("sage", 0x94a888ff),
    ("mint", 0xa4e0c0ff),
    ("teal", 0x227c7cff),
    ("dark-teal", 0x163c40ff),
    ("turquoise", 0x48ccc0ff),
    ("light-blue", 0x90c4eaff),
    ("blue", 0x2f64ceff),
    ("navy", 0x1c2a54ff),
    ("steel-blue", 0x4278a0ff),
    ("slate", 0x66708cff),
    ("purple", 0x743cacff),
    ("dark-purple", 0x36244eff),
    ("lavender", 0xb8a8e0ff),
    ("magenta", 0xd22ca4ff),
    ("pink", 0xf2a4c0ff),
    ("mauve", 0x8c6880ff),
];

static SEEN: LazyLock<Vec<(&str, Seen)>> =
    LazyLock::new(|| NAMES.iter().map(|(name, color)| (*name, seen(Color::hex(*color)))).collect());

/// More words that a palette can use. Each is near one above, and a picture is told with those.
const ALSO: [(&str, u32); 13] = [
    ("beige", 0xe0ccacff),
    ("bronze", 0x94703cff),
    ("copper", 0xb86c3cff),
    ("crimson", 0xb01c34ff),
    ("cyan", 0x34c4e4ff),
    ("forest-green", 0x2c5c34ff),
    ("indigo", 0x34308cff),
    ("khaki", 0xb0a468ff),
    ("ochre", 0xc08428ff),
    ("peach", 0xf8c0a0ff),
    ("sky-blue", 0x78b4e4ff),
    ("violet", 0x8a4cc8ff),
    ("wine", 0x702438ff),
];

/// How much sooner another hue is another color beside red than beside blue.
const RED: f64 = 1.3;
/// Two colors that are nearer than this are one in more or less light.
const SAME: f64 = 0.058;

pub fn names() -> impl Iterator<Item = &'static str> {
    NAMES.iter().chain(&ALSO).map(|(name, _)| *name)
}

/// One of the names, or `#rrggbb`.
pub fn parse(text: &str) -> Option<Seen> {
    let known = NAMES.iter().chain(&ALSO).find(|(name, _)| *name == text).map(|(_, color)| Color::hex(*color));
    known.or_else(|| (text.starts_with('#') && Color::html_is_valid(text)).then(|| Color::html(text))).map(seen)
}

pub fn code(color: Seen) -> String {
    format!("#{}", shown(color).to_html(false))
}

/// What people would call it.
pub fn name(color: Seen) -> &'static str {
    let far = |other: Seen| {
        let d = [0.6 * (color[0] - other[0]), color[1] - other[1], color[2] - other[2]];
        d.iter().map(|d| d * d).sum::<f64>()
    };
    let all = if is_plain(color) { &SEEN[..4] } else { &SEEN[4..] };
    let near = all.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
    near.map_or("grey", |(name, _)| name)
}

fn strength(color: Seen) -> f64 {
    color[1].hypot(color[2])
}

/// Black, grey and white: nobody sees a color in it.
pub fn is_plain(color: Seen) -> bool {
    color[0] < 0.17 || strength(color) < (0.045 * color[0]).max(0.014)
}

/// How far a color is from one that is wanted, whatever light falls on it. More light makes all three numbers of a color
/// larger by one factor, so the shadow of a red wall is as red as its bright side. Only a small part of the distance is
/// that of the lightness, to tell brown from orange.
fn apart(color: Seen, wanted: Seen) -> f64 {
    let by = wanted[0] / color[0].max(0.05);
    // Less light makes the noise of a dark place no stronger than it is.
    let by = by.min(2.);
    let d = [0.12 * (color[0] - wanted[0]), color[1] * by - wanted[1], color[2] * by - wanted[2]];
    // Haze and grey light make a color weaker, and it is still the same. A stronger one is another: yellow is no sand.
    let (along, own) = (strength(wanted), strength(color) * by);
    let turn = ((d[1] * d[1] + d[2] * d[2]) - (along - own).powi(2)).max(0.);
    let counts = if own < along { 0.13 } else { 0.45 };
    // Red ends soon: a little nearer to orange it is terracotta or rust. Blue and green are called so for much longer.
    let red = (0.89 * wanted[1] + 0.45 * wanted[2]) / along.max(1e-6);
    let narrow = if red > 0. { (2. * red * red - 1.).max(0.) } else { 0. };
    (d[0] * d[0] + (1. + RED * narrow) * turn + counts * (along - own).powi(2)).sqrt()
}

/// What a color of a picture is for a palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// One of its colors.
    Own(usize),
    /// Black, grey or white, which no palette has to name.
    Plain,
    Other,
}

pub fn fit(palette: &[Seen], color: Seen) -> Fit {
    let plain = is_plain(color);
    let far = |wanted: Seen| if plain { (color[0] - wanted[0]).abs() * 0.4 } else { apart(color, wanted) };
    let near = palette.iter().enumerate().filter(|(_, wanted)| is_plain(**wanted) == plain);
    let near = near.map(|(i, wanted)| (far(*wanted), i)).min_by(|a, b| a.0.total_cmp(&b.0));
    match near {
        Some((far, i)) if far < SAME => Fit::Own(i),
        _ if plain => Fit::Plain,
        _ => Fit::Other,
    }
}

/// The colors that make a picture, the largest first, and then what is small and strong. Each has the part of the picture
/// that is nearest to it.
pub fn find(colors: &[Seen]) -> Vec<(Seen, f64)> {
    const MAIN: usize = 4;
    let mut heaps: Vec<(Seen, f64)> = Vec::new();
    let mut by_name: BTreeMap<&str, (Seen, f64)> = BTreeMap::new();
    for color in colors.iter().filter(|color| !is_plain(**color)) {
        let heap = by_name.entry(name(*color)).or_insert(([0.; 3], 0.));
        (0..3).for_each(|i| heap.0[i] += color[i]);
        heap.1 += 1.;
    }
    let mut all: Vec<(Seen, f64)> = by_name.into_values().map(|(sum, n)| (sum.map(|v| v / n), n)).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (color, count) in all {
        match heaps.iter_mut().find(|heap| apart(color, heap.0) < SAME) {
            Some(heap) => {
                let whole = heap.1 + count;
                (0..3).for_each(|i| heap.0[i] = (heap.0[i] * heap.1 + color[i] * count) / whole);
                heap.1 = whole;
            }
            None => heaps.push((color, count)),
        }
    }
    let part = |count: f64| count / colors.len().max(1) as f64;
    heaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (main, small): (Vec<_>, Vec<_>) = heaps.into_iter().partition(|heap| part(heap.1) >= 0.05);
    let left: Vec<(Seen, f64)> = main.iter().skip(MAIN).chain(&small).copied().collect();
    let mut chosen: Vec<Seen> = main.iter().take(MAIN).map(|heap| heap.0).collect();
    let strong = left.into_iter().filter(|heap| strength(heap.0) > 0.11 && part(heap.1) >= 0.003);
    let mut strong: Vec<(Seen, f64)> = strong.collect();
    strong.sort_by(|a, b| (strength(b.0) * b.1.sqrt()).total_cmp(&(strength(a.0) * a.1.sqrt())));
    for (color, _) in strong.into_iter().take(2) {
        if chosen.iter().all(|own| apart(color, *own) > 1.3 * SAME) {
            chosen.push(color);
        }
    }
    let mut counts = vec![0.; chosen.len()];
    for color in colors {
        if let Fit::Own(i) = fit(&chosen, *color) {
            counts[i] += 1.;
        }
    }
    chosen.into_iter().zip(counts).map(|(color, count)| (color, part(count))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dye::of_light;

    /// A color of a name in so much light.
    fn lit(name: &str, light: f64) -> Seen {
        let color = NAMES.iter().find(|(own, _)| *own == name).map(|(_, color)| Color::hex(*color).srgb_to_linear());
        let color = color.unwrap();
        of_light([color.r, color.g, color.b].map(|v| f64::from(v) * light))
    }

    #[test]
    fn a_color_is_called_by_its_own_name() {
        for (color, _) in NAMES {
            assert_eq!(name(lit(color, 1.)), color);
        }
        assert_eq!(parse("#ff0000").map(name), Some("red"));
        assert_eq!(["sky-blue", "wine"].map(|word| parse(word).map(name)), [Some("light-blue"), Some("maroon")]);
        assert!(parse("teel").is_none() && parse("#12").is_none() && parse("ff0000").is_none());
        assert_eq!(parse(&code(lit("teal", 1.))).map(name), Some("teal"));
    }

    #[test]
    fn a_color_stays_itself_in_the_shadow_and_others_do_not_become_it() {
        let words = ["teal", "sand", "red"].map(|name| lit(name, 1.));
        for (i, name) in ["teal", "sand", "red"].into_iter().enumerate() {
            for light in [0.35, 0.6, 1., 1.3] {
                assert_eq!(fit(&words, lit(name, light)), Fit::Own(i), "{name} in {light}");
            }
        }
        for other in ["green", "purple", "blue", "pink", "yellow", "navy", "terracotta"] {
            assert_eq!(fit(&words, lit(other, 1.)), Fit::Other, "{other}");
        }
        assert_eq!(fit(&words, lit("grey", 0.5)), Fit::Plain);
        assert_eq!(fit(&[lit("white", 1.)], lit("white", 0.9)), Fit::Own(0), "somebody can ask for snow");
    }

    #[test]
    fn a_picture_is_told_in_few_colors_and_a_small_strong_one_is_not_lost() {
        let light = |i: u32| 0.5 + 0.5 * f64::from(i % 10) / 10.;
        let picture =
            (0..1000).map(|i| lit(["teal", "sand", "red"][usize::from(i > 600) + usize::from(i > 990)], light(i)));
        let found = find(&picture.collect::<Vec<_>>());
        let told: Vec<(&str, i64)> =
            found.iter().map(|(color, share)| (name(*color), (share * 100.).round() as i64)).collect();
        assert_eq!(told.iter().map(|one| one.1).collect::<Vec<_>>(), [60, 39, 1], "{told:?}");
        assert!(told[0].0.contains("teal") && told[2].0.contains("red"), "{told:?}");
    }
}
