//! Somebody who plays by the rules: it gives the commands that a player would give. For tests, and to measure.
use crate::fight::Bolt;
use crate::foes::{Act, Foe, Kind};
use crate::keeper::{HEAD, Player, on_ground, turn};
use crate::state::{Command, Phase, Pickup, State};
use agentengine_game::math::{real, scalar::single};
use agentengine_game::nav::Path;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

/// What to do in the next tick.
pub fn play(state: &State) -> Vec<Command> {
    let mut send = Vec::new();
    if state.phase == Phase::Title {
        send.push(Command::Begin);
    }
    let Some((_, feet, own)) = state.player().filter(|_| state.is_played()) else { return send };
    let chest = feet + Vec3::UP * 1.34;
    let clear = |at: Vec3| {
        let way = at - chest;
        state.physics.ray(chest, way, way.length() as f32, &Filter::on("default")).is_none()
    };
    let foes = foes(state);
    let seen = foes.iter().filter(|(at, foe)| clear(*at + height(foe)));
    let target = seen.min_by(|a, b| a.0.distance_to(feet).total_cmp(&b.0.distance_to(feet)));

    if let Some((at, foe)) = target {
        // Turn the camera, not faster than a hand can.
        let look = state.view;
        let from = look.eye(feet + HEAD);
        let way = *at + height(foe) - from;
        let yaw = real::atan2(-f64::from(way.x), -f64::from(way.z)).to_degrees() as f32;
        let pitch = real::atan2(f64::from(way.y), on_ground(way).length()).to_degrees() as f32;
        let (yaw, pitch) = (single::wrapf(yaw - look.yaw, -180., 180.), pitch - look.pitch);
        send.push(Command::Look { yaw: yaw.clamp(-7., 7.), pitch: pitch.clamp(-5., 5.) });
        if yaw.abs() < 3. && pitch.abs() < 3. && own.heat < 0.88 {
            send.push(Command::Fire);
        }
        let strikes = |foe: &Foe| matches!(foe.act, Act::Wind(left) if left < 8);
        if foes.iter().any(|(at, foe)| strikes(foe) && at.distance_to(feet) < f64::from(foe.reach) + 0.8) {
            send.push(if own.dash_in == 0 { Command::Dash } else { Command::Jump });
        }
        let orbs = state.world.all::<Bolt>().filter(|(_, bolt)| !bolt.mine);
        let near = orbs.filter_map(|(entity, _)| state.world.get::<Transform>(entity));
        let crowd = foes.iter().filter(|(at, _)| at.distance_to(feet) < 3.2).count();
        if own.pulse_in == 0 && (crowd > 1 || near.into_iter().any(|orb| orb.position.distance_to(chest) < 2.5)) {
            send.push(Command::Pulse);
        }
    }

    if let Some(way) = walk(state, feet, &own, &foes) {
        send.push(Command::Walk { x: way.x, y: -way.z });
    }
    send
}

/// All foes, with their feet.
fn foes(state: &State) -> Vec<(Vec3, &Foe)> {
    let all = state.world.all::<Foe>();
    all.filter_map(|(entity, foe)| Some((state.world.get::<Transform>(entity)?.position, foe))).collect()
}
fn height(foe: &Foe) -> Vec3 {
    Vec3::UP * if foe.kind == Kind::Abbot { 2.4 } else { 1.1 }
}

/// Where to walk, as seen by the camera.
fn walk(state: &State, feet: Vec3, own: &Player, foes: &[(Vec3, &Foe)]) -> Option<Vec3> {
    let path = way(state, feet, own, foes)?;
    let next = path.points().find(|at| on_ground(*at - feet).length() > 0.4)?;
    Some(turn(-state.view.yaw, 0.) * on_ground(next - feet).normalized())
}

/// To where few foes are, or to something that helps.
fn way(state: &State, feet: Vec3, own: &Player, foes: &[(Vec3, &Foe)]) -> Option<Path> {
    let mesh = &state.navigation.mesh;
    let help =
        state.world.all::<Pickup>().filter_map(|(entity, _)| Some(state.world.get::<Transform>(entity)?.position));
    let help =
        help.filter(|at| at.distance_to(feet) < 14.).min_by(|a, b| a.distance_to(feet).total_cmp(&b.distance_to(feet)));
    let danger = |at: Vec3| -> f64 {
        let near = foes.iter().map(|(foe, _)| 1. / (0.3 + foe.distance_to(at)).powi(2)).sum::<f64>();
        near + on_ground(at).length() * 0.004
    };
    let goal = if own.health < 60. && help.is_some() {
        help
    } else if foes.is_empty() {
        (feet.distance_to(Vec3::new(0., 0., 6.)) > 1.5).then_some(Vec3::new(0., 0., 6.))
    } else {
        let around = (0..12).filter_map(|i| mesh.nearest(feet + turn(i as f32 * 30., 0.) * Vec3::FORWARD * 5.));
        around.filter(|at| mesh.reachable(feet, *at).is_ok()).min_by(|a, b| danger(*a).total_cmp(&danger(*b)))
    };
    goal.and_then(|goal| mesh.path(feet, goal).ok())
}

