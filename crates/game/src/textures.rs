//! Pictures of files for the renderer and for sprites, and the patterns that need no file.
use agentengine_assets::{Format, Texture as Stored};
use agentengine_core::{Fault, Result};
use agentengine_render::{Format as Pixel, Pixels, Texture, TextureKind};
use agentengine_sprite::Image;

/// The largest level for a sprite, which makes its own smaller ones.
pub fn image(file: &str, stored: &Stored) -> Result<Image> {
    check(file, stored)?;
    let bytes = stored.width as usize * stored.height as usize * 4;
    Ok(Image { width: stored.width, height: stored.height, rgba: stored.data()[..bytes].to_vec() })
}

fn check(file: &str, stored: &Stored) -> Result<()> {
    if stored.format != Format::Rgba8 || stored.layers != 1 {
        return Err(Fault::new("only a single picture without block compression can be shown here")
            .at(format!("assets/{file}"), 0)
            .fix("change its recipe in assets.toml, or leave it out"));
    }
    Ok(())
}

pub fn convert(file: &str, stored: &Stored) -> Result<Texture> {
    check(file, stored)?;
    let pixels = Pixels {
        size: [stored.width, stored.height, 1],
        kind: TextureKind::D2,
        format: Pixel::Rgba8,
        bytes: stored.data().to_vec(),
    };
    Texture::mipmapped(pixels, stored.levels)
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
