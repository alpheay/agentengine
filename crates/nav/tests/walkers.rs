//! Walkers in small worlds: do they get there, what do they tell, and does a save change anything?
use agentengine_core::{Aabb, Vec2, Vec2i, Vec3};
use agentengine_nav::*;
use agentengine_reflect::{Reader, load, load_with, save, state_hash};
use agentengine_world::{Entity, Random, Transform, Transform2, Types, World};
use std::sync::Arc;

const TICK: f64 = 1. / 60.;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
fn block(x: f32, y: f32, z: f32, wide: f32, high: f32, deep: f32) -> Piece {
    Piece::block(Aabb::new(v(x, y, z), v(wide, high, deep)))
}
/// A hall of 20 by 10 metres, and what else there is.
fn hall(more: &[Piece]) -> NavMesh {
    let floor = block(0., -1., 0., 20., 1., 10.);
    let pieces = std::iter::once(&floor).chain(more).enumerate().map(|(i, piece)| (format!("{i}"), piece.clone()));
    NavMesh::build(NavSettings::default(), pieces).unwrap()
}
/// A wall across the hall with a door of this width in the middle.
fn door(wide: f32) -> [Piece; 2] {
    let side = 5. - wide / 2.;
    [block(9.8, 0., 0., 0.4, 3., side), block(9.8, 0., 5. + wide / 2., 0.4, 3., side)]
}
fn world() -> World {
    let mut all = Types::new();
    types(&mut all);
    World::with_types(all)
}
fn add(world: &mut World, name: &str, at: Vec3, walker: Walker) -> Entity {
    let entity = world.spawn(name);
    world.with(entity, Transform::at(at)).with(entity, walker);
    entity
}
fn at(world: &World, entity: Entity) -> Vec3 {
    world.get::<Transform>(entity).unwrap().position
}
fn state(world: &World, entity: Entity) -> &WalkerState {
    &world.get::<Walker>(entity).unwrap().state
}
/// Go on until all have arrived. Gives what happened and how many seconds it took.
fn run(world: &mut World, ground: &dyn Ground, most: f64) -> (Vec<Event>, f64) {
    let mut events = Vec::new();
    for tick in 0..(most / TICK) as u32 {
        events.extend(navigate(world, ground, TICK));
        if world.all::<Walker>().all(|(_, walker)| walker.has_arrived() || walker.goal.is_none()) {
            return (events, f64::from(tick) * TICK);
        }
    }
    let late: Vec<_> = world.all::<Walker>().filter(|(_, walker)| !walker.has_arrived()).collect();
    panic!("{} are not there after {most} seconds, such as {:?}", late.len(), late[0]);
}
/// How far two of them are inside each other, as a part of both radii.
fn overlap(world: &World) -> f64 {
    let all: Vec<_> = world.all::<Walker>().map(|(entity, walker)| (at(world, entity), walker.radius)).collect();
    let pairs = all.iter().enumerate().flat_map(|(i, a)| all[..i].iter().map(move |b| (a, b)));
    pairs.map(|(a, b)| 1. - a.0.distance_to(b.0) / f64::from(a.1 + b.1)).fold(0., f64::max)
}

#[test]
fn a_walker_goes_around_a_wall_and_tells_when_it_is_there() {
    let mesh = hall(&[block(9.8, 0., 0., 0.4, 3., 8.)]);
    let mut world = world();
    let goal = v(18., 0., 2.);
    let guard = add(&mut world, "guard", v(2., 0., 2.), Walker::default().with_goal(goal));
    let length = mesh.path(v(2., 0., 2.), goal).unwrap().length();
    let mut first = true;
    let mut before = at(&world, guard);
    let mut seconds = 0.;
    while !world.get::<Walker>(guard).unwrap().has_arrived() {
        let events = navigate(&mut world, &mesh, TICK);
        let now = at(&world, guard);
        assert!(mesh.nearest_within(now, 0.01).is_some(), "{now:?} is not on the mesh");
        assert!(before.distance_to(now) <= 3. * TICK + 1e-4);
        if first {
            assert_eq!(world.get::<Walker>(guard).unwrap().path().last(), Some(goal));
            first = false;
        }
        assert_eq!(events.is_empty(), !world.get::<Walker>(guard).unwrap().has_arrived());
        before = now;
        seconds += TICK;
        assert!(seconds < 20.);
    }
    assert!(at(&world, guard).distance_to(goal) <= 0.1);
    assert!((length / 3. ..length / 3. + 0.6).contains(&seconds), "{seconds} for {length}");
    // It looks where it went last, which is towards -Z.
    let forward = world.get::<Transform>(guard).unwrap().forward();
    assert!(forward.z < -0.6 && forward.x > 0.6, "{forward:?}");
    // It stays, and then goes to another goal.
    assert_eq!(navigate(&mut world, &mesh, TICK), []);
    world.get_mut::<Walker>(guard).unwrap().go(v(12., 0., 2.));
    navigate(&mut world, &mesh, TICK);
    assert_eq!(state(&world, guard), &WalkerState::Moving);
    world.get_mut::<Walker>(guard).unwrap().stop();
    (0..30).for_each(|_| assert_eq!(navigate(&mut world, &mesh, TICK), []));
    assert_eq!((state(&world, guard), world.get::<Walker>(guard).unwrap().wanted), (&WalkerState::Idle, Vec3::ZERO));
}

