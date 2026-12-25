//! What stands over the picture: the place, the lap and the hints, names, the speed, what one has, and large words.
use super::course::{self, Course};
use super::items::{self, Item};
use super::pages::{MEDALS, ordinal};
use super::race::{self, Entrant, FLIGHT, LIGHTS, Mode, Pilot, RULES, Race};
use super::state::State;
use super::view::{RESULT, pilot};
use crate::kit::car::Car;
use crate::kit::driver::Racer;
use crate::kit::icons;
use crate::kit::prompts::{self, Prompts};
use agentengine_game::canvas::Align;
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use std::f64::consts::TAU;

const HINTS: Prompts = Prompts::new(40.);
/// Of the three levels of a drift, as the sparks of `move/car` have them.
const SPARKS: [u32; 4] = [0xd5dbe6ff, 0x5cc8ffff, 0xffa53cff, 0xff6ad5ff];

/// Everything that `ui/hud` draws, in each tick of a race.
pub fn step(game: &mut State, player: Entity) {
    let (world, race, hud) = (&game.world, &mut game.race, &mut game.hud);
    let (Some(own), Some(racer), Some(car)) =
        (world.get::<Entrant>(player), world.get::<Racer>(player), world.get::<Car>(player))
    else {
        return;
    };
    let told = std::mem::take(&mut race.told);
    if !told.is_empty() {
        hud.say("bolt", &told);
    }
    if race.clock < -LIGHTS || race.is_over() {
        return;
    }
    let order = Race::order(world);
    let place = order.iter().position(|car| *car == player).unwrap_or(0) as u32 + 1;
    let lap = racer.lap() as u32;
    match game.choice.mode {
        Mode::Cup => {
            hud.race(lap, race.laps, place, order.len() as u32);
            hud.count("coin", own.coins, Some(RULES.coins));
        }
        mode => {
            hud.count("flag", lap.max(1), (mode == Mode::Trial).then_some(race.laps));
        }
    }
    let clock = hud.clock(race.clock.max(0.));
    if let Some(ghost) = &race.ghost {
        clock.text(&format!("Best {}", time(ghost.seconds.into())));
    }
    hud.map(world.global(player).origin, 130.);
    for other in order.iter().filter(|other| **other != player) {
        hud.mark("token", world.global(*other).origin).color(pilot(world, *other).color);
    }
    hud.starts(-race.clock);

    // The first minute explains itself.
    let first = game.drifts < 2;
    if race.clock < 0. {
        hud.hint("gas>", "Give gas at 1");
    } else if own.item.is_some() && own.waits <= 0. {
        hud.hint("item", "Use it");
    } else if first && car.now.drift != 0. {
        hud.hint("drift", if car.level() == 0 { "Hold it until the sparks are blue" } else { "Let go for a boost" });
    } else if first && car.now.speed > 14. && race::bend(world, racer.way + car.now.speed * 0.6).abs() > 0.02 {
        hud.hint("drift", "Hold in this curve");
    }
    if racer.wrong > 1.2 {
        hud.hint("back", "Wrong way! Back on the road");
    }
    if let Some((seconds, best)) = race.lap.take() {
        let last = game.choice.mode != Mode::Practice && racer.lap() as u32 == race.laps;
        let more = if last {
            "  Last lap!"
        } else if best {
            "  Best lap!"
        } else {
            ""
        };
        let text = format!("{}{more}", time(f64::from(seconds)));
        hud.say("flag", &text);
    }
}

