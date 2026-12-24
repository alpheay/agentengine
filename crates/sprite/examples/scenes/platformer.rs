//! Pixel art: terrain that chooses its tiles, a sky in layers, an animated hero, water that moves.
use crate::Made;
use crate::paint::*;
use agentengine_core::{Color, Vec2};
use agentengine_sprite::*;
use agentengine_world::{Transform2, World};

const HEAD: &str = "
    ....hhhh....
    ...hhhhhh...
    ..hhhhhhhh..
    ..hhhsssh...
    ..hhsskss...
    ..hhsskss...
    ...hsssss...
    ....sss.....
    ...rwrrr....
    ..rrwwrrr...
";
const LEGS: [&str; 5] = [
    // Standing.
    "..srrrrrrs..\n..sbbbbbbs..\n...bbbbbb...\n...bbb.bb...\n...bb..bb...\n...oo..ooo..",
    // Running.
    ".ssrrrrrr...\n.s.bbbbbss..\n...bbbbbb...\n..bbb..bbb..\n.obb....bbo.\n.oo......oo.",
    "..srrrrrs...\n..sbbbbbs...\n...bbbbb....\n....bbbb....\n...oobb.....\n...o.ooo....",
    "...srrrrrs..\n..ssbbbbb.s.\n...bbbbbb...\n..bbb..bbb..\n.obb....bbo.\n.oo......oo.",
    "..srrrrrs...\n..sbbbbbs...\n...bbbbb....\n....bbbb....\n....bboo....\n....ooo.o...",
];

fn hero() -> Image {
    let colors = [
        ('h', hex("#5a2f22")),
        ('s', hex("#f2b98c")),
        ('k', hex("#22202c")),
        ('r', hex("#d8443f")),
        ('w', hex("#f7e9c8")),
        ('b', hex("#36508c")),
        ('o', hex("#2c2433")),
    ];
    let mut image = Image::new(12 * 5, 16);
    for (i, legs) in LEGS.iter().enumerate() {
        image.paste(&Image::from_text(HEAD, &colors), i as u32 * 12, 0);
        image.paste(&Image::from_text(legs, &colors), i as u32 * 12, 10);
    }
    image
}

/// Earth with grass on it, for each way its neighbours can lie.
fn ground() -> Image {
    let blob = blob();
    let (earth, dark, grass) = (hex("#8a5a3c"), hex("#5d3a2e"), hex("#6bb03f"));
    let mut image = Image::new(16 * 8, 16 * 7);
    for (number, sum) in blob.iter().enumerate() {
        let has = |bit: u8| sum & bit != 0;
        let tile = Image::from_fn(16, 16, |px, py| {
            let (x, y) = (px as i32, py as i32);
            let far = |open: bool, distance: i32| if open { distance } else { 99 };
            let corner = |bit: u8, a: u8, b: u8, x: i32, y: i32| far(!has(bit) && has(a) && has(b), x.max(y));
            let side = far(!has(4), 15 - x).min(far(!has(64), x)).min(far(!has(16), 15 - y));
            let inner = corner(2, 1, 4, 15 - x, y).min(corner(128, 64, 1, x, y));
            // Round at the outside.
            let round = |open: bool, x: i32, y: i32| open && x + y < 3;
            if round(!has(1) && !has(64), x, y)
                || round(!has(1) && !has(4), 15 - x, y)
                || round(!has(16) && !has(64), x, 15 - y)
                || round(!has(16) && !has(4), 15 - x, 15 - y)
            {
                return Color::TRANSPARENT;
            }
            let top = far(!has(1), y).min(inner);
            let blades = 4 + (grain(x, 7) * 3.) as i32;
            if top == 0 {
                lit(grass, 1.35)
            } else if top < blades {
                lit(grass, if top == blades - 1 { 0.72 } else { 0.92 + grain(x, y) * 0.2 })
            } else {
                // Pebbles, and darker towards the borders.
                let stone = hills(x as f32 + 40., y as f32 + 9., 4.);
                let color = if stone > 0.78 {
                    lit(earth, 1.22)
                } else if stone < 0.22 {
                    lit(earth, 0.85)
                } else {
                    earth
                };
                match side {
                    0 => dark,
                    1 => mix(color, dark, 0.45),
                    _ if top == blades => mix(color, dark, 0.6),
                    _ => color,
                }
            }
        });
        image.paste(&tile, number as u32 % 8 * 16, number as u32 / 8 * 16);
    }
    image
}

