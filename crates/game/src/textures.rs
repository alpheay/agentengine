//! Pictures of files for the renderer and for sprites, and the patterns that need no file.
use agentengine_assets::{Format, Numbers, Texture as Stored};
use agentengine_core::{Color, Fault, Result};
use agentengine_render::{Format as Pixel, Pixels, Texture, TextureKind};
use agentengine_sprite::Image;

/// The largest level for a sprite, which makes its own smaller ones.
pub fn image(file: &str, stored: &Stored) -> Result<Image> {
    check(file, stored)?;
    Ok(Image { width: stored.width, height: stored.height, rgba: stored.rgba(0, 0) })
}

fn check(file: &str, stored: &Stored) -> Result<()> {
    if stored.layers != 1 {
        return Err(Fault::new("only a single picture can be shown here")
            .at(format!("assets/{file}"), 0)
            .fix("change its recipe in assets.toml, or leave it out"));
    }
    Ok(())
}

/// `dyes` are colors that change, see [`crate::dye`].
pub fn convert(file: &str, stored: &Stored, dyes: &[crate::dye::Dye]) -> Result<Texture> {
    check(file, stored)?;
    // Blocks have no texels to change, so a picture with other colors goes without them.
    let bytes = if dyes.is_empty() {
        stored.data().to_vec()
    } else {
        let mut texels = (0..stored.levels).flat_map(|level| stored.rgba(0, level)).collect::<Vec<u8>>();
        crate::dye::dye(&mut texels, dyes);
        texels
    };
    let format = match stored.format {
        _ if !dyes.is_empty() => Pixel::Rgba8,
        Format::Rgba8 => Pixel::Rgba8,
        Format::Bc3 => Pixel::Bc3,
        Format::Bc5 => Pixel::Bc5,
        Format::Bc7 => Pixel::Bc7,
    };
    let pixels = Pixels { size: [stored.width, stored.height, 1], kind: TextureKind::D2, format, bytes };
    Texture::mipmapped(pixels, stored.levels)
}

/// A table of colors with its side, from the numbers of a `.cube` file.
pub fn lut(file: &str, table: &Numbers) -> Result<(Texture, f32)> {
    let (&[blue, green, red, 3], Some(colors)) = (&table.shape[..], table.floats()) else {
        return Err(Fault::new("this is no table of colors")
            .at(format!("assets/{file}"), 0)
            .fix("name a `.cube` file with a 3D table"));
    };
    // Half a number, for every graphics card can mix those. The picture ends at 0 and 1 anyway.
    let half = |v: f32| (((v.clamp(0., 1.) * 2f32.powi(-112)).to_bits() + 0x1000) >> 13) as u16;
    let texel = |color: &[f32]| [half(color[0]), half(color[1]), half(color[2]), half(1.)];
    let bytes = colors.chunks_exact(3).flat_map(texel).flat_map(u16::to_le_bytes).collect();
    let size = [red, green, blue].map(|side| side as u32);
    let pixels = Pixels { size, kind: TextureKind::D3, format: Pixel::Rgba16Float, bytes };
    Ok((Texture::new(pixels)?, red as f32))
}

