//! Draws small worlds without a window and looks at their pixels.
use agentengine_core::{Color, Vec2};
use agentengine_gpu::{Gpu, Graph};
use agentengine_sprite::*;
use agentengine_world::{Entity, Transform2, World};
use std::sync::{Mutex, MutexGuard, OnceLock};
use wgpu::TextureFormat;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// One graphics card and one renderer for all tests, as a game has them.
fn painter() -> MutexGuard<'static, (Gpu, SpriteRenderer)> {
    static PAINTER: OnceLock<Mutex<(Gpu, SpriteRenderer)>> = OnceLock::new();
    let made = PAINTER.get_or_init(|| {
        let gpu = Gpu::headless().expect("a graphics card");
        let renderer = SpriteRenderer::new(&gpu, TextureFormat::Rgba8Unorm).expect("all shaders are right");
        Mutex::new((gpu, renderer))
    });
    made.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
fn draw(shot: &Shot<'_>) -> Check<Image> {
    let (gpu, renderer) = &mut *painter();
    let image = renderer.picture(gpu, shot)?;
    // To look at them: `AGENTENGINE_PICTURES=folder cargo test`.
    if let Ok(folder) = std::env::var("AGENTENGINE_PICTURES") {
        let name = std::thread::current().name().unwrap_or("picture").replace("::", "_");
        let picture = agentengine_testkit::Image { width: image.width, height: image.height, rgba: image.rgba.clone() };
        let number = std::fs::read_dir(&folder)?.count();
        picture.write_png(format!("{folder}/{name}-{number}.png"))?;
    }
    Ok(image)
}

fn color(c: [u8; 4]) -> Color {
    let [r, g, b, a] = c.map(|n| f32::from(n) / 255.);
    Color::new(r, g, b, a)
}
/// A picture of 2 x 2 pixels: red and green above blue and white.
fn four() -> Image {
    Image::from_text("RG\nBW", &[('R', color(RED)), ('G', color(GREEN)), ('B', color(BLUE)), ('W', color(WHITE))])
}
fn art() -> Check<Art> {
    let art = Art::default().pixels_per_unit(1.);
    art.insert("four", four(), Sheet::default())?;
    Ok(art)
}
fn black(world: &mut World, height: f32) -> Entity {
    let camera = world.spawn("camera");
    world.with(camera, Transform2::default());
    world.with(camera, Camera2 { background: Color::BLACK, ..Camera2::new(height) });
    camera
}
fn near(a: [u8; 4], b: [u8; 4], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}
/// The middle of each of the four pixels of the sprite in a picture of 8 x 8.
fn corners(image: &Image) -> [[u8; 4]; 4] {
    [image.pixel(2, 2), image.pixel(5, 2), image.pixel(2, 5), image.pixel(5, 5)]
}

/// Whoever was spawned in this tick has not been animated yet.
#[test]
fn a_new_sprite_shows_how_its_clip_begins() -> Check {
    let (mut world, art) = (World::new(), Art::default().pixels_per_unit(1.));
    let row = Image::from_text("RGB", &[('R', color(RED)), ('G', color(GREEN)), ('B', color(BLUE))]);
    art.insert("row", row, Sheet::grid(1, 1).clip("blink", [2, 0], 4.))?;
    black(&mut world, 1.);
    let hero = world.spawn("hero");
    world.with(hero, Transform2::default()).with(hero, Sprite::new("row").size(1., 1.));
    world.with(hero, SpriteAnimation::new("blink"));
    assert_eq!(draw(&Shot::new(&world, &art, [4, 4]))?.pixel(2, 2), BLUE);
    animate(&mut world, &art, 0.);
    assert_eq!(world.get::<Sprite>(hero).map(|own| own.frame.clone()), Some(Frame::Number(2)));
    Ok(())
}