/// A doorway of which one sees the next corner only from the last one.
struct Narrow(NavMesh, Vec<Vec3>);
impl Ground for Narrow {
    fn version(&self) -> u64 {
        self.0.version()
    }
    fn radius(&self) -> f32 {
        self.0.radius()
    }
    fn nearest(&self, point: Vec3) -> Option<Vec3> {
        Ground::nearest(&self.0, point)
    }
    fn find_path(&self, from: Vec3, to: Vec3, radius: f32, costs: &Costs, work: &mut u32) -> Result<Path, NoPath> {
        self.0.find_path(from, to, radius, costs, work)
    }
    fn is_clear(&self, from: Vec3, to: Vec3, radius: f32) -> bool {
        self.0.is_clear(from, to, radius)
    }
    fn straight(&self, from: Vec3, to: Vec3, _: f32, _: &Costs) -> Option<f64> {
        self.1.iter().any(|corner| corner.distance_to(from) < 1e-3).then(|| from.distance_to(to))
    }
    fn slide(&self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        self.0.slide(from, to, radius)
    }
    fn walls(&self, point: Vec3, radius: f32, within: f32, visit: &mut dyn FnMut(Vec2, f32)) {
        self.0.walls(point, radius, within, visit);
    }
}

/// A body that needs a moment to turn comes past a corner a little beside it. It goes on, and not back and forth.
#[test]
fn who_comes_past_a_corner_does_not_turn_back_for_ever() {
    let mesh = hall(&[block(9.8, 0., 0., 0.4, 3., 8.)]);
    let goal = v(18., 0., 2.);
    let corners = mesh.path(v(2., 0., 2.), goal).unwrap().stops.iter().map(|stop| stop.at).collect();
    let ground = Narrow(mesh, corners);
    let mut world = world();
    let walker = Walker { speed: 4.6, moves: false, ..Walker::default() };
    let guard = add(&mut world, "guard", v(2., 0., 2.), walker.with_goal(goal));
    let mut velocity = Vec3::ZERO;
    for _ in 0..600 {
        navigate(&mut world, &ground, TICK);
        let more = world.get::<Walker>(guard).unwrap().wanted - velocity;
        velocity += more * (15. * TICK / more.length().max(0.001)).min(1.);
        world.get_mut::<Transform>(guard).unwrap().position += velocity * TICK;
    }
    assert!(world.get::<Walker>(guard).unwrap().has_arrived(), "{:?}", at(&world, guard));
}

/// Two crowds that go through one door in opposite directions.
fn rush(count: usize) -> World {
    let mut world = world();
    let mut random = Random::new(4);
    for i in 0..count * 2 {
        let (row, place) = ((i / 2 / 6) as f32, (i / 2 % 6) as f32);
        let (x, z) = (1.5 + row * 1.2, 1.8 + place * 1.25 + random.range(0., 0.1) as f32);
        let (from, to) = (v(x, 0., z), v(x + 12., 0., z));
        let (from, to) = if i % 2 == 0 { (from, to) } else { (to, from) };
        let walker = Walker { speed: random.range(2.5, 3.5) as f32, ..Walker::default() };
        add(&mut world, "someone", from, walker.with_goal(to));
    }
    world
}