/// The same as a wish for the bots of `agentengine playtest`, which have keys and a mouse as a person has.
pub fn advise(state: &State, bot: &mut Bot) {
    let Some((_, feet, own)) = state.player().filter(|_| state.is_played()) else { return };
    let foes = foes(state);
    let chest = feet + Vec3::UP * 1.34;
    let clear =
        |at: Vec3| state.physics.ray(chest, at - chest, at.distance_to(chest) as f32, &Filter::on("default")).is_none();
    let seen = foes.iter().map(|(at, foe)| *at + height(foe)).filter(|at| clear(*at));
    if let Some(at) = seen.min_by(|a, b| a.distance_to(feet).total_cmp(&b.distance_to(feet))) {
        bot.aim(at);
        if own.heat < 0.88 {
            bot.press("fire");
        }
        if own.pulse_in == 0 && foes.iter().filter(|(at, _)| at.distance_to(feet) < 3.2).count() > 1 {
            bot.press("pulse");
        }
        let strikes = |(at, foe): &(Vec3, &Foe)| matches!(foe.act, Act::Wind(_)) && at.distance_to(feet) < 4.;
        if own.dash_in == 0 && foes.iter().any(strikes) {
            bot.press("dash");
        }
    }
    if let Some(way) = walk(state, feet, &own, &foes) {
        bot.push("right", way.x);
        bot.push("ahead", -way.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It takes the shortest way into a wave: everything before was tested elsewhere.
    fn at_wave(number: u32) -> Result<Play<State>> {
        let mut play = Play::<State>::new(7)?;
        play.click("title/begin")?.step(2);
        play.game_mut().wave = number - 1;
        play.game_mut().since = 10_000;
        play.game_mut().autopilot = true;
        play.step(2);
        assert_eq!((play.game().wave, play.game().phase), (number, Phase::Fight));
        Ok(play)
    }

    #[test]
    fn a_wave_is_fought_and_won() -> Result<()> {
        let mut play = at_wave(2)?;
        let ticks = play.until(60 * 120, |game| game.phase != Phase::Fight)?;
        let game = play.game();
        assert_eq!(game.phase, Phase::Lull, "dead after {ticks} ticks with {} beaten", game.kills);
        assert_eq!(game.kills, 8);
        assert!(play.sounds().contains(&"win"));
        play.check()
    }

    #[test]
    fn who_stands_still_falls_and_can_begin_again() -> Result<()> {
        let mut play = at_wave(3)?;
        play.game_mut().autopilot = false;
        play.until(60 * 60, |game| game.phase == Phase::Dead)?;
        play.step(60).click("end/again")?.step(2);
        let game = play.game();
        assert_eq!((game.phase, game.wave, game.score), (Phase::Lull, 0, 0));
        play.check()
    }

    #[test]
    fn a_barrel_takes_the_next_one_and_whoever_stands_there() -> Result<()> {
        let mut play = at_wave(1)?;
        play.game_mut().autopilot = false;
        play.until(200, |game| game.world.first::<Foe>().is_some())?;
        let foe = play.game().world.first::<Foe>().map(|(entity, _)| entity).unwrap();
        let barrels: Vec<Entity> = play.game().world.all::<crate::fight::Barrel>().map(|(entity, _)| entity).collect();
        let at = |play: &Play<State>, entity| play.game().world.get::<Transform>(entity).unwrap().position;
        let (first, second) = (at(&play, barrels[0]), at(&play, barrels[1]));
        let world = &mut play.game_mut().world;
        world.get_mut::<Transform>(barrels[1]).unwrap().position = first + Vec3::new(1.5, 0., 0.);
        world.get_mut::<Transform>(foe).unwrap().position = first + Vec3::new(0., -first.y, 1.2);
        world.get_mut::<crate::fight::Barrel>(barrels[0]).unwrap().fuse = Some(1);
        play.step(40);
        let world = &play.game().world;
        assert!(!world.contains(barrels[0]) && !world.contains(barrels[1]), "the second stood at {second:?}");
        assert!(!world.contains(foe));
        play.check()
    }
}