/// Four frames of a surface that moves, a tile below it, and a plank.
fn extras() -> Image {
    let water = Color::new(0.12, 0.4, 0.7, 0.93);
    let mut image = Image::new(16 * 6, 16);
    for frame in 0..4 {
        let tile = Image::from_fn(16, 16, |x, y| {
            let wave = ((x as f32 + frame as f32 * 4.) * std::f32::consts::TAU / 16.).sin() * 1.3 + 3.;
            match y as f32 - wave.round() {
                d if d < 0. => Color::TRANSPARENT,
                d if d < 1. => Color::new(0.92, 0.98, 1., 0.95),
                d if d < 2. => Color::new(0.5, 0.8, 0.98, 0.85),
                _ => water,
            }
        });
        image.paste(&tile, frame * 16, 0);
    }
    image.paste(&Image::from_fn(16, 16, |_, _| water), 64, 0);
    let wood = hex("#b98248");
    let plank = Image::from_fn(16, 16, |x, y| match (x, y) {
        (_, 6..) => Color::TRANSPARENT,
        (_, 0) => lit(wood, 1.3),
        (_, 5) => lit(wood, 0.55),
        (0 | 8, _) => lit(wood, 0.6),
        _ => lit(wood, 0.9 + grain(x as i32 / 3, y as i32) * 0.2),
    });
    image.paste(&plank, 80, 0);
    image
}

/// A ridge that fits to itself at both ends.
fn ridge(width: u32, height: u32, rough: f32, color: Color, foot: Color) -> Image {
    let line = |x: u32| {
        let t = x as f32 / width as f32 * std::f32::consts::TAU;
        let wave = |n: f32, start: f32| (t * n + start).sin() / n.sqrt();
        let peak = |n: f32, start: f32| 1. - ((t * n + start).sin()).abs() * 1.6;
        height as f32
            * (0.42
                - 0.13 * (wave(2., 0.4) + wave(5., 2.) * rough)
                - 0.12 * rough * (peak(3., 0.) + 0.5 * peak(7., 1.)))
    };
    Image::from_fn(width, height, |x, y| {
        let depth = y as f32 - line(x);
        if depth < 0. {
            return Color::TRANSPARENT;
        }
        let light = if line(x + 4) > line(x) && rough > 0.5 && depth < 40. { 0.88 } else { 1. };
        // Steps in place of a gradient, as an artist would do it.
        let steps = (depth / height as f32 * 6. + grain(x as i32 / 2, y as i32 / 2) * 0.5).floor() / 6.;
        lit(mix(color, foot, steps * 1.4), light)
    })
}
fn cloud() -> Image {
    let balls = [[14., 17., 9.], [27., 12., 12.], [41., 15., 10.], [51., 19., 6.]];
    Image::from_fn(60, 26, |x, y| {
        let inside = |dy: f32| balls.iter().any(|[a, b, r]| (x as f32 - a).hypot(y as f32 - b + dy) < *r);
        match (y < 24 && inside(0.), inside(5.)) {
            (false, _) => Color::TRANSPARENT,
            (true, true) => hex("#ffffff"),
            (true, false) => hex("#cfe3f2"),
        }
    })
}
fn tree() -> Image {
    let balls = [[24., 14., 13.], [12., 23., 10.], [36., 23., 11.], [24., 26., 13.]];
    Image::from_fn(48, 64, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        let depth = balls.iter().map(|[a, b, r]| r - (fx - a).hypot(fy - b)).fold(-9., f32::max);
        let leaf = depth + grain(x as i32, y as i32) * 1.5 > 1.;
        let bright = balls.iter().any(|[a, b, r]| (fx - a + 3.).hypot(fy - b + 4.) < r * 0.62);
        if leaf {
            let speck = if grain(x as i32 / 2, y as i32 / 2) > 0.85 { 1.15 } else { 1. };
            return lit(if bright { hex("#5f9e3a") } else { hex("#3b7a3a") }, speck);
        }
        let trunk = 3. + (fy - 56.).max(0.) * 0.4;
        if y > 30 && (fx - 24.).abs() < trunk {
            lit(hex("#6b4430"), if fx < 23. { 1.2 } else { 0.85 })
        } else {
            Color::TRANSPARENT
        }
    })
}
fn coin() -> Image {
    Image::from_fn(40, 10, |x, y| {
        let wide = [4.6, 3.2, 1.2, 3.2][x as usize / 10];
        let (dx, dy) = ((x % 10) as f32 - 4.5, y as f32 - 4.5);
        match (dx / wide).hypot(dy / 4.6) {
            d if d > 1. => Color::TRANSPARENT,
            d if d > 0.72 => hex("#b96f1c"),
            _ if dx < -0.3 * wide => hex("#fff3a8"),
            _ => hex("#f8c53a"),
        }
    })
}
fn slime() -> Image {
    Image::from_fn(32, 12, |x, y| {
        let low = if x < 16 { 0. } else { 2.5 };
        let (dx, dy) = ((x % 16) as f32 - 7.5, y as f32 - 12.);
        let d = (dx / (6.5 + low * 0.4)).hypot(dy / (10. - low));
        let eye = (y as f32 - low - 5.5).abs() < 1.1 && ((dx - 1.).abs() < 0.8 || (dx - 5.).abs() < 0.8);
        match d {
            d if d > 1. => Color::TRANSPARENT,
            _ if eye => hex("#1d2440"),
            d if d > 0.86 => hex("#5a3f9e"),
            _ if dy < -6.5 + low && dx < 0. => hex("#d3b8ff"),
            _ => hex("#9a74e0"),
        }
    })
}