#[test]
fn crowds_get_through_a_door_from_both_sides() {
    for (wide, count, most) in [(1.4, 10, 25.), (2.4, 18, 25.)] {
        let mesh = hall(&door(wide));
        let mut world = rush(count);
        let entities: Vec<Entity> = world.entities().collect();
        let mut steps = vec![[Vec3::ZERO; 3]; entities.len()];
        let (mut shakes, mut moves) = (0, 0);
        let mut seconds = 0.;
        while !world.all::<Walker>().all(|(_, walker)| walker.has_arrived()) {
            let before: Vec<Vec3> = entities.iter().map(|entity| at(&world, *entity)).collect();
            navigate(&mut world, &mesh, TICK);
            for (i, entity) in entities.iter().enumerate() {
                steps[i] = [steps[i][1], steps[i][2], at(&world, *entity) - before[i]];
                let [a, b, c] = steps[i];
                moves += u32::from(c.length() > 0.001);
                shakes += u32::from(a.dot(b) < 0. && b.dot(c) < 0.);
            }
            // In the crush at a corner of the door they get a few centimetres into each other.
            assert!(overlap(&world) < 0.15, "{seconds}: they walk through each other");
            seconds += TICK;
            assert!(seconds < most, "a jam in a door of {wide}");
        }
        assert!(shakes * 200 < moves, "{shakes} of {moves} steps go back and forth");
    }
}

/// The same world out of a save.
fn again(world: &World) -> World {
    let mut all = Types::new();
    types(all.add::<Transform>());
    let (again, notes) = load_with(&save(world), Reader::tolerant().give(Arc::new(all))).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    again
}

#[test]
fn a_save_in_the_middle_of_a_rush_changes_nothing() {
    let mut mesh = hall(&door(2.));
    mesh.put_link("tunnel", Link::new(v(9., 0., 1.), v(11., 0., 1.))).unwrap();
    let mut grid = Grid::new(20, 10).with_radius(0.4).with_origin(Vec2::new(0., -10.));
    (0..10).filter(|y| *y != 4).for_each(|y| assert!(grid.block(Vec2i::new(9, y))));
    let grounds: [&dyn Ground; 2] = [&mesh, &grid];
    for (which, ground) in grounds.into_iter().enumerate() {
        let mut world = rush(12);
        let cart = world.spawn("cart");
        world.with(cart, Transform::at(v(8., 0., 8.))).with(cart, Obstacle::new(0.7));
        let leader = world.find("someone").unwrap();
        add(&mut world, "follower", v(5., 0., 9.), Walker::default().with_goal(leader));
        let mut other = again(&world);
        for tick in 0..420 {
            if tick % 60 == 45 {
                other = again(&other);
            }
            let events = [&mut world, &mut other].map(|world| {
                world.get_mut::<Transform>(cart).unwrap().position.x += 0.01;
                navigate(world, ground, TICK)
            });
            assert_eq!(events[0], events[1]);
            assert_eq!(state_hash(&world), state_hash(&other), "tick {tick} on ground {which}");
        }
    }
    // The ground itself comes back as it was, too.
    let (mesh_again, _) = load::<NavMesh>(&save(&mesh)).unwrap();
    let (mut one, mut two) = (rush(6), rush(6));
    for _ in 0..200 {
        navigate(&mut one, &mesh, TICK);
        navigate(&mut two, &mesh_again, TICK);
    }
    assert_eq!(state_hash(&one), state_hash(&two));
}