#[test]
fn an_image_keeps_its_colours_and_its_even_squares() -> Check {
    let (mut world, art) = (World::new(), art()?);
    black(&mut world, 4.);
    let hero = world.spawn("hero");
    world.with(hero, Transform2::default()).with(hero, Sprite::new("four"));
    let image = draw(&Shot::new(&world, &art, [8, 8]))?;
    // Two pixels for each of the art, exactly, with nothing in between.
    for y in 0..8 {
        for x in 0..8 {
            let wanted = match (x, y) {
                (2..4, 2..4) => RED,
                (4..6, 2..4) => GREEN,
                (2..4, 4..6) => BLUE,
                (4..6, 4..6) => WHITE,
                _ => BLACK,
            };
            assert_eq!(image.pixel(x, y), wanted, "{x} {y}");
        }
    }
    let mut look = |sprite: Sprite, degrees: f32| -> Check<_> {
        world.with(hero, sprite).with(hero, Transform2 { degrees, ..Transform2::default() });
        Ok(corners(&draw(&Shot::new(&world, &art, [8, 8]))?))
    };
    let four = || Sprite::new("four");
    assert_eq!(look(Sprite { flip_x: true, ..four() }, 0.)?, [GREEN, RED, WHITE, BLUE]);
    assert_eq!(look(Sprite { flip_y: true, ..four() }, 0.)?, [BLUE, WHITE, RED, GREEN]);
    // Counterclockwise, as everything that turns.
    assert_eq!(look(four(), 90.)?, [GREEN, WHITE, RED, BLUE]);
    // A part of the image as large as the whole one.
    assert_eq!(look(Sprite { region: Some([1, 0, 1, 1]), ..four().size(2., 2.) }, 0.)?, [GREEN; 4]);
    assert_eq!(look(Sprite { region: Some([0, 1, 2, 1]), ..four().size(2., 2.) }, 0.)?, [BLUE, WHITE, BLUE, WHITE]);
    // Twice as wide and half as high, around its feet.
    let flat = Sprite { stretch: Vec2::new(2., 0.5), ..four().pivot(0.5, 0.) };
    assert_eq!(look(flat, 0.)?, [RED, GREEN, BLACK, BLACK]);
    assert_eq!(look(four().tint(Color::new(1., 0.5, 1., 0.5)), 0.)?[3], [128, 64, 128, 255]);
    assert_eq!(look(Sprite { flash: Color::WHITE, ..four() }, 0.)?, [WHITE; 4]);
    assert_eq!(look(Sprite { dissolve: 1., ..four() }, 0.)?, [BLACK; 4]);
    Ok(())
}

#[test]
fn pictures_blend_as_they_say() -> Check {
    let art = art()?;
    let look = |blend| -> Check<_> {
        let mut world = World::new();
        black(&mut world, 4.);
        let gray = |v: f32, a: f32| Color::new(v, v, v, a);
        let back = world.spawn("back");
        world.with(back, Transform2::default()).with(back, Shape2::rect(9., 9.).fill(gray(0.5, 1.)));
        let front = world.spawn("front");
        world.with(front, Transform2::default());
        world.with(front, Shape2 { blend, ..Shape2::rect(2., 2.).fill(gray(0.8, 0.5)).layer(1) });
        Ok(draw(&Shot::new(&world, &art, [8, 8]))?.pixel(4, 4)[0])
    };
    let near = |a: u8, b: f32| (f32::from(a) - b * 255.).abs() < 1.6;
    assert!(near(look(Blend::Normal)?, 0.65));
    assert!(near(look(Blend::Add)?, 0.9));
    assert!(near(look(Blend::Multiply)?, 0.45));
    assert!(near(look(Blend::Screen)?, 0.5 + 0.4 * 0.5));
    Ok(())
}

/// A set with an even colour for each tile, and between them pixels that must never be seen.
fn tiles() -> Check<Art> {
    let art = Art::default();
    let image = Image::from_fn(35, 16, |x, _| match x {
        0..16 => color([200, 100, 50, 255]),
        19..35 => color([50, 100, 200, 255]),
        _ => Color::MAGENTA,
    });
    let grid = Grid { size: [16, 16], margin: [0, 0], gap: [3, 0] };
    art.insert("tiles", image, Sheet { grid: Some(grid), ..Sheet::default() })?;
    Ok(art)
}

