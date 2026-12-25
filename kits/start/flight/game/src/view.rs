//! What one sees and hears of a race: cameras, rings, music, the instruments, large words, and lines when it is fast.
use super::race::{BEFORE, BLUE, Flyer, GOLD};
use super::state::{Command, State};
use crate::kit::flight::Flight;
use crate::kit::hud::Chart;
use agentengine_game::canvas::Align;
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use std::f64::consts::TAU;

/// The camera and the map of a new race.
pub fn arrive(game: &mut State) {
    let target = game.race.player.or(game.race.order.first().copied());
    // Whoever flies past right before the eye fades.
    game.world.each::<&mut Rig>(|_, rig| (rig.target, rig.fades) = (target, 2.));
    game.hud.chart = Chart::way(game.race.way.places.iter().copied(), 16.);
}

/// After all have moved.
pub fn step(game: &mut State, step: &mut Step<Command>) {
    let Some((player, flyer)) = game.race.player.zip(game.race.flyer(&game.world).cloned()) else { return };
    let (clock, place) = (game.race.clock, game.world.get::<Transform>(player).copied().unwrap_or_default());
    let flight = game.world.get::<Flight>(player).cloned().unwrap_or_default();
    let tick = step.seconds;
    let is = |at: f64| (at..at + tick).contains(&clock);
    if is(-3.) || is(-2.) || is(-1.) || is(0.) {
        step.sound(if is(0.) { "go" } else { "countdown" }, ());
        step.rumble(0.3, 0.1);
    }
    let (first, turns, over) = (clock <= step.seconds - BEFORE, is(-1.4), flyer.done.is_some());
    game.world.each::<&mut Rig>(|_, rig| {
        // The picture leans into curves with the ship, a little.
        rig.lean = if over { 0. } else { place.right().y() as f32 * -9. };
        rig.trauma = rig.trauma.max(if flight.now.boosting { 0.16 } else { 0. });
        if first {
            // Before the start one sees all of them from the side.
            (rig.kind, rig.spin, rig.pitch, rig.distance) = (RigKind::Orbit, 34., Some(-7.), Some(24.));
            rig.yaw = Some(140.);
        } else if turns {
            let ahead = place.forward();
            (rig.kind, rig.distance, rig.change) = (RigKind::Behind, Some(11.), 1.2);
            (rig.yaw, rig.pitch) = (Some(real::atan2(-ahead.x(), -ahead.z()).to_degrees() as f32), Some(-4.));
        } else if over && rig.kind != RigKind::Orbit {
            // Around the ship, which flies on.
            (rig.kind, rig.spin, rig.pitch, rig.distance) = (RigKind::Orbit, 20., Some(-10.), Some(15.));
            (rig.side, rig.zoom) = (Some(-4.5), 1.);
        }
    });
    if first {
        game.world.having::<&Rig>().into_iter().for_each(|camera| step.cut(camera));
    }
    paint(game, flyer.next, clock);
    step.music("race");
    let last = !game.race.free && flyer.way > game.race.way.long * (game.race.laps - 1) as f32;
    let heat = if last { 0.9 } else { 0.5 };
    step.heat(if clock < 0. || over { 0.15 } else { heat });
    if over {
        return;
    }

    let (hud, race) = (&mut game.hud, &game.race);
    let lap = (flyer.way / race.way.long).floor().max(0.) as u32 + 1;
    if race.free {
        hud.count("flag", lap, None);
        let clock = hud.clock((clock - race.lap_at).max(0.));
        if let Some(best) = race.best {
            clock.text(&format!("Best {best:.2}"));
        }
    } else {
        hud.race(lap, race.laps, race.place() as u32, race.order.len() as u32);
        hud.clock(clock.max(0.));
    }
    hud.starts(-clock);
    hud.map(place.position, 420.);
    for (other, flyer) in game.world.all::<Flyer>().filter(|(other, _)| *other != player) {
        hud.mark("flyer", game.world.global(other).origin).color(flyer.pilot.color);
    }
    // Over the picture only when one does not see it.
    let ring = race.way.at(race.metres(flyer.next)).0;
    let eye = game.world.first::<Rig>().map(|(camera, _)| game.world.global(camera)).unwrap_or_default();
    let away = (eye.basis.z() * -1.).angle_to(ring - eye.origin) > 0.8 && clock > 0.;
    let mark = hud.mark(if away { "goal" } else { "star" }, ring).color(Color::hex(GOLD));
    if away {
        mark.point();
    }
    // Whoever has never been around here is told how.
    match clock {
        _ if race.best.is_some() => {}
        0.6..7. => _ = hud.hint("steer+climb", "Through the middle of the rings"),
        // Until it is used.
        8. ..30. if flight.fuel() > 0.98 && !flight.now.boosting => _ = hud.hint("boost", "Boost"),
        30. ..36. => _ = hud.hint("roll", "Dodge"),
        7. ..60. if race.pulls => _ = hud.hint("", "Stay behind them: it fills your boost"),
        _ => {}
    }
}

