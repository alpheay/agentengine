//! Pictures of a mesh, of paths and of crowds, to look at: `cargo run --example pictures -p agentengine-nav [folder]`.
mod common;

use agentengine_core::{Color, Result, Vec3};
use agentengine_nav::*;
use agentengine_world::{Random, Transform, World};
use common::*;

/// People who go from anywhere to anywhere, with the way of each and where they are after ten seconds.
fn crowd(name: &str, ground: &dyn Ground, mut overlay: Overlay, middle: Vec3, count: usize) -> Result<()> {
    let mut random = Random::new(6);
    let mut place = || loop {
        let at = middle + v(random.range(-25., 25.) as f32, 0., random.range(-25., 25.) as f32);
        if let Some(at) = ground.nearest(at).filter(|near| near.distance_to(at) < 0.3) {
            return at;
        }
    };
    let mut world = World::new();
    for _ in 0..count {
        let walker = world.spawn_unnamed();
        world.with(walker, Transform::at(place())).with(walker, Walker::default().with_goal(place()));
    }
    let mut trails = vec![Vec::new(); count];
    for tick in 0..600 {
        navigate(&mut world, ground, 1. / 60.);
        if tick % 4 == 0 {
            world
                .all::<Transform>()
                .zip(&mut trails)
                .for_each(|((_, transform), trail)| trail.push(transform.position));
        }
    }
    explain(&world, ground).iter().for_each(|fault| println!("{name}: {fault}"));
    for (i, trail) in trails.into_iter().enumerate() {
        path(&mut overlay, trail.into_iter(), Color::from_hsv(i as f64 / count as f64, 0.6, 0.8));
    }
    overlay.add(Overlay::walkers(&world));
    save(name, &draw(&overlay, View::Above, 1200))
}

fn main() -> Result<()> {
    let areas = [("water".to_owned(), 6.), ("mud".to_owned(), 3.)].into();
    let mut mesh = NavMesh::build(NavSettings { areas, ..NavSettings::default() }, village())?;
    mesh.put_link("jump", Link::new(v(38., 3., 8.), v(38., 0., 11.)).one_way())?;
    let mut overlay = mesh.overlay();
    for (from, to) in [
        (v(6., 0., 6.), v(45., 0., 45.)),
        (v(14., 0., 12.), v(47.5, 3., 7.)),
        (v(2., 0., 48.), v(33., 0., 13.)),
        (v(47., 3., 7.), v(36., 0., 14.)),
        (v(30., 0., 28.), v(30., 0., 12.)),
    ] {
        if let Some(fault) = mesh.explain(from, to) {
            println!("{fault}");
        }
        path(&mut overlay, mesh.path(from, to).unwrap_or_default().points(), Color::new(0.4, 1., 0.5, 1.));
    }
    println!("{} polygons in {} tiles", mesh.polygon_count(), mesh.tile_count());
    crowd("village", &mesh, mesh.overlay(), v(25., 0., 25.), 80)?;
    let grid = town()?.with_radius(0.4);
    crowd("grid", &grid, grid.overlay(0.), v(16., 0., -10.), 80)?;
    save("mesh-above", &draw(&overlay, View::Above, 1400))?;
    save("mesh-slanted", &draw(&overlay, View::Slanted, 1400))
}