#[test]
fn no_line_is_between_tiles_at_any_zoom() -> Check {
    let art = tiles()?;
    for (height, x, smooth, by_y) in [
        (7.3, 0.013, false, false),
        (31.7, 0.37, false, false),
        (3.1, 0.2, false, false),
        (7.3, 0.013, true, false),
        (7.3, 0.013, false, true),
        (31.7, 0.37, true, true),
        (12.2, 0., false, true),
    ] {
        if smooth {
            let picture = art.get("tiles");
            art.insert("tiles", picture.image.clone(), picture.sheet.clone().smooth())?;
        }
        let mut world = World::new();
        let camera = black(&mut world, height);
        world.with(camera, Transform2 { position: Vec2::new(x, 0.21), degrees: 7. * x, ..Transform2::default() });
        let mut map = Tilemap::new("tiles");
        map.fill(0, [-40, -40, 80, 80], 0);
        map.layers[0].by_y = by_y;
        let ground = world.spawn("ground");
        world.with(ground, Transform2::default()).with(ground, map);
        let image = draw(&Shot::new(&world, &art, [97, 61]))?;
        for pixel in image.rgba.as_chunks::<4>().0 {
            assert!(near(*pixel, [200, 100, 50, 255], 1), "{pixel:?} at {height}");
        }
    }
    Ok(())
}

#[test]
fn an_image_that_repeats_has_no_line_either() -> Check {
    let art = Art::default();
    for smooth in [false, true] {
        let sheet = if smooth { Sheet::default().smooth() } else { Sheet::default() };
        art.insert("wall", Image::from_fn(16, 40, |_, _| color([200, 100, 50, 255])), sheet)?;
        for (height, degrees, repeat_y) in [(7.3, 8., false), (7.3, 0., true), (40., 3., true), (1.7, 20., true)] {
            let mut world = World::new();
            let camera = black(&mut world, height);
            world.with(camera, Transform2 { position: Vec2::new(0.4, 0.21), degrees, ..Transform2::default() });
            let far = world.spawn("far");
            let size = if repeat_y { 1. } else { 14. };
            world.with(far, Transform2::default()).with(far, Sprite::new("wall").size(size, size));
            world.with(far, Parallax { repeat_y, ..Parallax::far(0.5) });
            let image = draw(&Shot::new(&world, &art, [97, 61]))?;
            for pixel in image.rgba.as_chunks::<4>().0 {
                assert!(near(*pixel, [200, 100, 50, 255], 1), "{pixel:?} at {height}, smooth: {smooth}");
            }
        }
    }
    Ok(())
}

#[test]
fn a_tile_turns_and_flips() -> Check {
    let art = Art::default().pixels_per_unit(2.);
    art.insert("four", four(), Sheet::grid(2, 2))?;
    let look = |tile: &str| -> Check<_> {
        let mut world = World::new();
        black(&mut world, 2.);
        let mut map = Tilemap::new("four");
        map.set(0, [0, 0], tile);
        let ground = world.spawn("ground");
        world.with(ground, Transform2::at(Vec2::new(-0.5, -0.5))).with(ground, map);
        Ok(corners(&draw(&Shot::new(&world, &art, [8, 8]))?))
    };
    assert_eq!(look("0")?, [RED, GREEN, BLUE, WHITE]);
    assert_eq!(look("0x")?, [GREEN, RED, WHITE, BLUE]);
    assert_eq!(look("0y")?, [BLUE, WHITE, RED, GREEN]);
    // `t` mirrors at the line from the upper left, and with `x` it is a quarter turn to the right.
    assert_eq!(look("0t")?, [RED, BLUE, GREEN, WHITE]);
    assert_eq!(look("0tx")?, [BLUE, RED, WHITE, GREEN]);
    Ok(())
}

#[test]
fn what_is_in_front_is_drawn_last() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 4.);
    let mut add = |c, y: f32, shape: Shape2| {
        let entity = world.spawn("card");
        world.with(entity, Transform2::at(Vec2::new(0., y))).with(entity, shape.fill(color(c)));
    };
    let card = || Shape2::rect(3., 3.);
    add(RED, -0.1, card().by_y());
    add(GREEN, 0.1, card().by_y());
    add(WHITE, 0., card().layer(-1));
    assert_eq!(draw(&Shot::new(&world, &art, [8, 8]))?.pixel(4, 4), RED);
    let mut add = |c, y: f32, shape: Shape2| {
        let entity = world.spawn("card");
        world.with(entity, Transform2::at(Vec2::new(0., y))).with(entity, shape.fill(color(c)));
    };
    add(BLUE, 0., card().layer(1));
    let shot = Shot::new(&world, &art, [8, 8]);
    assert_eq!(draw(&shot)?.pixel(4, 4), BLUE);
    assert_eq!(pick(&shot, Vec2::new(4., 4.)).len(), 4);
    Ok(())
}

