//! Seen from above, in the dark: normal maps, lamps with shadows, a cone, and figures sorted by their feet.
use crate::Made;
use crate::paint::*;
use agentengine_core::{Color, Vec2};
use agentengine_sprite::*;
use agentengine_world::{Transform2, World};

const SIDE: i32 = 16;

/// How high the stone is at a pixel of a floor tile.
fn slab(tile: i32, x: i32, y: i32) -> f32 {
    // Two slabs beside each other, or one large one.
    let (x, y) = (x.rem_euclid(SIDE), y.rem_euclid(SIDE));
    let across = if tile % 3 == 1 { (x % 8).min(7 - x % 8) } else { x.min(15 - x) };
    let along = if tile % 3 == 2 { (y % 8).min(7 - y % 8) } else { y.min(15 - y) };
    let border = across.min(along);
    let rough = hills((x + tile * 31) as f32, (y + tile * 17) as f32, 4.) * 0.8;
    if border == 0 { 0. } else { 1.4 + rough + if border == 1 { -0.5 } else { 0. } }
}
/// How high a wall is at a pixel, for the sides at which it goes on: 1 up, 2 right, 4 down, 8 left.
fn wall(sides: i32, x: i32, y: i32) -> f32 {
    let has = |bit: i32| sides & bit != 0;
    if !has(4) && y >= 6 {
        // The front with its bricks.
        let row = (y - 6) / 5;
        let joint = (y - 6) % 5 == 4 || (x + row * 4).rem_euclid(8) == 7;
        return if joint { 0. } else { 1.2 + grain(x / 2 + sides * 9, y / 2) * 0.5 };
    }
    let open = |bit: i32, distance: i32| if has(bit) { 99 } else { distance };
    let border = open(1, y).min(open(2, 15 - x)).min(open(8, x)).min(open(4, 5 - y));
    if border < 2 { 3. } else { 2.2 + hills(x as f32 + 50., y as f32, 5.) * 0.6 }
}

const FLOORS: i32 = 6;

fn stones() -> (Image, Image) {
    let place = |x: u32, y: u32| (x as i32 / SIDE + y as i32 / SIDE * 8, x as i32 % SIDE, y as i32 % SIDE);
    let high = |x: i32, y: i32| {
        // The pixel beside a tile belongs to the next one in the image, so stay inside.
        let tile = x.div_euclid(SIDE) + y.div_euclid(SIDE) * 8;
        let (x, y) = (x.rem_euclid(SIDE), y.rem_euclid(SIDE));
        if tile < 8 { slab(tile, x, y) } else { wall(tile - 8, x, y) }
    };
    let image = Image::from_fn(128, 48, |x, y| {
        let (tile, px, py) = place(x, y);
        let speck = 0.94 + grain(x as i32, y as i32) * 0.12;
        if tile < 8 {
            let high = slab(tile, px, py);
            let warm = mix(hex("#7d7a86"), hex("#8b8378"), hills(x as f32, y as f32 + 80., 9.));
            return lit(warm, if high == 0. { 0.5 } else { (0.78 + high * 0.08) * speck });
        }
        let (sides, high) = (tile - 8, wall(tile - 8, px, py));
        if sides & 4 == 0 && py >= 6 {
            let brick = mix(hex("#8d5f4d"), hex("#a5765a"), grain((px + (py - 6) / 5 * 4) / 8 + sides, (py - 6) / 5));
            return lit(brick, if high == 0. { 0.45 } else { 1.05 * speck });
        }
        lit(hex("#4d4a5c"), if high >= 3. { 1.35 } else { 0.8 * speck })
    });
    let normals = Image::from_fn(128, 48, |x, y| {
        let (tile, ..) = place(x, y);
        let (left, top) = (tile % 8 * SIDE, tile / 8 * SIDE);
        // Beyond the border it goes on as at the border.
        let inside = |dx: i32, dy: i32| {
            high((x as i32 + dx).clamp(left, left + SIDE - 1), (y as i32 + dy).clamp(top, top + SIDE - 1))
        };
        let (sx, sy) = ((inside(-1, 0) - inside(1, 0)) * 0.7, (inside(0, 1) - inside(0, -1)) * 0.7);
        let long = (sx * sx + sy * sy + 1.).sqrt();
        Color::new(sx / long * 0.5 + 0.5, sy / long * 0.5 + 0.5, 0.5 / long + 0.5, 1.)
    });
    (image, normals)
}