#[test]
fn links_are_taken_by_name_and_wait_if_they_should() {
    let floor = [("west", block(0., -1., 0., 8., 1., 10.)), ("east", block(12., -1., 0., 8., 1., 10.))];
    let mut mesh = NavMesh::build(NavSettings::default(), floor).unwrap();
    let mut world = world();
    let hero = add(&mut world, "hero", v(2., 0., 5.), Walker::default().with_goal(v(18., 0., 5.)));
    let islands = Stuck::NoPath(NoPath::Islands);
    assert_eq!(navigate(&mut world, &mesh, TICK), [Event { entity: hero, happened: Happened::Stuck(islands) }]);
    assert_eq!(explain(&world, &mesh).len(), 1);
    assert!(explain(&world, &mesh)[0].cause.starts_with("walker `hero`: start and goal are on two islands"));
    mesh.put_link("jump", Link::new(v(7.5, 0., 5.), v(12.5, 0., 5.)).wait()).unwrap();
    let mut happened = Vec::new();
    for tick in 0..60 * 12 {
        let before = at(&world, hero);
        for event in navigate(&mut world, &mesh, TICK) {
            happened.push((tick, event.happened));
        }
        if matches!(state(&world, hero), WalkerState::Link { waiting: true, .. }) {
            assert!((before.x - 7.5).abs() < 0.3);
            if happened.last().is_some_and(|(at, _)| tick == at + 60) {
                world.get_mut::<Walker>(hero).unwrap().cross();
            }
        }
        assert!(before.distance_to(at(&world, hero)) < 3.05 * TICK);
    }
    let what: Vec<_> = happened.iter().map(|(_, what)| what.clone()).collect();
    let name = || "jump".to_owned();
    let along =
        [Happened::WaitsAtLink(name()), Happened::TookLink(name()), Happened::LeftLink(name()), Happened::Arrived];
    assert_eq!(what, along);
    assert!((60..65).contains(&(happened[1].0 - happened[0].0)));

    // Many on one link go one after the other, and not into each other.
    mesh.put_link("jump", Link::new(v(7.5, 0., 5.), v(12.5, 0., 5.))).unwrap();
    for i in 0..5 {
        let z = 2. + i as f32 * 1.3;
        add(&mut world, "west", v(3., 0., z), Walker::default().with_goal(v(17., 0., z)));
        add(&mut world, "east", v(17., 0., z + 0.3), Walker::default().with_goal(v(3., 0., z)));
    }
    let mut taken = 0;
    for _ in 0..60 * 60 {
        for event in navigate(&mut world, &mesh, TICK) {
            taken += u32::from(matches!(event.happened, Happened::TookLink(_)));
        }
        let on_it = |state: &WalkerState| matches!(state, WalkerState::Link { .. });
        let crossing: Vec<Vec3> =
            world.all::<Walker>().filter(|(_, w)| on_it(&w.state)).map(|(entity, _)| at(&world, entity)).collect();
        for (i, a) in crossing.iter().enumerate() {
            assert!(crossing[..i].iter().all(|b| a.distance_to(*b) > 0.7));
        }
    }
    assert_eq!(taken, 10);
    assert!(world.all::<Walker>().all(|(_, walker)| walker.has_arrived()));
}

#[test]
fn one_can_follow_somebody() {
    let mesh = hall(&[]);
    let mut world = world();
    let player = world.spawn("player");
    world.with(player, Transform::at(v(10., 0., 5.))).with(player, Obstacle::new(0.4));
    let dog = add(&mut world, "dog", v(2., 0., 5.), Walker { radius: 0.3, ..Walker::default() }.with_goal(player));
    let gap = |world: &World| at(world, dog).distance_to(at(world, player)) - 0.7;
    run(&mut world, &mesh, 5.);
    assert!((0. ..0.12).contains(&gap(&world)), "{}", gap(&world));
    for _ in 0..180 {
        world.get_mut::<Transform>(player).unwrap().position.x += 0.04;
        navigate(&mut world, &mesh, TICK);
    }
    assert!((0. ..1.6).contains(&gap(&world)), "{}", gap(&world));
    run(&mut world, &mesh, 5.);
    world.despawn(player);
    let gone = Event { entity: dog, happened: Happened::Stuck(Stuck::GoalGone) };
    assert_eq!(navigate(&mut world, &mesh, TICK), [gone]);
    assert_eq!(navigate(&mut world, &mesh, TICK), []);
}

#[test]
fn a_door_that_closes_makes_them_look_for_another_way() {
    let mut mesh = hall(&door(2.));
    let mut world = world();
    let one = add(&mut world, "one", v(6., 0., 5.), Walker::default().with_goal(v(18., 0., 5.)));
    (0..20).for_each(|_| assert_eq!(navigate(&mut world, &mesh, TICK), []));
    mesh.put("shut", block(9.8, 0., 3.5, 0.4, 3., 3.)).unwrap();
    let stuck = Event { entity: one, happened: Happened::Stuck(Stuck::NoPath(NoPath::Islands)) };
    assert_eq!(navigate(&mut world, &mesh, TICK), [stuck]);
    (0..100).for_each(|_| assert_eq!(navigate(&mut world, &mesh, TICK), []));
    assert!(at(&world, one).x < 9.5);
    assert!(mesh.remove("shut"));
    run(&mut world, &mesh, 10.);
    // A goal inside of a wall is stuck for another reason, and one in the way of a cart that never moves for a third.
    let mut walker = world.get_mut::<Walker>(one).unwrap();
    walker.go(v(60., 0., 5.));
    assert_eq!(navigate(&mut world, &mesh, TICK)[0].happened, Happened::Stuck(Stuck::NoPath(NoPath::NoGoal)));
    let cart = world.spawn("cart");
    world.with(cart, Transform::at(v(10., 0., 5.))).with(cart, Obstacle::new(1.));
    walker = world.get_mut::<Walker>(one).unwrap();
    walker.go(v(2., 0., 5.));
    let mut events = Vec::new();
    (0..60 * 9).for_each(|_| events.extend(navigate(&mut world, &mesh, TICK)));
    assert_eq!(events, [Event { entity: one, happened: Happened::Stuck(Stuck::Blocked) }]);
    world.despawn(cart);
    run(&mut world, &mesh, 10.);
}