#[test]
fn who_stands_before_a_row_of_tiles_is_in_front_of_it() -> Check {
    let art = tiles()?;
    let mut world = World::new();
    black(&mut world, 8.);
    let mut map = Tilemap::new("tiles");
    map.fill(0, [-4, 0, 8, 2], 0);
    // The upper half of what stands in the row with `y = 0`.
    map.layers.push(TileLayer { order: 1., by_y: true, ..TileLayer::default() });
    map.fill(1, [-4, 1, 8, 1], 1);
    map.layers[0].by_y = true;
    let wall = world.spawn("wall");
    world.with(wall, Transform2::at(Vec2::new(0., -1.))).with(wall, map);
    let figure = world.spawn("figure");
    // Its feet are at its origin, and it covers all rows.
    world.with(figure, Sprite::new("tiles").frame("1").size(3., 5.).pivot(0.5, 0.).tint(Color::GREEN).by_y());
    let mut look = |y: f32| -> Check<Vec<[u8; 4]>> {
        world.with(figure, Transform2::at(Vec2::new(0., y)));
        let image = draw(&Shot::new(&world, &art, [8, 8]))?;
        Ok([4, 3].map(|y| image.pixel(4, y)).to_vec())
    };
    let (low, high) = ([200, 100, 50, 255], [50, 100, 200, 255]);
    let me = look(-1.1)?;
    assert_eq!(me[0], me[1], "before all of the wall");
    assert_ne!(me, [low, high]);
    assert_eq!(look(-0.9)?, [low, high], "behind the wall, and behind its upper half");
    Ok(())
}

#[test]
fn shapes_have_smooth_borders_and_the_right_size() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 10.);
    let ball = world.spawn("ball");
    let mut check = |shape: Shape2, wanted: f32| -> Check {
        for degrees in [0., 33.] {
            world.with(ball, shape.clone().fill(Color::WHITE));
            world.with(ball, Transform2 { degrees, ..Transform2::default() });
            let image = draw(&Shot::new(&world, &art, [100, 100]))?;
            let found = image.rgba.as_chunks::<4>().0.iter().map(|p| f32::from(p[0]) / 255.).sum::<f32>() / 100.;
            assert!((found - wanted).abs() < wanted * 0.012 + 0.01, "{found} for {wanted}: {:?}", shape.form);
        }
        Ok(())
    };
    let pi = std::f32::consts::PI;
    check(Shape2::circle(3.), 9. * pi)?;
    check(Shape2::rect(4., 2.), 8.)?;
    check(Shape2::rect(4., 2.).corner(1.), 4. + pi)?;
    check(Shape2::capsule(5., 1.), 6. + pi)?;
    let star = [[-2., -2.], [2., -2.], [0., 0.], [2., 2.], [-2., 2.]].map(|[x, y]| Vec2::new(x, y));
    check(Shape2::polygon(star), 12.)?;
    check(Shape2::line([Vec2::new(-2., 0.), Vec2::new(2., 0.)], 1.), 4. + pi * 0.25)?;
    Ok(())
}