/// `1:23.45`
pub fn time(seconds: f64) -> String {
    let hundredths = (seconds * 100.).round().max(0.) as u64;
    format!("{}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

/// Over the picture: names, the speed, what one has, and lines at the edges when it is fast.
pub fn draw(game: &State, frame: &mut Frame) {
    marks(game, frame);
    if game.menus.is_open() || !game.race.on {
        return;
    }
    let Some(player) = race::player(&game.world) else { return };
    let (Some(car), Some(own)) = (game.world.get::<Car>(player), game.world.get::<Entrant>(player)) else { return };
    let (race, unit) = (&game.race, frame.unit);
    if race.clock < -LIGHTS {
        flight(game, frame);
        return;
    }
    let fast = car.now.boost.min(0.4) * 2.5 + car.now.draft * 0.6 + ((car.now.speed / car.top) - 0.96).clamp(0., 0.1);
    if !race.is_over() {
        lines(frame, fast.min(1.));
    }
    if !race.is_over() {
        names(game, frame, player);
    }
    game.hud.draw(frame);
    if race.is_over() {
        finished(game, frame);
        return;
    }
    let corner = frame.size - Vec2::new(112., 104.) * f64::from(unit);
    speed(frame, car, corner, unit);
    if game.choice.mode == Mode::Cup {
        item(frame, own, corner - Vec2::new(0., 128. * unit), unit, race.clock);
        if let Some((far, side)) = items::next_behind(&game.world, player) {
            warning(frame, far, side);
        }
    }
}

/// A tyre comes from behind: a sign at the lower edge, on the side of the tyre, which grows and blinks.
fn warning(frame: &mut Frame, far: f32, side: f32) {
    let unit = frame.unit;
    let near = 1. - far / 45.;
    let at = Vec2::new(frame.size.x * 0.5 + side * 40. * unit, frame.size.y - 128. * unit);
    let radius = (22. + 16. * near) * unit;
    let blinks = (frame.time * if near > 0.6 { 10. } else { 5. }).fract() < 0.6;
    frame.circle(at, radius + 5. * unit, Color::hex(0x0e131fff).with_alpha(0.8));
    frame.circle(at, radius, Color::hex(if blinks { 0xff3d3dff } else { 0x8f1f28ff }));
    let icon = Rect2::new(at - Vec2::new(radius, radius) * 0.72, Vec2::new(radius, radius) * 1.44);
    icons::draw(&mut frame.canvas, "target", icon, Color::WHITE);
}

/// Names over those who are near, the nearest first. Where two would lie on each other the farther one waits.
fn names(game: &State, frame: &mut Frame, player: Entity) {
    let unit = frame.unit;
    let me = frame.place(player).origin;
    let mut near: Vec<(f64, Vec3, String)> = Vec::new();
    for (entity, other) in game.world.all::<Entrant>().filter(|(entity, _)| *entity != player) {
        let at = frame.place(entity).origin;
        near.push(((at - me).length(), at, other.pilot.clone()));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pilots = game.world.files::<Pilot>();
    let mut taken: Vec<Rect2> = Vec::new();
    for (far, at, key) in near {
        let (Some(spot), Some(own)) = (frame.at(at + Vec3::UP * 2.3), pilots.get(&key)) else { continue };
        let seen = ((46. - far) / 14.).min((far - 5.) / 3.).clamp(0., 0.95);
        let size = 15. * unit;
        let wide = frame.text_width(&own.name, size) + 18. * unit;
        let plate = Rect2::new(spot - Vec2::new(wide * 0.5, 13. * unit), Vec2::new(wide, 25. * unit));
        if seen <= 0. || taken.iter().any(|other| other.intersects(plate)) {
            continue;
        }
        taken.push(plate);
        frame.rounded(plate, 9. * unit, Color::hex(0x0e131fff).with_alpha(0.66 * seen));
        let line =
            Rect2::new(spot + Vec2::new(wide * -0.5 + 9. * unit, 7. * unit), Vec2::new(wide - 18. * unit, 2.5 * unit));
        frame.rect(line, own.color.with_alpha(seen));
        frame.text_centered(&own.name, spot - Vec2::new(0., 11. * unit), size, Color::WHITE.with_alpha(seen));
    }
}

/// The name of the track while the camera flies.
fn flight(game: &State, frame: &mut Frame) {
    let Some(track) = RULES.tracks.get(game.choice.track) else { return };
    let (unit, size) = (frame.unit, frame.size);
    let seen = ((game.race.clock + LIGHTS + FLIGHT) * 2.).min((-LIGHTS - game.race.clock) * 3.).clamp(0., 1.);
    let left = 56. * unit;
    let y = size.y - 178. * unit;
    let dark = Color::hex(0x0e131fff);
    let bars = 54. * unit * seen as f32;
    frame.rect(Rect2::new(Vec2::ZERO, Vec2::new(size.x, bars)), dark);
    frame.rect(Rect2::new(Vec2::new(0., size.y - bars), Vec2::new(size.x, bars)), dark);
    let class = &RULES.classes[game.class()];
    let above = match game.choice.mode {
        Mode::Cup => format!("Race {} of {} · {}", game.round + 1, RULES.tracks.len(), class.name),
        Mode::Trial => format!("Time trial · {}", class.name),
        Mode::Practice => format!("Practice · {}", class.name),
    };
    let write = |frame: &mut Frame, font, text: &str, y: f32, size: f32, color: Color| {
        for (dx, dy) in [(0., 2.), (1.5, 1.), (-1.5, 1.)] {
            let at = Vec2::new(left + dx * unit, y + dy * unit);
            frame.write(font, text, at, size, dark.with_alpha(0.75 * seen), Align::Left);
        }
        frame.write(font, text, Vec2::new(left, y), size, color.with_alpha(seen), Align::Left);
    };
    let wide = frame.text_width(&track.text, 20. * unit).max(frame.text_width(&track.name, 62. * unit));
    let plate = Rect2::new(Vec2::new(left - 20. * unit, y - 40. * unit), Vec2::new(wide + 40. * unit, 146. * unit));
    frame.rounded(plate, 14. * unit, dark.with_alpha(0.6 * seen));
    write(frame, fonts::TEXT, &above, y - 28. * unit, 21. * unit, class.color);
    write(frame, fonts::TITLE, &track.name, y, 58. * unit, Color::WHITE);
    write(frame, fonts::TEXT, &track.text, y + 68. * unit, 20. * unit, Color::WHITE);
}

/// The place, large, until the page with the result is there.
fn finished(game: &State, frame: &mut Frame) {
    let (race, unit) = (&game.race, frame.unit);
    let age = race.after();
    let seen = ((RESULT - age) * 4.).clamp(0., 1.);
    if seen <= 0. {
        return;
    }
    let (text, color) = match (game.choice.mode, race.place()) {
        (Mode::Cup, place @ 1..=3) => (format!("{}!", ordinal(place)), MEDALS[place - 1].2),
        (Mode::Cup, place) => (ordinal(place), 0xffffffff),
        _ => ("Finish!".into(), 0xffffffff),
    };
    // It falls into the picture and stays.
    let falls = (1. - age / 0.22).max(0.) as f32;
    let size = (118. + 150. * falls * falls) * unit;
    let at = Vec2::new(frame.size.x * 0.5, frame.size.y * 0.27 - size * 0.5);
    for i in 0..12 {
        let away = Vec2::from_angle(TAU * f64::from(i) / 12.) * f64::from(6. * unit);
        frame.write(fonts::TITLE, &text, at + away, size, Color::hex(0x0e131fff).with_alpha(seen), Align::Center);
    }
    frame.write(fonts::TITLE, &text, at, size, Color::hex(color).with_alpha(seen), Align::Center);
}

/// Lines from the edges to the middle.
fn lines(frame: &mut Frame, fast: f32) {
    if fast < 0.05 {
        return;
    }
    let middle = frame.size * 0.5;
    let beat = (frame.time * 24.).floor();
    for i in 0..34 {
        let luck = |n: f64| (real::sin(f64::from(i) * 12.9898 + beat * 78.233 + n * 37.7) * 43758.5453).rem_euclid(1.);
        let way = Vec2::from_angle(TAU * (f64::from(i) + luck(1.)) / 34.);
        let near = 0.80 + 0.35 * luck(2.);
        let from = middle + Vec2::new(way.x * middle.x, way.y * middle.y) * near;
        let to = middle + Vec2::new(way.x * middle.x, way.y * middle.y) * 1.6;
        let color = Color::WHITE.with_alpha(0.32 * f64::from(fast) * luck(3.));
        frame.line(from, to, (1.5 + 3.5 * luck(4.) as f32) * frame.unit, color);
    }
}

/// A round instrument: the speed, and around it what the drift is worth.
fn speed(frame: &mut Frame, car: &Car, at: Vec2, unit: f32) {
    let (radius, from, all) = (56. * unit, TAU * 0.375, TAU * 0.75);
    let ground = Color::hex(0x0e131fff).with_alpha(0.72);
    frame.circle(at, radius + 14. * unit, ground);
    let share = f64::from(car.now.speed / (car.top * car.boost)).clamp(0., 1.);
    let hot = car.now.boost > 0.;
    let color = Color::hex(if hot { 0xffa53cff } else { 0xffffffff });
    let canvas = &mut frame.canvas;
    canvas.draw_arc(at, radius, from, from + all, 48, Color::WHITE.with_alpha(0.16), 9. * unit, true);
    canvas.draw_arc(at, radius, from, from + all * share.max(0.004), 48, color, 9. * unit, true);
    if car.now.drift != 0. {
        let level = car.level() as usize;
        let next = car.drift_levels.get(level).copied().unwrap_or(car.now.charge.max(0.1));
        let last = if level == 0 { 0. } else { car.drift_levels[level - 1] };
        let part = f64::from((car.now.charge - last) / (next - last).max(0.01)).clamp(0., 1.);
        let [now, then] = [SPARKS[level], SPARKS[(level + 1).min(3)]].map(Color::hex);
        canvas.draw_arc(at, radius + 11. * unit, from, from + all, 48, now, 5. * unit, true);
        if level < 3 {
            canvas.draw_arc(at, radius + 11. * unit, from, from + all * part.max(0.004), 48, then, 5. * unit, true);
        }
    }
    let number = format!("{:.0}", car.kmh() * RULES.dial);
    frame.write(fonts::TITLE, &number, at - Vec2::new(0., 27. * unit), 42. * unit, Color::WHITE, Align::Center);
    frame.text_centered("km/h", at + Vec2::new(0., 18. * unit), 14. * unit, Color::hex(0xd5dbe6ff));
}

/// The box with what one has.
fn item(frame: &mut Frame, own: &Entrant, at: Vec2, unit: f32, time: f64) {
    let half = 34. * unit;
    let rect = Rect2::new(at - Vec2::new(half, half), Vec2::new(half, half) * 2.);
    let name = own.item.map(Item::icon);
    frame.rounded(rect, 14. * unit, Color::hex(0x0e131fff).with_alpha(if name.is_some() { 0.78 } else { 0.4 }));
    let Some((icon, color)) = name else { return };
    let jump = 1. + 0.05 * real::sin(time * 6.) as f32;
    let side = 46. * unit * jump;
    let place = Rect2::new(at - Vec2::new(side, side) * 0.5, Vec2::new(side, side));
    icons::draw(&mut frame.canvas, icon, place, Color::hex(color));
    let grip = frame.grip();
    let signs = HINTS.signs(&grip, "item");
    let high = 24. * unit;
    let corner = at + Vec2::new(half - 10. * unit, half - 14. * unit);
    prompts::draw(&mut frame.canvas, &signs[..signs.len().min(1)], corner, high);
}

/// `shot --overlay course` writes the metres on the road, for whoever puts something beside it.
fn marks(game: &State, frame: &mut Frame) {
    let Some((entity, course)) = game.world.first::<Course>().filter(|_| frame.overlay("course")) else { return };
    let (points, origin) = (course.points(), game.world.global(entity).origin);
    for i in 0..(game.race.long / 20.) as u32 {
        let (at, ahead) = course::at(&points, i as f32 * 20.);
        let (at, side) = (at + origin + Vec3::UP * 0.4, ahead.cross(Vec3::UP) * 4.5);
        frame.line3(at - side, at + side, Color::hex(0xff3fd0ff));
        frame.label(at, format!("{}", i * 20), Color::WHITE);
    }
}
