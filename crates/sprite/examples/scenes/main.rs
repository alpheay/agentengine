//! Draws a platformer, a cellar with lamps, a prototype out of shapes and a gallery of all effects, from
//! images made in code.
//!
//! ```sh
//! cargo run --release -p agentengine-sprite --example scenes -- <folder>
//! ```
//! Every scene is written three times: as it is, with the overlay for agents, and from near by. What can be
//! seen is printed.
mod cellar;
mod gallery;
mod paint;
mod platformer;
mod prototype;

use agentengine_core::Vec2;
use agentengine_gpu::Gpu;
use agentengine_sprite::{Art, Overlay, Shot, SpriteRenderer, View2, animate, inspect, problems};
use agentengine_testkit::Image;
use agentengine_world::World;

pub type Made<T = (World, Art)> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Made<()> {
    let folder = std::env::args().nth(1).ok_or("name a folder for the pictures")?;
    std::fs::create_dir_all(&folder)?;
    let gpu = Gpu::headless()?;
    let mut renderer = SpriteRenderer::new(&gpu, wgpu::TextureFormat::Rgba8Unorm)?;
    let scenes: [(&str, fn() -> Made); 4] = [
        ("platformer", platformer::scene),
        ("cellar", cellar::scene),
        ("prototype", prototype::scene),
        ("gallery", gallery::scene),
    ];
    for (name, scene) in scenes {
        let (mut world, art) = scene()?;
        art.load_world(&world)?;
        for problem in problems(&world, &art) {
            println!("{name}: {problem}");
        }
        // Half a second, so that nothing stands at its first frame.
        for _ in 0..30 {
            animate(&mut world, &art, 1. / 60.);
        }
        let shot = Shot::new(&world, &art, [1280, 720]).time(0.5);
        println!("\n{name}, front to back:");
        for seen in inspect(&shot).iter().take(12) {
            println!("  {seen}");
        }
        // Between two sizes of pixels and turned, where bad scaling is seen at once.
        let close = View2::new(shot.look().center - Vec2::new(4., 1.5), 4.3, shot.size).turned(8.);
        let pictures = [("", shot), ("-overlay", shot.overlay(Overlay::ALL)), ("-close", shot.view(close))];
        for (ending, shot) in pictures {
            let image = renderer.picture(&gpu, &shot)?;
            let image = Image { width: image.width, height: image.height, rgba: image.rgba };
            image.write_png(format!("{folder}/{name}{ending}.png"))?;
        }
    }
    Ok(())
}