#[test]
fn a_lamp_lights_and_a_wall_stops_it() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 10.);
    let floor = world.spawn("floor");
    world.with(floor, Transform2::default());
    world.with(floor, Shape2::rect(20., 20.).fill(Color::new(0.8, 0.6, 0.4, 1.)));
    let plain = draw(&Shot::new(&world, &art, [100, 100]))?;
    // Light of 1 changes no colour.
    let ambient = world.spawn("ambient");
    world.with(ambient, Ambient2 { color: Color::WHITE, energy: 1. });
    assert_eq!(draw(&Shot::new(&world, &art, [100, 100]))?, plain);

    world.with(ambient, Ambient2 { color: Color::WHITE, energy: 0. });
    let lamp = world.spawn("lamp");
    world.with(lamp, Transform2::default()).with(lamp, Light2::point(6., Color::WHITE));
    let wall = world.spawn("wall");
    world.with(wall, Transform2::at(Vec2::new(2., 0.)));
    world.with(wall, Occluder2::new(Shape2::rect(0.5, 2.).form));
    let image = draw(&Shot::new(&world, &art, [100, 100]))?;
    assert!(near(image.pixel(50, 50), plain.pixel(50, 50), 2), "{:?}", image.pixel(50, 50));
    let (left, right) = (image.pixel(10, 50), image.pixel(90, 50));
    assert!(left[0] > 40 && right[0] == 0, "{left:?} {right:?}");
    // The wall itself can be seen from the side of the lamp.
    assert!(image.pixel(69, 50)[0] > 60, "{:?}", image.pixel(69, 50));
    // It is dark beyond the reach.
    assert_eq!(image.pixel(1, 1), BLACK);

    // Tiles stop it too, and what is unlit does not care.
    art.insert("wall", Image::from_fn(1, 1, |_, _| Color::WHITE), Sheet::default().tag("solid", 0))?;
    world.despawn(wall);
    let mut map = Tilemap::new("wall");
    map.fill(0, [-3, -1, 1, 2], 0);
    let wall = world.spawn("tiles");
    world.with(wall, Transform2::default()).with(wall, map);
    let sign = world.spawn("sign");
    world.with(sign, Transform2::at(Vec2::new(-4.5, 4.5)));
    world.with(sign, Shape2 { lighting: Lighting::Unlit, ..Shape2::rect(1., 1.).fill(color(GREEN)).layer(1) });
    let image = draw(&Shot::new(&world, &art, [100, 100]))?;
    let (left, right) = (image.pixel(10, 50), image.pixel(90, 50));
    assert!(right[0] > 40 && left[0] == 0, "{left:?} {right:?}");
    assert_eq!(image.pixel(5, 5), GREEN);
    Ok(())
}

/// The lantern of somebody who stands against a step is within the step. It shines from the wall into the room, and does not
/// make the ground glow from inside.
#[test]
fn a_lamp_within_a_wall_shines_from_its_surface() -> Check {
    let art = art()?;
    art.insert("wall", Image::from_fn(1, 1, |_, _| Color::WHITE), Sheet::default().tag("solid", 0))?;
    let mut world = World::new();
    black(&mut world, 10.);
    let ambient = world.spawn("ambient");
    world.with(ambient, Ambient2 { color: Color::WHITE, energy: 0. });
    let back = world.spawn("back");
    world.with(back, Transform2::default()).with(back, Shape2::rect(20., 20.).fill(Color::WHITE));
    // Rock from x = 1 to the right, and somebody on the left who carries a lamp in his hand.
    let rock = world.spawn("rock");
    world.with(rock, Transform2::default());
    let bearer = world.spawn("bearer");
    world.with(bearer, Transform2::at(Vec2::new(0., -0.5)));
    let lamp = world.spawn("lamp");
    world.attach(lamp, Some(bearer))?;
    world.with(lamp, Light2::point(4., Color::WHITE));
    let mut map = Tilemap::new("wall");
    map.fill(0, [1, -6, 6, 12], 0);
    for tiles in [true, false] {
        if tiles {
            world.with(rock, map.clone());
        } else {
            world.remove::<Tilemap>(rock);
            world.with(rock, Transform2::at(Vec2::new(4., 0.)));
            world.with(rock, Occluder2::new(Shape2::rect(6., 12.).form));
        }
        let mut held = |x: f64| {
            world.with(lamp, Transform2::at(Vec2::new(x as _, 0.5)));
            draw(&Shot::new(&world, &art, [100, 100]))
        };
        // Ten pixels are a unit, and the middle of the picture is 50.
        let room = held(0.96)?;
        for x in [1., 1.02, 1.2, 1.45] {
            let image = held(x)?;
            let (left, deep) = (image.pixel(40, 50), image.pixel(72, 50));
            assert!(left[0] > 100 && deep[0] == 0, "{tiles}, at {x}: {left:?} in the room, {deep:?} in the rock");
            // On the way from the hand to the wall it moves by less than half a unit.
            let far = |a: [u8; 4], b: [u8; 4]| a[0].abs_diff(b[0]);
            assert!(far(left, room.pixel(40, 50)) < 25, "{tiles}, at {x}: {left:?} and {:?}", room.pixel(40, 50));
        }
        // Free, however near, it is where it is.
        assert_ne!(held(0.9)?, room);
        // A lamp deep in the rock was put there by somebody who wants that glow.
        assert!(held(4.)?.pixel(88, 50)[0] > 100);
    }
    Ok(())
}

