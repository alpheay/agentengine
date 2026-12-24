//! The icon of a game, in the sizes and formats that the systems want.
use crate::picture::{Pixels, encode};
use agentengine_core::{Color, Result};
use std::path::Path;

/// The own `icon.png` of a game, beside its Cargo.toml or in `assets`, or one that is made up from its name.
pub fn of(folder: &Path, name: &str) -> Result<Pixels> {
    for file in ["icon.png", "assets/icon.png"] {
        let file = folder.join(file);
        if file.is_file() {
            return Pixels::read_png(&file).map_err(|fault| fault.at(file.display().to_string(), 0));
        }
    }
    Ok(made(name))
}

/// A cube on a coloured ground. Another name gives another colour, so that two games are not mixed up.
fn made(name: &str) -> Pixels {
    const SIDE: u32 = 512;
    let mut hash = agentengine_reflect::StateHash::new();
    hash.bytes(name.as_bytes());
    let hue = (hash.finish() % 360) as f64 / 360.;
    let (top, low) = (Color::from_hsv(hue, 0.55, 0.62), Color::from_hsv((hue + 0.08) % 1., 0.75, 0.3));
    // The three sides of a cube that one can see, as corners around its middle.
    let side = |shade: f64, corners: [[f32; 2]; 4]| (Color::rgb(shade, shade, shade), corners);
    let (w, h) = (0.27f32, 0.156f32);
    let sides = [
        side(1., [[0., -2. * h], [w, -h], [0., 0.], [-w, -h]]),
        side(0.82, [[-w, -h], [0., 0.], [0., 2. * h], [-w, h]]),
        side(0.64, [[0., 0.], [w, -h], [w, h], [0., 2. * h]]),
    ];
    let inside = |corners: &[[f32; 2]; 4], x: f32, y: f32| {
        (0..4).all(|i| {
            let ([ax, ay], [bx, by]) = (corners[i], corners[(i + 1) % 4]);
            // Corners go one way for all three, seen on a screen.
            (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.
        }) || (0..4).all(|i| {
            let ([ax, ay], [bx, by]) = (corners[i], corners[(i + 1) % 4]);
            (bx - ax) * (y - ay) - (by - ay) * (x - ax) <= 0.
        })
    };
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (x, y) = ((x as f32 + 0.5) / SIDE as f32 - 0.5, (y as f32 + 0.5) / SIDE as f32 - 0.5);
            let ground = top.lerp(low, f64::from((x + y + 1.) / 2.));
            // A little of the ground shines through, so that both belong together.
            let color = sides.iter().find(|(_, corners)| inside(corners, x, y));
            let color = color.map_or(ground, |(shade, _)| shade.lerp(ground, 0.1));
            rgba.extend([color.r, color.g, color.b, 1.].map(|part| (part.clamp(0., 1.) * 255.).round() as u8));
        }
    }
    Pixels { width: SIDE, height: SIDE, rgba }
}

/// The picture in the middle of a square, `share` of its width. Each pixel is the mean of all that lies below it.
pub fn sized(picture: &Pixels, side: u32, share: f32) -> Pixels {
    let (width, height) = (picture.width.max(1) as f32, picture.height.max(1) as f32);
    // Pixels of the picture for one of the result.
    let step = width.max(height) / (side as f32 * share);
    let start = |length: f32| length / 2. - side as f32 * step / 2.;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        let rows = weights(start(height) + y as f32 * step, step, picture.height);
        for x in 0..side {
            let columns = weights(start(width) + x as f32 * step, step, picture.width);
            let mut sum = [0f32; 4];
            for (row, down) in &rows {
                for (column, along) in &columns {
                    let at = ((row * picture.width + column) * 4) as usize;
                    let pixel = &picture.rgba[at..at + 4];
                    let weight = down * along * f32::from(pixel[3]);
                    (0..3).for_each(|c| sum[c] += f32::from(pixel[c]) * weight);
                    sum[3] += weight;
                }
            }
            let color = |c: usize| if sum[3] > 0. { (sum[c] / sum[3]).round() as u8 } else { 0 };
            rgba.extend([color(0), color(1), color(2), (sum[3] / (step * step)).round().min(255.) as u8]);
        }
    }
    Pixels { width: side, height: side, rgba }
}

/// Which pixels lie between two places, and how much of each.
fn weights(from: f32, length: f32, count: u32) -> Vec<(u32, f32)> {
    let to = from + length;
    let (first, last) = (from.floor().max(0.) as u32, to.ceil().clamp(0., count as f32) as u32);
    (first..last).map(|i| (i, (to.min(i as f32 + 1.) - from.max(i as f32)).max(0.))).collect()
}