#[test]
fn a_flat_game_walks_on_a_grid() {
    let grid = Grid::parse(
        "..........
         .####.###.
         .#..#...#.
         .#.##.#.#.
         .#......#.
         .########.
         ..........",
    )
    .unwrap()
    .with_cell_size(16.)
    .with_radius(5.);
    let mut world = world();
    let cell = |x: i32, y: i32| grid.center(Vec2i::new(x, y));
    let walker = Walker { speed: 60., acceleration: 600., radius: 5., reach: 1., ..Walker::default() };
    for (from, to) in [(cell(0, 0), cell(2, 4)), (cell(2, 4), cell(9, 6)), (cell(9, 0), cell(3, 4))] {
        let entity = world.spawn("ghost");
        world.with(entity, Transform2::at(from)).with(entity, walker.clone().with_goal(to));
    }
    let mut seconds = 0.;
    while !world.all::<Walker>().all(|(_, walker)| walker.has_arrived()) {
        navigate(&mut world, &grid, TICK);
        for (_, transform) in world.all::<Transform2>() {
            assert!(grid.is_free(grid.cell_at(transform.position)), "{:?}", transform.position);
        }
        seconds += TICK;
        assert!(seconds < 20.);
    }
    for (entity, walker) in world.all::<Walker>() {
        let Some(Goal::Point(goal)) = walker.goal else { panic!() };
        assert!(world.get::<Transform2>(entity).unwrap().position.distance_to(Vec2::new(goal.x, goal.y)) < 6.);
    }
    // On a grid below a game in space, the game keeps the heights.
    let mut space = self::world();
    let one = add(&mut space, "one", v(8., 7., -8.), walker.with_goal(v(150., 3., -8.)));
    run(&mut space, &grid, 6.);
    assert_eq!(at(&space, one).y, 7.);
}

#[test]
fn a_game_with_physics_moves_them_itself() {
    let mesh = hall(&door(2.));
    let mut world = world();
    let walker = Walker { moves: false, lift: 0.9, ..Walker::default() };
    let one = add(&mut world, "one", v(2., 0.9, 2.), walker.with_goal(v(18., 0., 8.)));
    let mut seconds = 0.;
    while !world.get::<Walker>(one).unwrap().has_arrived() {
        let before = *world.get::<Transform>(one).unwrap();
        navigate(&mut world, &mesh, TICK);
        assert_eq!(world.get::<Transform>(one), Some(&before));
        let wanted = world.get::<Walker>(one).unwrap().wanted;
        assert!(wanted.length() <= 3.001 && wanted.y == 0.);
        // Something slows it down.
        world.get_mut::<Transform>(one).unwrap().position += wanted * (TICK * 0.8);
        seconds += TICK;
        assert!(seconds < 12.);
    }
}

#[test]
fn searches_are_spread_over_ticks() {
    let mesh = hall(&door(2.));
    let mut world = world();
    for i in 0..60 {
        let from = v(1. + (i % 10) as f32 * 0.85, 0., 1. + (i / 10) as f32 * 0.9);
        add(
            &mut world,
            "one",
            from,
            Walker::default().with_goal(v(12. + (i % 7) as f32, 0., 2. + (i / 7) as f32 * 0.8)),
        );
    }
    let waiting = |world: &World| world.all::<Walker>().filter(|(_, w)| w.state == WalkerState::Planning).count();
    let mut left = vec![60];
    while left[left.len() - 1] > 0 {
        navigate_with(&mut world, &mesh, TICK, &Options { work: 100, ..Options::default() });
        left.push(waiting(&world));
    }
    let done: Vec<usize> = left.windows(2).map(|two| two[0] - two[1]).collect();
    assert!(done.len() >= 4 && done.iter().all(|done| (1..=20).contains(done)), "{done:?}");
    // Even without any work to spend, one gets a path in every tick.
    let mut world = rush(3);
    navigate_with(&mut world, &mesh, TICK, &Options { work: 0, ..Options::default() });
    assert_eq!(waiting(&world), 5);
}