#[test]
fn a_retro_picture_has_only_whole_pixels_of_the_art() -> Check {
    let art = art()?;
    let mut world = World::new();
    let camera = black(&mut world, 16.);
    let retro = Camera2 { pixel_perfect: PixelPerfect::Retro, pixels_per_unit: 1., ..Camera2::new(16.) };
    world.with(camera, Camera2 { background: Color::BLACK, ..retro });
    world.with(camera, Transform2::at(Vec2::new(0.25, 0.)));
    let hero = world.spawn("hero");
    world.with(hero, Transform2 { degrees: 30., ..Transform2::default() });
    world.with(hero, Sprite::new("four").size(6., 6.));
    let image = draw(&Shot::new(&world, &art, [64, 64]))?;
    // A pixel of the art is 4 x 4. The camera stands a quarter of one to the right, so the first is cut.
    let colors = [RED, GREEN, BLUE, WHITE, BLACK];
    for y in 0..64 {
        for x in 0..64 {
            let pixel = image.pixel(x, y);
            assert!(colors.contains(&pixel), "{pixel:?}");
            let first = image.pixel((x + 1) / 4 * 4 - 1, y / 4 * 4);
            assert!(x < 3 || pixel == first, "{x} {y}");
        }
    }
    assert!([RED, GREEN, BLUE, WHITE].iter().all(|c| image.rgba.as_chunks::<4>().0.contains(c)));
    Ok(())
}

#[test]
fn a_target_with_srgb_shows_the_same_colours() -> Check {
    let art = art()?;
    let mut world = World::new();
    let camera = black(&mut world, 4.);
    let background = Color::new(0.3, 0.5, 0.1, 1.);
    world.with(camera, Camera2 { background, ..Camera2::new(4.) });
    let hero = world.spawn("hero");
    world.with(hero, Transform2::default());
    world.with(hero, Sprite::new("four").tint(Color::new(0.7, 0.4, 0.2, 1.)));
    let mut renderer = SpriteRenderer::new(&painter().0, TextureFormat::Bgra8UnormSrgb)?;
    for lamp in [false, true] {
        if lamp {
            world.with(hero, Light2 { height: 0.5, ..Light2::point(3., Color::WHITE) });
        }
        let shot = Shot::new(&world, &art, [16, 16]);
        let plain = draw(&shot)?;
        let other = renderer.picture(&painter().0, &shot)?;
        let pixels = plain.rgba.as_chunks::<4>().0.iter().zip(other.rgba.as_chunks::<4>().0);
        for (a, b) in pixels {
            assert!(near(*a, *b, 1), "{a:?} {b:?}, lamp: {lamp}");
        }
    }
    Ok(())
}

#[test]
fn a_past_moves_things_between_two_ticks() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 4.);
    let hero = world.spawn("hero");
    world.with(hero, Transform2::at(Vec2::new(-1., 0.))).with(hero, Sprite::new("four"));
    let mut past = Past::default();
    past.remember(&world);
    world.with(hero, Transform2::at(Vec2::new(1., 0.)));
    let shot = Shot::new(&world, &art, [8, 8]);
    let row = |weight: f64| -> Check<Vec<bool>> {
        let image = draw(&shot.between(&past, weight))?;
        Ok((0..8).map(|x| image.pixel(x, 2) != BLACK).collect())
    };
    let from = |first: usize| -> Vec<bool> { (0..8).map(|x| (first..first + 4).contains(&x)).collect() };
    assert_eq!((row(0.)?, row(0.5)?, row(1.)?), (from(0), from(2), from(4)));
    Ok(())
}

