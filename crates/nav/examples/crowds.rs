//! Crowds in places where crowds have trouble. Prints how well they do, and draws the way of everybody:
//! `cargo run --release --example crowds -p agentengine-nav [folder] [name]`.
mod common;

use agentengine_core::{Color, Result, Vec3, jobs};
use agentengine_nav::*;
use agentengine_testkit::Image;
use agentengine_world::{Random, Transform, World};
use common::*;
use std::f64::consts::TAU;

const TICK: f64 = 1. / 60.;

struct Scene {
    name: &'static str,
    ground: Box<dyn Ground + Send>,
    overlay: Overlay,
    radius: f32,
    /// From where to where.
    walkers: Vec<(Vec3, Vec3)>,
}

fn scene(name: &'static str, pieces: Vec<Piece>, walkers: Vec<(Vec3, Vec3)>) -> Scene {
    let pieces = pieces.into_iter().enumerate().map(|(i, piece)| (format!("{i}"), piece));
    let mesh = NavMesh::build(NavSettings::default(), pieces).unwrap();
    Scene { name, overlay: mesh.overlay(), ground: Box::new(mesh), radius: 0.4, walkers }
}
fn floor(wide: f32, deep: f32) -> Piece {
    block(0., -1., 0., wide, 1., deep)
}
/// Rows of people, `wide` in each.
fn rows(count: usize, wide: usize, first: Vec3, step: f32) -> impl Iterator<Item = Vec3> {
    (0..count).map(move |i| first + v((i / wide) as f32 * step, 0., (i % wide) as f32 * step.abs()))
}
/// Two rooms with a gap in the wall between them.
fn rooms(gap: f32) -> Vec<Piece> {
    let side = (16. - gap) / 2.;
    vec![floor(30., 16.), block(14.8, 0., 0., 0.4, 3., side), block(14.8, 0., side + gap, 0.4, 3., side)]
}

/// Many who go from anywhere to anywhere through alleys that are too narrow for two.
fn alleys(name: &'static str, radius: f32) -> Scene {
    let grid = town().unwrap().with_radius(radius);
    let mut random = Random::new(6);
    let mut place = || loop {
        let at = v(random.range(0., 32.) as f32, 0., random.range(-19., 0.) as f32);
        if let Some(at) = Ground::nearest(&grid, at).filter(|near| near.distance_to(at) < 0.3) {
            return at;
        }
    };
    let walkers = (0..60).map(|_| (place(), place())).collect();
    Scene { name, overlay: grid.overlay(0.), ground: Box::new(grid), radius, walkers }
}

fn scenes() -> Vec<Scene> {
    let circle = |count: usize, radius: f64| -> Vec<(Vec3, Vec3)> {
        let at = |i: usize| {
            let turn = agentengine_core::Vec2::from_angle(i as f64 / count as f64 * TAU) * radius;
            v(15. + turn.x, 0., 15. + turn.y)
        };
        (0..count).map(|i| (at(i), at(i + count / 2))).collect()
    };
    let through = |count: usize, wide: usize, step: f32| {
        rows(count, wide, v(12., 0., 2.), -step).map(|at| (at, v(26., 0., 8.))).collect::<Vec<_>>()
    };
    let both = |count: usize| {
        let east = rows(count, 6, v(11., 0., 4.), -1.2).map(|at| (at, at + v(16., 0., 0.)));
        let west = rows(count, 6, v(19., 0., 4.6), 1.2).map(|at| (at, at - v(16., 0., 0.)));
        east.chain(west).collect::<Vec<_>>()
    };
    let hall = |deep: f32| vec![floor(50., deep)];
    let face = |count: usize, wide: usize| {
        let east = rows(count, wide, v(17., 0., 1.), -1.1).map(|at| (at, at + v(30., 0., 0.)));
        let west = rows(count, wide, v(33., 0., 1.2), 1.1).map(|at| (at, at - v(30., 0., 0.)));
        east.chain(west).collect::<Vec<_>>()
    };
    let crossing = {
        let east = rows(48, 6, v(9., 0., 12.), -1.1).map(|at| (at, at + v(20., 0., 0.)));
        let south = rows(48, 6, v(9., 0., 12.), -1.1).map(|at| (v(at.z, 0., at.x), v(at.z, 0., at.x + 20.)));
        east.chain(south).collect::<Vec<_>>()
    };
    vec![
        scene("two", hall(8.), vec![(v(10., 0., 4.), v(30., 0., 4.)), (v(30., 0., 4.), v(10., 0., 4.))]),
        scene("circle-12", vec![floor(30., 30.)], circle(12, 8.)),
        scene("circle-60", vec![floor(30., 30.)], circle(60, 13.)),
        scene("crossing", vec![floor(32., 32.)], crossing),
        scene("facing", hall(9.), face(40, 7)),
        scene("facing-narrow", hall(3.4), face(12, 2)),
        scene("door-1", rooms(1.4), through(60, 10, 1.2)),
        scene("door-2", rooms(2.4), through(60, 10, 1.2)),
        scene("both-ways-1", rooms(1.4), both(12)),
        scene("both-ways-2", rooms(2.4), both(24)),
        alleys("alleys-slim", 0.3),
        alleys("alleys-wide", 0.4),
        scene("one-point", vec![floor(30., 30.)], {
            let mut all: Vec<_> = circle(50, 13.).into_iter().map(|(at, _)| (at, v(15., 0., 15.))).collect();
            all.extend(circle(50, 11.5).into_iter().map(|(at, _)| (at, v(15., 0., 15.))));
            all
        }),
    ]
}

/// How well a crowd did.
#[derive(Clone, Copy, Default)]
struct Score {
    there: usize,
    arrivals: u32,
    seconds: f64,
    detour: f64,
    overlap: f64,
    shake: f64,
    turns: f64,
    stuck: u32,
}

