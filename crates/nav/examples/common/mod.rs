//! A small drawing board for overlays, and a level to walk in. No graphics card is needed.
#![allow(dead_code)]
use agentengine_core::math::real;
use agentengine_core::{Aabb, Color, Result, Vec2, Vec3};
use agentengine_nav::{Grid, Overlay, Piece};
use agentengine_testkit::Image;
use agentengine_world::Random;

/// Where the picture is taken from.
#[derive(Clone, Copy)]
pub enum View {
    /// From above, with -Z at the top.
    Above,
    /// From the front and above, so that heights can be seen.
    Slanted,
}

/// Draw an overlay so that it fills a picture.
pub fn draw(overlay: &Overlay, view: View, width: u32) -> Image {
    let flat = |p: Vec3| match view {
        View::Above => Vec2::new(p.x, p.z),
        View::Slanted => Vec2::new(p.x + p.z * 0.35, p.z * 0.6 - p.y),
    };
    let points: Vec<Vec2> = overlay.lines.iter().flat_map(|line| [flat(line.from), flat(line.to)]).collect();
    let low = points.iter().fold(Vec2::INF, |low, p| low.min(*p));
    let high = points.iter().fold(-Vec2::INF, |high, p| high.max(*p));
    let scale = f64::from(width - 20) / (high.x() - low.x()).max(0.1);
    let height = ((high.y() - low.y()) * scale) as u32 + 20;
    let mut rgba = [18, 20, 26, 255].repeat((width * height) as usize);
    for line in &overlay.lines {
        let [from, to] = [line.from, line.to].map(|p| (flat(p) - low) * scale + Vec2::splat(10.));
        let steps = (to - from).length().ceil().max(1.);
        for i in 0..=steps as u32 {
            let at = from.lerp(to, f64::from(i) / steps);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (at.x.floor() as i32 + dx, at.y.floor() as i32 + dy);
                if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                    continue;
                }
                // How much of this pixel the point covers.
                let cover = (1. - (at.x - x as f32).abs()).max(0.) * (1. - (at.y - y as f32).abs()).max(0.);
                let place = (y as u32 * width + x as u32) as usize * 4;
                for (value, new) in rgba[place..place + 3].iter_mut().zip([line.color.r, line.color.g, line.color.b]) {
                    *value = (f32::from(*value) + (new * 255. - f32::from(*value)) * cover) as u8;
                }
            }
        }
    }
    Image { width, height, rgba }
}

/// Several pictures of the same width on one, in columns.
pub fn sheet(images: &[Image], columns: usize) -> Image {
    let wide = images[0].width;
    let mut heights = vec![0; columns];
    let mut places = Vec::new();
    for image in images {
        let column = (0..columns).min_by_key(|column| heights[*column]).unwrap_or(0);
        places.push((column as u32 * wide, heights[column]));
        heights[column] += image.height;
    }
    let (width, height) = (wide * columns as u32, heights.into_iter().max().unwrap_or(0));
    let mut rgba = [40, 42, 50, 255].repeat((width * height) as usize);
    for (image, (left, top)) in images.iter().zip(places) {
        for (y, row) in image.rgba.chunks((image.width * 4) as usize).enumerate() {
            let first = (((top + y as u32) * width + left) * 4) as usize;
            rgba[first..first + row.len()].copy_from_slice(row);
        }
    }
    Image { width, height, rgba }
}

pub fn save(name: &str, image: &Image) -> Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| "target/nav".into());
    std::fs::create_dir_all(&folder)?;
    let path = format!("{folder}/{name}.png");
    image.write_png(&path)?;
    println!("{path}");
    Ok(())
}

