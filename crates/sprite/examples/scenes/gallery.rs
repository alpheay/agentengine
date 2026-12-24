//! Every effect beside the others, with its name.
use crate::Made;
use crate::paint::*;
use agentengine_core::{Color, Vec2};
use agentengine_sprite::*;
use agentengine_world::{Transform2, World};

/// Smooth art with thin lines, large enough that it needs mipmaps.
fn badge() -> Image {
    Image::from_fn(512, 512, |x, y| {
        let (dx, dy) = (x as f32 - 255.5, y as f32 - 255.5);
        let (far, angle) = (dx.hypot(dy), dy.atan2(dx));
        let edge = (250. - far).clamp(0., 1.);
        let ray = ((angle * 12.).sin() * far * 0.08 + 0.5).clamp(0., 1.);
        let ring = ((far * 0.25).sin() * 4.).clamp(0., 1.);
        let color = if far > 170. {
            mix(hex("#24304f"), hex("#f2c14e"), ring)
        } else {
            mix(hex("#e4572e"), hex("#fff4dc"), ray)
        };
        Color::new(color.r, color.g, color.b, edge)
    })
}

pub fn scene() -> Made {
    let art = Art::default();
    let colors = [
        ('g', hex("#58b368")),
        ('d', hex("#2f7a4d")),
        ('w', hex("#f4f7f2")),
        ('k', hex("#20242e")),
        ('r', hex("#d9414e")),
    ];
    let frog = "
        ...gg....gg...
        ..gwwg..gwwg..
        ..gwkggggwkg..
        ..gggggggggg..
        .gggggggggggg.
        .gkggggggggkg.
        .ggkkkkkkkkgg.
        ..gggrrrrggg..
        .dgggggggggggd
        .dggwwwwwwggd.
        ..dgwwwwwwgd..
        .ddd......ddd.
    ";
    art.insert("frog", Image::from_text(frog, &colors), Sheet::default())?;
    art.insert("badge", badge(), Sheet::default().smooth().per_unit(512.))?;
    let light = Image::from_fn(64, 64, |x, y| {
        let far = (x as f32 - 31.5).hypot(y as f32 - 31.5) / 32.;
        Color::new(1., 0.6, 0.25, (1. - far).max(0.))
    });
    art.insert("light", light, Sheet::default().smooth().per_unit(32.))?;

    let mut world = World::new();
    let w = &mut world;
    put(w, "camera", 0., 0., Camera2 { background: hex("#39425a"), ..Camera2::new(11.25) });
    let label = |w: &mut World, text: &str, x: f32, y: f32| {
        put(w, text, x, y, Text2::new(text, 0.3).color(hex("#c9d2e8")));
    };
    let frog = || Sprite::new("frog").size(1.7, 0.);
    let effects = [
        ("plain", frog()),
        ("outline 1", Sprite { outline_width: 1., ..frog() }),
        ("outline 3", Sprite { outline_width: 3., outline: hex("#ffd166"), ..frog() }),
        ("flash 0.7", Sprite { flash: Color::new(1., 1., 1., 0.7), ..frog() }),
        ("tint", frog().tint(hex("#ff9d9d"))),
        ("dissolve 0.2", Sprite { dissolve: 0.2, ..frog() }),
        ("dissolve 0.5", Sprite { dissolve: 0.5, ..frog() }),
        ("dissolve 0.8", Sprite { dissolve: 0.8, ..frog() }),
    ];
    for (i, (name, sprite)) in effects.into_iter().enumerate() {
        let x = i as f32 * 2.4 - 8.4;
        put(w, "frog", x, 4.2, sprite);
        label(w, name, x, 2.9);
    }
    for (i, blend) in [Blend::Normal, Blend::Add, Blend::Multiply, Blend::Screen].into_iter().enumerate() {
        let x = i as f32 * 2.4 - 8.4;
        for (n, color) in ["#14161c", "#6b7894", "#f0f2f7"].into_iter().enumerate() {
            put(w, "strip", x + n as f32 * 0.7 - 0.7, 1.4, Shape2::rect(0.7, 2.).fill(hex(color)));
        }
        put(w, "light", x, 1.4, Sprite { blend, ..Sprite::new("light").layer(1) });
        label(w, &format!("{blend:?}"), x, 0.1);
    }
    for (x, size) in [(1.6, 2.4), (3.7, 1.2), (4.8, 0.6), (5.4, 0.3), (5.7, 0.15)] {
        put(w, "badge", x, 1.4, Sprite::new("badge").size(size, size));
    }
    let turned = put(w, "badge", 7.6, 1.4, Sprite { outline_width: 7., ..Sprite::new("badge").size(2., 2.) });
    w.with(turned, Transform2 { position: Vec2::new(7.6, 1.4), degrees: 20., ..Transform2::default() });
    label(w, "smooth art of 512 pixels", 3.6, 0.1);
    label(w, "outline 7", 7.6, 0.1);

    for (i, form) in [
        Shape2::rect(1.8, 1.2),
        Shape2::rect(1.8, 1.2).corner(0.4),
        Shape2::circle(0.7),
        Shape2::capsule(1.6, 0.4),
        Shape2::polygon([[-0.8, -0.6], [0.9, -0.6], [0., 0.8]].map(|[x, y]| Vec2::new(x, y))),
        Shape2::line([[-0.8, -0.5], [-0.2, 0.6], [0.3, -0.4], [0.8, 0.5]].map(|[x, y]| Vec2::new(x, y)), 0.16),
    ]
    .into_iter()
    .enumerate()
    {
        let x = i as f32 * 2.4 - 8.4;
        let line = matches!(form.form, Form::Line { .. });
        let shape = form.fill(hex("#5fb7ff")).edge(hex("#e8f3ff"), if line { 0. } else { 0.06 });
        let shape = put(w, "shape", x, -1.3, shape);
        w.with(shape, Transform2 { position: Vec2::new(x, -1.3), degrees: i as f32 * 5., ..Transform2::default() });
    }
    let wide = put(w, "wide", 7.2, -1.3, Shape2::circle(0.7).fill(hex("#ff8a5f")).edge(Color::WHITE, 0.08));
    w.with(wide, Transform2 { position: Vec2::new(7.2, -1.3), scale: Vec2::new(1.8, 0.8), ..Transform2::default() });

    let text = "Letters are as sharp at every size as their pixels allow.";
    for (y, size) in [(-2.7, 0.2), (-3.1, 0.3), (-3.6, 0.45)] {
        put(w, "text", -9., y, Text2::new(text, size).pivot(0., 0.5));
    }
    put(
        w,
        "title",
        -9.,
        -4.6,
        Text2::new("Outlined", 1.2).pivot(0., 0.5).color(hex("#ffd166")).outline(hex("#20242e"), 0.1),
    );
    let tilted = put(w, "tilted", 1.2, -4.4, Text2::new("Turned by 10", 0.8));
    w.with(tilted, Transform2 { position: Vec2::new(1.2, -4.4), degrees: 10., ..Transform2::default() });
    let wrapped = Text2 {
        wrap: 4.4,
        align: TextAlign::Right,
        ..Text2::new("A text that is too long for its place goes on in the next line.", 0.4)
    };
    put(w, "wrapped", 7., -3.9, wrapped);
    Ok((world, art))
}