#[test]
fn those_above_and_those_who_stand_are_not_in_the_way() {
    // One on a bridge and one below it, at the same time at the same place on the map.
    let mesh = hall(&[block(0., 3., 4., 20., 0.2, 2.)]);
    let mut world = world();
    let high = add(&mut world, "high", v(2., 3.2, 5.), Walker::default().with_goal(v(18., 3.2, 5.)));
    let low = add(&mut world, "low", v(18., 0., 5.), Walker::default().with_goal(v(2., 0., 5.)));
    let (_, seconds) = run(&mut world, &mesh, 10.);
    assert!(seconds < 16. / 3. + 0.4);
    for (entity, height) in [(high, 3.2), (low, 0.)] {
        assert!((at(&world, entity).z - 5.).abs() < 0.01 && (at(&world, entity).y - height).abs() < 0.01);
    }
    // Somebody without a goal steps out of the way of a player.
    let mesh = hall(&[]);
    let mut world = self::world();
    let bored = add(&mut world, "bored", v(10., 0., 5.1), Walker::default());
    let player = world.spawn("player");
    world.with(player, Transform::at(v(6., 0., 5.))).with(player, Obstacle::default());
    for _ in 0..200 {
        world.get_mut::<Transform>(player).unwrap().position.x += 0.04;
        navigate(&mut world, &mesh, TICK);
        assert!(at(&world, bored).distance_to(at(&world, player)) > 0.7);
    }
    assert!(at(&world, bored).x < 12., "it runs away instead of making room");
}

#[test]
fn a_level_at_the_origin_can_hold_its_walkers() {
    let mesh = hall(&[]);
    let mut world = world();
    let level = world.spawn("level");
    world.insert(level, Transform::default());
    let guard = add(&mut world, "guard", v(2., 0., 2.), Walker::default().with_goal(v(6., 0., 2.)));
    world.attach(guard, Some(level)).unwrap();
    run(&mut world, &mesh, 5.);
    assert!(at(&world, guard).distance_to(v(6., 0., 2.)) < 0.3 && explain(&world, &mesh).is_empty());
}

#[test]
fn a_walker_that_cannot_walk_is_explained() {
    let mesh = hall(&[]);
    let mut world = world();
    let lost = world.spawn("lost");
    world.with(lost, Walker::default().with_goal(v(2., 0., 2.)));
    let child = add(&mut world, "child", v(1., 0., 1.), Walker::default().with_goal(v(2., 0., 2.)));
    let cart = world.spawn("cart");
    world.insert(cart, Transform::at(v(1., 0., 0.)));
    world.attach(child, Some(cart)).unwrap();
    add(&mut world, "giant", v(5., 0., 5.), Walker::new(1., 2.));
    add(&mut world, "statue", v(5., 0., 2.), Walker::new(0., 0.3).with_goal(v(2., 0., 2.)));
    add(&mut world, "fine", v(8., 0., 2.), Walker::default().with_goal(v(2., 0., 2.)));
    navigate(&mut world, &mesh, TICK);
    let told: Vec<String> = explain(&world, &mesh).into_iter().map(|fault| fault.cause).collect();
    let begin =
        ["`lost`: it has no place", "`child`: it is attached", "`giant`: its radius is 2", "`statue`: its speed"];
    assert_eq!(told.len(), begin.len(), "{told:?}");
    assert!(told.iter().zip(begin).all(|(told, begin)| told.contains(begin)), "{told:?}");
    // What a walker must not use is no way for it.
    let mut mesh = hall(&door(2.));
    mesh.put("water", Piece::zone(Aabb::new(v(9., -1., 0.), v(2., 3., 10.)), "water")).unwrap();
    let costs = [("water".to_owned(), f32::INFINITY)].into();
    let mut world = self::world();
    add(&mut world, "cat", v(2., 0., 5.), Walker { costs, ..Walker::default() }.with_goal(v(18., 0., 5.)));
    add(&mut world, "duck", v(2., 0., 3.), Walker::default().with_goal(v(18., 0., 3.)));
    let forbidden = Happened::Stuck(Stuck::NoPath(NoPath::Forbidden));
    assert_eq!(
        navigate(&mut world, &mesh, TICK).into_iter().map(|event| event.happened).collect::<Vec<_>>(),
        [forbidden]
    );
    let overlay = Overlay::walkers(&world);
    assert_eq!(overlay.labels.len(), 1);
    assert!(overlay.lines.len() > 24);
}