/// Patterns that show size and motion without a file. They are bright, because the color of the material is
/// multiplied with them.
pub fn own(name: &str) -> Option<Result<Texture>> {
    const SIDE: usize = 256;
    let shade: fn(f64, f64) -> f64 = match name {
        "checker" => |x, y| if (x < 0.5) == (y < 0.5) { 1. } else { 0.82 },
        "grid" => |x, y| {
            let edge = |v: f64, n: f64, width: f64| {
                let cell = (v * n).fract();
                cell.min(1. - cell) / n < width
            };
            if edge(x, 1., 0.008) || edge(y, 1., 0.008) {
                0.7
            } else if edge(x, 4., 0.003) || edge(y, 4., 0.003) {
                0.88
            } else {
                1.
            }
        },
        "dots" => |x, y| if (x - 0.5).hypot(y - 0.5) < 0.12 { 0.7 } else { 1. },
        _ => return None,
    };
    let mut level: Vec<f64> = (0..SIDE * SIDE)
        .map(|i| {
            // Four samples make the edges smooth.
            let at = |v: usize, o: f64| (v as f64 + o) / SIDE as f64;
            let (x, y) = (i % SIDE, i / SIDE);
            [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .iter()
                .map(|(a, b)| shade(at(x, *a), at(y, *b)) * 0.25)
                .sum()
        })
        .collect();
    let (mut bytes, mut side, mut levels) = (Vec::new(), SIDE, 0);
    loop {
        for v in &level {
            let v = (v * 255.).round() as u8;
            bytes.extend([v, v, v, 255]);
        }
        levels += 1;
        if side == 1 {
            break;
        }
        side /= 2;
        level = (0..side * side)
            .map(|i| {
                let (x, y) = (2 * (i % side), 2 * (i / side));
                let row = side * 2;
                (level[y * row + x] + level[y * row + x + 1] + level[(y + 1) * row + x] + level[(y + 1) * row + x + 1])
                    * 0.25
            })
            .collect();
    }
    let size = [SIDE as u32, SIDE as u32, 1];
    Some(Texture::mipmapped(Pixels { size, kind: TextureKind::D2, format: Pixel::Rgba8, bytes }, levels))
}

/// Tiles for a map without a file: `sets = ["blocks"]`. Each terrain has a tile for every way in which its
/// neighbours can lie.
pub const BLOCKS: &str = r#"
grid = { size = [16, 16] }
terrains.grass = { kind = "blob", tiles = "0-46", tags = ["solid"] }
terrains.stone = { kind = "blob", tiles = "47-93", tags = ["solid"] }
terrains.water = { kind = "blob", tiles = "94-140", tags = ["water"] }
terrains.floor = { kind = "blob", tiles = "141-187" }
"#;

pub fn blocks() -> Image {
    const SIDE: u32 = 16;
    // The neighbours around the clock from above, as bits. A corner only counts between two sides.
    let counts = |mask: &u32| (0..4).all(|i| mask & 2 << (2 * i) == 0 || mask >> (2 * i) & 1 == 1 && beside(*mask, i));
    let masks: Vec<u32> = (0..256).filter(counts).collect();
    Image::from_fn(SIDE * masks.len() as u32, SIDE * 4, |x, y| {
        let mask = masks[(x / SIDE) as usize];
        block(y / SIDE, mask, (x % SIDE) as i32, (y % SIDE) as i32)
    })
}

/// Whether the side after a corner is there too.
fn beside(mask: u32, corner: u32) -> bool {
    mask >> ((2 * corner + 2) % 8) & 1 == 1
}

fn block(kind: u32, mask: u32, x: i32, y: i32) -> Color {
    const LAST: i32 = 15;
    let open = |bit: u32| mask & bit == 0;
    let (up, right, down, left) = (open(1), open(4), open(16), open(64));
    // How far it is to the nearest edge on each side, or far away if the terrain goes on there.
    let to = |open: bool, distance: i32| if open { distance } else { 99 };
    let (top, sides, bottom) = (to(up, y), to(left, x).min(to(right, LAST - x)), to(down, LAST - y));
    let grain = (x * 7 + y * 13 + x * y * 3 + (x ^ y) * 5) % 11;
    let shade = |color: &str, by: f32| {
        let color = Color::html(color);
        Color::new(color.r * by, color.g * by, color.b * by, color.a)
    };
    let round =
        [(up, left, x, y), (up, right, LAST - x, y), (down, left, x, LAST - y), (down, right, LAST - x, LAST - y)];
    if round.iter().any(|(a, b, x, y)| *a && *b && x + y < 2) && kind != 3 {
        return Color::new(0., 0., 0., 0.);
    }
    // Where two sides go on and the corner between them does not.
    let inner = !up && ((!left && open(128) && x < 3) || (!right && open(2) && x > LAST - 3)) && y < 3;
    match kind {
        0 => {
            let blades = 4 + (x * 5 + x / 3) % 3;
            match top {
                0 => Color::html("#a4dd6c"),
                1 => Color::html("#86c95a"),
                _ if top < blades => shade("#5fa84a", if (x + y) % 5 == 0 { 0.93 } else { 1. }),
                _ if top == blades => Color::html("#4a3527"),
                _ if inner => Color::html("#5fa84a"),
                _ if sides == 0 || bottom == 0 => Color::html("#4f3829"),
                _ => shade(
                    "#73513a",
                    if grain == 0 {
                        0.84
                    } else if grain == 5 {
                        1.12
                    } else {
                        1.
                    },
                ),
            }
        }
        1 => {
            let row = y / 8;
            let seam = y % 8 == 7 || (x + row * 8) % 16 == 15;
            match (top, sides, bottom) {
                (0, ..) => Color::html("#b3bccb"),
                (_, 0, _) | (_, _, 0) => Color::html("#4a5161"),
                _ if seam => Color::html("#596173"),
                _ if y % 8 == 0 => Color::html("#8a93a5"),
                _ => shade("#7a8394", if grain == 0 { 0.92 } else { 1. }),
            }
        }
        2 => match top {
            0 | 1 => Color::new(0.75, 0.93, 1., 0.9),
            _ => Color::new(0.2, 0.5, 0.85, if grain == 3 { 0.7 } else { 0.62 }),
        },
        _ => {
            let edge = top.min(sides).min(bottom) == 0;
            let seam = x == LAST || y == LAST;
            shade(
                "#5b6472",
                if edge {
                    0.72
                } else if seam {
                    0.88
                } else if grain == 0 {
                    0.96
                } else {
                    1.
                },
            )
        }
    }
}
