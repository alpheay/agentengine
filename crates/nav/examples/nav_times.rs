//! How long things take: `cargo run --release --example nav_times -p agentengine-nav`.
mod common;

use agentengine_core::{Result, Vec2, Vec2i, Vec3};
use agentengine_nav::*;
use agentengine_world::{Random, Transform, World};
use common::*;
use std::hint::black_box;
use std::time::Instant;

/// Tell how long each of `count` runs takes: on average, and the slowest one.
fn time<T>(what: &str, count: u32, mut work: impl FnMut(u32) -> T) {
    let (mut sum, mut worst) = (0., 0f64);
    for i in 0..count {
        let start = Instant::now();
        black_box(work(i));
        let took = start.elapsed().as_secs_f64() * 1000.;
        (sum, worst) = (sum + took, worst.max(took));
    }
    println!("{what:58} {:>9.4} ms, at most {worst:>8.3}", sum / f64::from(count));
}

/// Rooms of 16 by 16 cells with a door in each wall, and rubble in them.
fn rooms(random: &mut Random) -> Grid {
    let mut grid = Grid::new(512, 512);
    for cell in grid.cells().collect::<Vec<_>>() {
        let wall = (cell.x % 16 == 0 && cell.y % 16 != 7) || (cell.y % 16 == 0 && cell.x % 16 != 9);
        if wall || random.chance(0.08) {
            grid.block(cell);
        }
    }
    grid
}

fn grids() {
    let mut random = Random::new(1);
    let mut open = Grid::new(512, 512);
    (0..52_000).for_each(|_| {
        open.block(Vec2i::new(random.whole(0, 511) as i32, random.whole(0, 511) as i32));
    });
    let rooms = rooms(&mut random);
    let mut costs = rooms.clone();
    for cell in costs.cells().filter(|cell| (cell.x / 40 + cell.y / 40) % 3 == 0).collect::<Vec<_>>() {
        if costs.is_free(cell) {
            costs.set_cost(cell, 3);
        }
    }
    for (name, mut grid) in [("a fifth blocked", open), ("rooms", rooms), ("rooms, with costs", costs)] {
        let mut free = |grid: &Grid| loop {
            let cell = Vec2i::new(random.whole(0, 511) as i32, random.whole(0, 511) as i32);
            if grid.is_free(cell) {
                return cell;
            }
        };
        let ends: Vec<_> = (0..400).map(|_| (free(&grid), free(&grid))).collect();
        grid.is_reachable(ends[0].0, ends[0].1);
        let end = |i: u32| ends[i as usize % ends.len()];
        time(&format!("512x512, {name}: a path"), 400, |i| grid.path(end(i).0, end(i).1));
        time(&format!("512x512, {name}: a flow for everybody"), 20, |i| grid.flow(&[end(i).1]));
        time(&format!("512x512, {name}: where one gets in 20 moves"), 100, |i| grid.distances(end(i).0, 20.));
        time(&format!("512x512, {name}: close a cell, ask, open it again"), 200, |i| {
            grid.block(end(i).0);
            let closed = grid.is_reachable(end(i).0, end(i).1);
            grid.open(end(i).0);
            closed
        });
    }
}

/// 200 by 200 metres of hills with 250 round towers: 100,000 triangles.
fn country() -> Vec<(String, Piece)> {
    let mut pieces = vec![("hills".to_owned(), terrain(Vec2::ZERO, 200., 212, |x, z| hills(x, z) * 0.7))];
    let mut random = Random::new(2);
    for i in 0..250 {
        let (x, z) = (random.range(4., 196.) as f32, random.range(4., 196.) as f32);
        pieces.push((format!("tower {i}"), pillar(v(x, -4., z), random.range(0.5, 3.) as f32, 12., 14)));
    }
    pieces
}

fn meshes() -> Result<NavMesh> {
    let pieces = country();
    let mut mesh = NavMesh::default();
    time("a mesh of 200x200 m from 100,000 triangles", 3, |_| {
        mesh = NavMesh::build(NavSettings::default(), pieces.clone()).unwrap();
    });
    println!("  {} polygons in {} tiles", mesh.polygon_count(), mesh.tile_count());
    let mut random = Random::new(3);
    time("put a crate on it, or take it away", 40, |i| {
        let at = v(random.range(10., 190.) as f32, -5., random.range(10., 190.) as f32);
        if i % 2 == 0 {
            mesh.put("crate", block(at.x, at.y, at.z, 1., 12., 1.)).unwrap()
        } else {
            mesh.remove("crate");
        }
    });
    let start = v(100., 0., 100.);
    let ends: Vec<Vec3> = (0..2000).filter_map(|_| mesh.random_point(start, f32::INFINITY, &mut random)).collect();
    let end = |i: u32| (ends[i as usize % 1000], ends[1000 + i as usize % 1000]);
    let start = Instant::now();
    let length: f64 = (0..1000).filter_map(|i| Some(mesh.path(end(i).0, end(i).1).ok()?.length())).sum();
    let took = start.elapsed().as_secs_f64() * 1000.;
    println!("{:58} {took:>9.3} ms, {:.0} m each", "1,000 paths across it", length / 1000.);
    time("  one of them", 1000, |i| mesh.path(end(i).0, end(i).1));
    time("a ray along it", 1000, |i| mesh.ray(end(i).0, end(i).1));
    time("the nearest point", 1000, |i| mesh.nearest(end(i).0));
    Ok(mesh)
}

fn crowds(mesh: &NavMesh) {
    let mut random = Random::new(5);
    let mut grid = Grid::new(200, 200).with_radius(0.4).with_origin(Vec2::new(0., -200.));
    for cell in grid.cells().collect::<Vec<_>>() {
        if mesh.nearest_within(ground(grid.center(cell), 0.), 6.).is_none() || random.chance(0.05) {
            grid.block(cell);
        }
    }
    let grounds: [(&str, &dyn Ground); 2] = [("a mesh", mesh), ("a grid", &grid)];
    for (name, ground) in grounds {
        for (what, one) in [("each with a goal of its own", false), ("all to one goal", true)] {
            let mut world = World::new();
            let place = |random: &mut Random| loop {
                let at = v(random.range(60., 140.) as f32, 0., random.range(60., 140.) as f32);
                if let Some(at) = ground.nearest(at) {
                    return at;
                }
            };
            for _ in 0..1000 {
                let goal = if one { v(100., 0., 100.) } else { place(&mut random) };
                let walker = world.spawn_unnamed();
                world.with(walker, Transform::at(place(&mut random))).with(walker, Walker::default().with_goal(goal));
            }
            time(&format!("a tick with 1,000 walkers on {name}, {what}"), 600, |_| {
                navigate(&mut world, ground, 1. / 60.)
            });
            let there = world.all::<Walker>().filter(|(_, walker)| walker.has_arrived()).count();
            println!("  {there} have arrived after 10 seconds");
        }
    }
}

fn main() -> Result<()> {
    grids();
    crowds(&meshes()?);
    Ok(())
}