/// As icons look on a Mac: a square without holes gets round corners and a margin. One with a shape of its own keeps it.
fn round(picture: &Pixels, side: u32) -> Pixels {
    let alpha = |x: u32, y: u32| picture.rgba[((y * picture.width + x) * 4 + 3) as usize];
    let (right, low) = (picture.width - 1, picture.height - 1);
    let full = picture.width == picture.height
        && [(0, 0), (right, 0), (0, low), (right, low)].iter().all(|(x, y)| alpha(*x, *y) == 255);
    if !full {
        return sized(picture, side, 1.);
    }
    let mut made = sized(picture, side, 0.805);
    let (middle, half, corner) = (side as f32 / 2., side as f32 * 0.4025, side as f32 * 0.18);
    for (i, pixel) in made.rgba.chunks_exact_mut(4).enumerate() {
        let away = |place: u32| ((place as f32 + 0.5 - middle).abs() - (half - corner)).max(0.);
        let (x, y) = (away(i as u32 % side), away(i as u32 / side));
        let inside = (corner - (x * x + y * y).sqrt() + 0.5).clamp(0., 1.);
        pixel[3] = (f32::from(pixel[3]) * inside).round() as u8;
    }
    made
}

fn png(picture: &Pixels) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    encode(picture, &mut bytes)?;
    Ok(bytes)
}

/// The file `icon.icns` of an application for the Mac.
pub fn icns(picture: &Pixels) -> Result<Vec<u8>> {
    // The kinds that hold a PNG. The second half is for screens with twice as many pixels.
    const KINDS: [(&[u8; 4], u32); 8] = [
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
        (b"ic14", 512),
        (b"ic10", 1024),
    ];
    let mut body = Vec::new();
    for (kind, side) in KINDS {
        let png = png(&round(picture, side))?;
        body.extend(kind);
        body.extend((png.len() as u32 + 8).to_be_bytes());
        body.extend(png);
    }
    Ok([b"icns".as_slice(), &(body.len() as u32 + 8).to_be_bytes(), &body].concat())
}

/// A compiled resource for the linker of Windows: the icon that a program shows in its window and in a folder.
pub fn res(picture: &Pixels) -> Result<Vec<u8>> {
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    let mut out = Vec::new();
    // Every file begins with an empty entry.
    entry(&mut out, 0, 0, 0, &[]);
    let sides = [16u32, 24, 32, 48, 64, 256];
    let mut group = [0u16, 1, sides.len() as u16].iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    for (side, number) in sides.into_iter().zip(1u16..) {
        let small = sized(picture, side, 1.);
        let image = if side < 256 { bitmap(&small) } else { png(&small)? };
        // 256 is written as 0.
        group.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((image.len() as u32).to_le_bytes());
        group.extend(number.to_le_bytes());
        entry(&mut out, ICON, number, 0x1010, &image);
    }
    entry(&mut out, GROUP, 1, 0x1030, &group);
    Ok(out)
}

fn entry(out: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    // A number in place of a name begins with FFFF.
    [0xFFFF, kind, 0xFFFF, name].iter().for_each(|part| out.extend(part.to_le_bytes()));
    out.extend(0u32.to_le_bytes());
    let language = if kind == 0 { 0u16 } else { 1033 };
    [flags, language].iter().for_each(|part| out.extend(part.to_le_bytes()));
    out.extend([0; 8]);
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// 32 bits for each pixel from the bottom up, and a mask that nobody looks at any more.
fn bitmap(picture: &Pixels) -> Vec<u8> {
    let side = picture.width;
    let mut out = Vec::new();
    // Twice as high, because of the mask.
    [40, side, side * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0].iter().for_each(|word: &u32| out.extend(word.to_le_bytes()));
    for row in picture.rgba.chunks_exact(side as usize * 4).rev() {
        out.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
    }
    let row = side.div_ceil(32) as usize * 4;
    out.resize(out.len() + row * side as usize, 0);
    out
}

#[test]
fn icons_have_every_size_and_keep_their_colors() {
    let made = made("hop");
    assert_ne!(made.rgba, self::made("hip").rgba);
    let small = sized(&made, 16, 1.);
    assert_eq!((small.width, small.rgba.len()), (16, 16 * 16 * 4));
    assert!(small.rgba.chunks(4).all(|pixel| pixel[3] == 255));
    // A wide picture gets empty stripes above and below, a tiny one larger pixels.
    let wide = Pixels { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 255] };
    let large = sized(&wide, 8, 1.);
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&large.rgba[(y * 8 + x) * 4..][..4]).unwrap();
    assert_eq!([at(0, 0), at(1, 3), at(6, 4)], [[0; 4], [255, 0, 0, 255], [0, 0, 255, 255]]);
    let rounded = round(&made, 128);
    assert_eq!((rounded.rgba[3], rounded.rgba[(64 * 128 + 64) * 4 + 3]), (0, 255));

    let icns = icns(&made).unwrap();
    assert_eq!(u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize, icns.len());
    let res = res(&made).unwrap();
    let (mut at, mut kinds) = (0, Vec::new());
    while at < res.len() {
        let size = u32::from_le_bytes(res[at..at + 4].try_into().unwrap()) as usize;
        kinds.push((res[at + 10], res[at + 14]));
        at = (at + 32 + size).next_multiple_of(4);
    }
    assert_eq!(kinds, [(0, 0), (3, 1), (3, 2), (3, 3), (3, 4), (3, 5), (3, 6), (14, 1)]);
}