#[test]
fn text_and_the_overlay_are_drawn() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 10.);
    let sign = world.spawn("sign");
    world.with(sign, Transform2::default()).with(sign, Text2::new("HI", 4.));
    let shot = Shot::new(&world, &art, [100, 100]);
    let plain = draw(&shot)?;
    let bright = plain.rgba.as_chunks::<4>().0.iter().filter(|p| p[0] > 200).count();
    assert!((200..2000).contains(&bright), "{bright}");
    assert_ne!(draw(&shot.overlay(Overlay::ALL))?, plain);
    Ok(())
}

/// Targets of 8 x 8, and their rows with the number 3 after one submission.
struct Targets(Vec<(wgpu::Texture, wgpu::TextureView)>);

impl Targets {
    const SIZE: wgpu::Extent3d = wgpu::Extent3d { width: 8, height: 8, depth_or_array_layers: 1 };

    fn new(gpu: &Gpu, count: usize) -> Self {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC;
        let target = |_| {
            let format = TextureFormat::Rgba8Unorm;
            let target = agentengine_gpu::texture(&gpu.device, "view", Self::SIZE, format, 1, usage);
            let view = target.create_view(&Default::default());
            (target, view)
        };
        Self((0..count).map(target).collect())
    }
    fn submit(&self, gpu: &Gpu, mut graph: Graph) -> Check<Vec<Vec<[u8; 4]>>> {
        const PICTURE: u64 = 256 * 8;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: PICTURE * self.0.len() as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        for (i, (target, _)) in self.0.iter().enumerate() {
            let layout = wgpu::TexelCopyBufferLayout {
                offset: i as u64 * PICTURE,
                bytes_per_row: Some(256),
                rows_per_image: None,
            };
            let to = wgpu::TexelCopyBufferInfo { buffer: &buffer, layout };
            graph.encoder.copy_texture_to_buffer(target.as_image_copy(), to, Self::SIZE);
        }
        let frame = graph.submit(gpu)?;
        let bytes = gpu.map_read(&buffer, frame.index)?;
        let row = |picture: &[u8]| picture[3 * 256..][..32].as_chunks::<4>().0.to_vec();
        Ok(bytes.chunks_exact(PICTURE as usize).map(row).collect())
    }
}

#[test]
fn many_pictures_in_one_submission_and_no_new_pipelines() -> Check {
    let art = art()?;
    let mut world = World::new();
    black(&mut world, 4.);
    let hero = world.spawn("hero");
    world.with(hero, Transform2::default()).with(hero, Sprite::new("four"));
    let (gpu, renderer) = &mut *painter();
    let made = gpu.pipelines_made();
    let mut graph = Graph::new(gpu, 0)?;
    let targets = Targets::new(gpu, 3);
    for (i, (_, view)) in targets.0.iter().enumerate() {
        world.with(hero, Transform2::at(Vec2::new(i as f32 - 1., 0.)));
        let drawn = renderer.draw(gpu, &mut graph, &Shot::new(&world, &art, [8, 8]), view)?;
        assert_eq!((drawn.quads, drawn.batches, drawn.lamps), (1, 1, 0));
    }
    // Another picture before the last one, and then the world again without its background.
    renderer.paste(gpu, &mut graph, &targets.0[0].1, [8, 8], &targets.0[2].1);
    renderer.draw(gpu, &mut graph, &Shot::new(&world, &art, [8, 8]).over(), &targets.0[2].1)?;
    let rows = targets.submit(gpu, graph)?;
    assert_eq!(rows[1], [BLACK, BLACK, RED, RED, GREEN, GREEN, BLACK, BLACK]);
    assert_eq!(rows[2], [RED, RED, GREEN, GREEN, RED, RED, GREEN, GREEN]);
    assert_eq!(gpu.pipelines_made(), made);
    Ok(())
}

#[test]
fn a_tile_that_changes_stays_in_a_picture_from_before() -> Check {
    let art = Art::default().pixels_per_unit(1.);
    art.insert("four", four(), Sheet::grid(1, 1))?;
    let mut world = World::new();
    black(&mut world, 4.);
    let mut map = Tilemap::new("four");
    map.fill(0, [-40, -40, 80, 80], 0);
    let ground = world.spawn("ground");
    world.with(ground, Transform2::default()).with(ground, map);
    let (gpu, renderer) = &mut *painter();
    // Twice, so that places in the buffer are used again.
    for _ in 0..2 {
        let mut graph = Graph::new(gpu, 0)?;
        let targets = Targets::new(gpu, 4);
        for (number, (_, view)) in (0..).zip(&targets.0) {
            world.get_mut::<Tilemap>(ground).ok_or("no map")?.fill(0, [-2, 0, 4, 1], number);
            renderer.draw(gpu, &mut graph, &Shot::new(&world, &art, [8, 8]), view)?;
        }
        assert_eq!(targets.submit(gpu, graph)?, [[RED; 8], [GREEN; 8], [BLUE; 8], [WHITE; 8]]);
    }
    Ok(())
}

