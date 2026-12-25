//! What one sees and hears of a race: the cameras, the lights at the start, blows and coins, and the music.
use super::course::Course;
use super::items::{self, News};
use super::pages::medal;
use super::race::{self, Entrant, FLIGHT, LIGHTS, Mode, Pilot, Race};
use super::signs;
use super::state::{Command, State};
use crate::kit::car::{Car, Chase};
use crate::kit::driver::Racer;
use agentengine_game::prelude::*;

/// Seconds from the finish until the page with the result.
pub const RESULT: f64 = 3.2;

/// The cameras and the map of a new race.
pub fn arrive(game: &mut State, start: &Start) -> Result<()> {
    game.hud.chart = game.chart();
    let world = &mut game.world;
    let player = race::player(world);
    let first = world.all::<Racer>().next().map(|(entity, _)| entity);
    world.each::<&mut Rig>(|_, rig| rig.target = player.or(first));
    // One that flies over the track before the start, stands beside the road behind the title, and looks back.
    let eye = start.spawn(world, "race/eye", "eye", Vec3::UP * 20.)?;
    if let Some(camera) = world.get_mut::<Camera>(eye) {
        camera.priority = 9;
    }
    Ok(())
}

/// Look from here to there with the eye beside the road.
fn look<C>(world: &mut World, step: &mut Step<C>, from: Vec3, to: Vec3, cut: bool) {
    let ground = step.ground(world, from).map_or(-100., |ground| ground.at.y);
    let from = Vec3::new(from.x, from.y.max(ground + 1.6), from.z);
    let Some(eye) = world.find("eye") else { return };
    if let Some(place) = world.get_mut::<Transform>(eye) {
        *place = Transform::at(from).look_at(to);
    }
    if cut {
        step.cut(eye);
    }
}

/// Before the lights: a few places of the track, and then down to the grid.
fn fly<C>(world: &mut World, step: &mut Step<C>, clock: f64) {
    let Some(views) = world.first::<Course>().map(|(_, course)| course.views.clone()) else { return };
    let time = clock + LIGHTS + FLIGHT;
    let each = FLIGHT / views.len().max(1) as f64;
    let i = (time / each) as usize;
    let Some([metres, side, high]) = views.get(i) else { return };
    let part = time - each * i as f64;
    let on = |more: f64, side: f32| race::on_road(world, metres + more as f32, side).map(|at| at.position);
    let (Some(from), Some(to)) = (on(part * 7., *side), on(26. + part * 7., 0.)) else { return };
    look(world, step, from + Vec3::UP * f64::from(*high), to + Vec3::UP, part < step.seconds * 1.5);
}

/// Behind the title: a camera beside the road, which looks after them, and then the next one.
fn watch<C>(world: &mut World, step: &mut Step<C>, clock: f64) {
    const EACH: f64 = 5.5;
    let Some(first) = Race::order(world).into_iter().nth(2) else { return };
    let Some(way) = world.get::<Racer>(first).map(|racer| racer.way) else { return };
    let cut = clock % EACH < step.seconds * 1.5;
    let Some(eye) = world.find("eye") else { return };
    let mut from = world.global(eye).origin;
    if cut {
        let turn = (clock / EACH) as i64;
        let side = [7.5, -8., 8.5, -7.][turn.rem_euclid(4) as usize];
        let Some(place) = race::on_road(world, way + 48., side) else { return };
        from = place.position + Vec3::UP * [2.2, 4.6, 1.3, 7.][turn.rem_euclid(4) as usize];
    }
    // The menu is in the middle of the picture, and the cars are beside it.
    let to = world.global(first).origin + Vec3::UP * 0.8;
    let to = to + (to - from).cross(Vec3::UP) * 0.5;
    look(world, step, from, to, cut);
}

/// The lamps over the start: three red ones, one after the other, and then all green.
pub fn lights(game: &mut State, step: &mut Step<Command>) {
    let clock = game.race.clock;
    let lit = if clock < -LIGHTS || clock > 4. { 0 } else { (clock + LIGHTS).floor() as usize + 1 };
    let course = game.world.first::<Course>().map(|(entity, _)| game.world.label(entity)).unwrap_or_default();
    for i in 0..3 {
        let Some(lamp) = game.world.find(&format!("{course}.lights.lamp-{}", i + 1)) else { continue };
        let color = match (lit > i, clock >= 0.) {
            (true, true) => 0x3dff7aff,
            (true, false) => 0xff3328ff,
            _ => 0x16181cff,
        };
        if let Some(material) = game.world.get_mut::<Material>(lamp) {
            (material.emission, material.energy) = (Color::hex(color), if lit > i { 5. } else { 0. });
        }
    }
    if race::player(&game.world).is_none() {
        return;
    }
    let is = |at: f64| (at..at + step.seconds).contains(&clock);
    if is(-3.) || is(-2.) || is(-1.) {
        step.sound("countdown", ());
        step.rumble(0.2, 0.08);
    } else if is(0.) {
        step.sound("go", ());
        step.rumble(0.6, 0.25);
    }
}

pub fn music(game: &State, step: &mut Step<Command>) {
    let playing = game.menus.playing.as_str();
    if !game.race.on || playing.is_empty() {
        step.music(if playing == super::state::PODIUM { "victory" } else { "menu" });
        return;
    }
    if game.race.clock < -LIGHTS {
        return;
    }
    step.music("race");
    let lap = race::player(&game.world).and_then(|player| game.world.get::<Racer>(player)).map_or(0, |own| own.lap());
    let last = game.choice.mode != Mode::Practice && lap as u32 >= game.race.laps;
    step.heat(if game.race.clock < 0. || game.race.is_over() {
        0.15
    } else if last {
        0.9
    } else {
        0.5
    });
}