/// Let a scene play for at most `seconds`, and draw it. Everybody starts a little beside their place, in another way
/// for each seed.
fn play(scene: &Scene, seconds: u32, seed: u64) -> (Score, Image) {
    let mut random = Random::new(seed);

    let Scene { ground, walkers, radius, .. } = scene;
    let mut world = World::new();
    let mut trails: Vec<Vec<Vec3>> = Vec::new();
    for (from, to) in walkers {
        let from =
            *from + v(random.range(0., 0.05) as f32, 0., random.range(0., 0.05) as f32) * f64::from(seed.min(1) as u32);
        let walker = world.spawn_unnamed();
        world.with(walker, Transform::at(from)).with(walker, Walker::new(3., *radius).with_goal(*to));
        trails.push(vec![from]);
    }
    let entities: Vec<_> = world.entities().collect();
    let (mut worst, mut shake, mut turns, mut moving) = (0f64, 0., 0u32, 0u32);
    let (mut arrived, mut stuck, mut last) = (0, 0, 0);
    let mut before = vec![(Vec3::ZERO, Vec3::ZERO); entities.len()];
    for tick in 0..60 * seconds {
        for event in navigate(&mut world, &**ground, TICK) {
            match event.happened {
                Happened::Arrived => (arrived, last) = (arrived + 1, tick),
                Happened::Stuck(_) => stuck += 1,
                _ => {}
            }
        }
        let at: Vec<Vec3> = entities.iter().map(|e| world.get::<Transform>(*e).unwrap().position).collect();
        for (i, a) in at.iter().enumerate() {
            for b in &at[..i] {
                worst = worst.max(1. - a.distance_to(*b) / f64::from(radius * 2.));
            }
            let step = *a - trails[i][trails[i].len() - 1];
            let (one, two) = before[i];
            if step.length() > 0.0005 || one.length() > 0.0005 {
                moving += 1;
                shake += (step - one).length() / TICK / TICK;
                // A step back and forth again within three ticks is shaking.
                if step.dot(one) < 0. && one.dot(two) < 0. {
                    turns += 1;
                }
            }
            before[i] = (step, one);
            trails[i].push(*a);
        }
        if world.all::<Walker>().all(|(_, walker)| walker.has_arrived()) {
            break;
        }
    }
    let length = |trail: &Vec<Vec3>| trail.windows(2).map(|leg| leg[0].distance_to(leg[1])).sum::<f64>();
    let direct: f64 = walkers
        .iter()
        .map(|(from, to)| ground.find_path(*from, *to, *radius, &Costs::new(), &mut 0).unwrap().length())
        .sum();
    let there = world.all::<Walker>().filter(|(_, walker)| walker.has_arrived()).count();
    let score = Score {
        there,
        arrivals: arrived,
        seconds: if there == walkers.len() { f64::from(last) * TICK } else { f64::from(seconds) },
        detour: trails.iter().map(length).sum::<f64>() / direct,
        overlap: worst,
        shake: shake / f64::from(moving.max(1)),
        turns: f64::from(turns) / f64::from(moving.max(1)),
        stuck,
    };
    let mut overlay = scene.overlay.clone();
    for (i, trail) in trails.iter().enumerate() {
        let color = Color::from_hsv(i as f64 / trails.len() as f64, 0.6, 1.);
        path(&mut overlay, trail.iter().copied().step_by(4), color);
    }
    overlay.add(Overlay::walkers(&world));
    (score, draw(&overlay, View::Above, 620))
}

fn main() -> Result<()> {
    let only = std::env::args().nth(2).unwrap_or_default();
    let scenes: Vec<Scene> =
        scenes().into_iter().filter(|scene| only.split(',').any(|only| scene.name.starts_with(only))).collect();
    println!(
        "{:14} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>6}",
        "", "there", "arrivals", "seconds", "longest", "detour", "overlap", "shake", "turns", "stuck"
    );
    const SEEDS: u64 = 5;
    let games: Vec<(usize, u64)> = (0..scenes.len()).flat_map(|i| (0..SEEDS).map(move |seed| (i, seed))).collect();
    let played = jobs::map(&games, |(i, seed)| {
        play(&scenes[*i], if scenes[*i].name.starts_with("alleys") { 180 } else { 60 }, *seed)
    });
    for (scene, games) in scenes.iter().zip(played.chunks(SEEDS as usize)) {
        let mean = |of: fn(&Score) -> f64| games.iter().map(|(score, _)| of(score)).sum::<f64>() / SEEDS as f64;
        let most = |of: fn(&Score) -> f64| games.iter().map(|(score, _)| of(score)).fold(0., f64::max);
        println!(
            "{:14} {:>4}/{:<4} {:>8.1} {:>8.1} {:>8.1} {:>8.3} {:>7.1}% {:>8.2} {:>8.4} {:>6.1}",
            scene.name,
            mean(|score| score.there as f64),
            scene.walkers.len(),
            mean(|score| f64::from(score.arrivals)),
            mean(|score| score.seconds),
            most(|score| score.seconds),
            mean(|score| score.detour),
            most(|score| score.overlap) * 100.,
            mean(|score| score.shake),
            mean(|score| score.turns),
            mean(|score| f64::from(score.stuck)),
        );
    }
    // The one that took longest has most to tell.
    let slowest =
        |games: &[(Score, Image)]| (0..games.len()).max_by(|a, b| games[*a].0.seconds.total_cmp(&games[*b].0.seconds));
    let images: Vec<Image> =
        played.chunks(SEEDS as usize).filter_map(|games| Some(games[slowest(games)?].1.clone())).collect();
    save(&format!("crowds{only}"), &sheet(&images, if images.len() > 3 { 3 } else { 1 }))
}