#[test]
fn walkers_stay_on_a_cheap_road() {
    let zone = |x: f32, z: f32, wide: f32, deep: f32| Piece::zone(Aabb::new(v(x, -0.5, z), v(wide, 1., deep)), "road");
    let pieces = [
        ("floor", block(0., -1., 0., 20., 1., 20.)),
        ("east", zone(0., 0., 20., 3.)),
        ("south", zone(17., 0., 3., 20.)),
    ];
    let settings = NavSettings { areas: [("road".to_owned(), 0.3)].into(), ..NavSettings::default() };
    let mesh = NavMesh::build(settings, pieces).unwrap();
    let mut world = world();
    let cart = add(&mut world, "cart", v(1., 0., 1.), Walker::default().with_goal(v(19., 0., 19.)));
    let mut beside = 0f32;
    while !world.get::<Walker>(cart).unwrap().has_arrived() {
        navigate(&mut world, &mesh, TICK);
        let at = at(&world, cart);
        beside = beside.max((at.z - 3.).min(17. - at.x));
    }
    assert!(beside < 0.5, "{beside} m beside the road");
}

/// All events until nobody moves any more, and how many seconds that took.
fn rest(world: &mut World, ground: &dyn Ground) -> (Vec<Event>, f64) {
    let mut events = Vec::new();
    for tick in 0..60 * 30 {
        events.extend(navigate(world, ground, TICK));
        if world.all::<Walker>().all(|(_, walker)| walker.path().next().is_none() && walker.wanted == Vec3::ZERO) {
            return (events, f64::from(tick) * TICK);
        }
    }
    let late: Vec<_> = world.all::<Walker>().filter(|(_, walker)| walker.path().next().is_some()).collect();
    panic!("{} never rest, such as {:?}", late.len(), late[0]);
}
fn near(goal: Vec3) -> Walker {
    Walker { approach: true, ..Walker::default() }.with_goal(goal)
}

#[test]
fn a_walker_without_a_way_goes_near_until_there_is_one() {
    let mut mesh = hall(&door(2.));
    mesh.put("shut", block(9.8, 0., 3.5, 0.4, 3., 3.)).unwrap();
    let mut world = world();
    let one = add(&mut world, "one", v(2., 0., 2.), near(v(18., 0., 5.)));
    assert_eq!(navigate(&mut world, &mesh, TICK), []);
    assert_eq!(state(&world, one), &WalkerState::Approaching(NoPath::Islands));
    assert!(explain(&world, &mesh)[0].cause.contains("as near as it can"));
    // A save in the middle of its way does not matter.
    let mut copy = again(&world);
    let events: Vec<_> = (0..60 * 5)
        .flat_map(|_| {
            let events = navigate(&mut world, &mesh, TICK);
            assert_eq!(events, navigate(&mut copy, &mesh, TICK));
            assert_eq!(state_hash(&world), state_hash(&copy));
            events
        })
        .collect();
    // It says so once and stays there.
    assert_eq!(events, [Event { entity: one, happened: Happened::Stuck(Stuck::NoPath(NoPath::Islands)) }]);
    assert!(at(&world, one).distance_to(v(9.4, 0., 5.)) < 0.2, "{:?}", at(&world, one));
    // Then the way opens.
    assert!(mesh.remove("shut"));
    run(&mut world, &mesh, 6.);
    // The place nearest to a goal beside the ground is at its edge.
    world.get_mut::<Walker>(one).unwrap().go(v(30., 0., 5.));
    rest(&mut world, &mesh);
    assert_eq!(state(&world, one), &WalkerState::Stuck(Stuck::NoPath(NoPath::NoGoal)));
    assert!(at(&world, one).x > 19.4);
    // Whoever does not ask for it stops where it is.
    world.get_mut::<Walker>(one).unwrap().approach = false;
    world.get_mut::<Walker>(one).unwrap().go(v(-30., 0., 5.));
    assert_eq!(navigate(&mut world, &mesh, TICK).len(), 1);
    assert!(at(&world, one).x > 19.4);
    assert!(explain(&world, &mesh)[0].fix.contains("`approach = true`"));
}