/// The player is over the line.
pub fn finish(game: &mut State, step: &mut Step<Command>, car: Entity) {
    let good = match game.choice.mode {
        Mode::Cup => game.race.place() <= 3,
        _ => game.race.best(game.world.get::<Racer>(car)).is_some_and(|best| medal(game, best) > 0),
    };
    step.stinger(if good { "won" } else { "lost" });
    step.sound(if good { "win" } else { "notice" }, ());
    step.rumble(0.7, 0.4);
    let place = game.world.global(car);
    for ahead in [6., 14.] {
        step.effect(&mut game.world, "confetti", place.origin - place.basis.z() * ahead + Vec3::UP * 2.);
    }
    for camera in game.world.having::<&Chase>() {
        game.world.remove::<Chase>(camera);
    }
    game.world.each::<&mut Rig>(|_, rig| {
        // Around the car, which stands left of the page with the result.
        (rig.kind, rig.spin, rig.pitch, rig.distance) = (RigKind::Orbit, 24., Some(-14.), Some(7.5));
        // Barriers do not push it to the car, which would be out of the picture then.
        (rig.side, rig.solid) = (Some(2.5), false);
    });
}

/// Coins, hits and what a bubble held off.
pub fn tell(game: &mut State, step: &mut Step<Command>, news: &News, player: Option<Entity>) {
    if game.race.is_over() {
        return;
    }
    let mine = |who: &Entity| Some(*who) == player;
    let name = |who: Entity| pilot(&game.world, who).name;
    match news {
        News::Coin(who) if mine(who) => {
            let coins = game.world.get::<Entrant>(*who).map_or(0, |own| own.coins);
            let sound = step.sound("coin", ());
            (sound.volume, sound.pitch) = (0.7, 0.94 + coins as f32 * 0.03);
        }
        News::Hit { who, by } if mine(who) => {
            let text = by.map(|by| format!("{} got you", name(by))).unwrap_or_default();
            game.hud.say("target", &text);
            step.shake(&mut game.world, 0.7, ());
            step.rumble(0.9, 0.35);
        }
        News::Hit { who, by: Some(by) } if mine(by) => {
            let text = format!("Hit! {} spins", name(*who));
            game.hud.say("target", &text);
            step.sound("confirm", ());
        }
        News::Safe(who) if mine(who) => game.hud.say("shield", "The bubble held"),
        _ => {}
    }
}

/// Who drives this car.
pub fn pilot(world: &World, car: Entity) -> Pilot {
    let key = world.get::<Entrant>(car).map(|own| own.pilot.clone()).unwrap_or_default();
    world.files::<Pilot>().get(&key).cloned().unwrap_or_default()
}

/// Everything after the cars have moved.
pub fn step(game: &mut State, step: &mut Step<Command>, player: Option<Entity>) {
    let clock = game.race.clock;
    let Some(player) = player else {
        watch(&mut game.world, step, clock);
        return;
    };
    if clock < -LIGHTS {
        fly(&mut game.world, step, clock);
    }
    let Some(main) = game.world.first::<Rig>().map(|(entity, _)| entity) else { return };
    if (-LIGHTS..-LIGHTS + step.seconds).contains(&clock) {
        step.camera(&mut game.world, main, 0.);
    }
    look_back(game, step, main, player);
    let above = game.world.global(player).origin;
    if let Some(place) = game.world.find("rain").and_then(|rain| game.world.get_mut::<Transform>(rain)) {
        place.position = above;
    }
    if let Some((level, boost)) = game.world.get::<Car>(player).map(|car| (car.level(), car.now.boost)) {
        if level > game.race.level {
            let sound = step.sound("confirm", ());
            (sound.volume, sound.pitch) = (0.5, 0.9 + 0.2 * level as f32);
            step.rumble(0.15 * level as f32, 0.08);
        }
        game.race.level = level;
        // The camera trembles for as long as it lasts.
        if boost > 0. && game.world.get::<Rig>(main).is_some_and(|rig| rig.trauma < 0.24) {
            step.shake(&mut game.world, 0.05, ());
        }
    }
    let near = items::next_behind(&game.world, player).map(|(far, _)| if far < 18. { 6 } else { 12 });
    if near.is_some_and(|ticks| step.tick.0.is_multiple_of(ticks)) {
        step.sound("warning", ()).volume = 0.6;
    }
    if game.race.is_over() && game.race.after() < RESULT && game.race.place() <= 3 && step.tick.0.is_multiple_of(20) {
        let side = f64::from(step.tick.0 as u32 / 20 % 3) * 3. - 3.;
        let place = game.world.global(player);
        step.effect(&mut game.world, "confetti", place.origin + place.basis.x() * side + Vec3::UP * 2.5);
    }
    signs::step(game, player);
}

fn look_back(game: &mut State, step: &mut Step<Command>, main: Entity, player: Entity) {
    if game.race.clock < 0. {
        return;
    }
    let Some(eye) = game.world.find("eye") else { return };
    let is = game.world.get::<Camera>(eye).map(|eye| eye.priority)
        > game.world.get::<Camera>(main).map(|main| main.priority);
    if game.back {
        let place = game.world.global(player);
        let back = place.basis.z();
        let from = place.origin - back * 5.2 + Vec3::UP * 2.1;
        look(&mut game.world, step, from, place.origin + back * 6. + Vec3::UP * 0.6, !is);
    }
    if game.back != is {
        step.camera(&mut game.world, if game.back { eye } else { main }, 0.);
    }
}