#[test]
fn what_a_renderer_keeps_is_never_seen() -> Check {
    let gpu = Gpu::headless()?;
    let mut kept = SpriteRenderer::new(&gpu, TextureFormat::Rgba8Unorm)?;
    let mut seed = 7u32;
    let mut roll = move |sides: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % sides
    };
    let picture = |size: [u32; 2], c: u32| {
        let c = color([c as u8, (c * 7) as u8, (c * 31) as u8, 255]);
        Image::from_fn(size[0], size[1], move |x, y| if (x / 3 + y / 2) % 3 == 0 { Color::TRANSPARENT } else { c })
    };
    // Two worlds, which one renderer draws in turn: a game and its map, for example.
    let art = Art::default();
    art.insert("tiles", picture([64, 16], 90), Sheet::grid(16, 16).tag("solid", 1))?;
    let mut worlds = Vec::new();
    for _ in 0..2 {
        let mut world = World::new();
        black(&mut world, 12.);
        let ambient = world.spawn("ambient");
        world.with(ambient, Ambient2 { color: Color::WHITE, energy: 0.4 });
        let ground = world.spawn("ground");
        world.with(ground, Transform2::default()).with(ground, Tilemap::new("tiles"));
        worlds.push((world, ground, Vec::<Entity>::new()));
    }
    let mut wrong = Vec::new();
    for round in 0..240 {
        let (world, ground, things) = &mut worlds[roll(2) as usize];
        let place = Transform2::at(Vec2::new(roll(160) as f32 * 0.1 - 8., roll(120) as f32 * 0.1 - 6.));
        let thing = world.spawn("thing");
        world.with(thing, place);
        match roll(9) {
            0 => {
                let size = [1 + roll(400), 1 + roll(300)];
                art.insert(&format!("p{}", roll(12)), picture(size, round), Sheet::default())?;
            }
            1..=2 => {
                let name = format!("p{}", roll(12));
                world.with(thing, Sprite::new(name).size(2., 2.).layer(roll(3) as i32));
            }
            3 => {
                world.with(
                    thing,
                    Text2::new(format!("{} {round}", char::from(33 + roll(90) as u8)), 0.2 + roll(30) as f32 * 0.1),
                );
            }
            4 => {
                world.with(thing, Light2::point(1. + roll(6) as f32, color([255, 200, 90, 255])));
            }
            5 => {
                world.with(thing, Occluder2::new(Shape2::rect(0.5, 1. + roll(3) as f32).form));
            }
            6 => {
                world.with(thing, Shape2::circle(0.2 + roll(20) as f32 * 0.1).fill(color(BLUE)));
            }
            _ => {
                let map = world.get_mut::<Tilemap>(*ground).ok_or("no map")?;
                let cells = [roll(90) as i32 - 45, roll(90) as i32 - 45, 1 + roll(40) as i32, 1 + roll(40) as i32];
                if roll(4) == 0 { map.clear(0, [cells[0], cells[1]]) } else { map.fill(0, cells, roll(4)) }
            }
        }
        things.push(thing);
        if things.len() > 25 {
            world.despawn(things.remove(roll(25) as usize));
        }
        let size = [[160, 120], [90, 120], [200, 50]][roll(20).min(2) as usize];
        let shot = Shot::new(world, &art, size).time(f64::from(round));
        let image = kept.picture(&gpu, &shot)?;
        if round % 6 == 5 {
            let new = SpriteRenderer::new(&gpu, TextureFormat::Rgba8Unorm)?.picture(&gpu, &shot)?;
            let apart = image.rgba.iter().zip(&new.rgba).filter(|(a, b)| a != b).count();
            if apart > 0 {
                wrong.push((round, apart));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    Ok(())
}