#[test]
fn what_is_forbidden_or_leads_only_back_is_no_way_near() {
    let mut mesh = hall(&door(2.));
    mesh.put("water", Piece::zone(Aabb::new(v(6., -1., 0.), v(8., 3., 10.)), "water")).unwrap();
    let mut world = world();
    let costs: Costs = [("water".to_owned(), f32::INFINITY)].into();
    let cat = add(&mut world, "cat", v(2., 0., 5.), Walker { costs, ..near(v(18., 0., 5.)) });
    rest(&mut world, &mesh);
    assert_eq!(state(&world, cat), &WalkerState::Stuck(Stuck::NoPath(NoPath::Forbidden)));
    assert!((5.5..6.1).contains(&at(&world, cat).x), "{:?}", at(&world, cat));
    // A jump down, and the goal is up there.
    let mut mesh = hall(&[block(0., 0., 0., 5., 4., 10.)]);
    mesh.put_link("jump", Link::new(v(4., 4., 5.), v(6., 0., 5.)).one_way()).unwrap();
    let mut world = self::world();
    let one = add(&mut world, "one", v(18., 0., 5.), near(v(3., 4., 2.)));
    rest(&mut world, &mesh);
    assert!(matches!(state(&world, one), WalkerState::Stuck(Stuck::NoPath(_))), "{:?}", state(&world, one));
    assert!(at(&world, one).distance_to(v(5.4, 0., 2.)) < 0.3, "{:?}", at(&world, one));
}

#[test]
fn many_stand_around_the_nearest_place_and_say_so_once() {
    let mesh = hall(&[block(9.8, 0., 0., 0.4, 3., 10.)]);
    let mut world = world();
    for i in 0..12 {
        add(&mut world, "one", v(1. + (i % 3) as f32, 0., 1. + (i / 3) as f32 * 2.), near(v(12., 0., 5.)));
    }
    let (events, seconds) = rest(&mut world, &mesh);
    assert!(seconds < 12., "{seconds}");
    let blocked = events.iter().filter(|event| event.happened == Happened::Stuck(Stuck::Blocked)).count();
    assert_eq!(events.len() - blocked, 12, "{events:?}");
    assert!(blocked <= 2 && overlap(&world) < 0.2, "{blocked} {}", overlap(&world));
    let far = world.all::<Walker>().map(|(entity, _)| at(&world, entity).distance_to(v(9.4, 0., 5.)));
    assert!(far.fold(0., f64::max) < 3.5);
    (0..200).for_each(|_| assert_eq!(navigate(&mut world, &mesh, TICK), []));
}

#[test]
fn a_walker_keeps_beside_somebody_behind_a_fence() {
    let grid = Grid::parse(
        "............
         ............
         ############
         ............",
    )
    .unwrap();
    let mut world = world();
    let hare = world.spawn("hare");
    world.with(hare, Transform2::at(Vec2::new(1.5, 0.5)));
    let dog = world.spawn("dog");
    let walker = Walker { approach: true, reach: 0.5, ..Walker::new(4., 0.3) }.with_goal(hare);
    world.with(dog, Transform2::at(Vec2::new(10.5, 3.5))).with(dog, walker);
    let place = |world: &World, who| world.get::<Transform2>(who).unwrap().position;
    rest(&mut world, &grid);
    assert_eq!(state(&world, dog), &WalkerState::Stuck(Stuck::NoPath(NoPath::Islands)));
    assert!(place(&world, dog).distance_to(Vec2::new(1.5, 2.3)) < 0.2, "{:?}", place(&world, dog));
    for tick in 1..=180 {
        world.get_mut::<Transform2>(hare).unwrap().position.x = 1.5 + tick as f32 * 0.05;
        navigate(&mut world, &grid, TICK);
        let (hare, dog) = (place(&world, hare), place(&world, dog));
        assert!((hare.x - dog.x).abs() < 1.5 && dog.y > 2., "{hare:?} {dog:?}");
    }
    // Where it can get to is looked for all over the grid if it must be.
    let far = Grid::parse(&format!("{}\n{}", "#".repeat(300), ".".to_owned() + &"#".repeat(299))).unwrap();
    let path = far.find_nearest(v(0.5, 0., -0.5), v(299., 0., -0.5), 0., &Costs::new(), &mut 0).unwrap();
    assert!(path.stops.last().unwrap().at.x < 1.);
}