const LEVEL: &str = "
..............................
..............................
..............................
..............................
...................===........
..............................
...........====..........ggggg
.........................ggggg
gg.....................ggggggg
ggg..................ggggggggg
gggggg.....gg.......gggggggggg
gggggggggggggg~~~~~~gggggggggg
gggggggggggggg______gggggggggg
gggggggggggggg______gggggggggg
gggggggggggggggggggggggggggggg
";

pub fn scene() -> Made {
    let art = Art::default();
    let clips = |sheet: Sheet| sheet.clip("idle", 0, 4.).clip("run", 1..5, 10.);
    art.insert("hero", hero(), clips(Sheet::grid(12, 16).pivot(0.5, 0.)))?;
    art.insert("ground", ground(), Sheet::grid(16, 16).terrain("grass", TerrainKind::Blob, 0..47, &["solid"]))?;
    let mut extra = Sheet::grid(16, 16).clip("water", 0..4, 6.).tag("solid", 5);
    extra.moving.insert(0, "water".into());
    art.insert("extras", extras(), extra)?;
    let foot = hex("#b9dcec");
    art.insert("mountains", ridge(384, 110, 1., hex("#7d9ccb"), foot), Sheet::default().pivot(0., 0.))?;
    art.insert("hills", ridge(320, 90, 0.25, hex("#74b38c"), hex("#a9d3a0")), Sheet::default().pivot(0., 0.))?;
    art.insert("cloud", cloud(), Sheet::default())?;
    art.insert("tree", tree(), Sheet::default().pivot(0.5, 0.))?;
    art.insert("coin", coin(), Sheet::grid(10, 10).clip("turn", 0..4, 8.))?;
    art.insert("slime", slime(), Sheet::grid(16, 12).clip("breathe", 0..2, 3.).pivot(0.5, 0.))?;
    let sky = Image::from_fn(1, 180, |_, y| mix(hex("#5aa6e6"), hex("#dff1f4"), (y / 6) as f32 / 26.));
    art.insert("sky", sky, Sheet::default())?;

    let mut world = World::new();
    let w = &mut world;
    let sky = put(w, "sky", 0., 0., Sprite::new("sky").size(24., 12.).layer(-100));
    w.with(sky, Parallax { factor: Vec2::ZERO, ..Parallax::default() });
    for (name, factor, y, layer) in [("mountains", 0.15, -2.2, -90), ("hills", 0.4, -1.6, -80)] {
        let far = put(w, name, 0., y, Sprite::new(name).layer(layer));
        w.with(far, Parallax { factor: Vec2::new(factor, factor), repeat_x: true, ..Parallax::default() });
    }
    for (x, y) in [(-6.5, 3.4), (1.5, 4.2), (7.5, 2.7)] {
        let cloud = put(w, "cloud", x, y, Sprite::new("cloud").layer(-85));
        w.with(cloud, Parallax { factor: Vec2::splat(0.1), drift: Vec2::new(-0.2, 0.), ..Parallax::default() });
    }

    let legend = [('g', "grass"), ('~', "1:0"), ('_', "1:4"), ('=', "1:5")];
    let mut map = Tilemap::from_text("ground", LEVEL, &legend)?;
    map.sets.push("extras".into());
    // The water is before the hero, so it goes into a layer of its own.
    let water: Vec<_> = map.layers[0]
        .cells
        .iter()
        .filter(|(_, tile)| tile.set == 1 && !matches!(tile.kind, TileKind::Number(5)))
        .collect();
    for (cell, tile) in water {
        map.clear(0, cell);
        map.set(1, cell, tile);
    }
    map.layers[1].layer = 5;
    put(w, "level", 0., 0., map);

    for (x, y, flip_x) in [(5.3, 5., false), (23.4, 7., false), (27., 9., true)] {
        put(w, "tree", x, y, Sprite { flip_x, ..Sprite::new("tree").layer(-1) });
    }
    let hero = put(w, "hero", 9.2, 4., Sprite::new("hero").layer(2));
    w.with(hero, SpriteAnimation::new("run"));
    for (i, x) in [11.5, 12.5, 13.5, 14.5].into_iter().enumerate() {
        let coin = put(w, "coin", x, 9.6, Sprite::new("coin").layer(1));
        w.with(coin, SpriteAnimation { time: i as f64 * 0.1, ..SpriteAnimation::new("turn") });
    }
    let slime = put(w, "slime", 21.9, 6., Sprite { flip_x: true, ..Sprite::new("slime").layer(2) });
    w.with(slime, SpriteAnimation::new("breathe"));
    let hurt = Sprite { flash: Color::new(1., 1., 1., 0.75), ..Sprite::new("slime").layer(2) };
    put(w, "hit slime", 12.2, 5., Sprite { outline: hex("#fff3a8"), outline_width: 1., ..hurt });
    put(w, "sign", 12.8, 10.6, Text2::new("Run!", 0.8).outline(hex("#2c2433"), 0.09).layer(9));

    let camera = put(w, "camera", 14.4, 7.2, Camera2 { pixel_perfect: PixelPerfect::Snap, ..Camera2::new(11.25) });
    w.with(camera, Transform2::at(Vec2::new(14.4, 7.2)));
    Ok((world, art))
}