/// A barrel or a pillar: a round thing that stands upright.
fn round(width: u32, height: u32, color: Color, bands: bool) -> (Image, Image) {
    let half = width as f32 / 2.;
    let lid = half * 0.45;
    let inside = move |x: f32, y: f32| {
        let dx = (x - half + 0.5) / half;
        let bow = (1. - dx * dx).max(0.).sqrt() * lid;
        (dx.abs() < 1. && y >= lid - bow && y < height as f32 - lid + bow).then_some((dx, y < lid + bow))
    };
    let image = Image::from_fn(width, height, |x, y| match inside(x as f32, y as f32) {
        None => Color::TRANSPARENT,
        Some((_, true)) => lit(color, 1.25 + grain(x as i32, y as i32) * 0.08),
        Some((dx, false)) => {
            let from_top = y as f32 - lid - (1. - dx * dx).max(0.).sqrt() * lid;
            let band = bands && (from_top as i32 % 6 == 2);
            let plank = if bands && x % 4 == 0 { 0.8 } else { 1. };
            lit(if band { hex("#5b6070") } else { color }, plank * (0.95 - dx.abs() * 0.25))
        }
    });
    let normals = Image::from_fn(width, height, |x, y| match inside(x as f32, y as f32) {
        Some((dx, false)) => Color::new(dx * 0.42 + 0.5, 0.25, 0.8, 1.),
        _ => Color::new(0.5, 0.5, 1., 1.),
    });
    (image, normals)
}
fn knight() -> Image {
    let colors = [
        ('m', hex("#aab4c8")),
        ('M', hex("#dfe6f2")),
        ('d', hex("#5d6680")),
        ('k', hex("#1c1d2b")),
        ('p', hex("#d8443f")),
        ('b', hex("#3f63b0")),
        ('B', hex("#2f4a86")),
        ('o', hex("#4a3328")),
        ('y', hex("#f0c04a")),
    ];
    let rows = "
        .....pp.....
        ....ppp.....
        ...mMMmm....
        ..mMMmmmd...
        ..mMmmmmd...
        ..mkkkkkd...
        ..mmkmkmd...
        ...dmmmd....
        ..bbByBbb...
        .mbbByBbbm..
        .mbbbybbbm..
        .m.bbybb.m..
        ...BBBBB....
        ...mm.mm....
        ...mm.mm....
        ...oo.oo....
    ";
    Image::from_text(rows, &colors)
}
fn flame() -> Image {
    Image::from_fn(30, 14, |x, y| {
        let frame = x / 10;
        let sway = ((y as f32 * 0.6 + frame as f32 * 2.1).sin()) * (13. - y as f32) * 0.09;
        let dx = ((x % 10) as f32 - 4.5 - sway).abs();
        let wide = ((y as f32 + 1.) / 14.).powf(0.8) * 4.4 * if y > 10 { 0.8 } else { 1. };
        match dx / wide {
            d if d > 1. => Color::TRANSPARENT,
            d if d > 0.68 => hex("#f0652a"),
            d if d > 0.3 => hex("#ffb13d"),
            _ => hex("#fff2b0"),
        }
    })
}
fn crystal() -> Image {
    let colors = [('l', hex("#c9fff4")), ('c', hex("#5fe3d0")), ('d', hex("#2a9c9c"))];
    let rows = "
        ....l.......
        ...lcd......
        ...lcd..l...
        ...lcd.lcd..
        ...lcd.lcd..
        .l.lcddlcd..
        lcdlcddlcd..
        lcdlcddlcdd.
        lcddccddcdd.
        .dddddddddd.
    ";
    Image::from_text(rows, &colors)
}

const ROOMS: &str = "
########################
########################
##........##........####
##........##........####
##........##........####
##..................####
##..................####
##........##........####
#######..###............
#######..###............
##........######..######
##......................
##......................
##........######..######
########################
########################
";

