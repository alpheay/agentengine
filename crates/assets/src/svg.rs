//! Vector images, drawn once when they are cooked.
use crate::texture::WIDEST;
use agentengine_core::{Fault, Result};
use resvg::{tiny_skia, usvg};

/// The renderer looks at only four lines per texel, which shows on shallow
/// edges. Drawn this many times larger and averaged, edges are smooth.
const FINER: u32 = 4;

/// Width, height and RGBA texels that are not multiplied by alpha.
pub(crate) fn draw(bytes: &[u8], scale: f32) -> Result<(u32, u32, Vec<u8>)> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &usvg::Resolvers::default())
        .map_err(|e| Fault::new(e.to_string()))?;
    let size = tree.size();
    let (width, height) = ((size.width() * scale).round() as u32, (size.height() * scale).round() as u32);
    if width.max(height) > WIDEST / FINER {
        return Err(Fault::new(format!("a picture of {width} x {height}")).fix("set a smaller size or scale"));
    }
    let canvas =
        width.checked_mul(FINER).zip(height.checked_mul(FINER)).and_then(|(w, h)| tiny_skia::Pixmap::new(w, h));
    let mut canvas = canvas
        .ok_or_else(|| Fault::new(format!("{width} x {height} texels")).fix("set a sensible width and height"))?;
    let scale = scale * FINER as f32;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut canvas.as_mut());

    let mut texels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            texels.extend(average(&canvas, x, y));
        }
    }
    Ok((width, height, texels))
}

/// The mean of a block of samples. They are multiplied by alpha, so clear ones
/// do not darken the colour.
fn average(canvas: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
    let mut sum = [0u32; 4];
    for row in y * FINER..(y + 1) * FINER {
        let start = (row * canvas.width() + x * FINER) as usize * 4;
        for sample in canvas.data()[start..start + FINER as usize * 4].as_chunks::<4>().0 {
            (0..4).for_each(|c| sum[c] += u32::from(sample[c]));
        }
    }
    let alpha = sum[3];
    let samples = FINER * FINER;
    let colour = |c: usize| (sum[c] * 255 + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
    [colour(0), colour(1), colour(2), ((alpha + samples / 2) / samples) as u8]
}
