//! Pictures: smaller, and in a kind that takes few bytes.
use crate::options::{Kind, Options};
use agentengine_assets::{Format, Gltf};
use agentengine_core::{Fault, Result};
use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, RgbaImage, imageops::FilterType};
use std::path::Path;

pub struct Picture {
    /// What the materials call it.
    pub path: String,
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// Before and after.
    pub sizes: [[u32; 2]; 2],
}

/// The texels of a picture that a material names: inside of the model, or a file in the `folder` beside it.
pub fn texels(path: &str, gltf: &Gltf, folder: &Path) -> Result<RgbaImage> {
    if let Some((_, texture)) = gltf.images.iter().find(|(known, _)| known == path) {
        let wrong = || Fault::new(format!("the picture {path} cannot be changed"));
        if texture.format != Format::Rgba8 {
            return Err(wrong().fix("use a PNG, JPEG or WebP picture"));
        }
        return RgbaImage::from_raw(texture.width, texture.height, texture.level(0, 0).to_vec()).ok_or_else(wrong);
    }
    let bytes = std::fs::read(folder.join(path)).map_err(|e| Fault::from(e).at(path, 0))?;
    let picture = image::load_from_memory(&bytes).map_err(|e| Fault::new(e.to_string()).at(path, 0))?;
    Ok(picture.into_rgba8())
}

/// Make a picture smaller and encode it. `exact` is for numbers, such as those of a normal map.
pub fn pack(path: &str, texels: &RgbaImage, exact: bool, options: &Options) -> Result<Picture> {
    let before = [texels.width(), texels.height()];
    let factor = f64::from(options.texture) / f64::from(before[0].max(before[1]));
    let picture = if factor < 1.0 {
        let size = before.map(|side| ((f64::from(side) * factor).round() as u32).max(1));
        image::imageops::resize(texels, size[0], size[1], FilterType::Triangle)
    } else {
        texels.clone()
    };
    let after = [picture.width(), picture.height()];
    let solid = picture.pixels().all(|p| p.0[3] == 255);
    let encode = |kind: Kind| -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let whole = DynamicImage::ImageRgba8(picture.clone());
        let plain = whole.to_rgb8();
        let (texels, color) = if solid {
            (plain.as_raw(), ExtendedColorType::Rgb8)
        } else {
            (picture.as_raw(), ExtendedColorType::Rgba8)
        };
        let [w, h] = after;
        match kind {
            // A normal map shows every block of a weak JPEG.
            Kind::Jpeg => {
                let quality = if exact { options.quality.max(95) } else { options.quality };
                JpegEncoder::new_with_quality(&mut bytes, quality).write_image(&plain, w, h, ExtendedColorType::Rgb8)
            }
            Kind::Png => PngEncoder::new(&mut bytes).write_image(texels, w, h, color),
            Kind::Webp | Kind::Auto => WebPEncoder::new_lossless(&mut bytes).write_image(texels, w, h, color),
        }
        .map_err(|e| Fault::new(format!("the picture {path} cannot be written: {e}")))?;
        Ok(bytes)
    };
    let (mime, bytes) = match options.picture {
        Kind::Png => ("image/png", encode(Kind::Png)?),
        Kind::Jpeg if solid => ("image/jpeg", encode(Kind::Jpeg)?),
        Kind::Jpeg | Kind::Webp => ("image/webp", encode(Kind::Webp)?),
        Kind::Auto => {
            let webp = encode(Kind::Webp)?;
            let jpeg = if solid { encode(Kind::Jpeg)? } else { Vec::new() };
            if solid && jpeg.len() * 4 < webp.len() * 3 { ("image/jpeg", jpeg) } else { ("image/webp", webp) }
        }
    };
    let name = path.rsplit(['#', '/']).next().unwrap_or(path);
    let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned();
    Ok(Picture { path: path.to_owned(), name, mime, bytes, sizes: [before, after] })
}