pub fn scene() -> Made {
    let art = Art::default();
    let (image, normal) = stones();
    art.insert("stones-normal", normal, Sheet::default())?;
    let sheet = Sheet::grid(16, 16).normals("stones-normal");
    art.insert("stones", image, sheet.terrain("wall", TerrainKind::Sides, 8..24, &["solid"]))?;
    for (name, (image, normal)) in
        [("barrel", round(14, 17, hex("#a06a3c"), true)), ("pillar", round(16, 32, hex("#8f8c9c"), false))]
    {
        art.insert(&format!("{name}-normal"), normal, Sheet::default())?;
        art.insert(name, image, Sheet::default().normals(&format!("{name}-normal")).pivot(0.5, 0.1))?;
    }
    art.insert("knight", knight(), Sheet::default().pivot(0.5, 0.05))?;
    art.insert("flame", flame(), Sheet::grid(10, 14).clip("burn", 0..3, 9.).pivot(0.5, 0.1))?;
    let halo = Image::from_fn(64, 64, |x, y| {
        let far = (x as f32 - 31.5).hypot(y as f32 - 31.5) / 32.;
        Color::new(1., 1., 1., (1. - far).max(0.).powi(2))
    });
    art.insert("halo", halo, Sheet::default().smooth().per_unit(24.))?;
    art.insert("crystal", crystal(), Sheet::default().pivot(0.5, 0.1))?;

    let mut world = World::new();
    let w = &mut world;
    let mut map = Tilemap::from_text("stones", ROOMS, &[('#', "wall")])?;
    let mut floor = TileLayer { name: "floor".into(), layer: -10, ..TileLayer::default() };
    for y in 0..16 {
        for x in 0..24 {
            floor.cells.set([x, y], (grain(x, y + 3) * FLOORS as f32) as u32);
        }
    }
    map.layers[0].name = "walls".into();
    map.layers[0].layer = -5;
    map.layers.insert(0, floor);
    put(w, "rooms", 0., 0., map);

    let solid = |w: &mut World, name: &str, image: &str, x: f32, y: f32, radius: f32| {
        let sprite = Sprite { lighting: Lighting::Shadowless, ..Sprite::new(image).by_y() };
        let thing = put(w, name, x, y, sprite);
        w.with(thing, Occluder2::new(Form::Circle { radius }));
    };
    for (x, y) in [(5., 12.), (8., 12.), (5., 9.6), (8., 9.6)] {
        solid(w, "pillar", "pillar", x, y, 0.4);
    }
    for (x, y) in [(18.6, 13.2), (19.3, 12.5), (18.2, 12.3), (2.8, 5.2)] {
        solid(w, "barrel", "barrel", x, y, 0.35);
    }
    for (x, y) in [(6.5, 10.7), (13.2, 13.), (3., 3.2)] {
        let torch = put(w, "torch", x, y, Sprite { lighting: Lighting::Unlit, ..Sprite::new("flame").by_y() });
        w.with(torch, SpriteAnimation { time: f64::from(x), ..SpriteAnimation::new("burn") });
        w.with(torch, Light2 { energy: 1.6, height: 0.9, ..Light2::point(7., hex("#ffb066")) });
        let halo = Sprite { blend: Blend::Add, lighting: Lighting::Unlit, ..Sprite::new("halo").layer(3) };
        put(w, "halo", x, y + 0.35, halo.tint(Color::new(1., 0.55, 0.2, 0.5)));
    }
    for (x, y) in [(17., 8.4), (22.6, 7.2)] {
        let crystal = put(w, "crystal", x, y, Sprite { lighting: Lighting::Unlit, ..Sprite::new("crystal").by_y() });
        w.with(crystal, Light2 { energy: 1.1, height: 0.7, ..Light2::point(4.5, hex("#4fe6d2")) });
    }
    let knight = Sprite { lighting: Lighting::Shadowless, ..Sprite::new("knight").by_y() };
    let knight = put(w, "knight", 11.2, 4.4, knight);
    let lantern = Light2 { energy: 1.8, softness: 0.5, height: 1.2, ..Light2::cone(9., 50., hex("#fff0cf")) };
    let lantern = put(w, "lantern", 0.3, 0.4, lantern);
    w.with(lantern, Transform2 { position: Vec2::new(0.5, 0.4), degrees: 4., ..Transform2::default() });
    w.attach(lantern, Some(knight))?;
    put(
        w,
        "glow of the lantern",
        11.2,
        4.7,
        Light2 { shadows: false, energy: 0.5, ..Light2::point(2., hex("#fff0cf")) },
    );
    put(w, "ambient", 0., 0., Ambient2::default());
    let camera = Camera2 { pixel_perfect: PixelPerfect::Snap, background: Color::BLACK, ..Camera2::new(11.25) };
    put(w, "camera", 11.7, 8.6, camera);
    Ok((world, art))
}
