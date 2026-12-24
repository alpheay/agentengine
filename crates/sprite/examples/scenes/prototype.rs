//! A game without any image, as an agent begins one.
use crate::Made;
use crate::paint::*;
use agentengine_core::{Color, Vec2};
use agentengine_sprite::*;
use agentengine_world::{Transform2, World};

pub fn scene() -> Made {
    let mut world = World::new();
    let w = &mut world;
    put(w, "camera", 0., 0., Camera2 { background: hex("#1b2030"), ..Camera2::new(12.) });
    let edge = hex("#4a5578");
    put(w, "court", 0., 0., Shape2::rect(20., 11.).corner(0.4).fill(hex("#242b40")).edge(edge, 0.08).layer(-2));
    put(w, "middle", 0., 0., Shape2::circle(2.).fill(Color::TRANSPARENT).edge(edge, 0.06).layer(-1));
    for (x, color) in [(-9., "#5fb7ff"), (9., "#ff8a5f")] {
        put(w, "paddle", x, x * 0.12, Shape2::capsule(2.6, 0.25).fill(hex(color)));
    }
    for (i, color) in ["#ff6b81", "#ffa94d", "#ffe066", "#8ce99a", "#74c0fc"].into_iter().enumerate() {
        for row in 0..3 {
            let brick = Shape2::rect(1.8, 0.6).corner(0.12).fill(lit(hex(color), 1. - row as f32 * 0.12));
            put(w, "brick", i as f32 * 2. - 4., 4.4 - row as f32 * 0.8, brick);
        }
    }
    for i in 0..6 {
        let ghost = Color::new(1., 1., 1., 0.05 + i as f32 * 0.05);
        put(w, "trail", 1.6 - i as f32 * 0.35, -2.2 + i as f32 * 0.3, Shape2::circle(0.3).fill(ghost));
    }
    put(w, "ball", -0.6, -0.3, Shape2::circle(0.35).fill(Color::WHITE).layer(1));
    let star: Vec<Vec2> = (0..10)
        .map(|i| {
            let (angle, far) = (i as f32 * std::f32::consts::PI / 5., if i % 2 == 0 { 0.8 } else { 0.35 });
            Vec2::new(angle.sin() * far, angle.cos() * far)
        })
        .collect();
    let star = put(w, "bonus", 5.2, -3., Shape2::polygon(star).fill(hex("#ffe066")).edge(hex("#fff8d8"), 0.07));
    w.with(star, Transform2 { position: Vec2::new(5.2, -3.), degrees: 12., ..Transform2::default() });
    let path = [[-7.5, -4.2], [-5., -3.2], [-3.5, -4.4], [-1.5, -3.8]].map(|[x, y]| Vec2::new(x, y));
    put(w, "path", 0., 0., Shape2::line(path, 0.12).fill(hex("#8ce99a")));
    put(w, "score", 0., -4.6, Text2::new("3 : 2", 1.2).color(hex("#dfe6ff")));
    Ok((world, Art::default()))
}