pub fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
pub fn block(x: f32, y: f32, z: f32, wide: f32, high: f32, deep: f32) -> Piece {
    Piece::block(Aabb::new(v(x, y, z), v(wide, high, deep)))
}
/// A surface over a square grid with a height for each point.
pub fn terrain(low: Vec2, size: f32, parts: u32, height: impl Fn(f32, f32) -> f32) -> Piece {
    let step = size / parts as f32;
    let mut points = Vec::new();
    for z in 0..=parts {
        for x in 0..=parts {
            let (x, z) = (low.x + x as f32 * step, low.y + z as f32 * step);
            points.push(v(x, height(x, z), z));
        }
    }
    let mut triangles = Vec::new();
    for z in 0..parts {
        for x in 0..parts {
            let a = z * (parts + 1) + x;
            let (b, c, d) = (a + 1, a + parts + 1, a + parts + 2);
            triangles.extend([a, c, b, b, c, d]);
        }
    }
    Piece::triangles(&points, &triangles)
}
pub fn hills(x: f32, z: f32) -> f32 {
    let wave = |v: f32, long: f64| real::sin(f64::from(v) / long);
    (wave(x, 9.) * wave(z, 7.) * 2.5 + wave(x + z, 4.) * 0.4) as f32
}
/// A round pillar of triangles.
pub fn pillar(center: Vec3, radius: f32, height: f32, sides: u32) -> Piece {
    let ring = |i: u32| Vec2::from_angle(f64::from(i) / f64::from(sides) * std::f64::consts::TAU) * f64::from(radius);
    let mut points = vec![center, center + v(0., height, 0.)];
    for i in 0..sides {
        let at = center + v(ring(i).x, 0., ring(i).y);
        points.extend([at, at + v(0., height, 0.)]);
    }
    let mut triangles = Vec::new();
    for i in 0..sides {
        let (a, b) = (2 + i * 2, 2 + (i + 1) % sides * 2);
        triangles.extend([a, a + 1, b, b, a + 1, b + 1, 1, b + 1, a + 1]);
    }
    Piece::triangles(&points, &triangles).solid()
}

/// Rooms with doors, stairs to a gallery, a bridge, round pillars, a pond and a hill.
pub fn village() -> Vec<(String, Piece)> {
    let mut pieces = vec![(
        "ground".to_owned(),
        terrain(Vec2::ZERO, 50., 25, |x, z| if x > 30. && z > 26. { hills(x - 30., z - 26.) * 0.8 } else { 0. }),
    )];
    let mut add = |name: &str, piece: Piece| pieces.push((format!("{name} {}", pieces.len()), piece));
    // A house with two rooms and three doors.
    for (x, z, wide, deep) in [
        (4., 4., 14., 0.4),
        (4., 14., 6., 0.4),
        (11.4, 14., 6.6, 0.4),
        (4., 4., 0.4, 10.),
        (18., 4., 0.4, 4.),
        (18., 9.4, 0.4, 5.),
        (11., 4., 0.3, 3.),
        (11., 8.4, 0.3, 5.6),
    ] {
        add("wall", block(x, 0., z, wide, 3., deep));
    }
    for i in 0..10 {
        add("step", block(24. + i as f32 * 0.35, 0., 6., 0.35, (i + 1) as f32 * 0.3, 2.));
    }
    add("gallery", block(27.5, 2.8, 5., 12., 0.2, 4.));
    add("bridge", block(39.5, 2.8, 6.2, 6., 0.2, 1.8));
    add("tower", block(45.5, 0., 4., 4., 3., 6.));
    let mut random = Random::new(3);
    for _ in 0..14 {
        let (x, z) = (random.range(3., 27.) as f32, random.range(18., 47.) as f32);
        add("pillar", pillar(v(x, 0., z), random.range(0.3, 1.8) as f32, 3., 12));
    }
    let center = v(30., 0., 20.);
    add("pond", pillar(center, 3.5, 0.02, 16).area("water"));
    pieces.push(("mud".to_owned(), Piece::zone(Aabb::new(v(20., -1., 12.), v(6., 3., 5.)), "mud")));
    pieces
}

/// Lines a little above a path.
pub fn path(overlay: &mut Overlay, points: impl Iterator<Item = Vec3>, color: Color) {
    let points: Vec<Vec3> = points.map(|p| p + v(0., 0.1, 0.)).collect();
    points.windows(2).for_each(|leg| overlay.line(leg[0], leg[1], color));
}

/// Houses with alleys between them that are one cell wide, and gardens with high grass.
pub fn town() -> Result<Grid> {
    let rows = [
        "................................",
        ".######.######..................",
        ".#....#.#....#...55555555.......",
        ".#...........#...55555555.......",
        ".#....#.#....#...55555555..####.",
        ".######.###.##.............#..#.",
        "...........................#....",
        "..##..##..##..##..##..##...#..#.",
        "..##..##..##..##..##..##...####.",
        "................................",
        ".#.#.#.#.#.#.#.#.#.#.#.#.#.#.#..",
        "................................",
        ".###############.##############.",
        ".#.............#.#............#.",
        ".#...555555......#............#.",
        ".#...555555....#.#............#.",
        ".#.............#.....55555....#.",
        ".###.###########.#######.######.",
        "................................",
    ];
    Grid::from_rows(&rows)
}