/// The light of the next ring is gold, with a small ring in its middle that is worth more. The one after it glows, too.
fn paint(game: &mut State, next: usize, clock: f64) {
    let (n, beat) = (game.race.rings.len(), 0.5 + 0.5 * real::sin(clock * 7.) as f32);
    for (i, ring) in game.race.rings.iter().enumerate() {
        // Those right before the start would be in the picture while all fly to it.
        if let Some(place) = game.world.get_mut::<Transform>(*ring) {
            place.scale = Vec3::splat(if clock < 0. && i + 2 > n { 0.001 } else { 1. });
        }
        let away = (i + n - next % n) % n;
        let (color, energy) =
            [(0xff8c1aff, 0.9 + 0.45 * beat), (0xffc46aff, 0.6)].get(away).copied().unwrap_or((BLUE, 0.35));
        for part in game.world.children(*ring).to_vec() {
            let name = game.world.name(part).unwrap_or_default().to_owned();
            if name.ends_with("heart")
                && let Some(place) = game.world.get_mut::<Transform>(part)
            {
                place.scale = Vec3::splat(if away == 0 { 1. + 0.05 * beat } else { 0.001 });
            } else if name.ends_with("light")
                && let Some(material) = game.world.get_mut::<Material>(part)
            {
                (material.color, material.emission, material.energy) = (Color::hex(color), Color::hex(color), energy);
            }
        }
    }
}

/// Over the picture: lines in the air, names, the speed with the boost, and large words.
pub fn draw(game: &State, frame: &mut Frame) {
    if frame.overlay("way") {
        for metres in (0..game.race.way.long as u32).step_by(25) {
            frame.label(game.race.way.at(metres as f32).0, metres.to_string(), Color::WHITE);
        }
    }
    let Some(player) = game.race.player.filter(|_| !game.race.is_over(&game.world)) else { return };
    let Some(flight) = game.world.get::<Flight>(player) else { return };
    let (unit, me) = (frame.unit, frame.place(player).origin);
    for (other, flyer) in game.world.all::<Flyer>().filter(|(other, _)| *other != player) {
        let at = frame.place(other).origin;
        let seen = ((150. - (at - me).length()) / 40.).clamp(0., 1.);
        if let Some(spot) = frame.at(at + Vec3::UP * 3.6) {
            shout(frame, &flyer.pilot.name, spot, 20. * unit, flyer.pilot.color.with_alpha(seen));
        }
    }

    // The speed, with the boost around it.
    let at = frame.size - Vec2::new(104., 100.) * f64::from(unit);
    let color = Color::hex(if flight.now.boosting { GOLD } else { BLUE });
    frame.circle(at, 70. * unit, Color::hex(0x0e131fb8));
    for (part, color) in [(1., Color::WHITE.with_alpha(0.16)), (f64::from(flight.fuel()).max(0.004), color)] {
        frame.canvas.draw_arc(at, 56. * unit, TAU * 0.375, TAU * (0.375 + 0.75 * part), 48, color, 10. * unit, true);
    }
    let speed = format!("{:.0}", flight.kmh());
    frame.write(fonts::TITLE, &speed, at - Vec2::new(0., 24. * unit), 40. * unit, Color::WHITE, Align::Center);
    frame.text_centered("km/h", at + Vec2::new(0., 20. * unit), 15. * unit, color);
    if game.race.pulls {
        shout(frame, "Slipstream", at - Vec2::new(0., 108. * unit), 26. * unit, Color::hex(GOLD));
    }
    // It jumps out, stays, and goes.
    let (text, color, left) = &game.race.said;
    let (new, old) = (((1.1 - left) / 0.14).min(1.), (left / 0.25).min(1.));
    let (size, at) = ((70. - 18. * new) as f32 * unit, Vec2::new(frame.size.x * 0.5, frame.size.y * 0.2));
    shout(frame, text, at, size, color.with_alpha(old));
}

/// Words that can be read on any picture.
fn shout(frame: &mut Frame, text: &str, at: Vec2, size: f32, color: Color) {
    let dark = Color::hex(0x0a0e18ff).with_alpha((0.7 * color.a).into());
    for (x, y) in [(-2., 0.), (2., 0.), (0., -2.), (0., 4.)] {
        frame.write(fonts::TITLE, text, at + Vec2::new(x, y) * f64::from(frame.unit), size, dark, Align::Center);
    }
    frame.write(fonts::TITLE, text, at, size, color, Align::Center);
}
