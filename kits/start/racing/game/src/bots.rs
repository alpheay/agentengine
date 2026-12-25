//! How bots play it, for `agentengine playtest` and the tests.
use super::race::{self, Entrant, Race};
use super::state::{GARAGE, State};
use crate::kit::car::{Car, Wish};
use crate::kit::driver::Racer;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// What counts, and what a player would do: look along the road, brake before narrow curves, drift in long ones.
pub fn playtest(game: &State, bot: &mut Bot) {
    let place = game.race.place();
    let over = game.race.is_over();
    bot.won(over && place <= 3);
    bot.lost(over && place > 3);
    let Some(player) = race::player(&game.world) else {
        // From the title into the first race.
        bot.plan(|bot| match game.menus.playing.as_str() {
            "" => bot.click("title/entries/cup"),
            GARAGE => bot.click("garage/race"),
            _ => bot.wait(),
        });
        return;
    };
    bot.player(player, &game.world);
    let Some(racer) = game.world.get::<Racer>(player) else { return };
    bot.progress(racer.way);
    // `Race::place` is that of the end.
    let ahead = Race::order(&game.world).into_iter().take_while(|own| *own != player).count();
    bot.value("place", if over { place } else { ahead + 1 } as f64);
    // Lines of the diary of `agentengine watch`.
    if game.race.clock > 0. && !over {
        bot.tell(format!("lap {} of {}", racer.lap(), game.race.laps));
    }
    if racer.wrong > 1. {
        bot.tell("drives the wrong way");
    }
    if let (true, Some(first)) = (over, game.race.results.first()) {
        // Seconds after the first one.
        let mine = game.race.results.iter().find(|line| line.player).map_or(0., |line| line.seconds);
        bot.value("behind", mine - first.seconds);
        bot.value("seconds", mine);
    }
    bot.value("put back", game.race.backs);
    let wish = drive(game, player);
    let has = game.world.get::<Entrant>(player).is_some_and(|own| own.item.is_some());
    bot.plan(|bot| {
        bot.push("steer", f64::from(wish.steer));
        bot.push("gas", f64::from(wish.gas));
        if wish.drift {
            bot.press("drift");
        }
        if has && wish.steer.abs() < 0.3 {
            bot.press("item");
        }
    });
}

/// How somebody drives who knows the road.
fn drive(game: &State, player: Entity) -> Wish {
    let (Some(car), Some(racer)) = (game.world.get::<Car>(player), game.world.get::<Racer>(player)) else {
        return Wish::default();
    };
    if game.race.clock < 0. {
        return Wish { gas: if game.race.clock > -0.8 { 1. } else { 0. }, ..Wish::default() };
    }
    // As fast as the next curves allow, with time to brake.
    let speed = car.now.speed.max(6.);
    let bend = |far: f32| race::bend(&game.world, racer.way + speed * 0.06 + far);
    let most = (0..9).map(|i| i as f32 * 5.).fold(f32::MAX, |most, far| {
        let curve = car.grip * 0.7 / bend(far).abs().max(1e-3);
        most.min((curve + car.brake * 1.1 * (far - speed * 0.12).max(0.)).sqrt())
    });
    // Around the circle that leads to a place some way ahead, and sideways where the curve is long enough.
    let look = 4.5 + speed * 0.46;
    let circle = 2. * real::sin(race::ahead(&game.world, player, look).clamp(-1.4, 1.4).into()) as f32 / look;
    let steer = circle / (1. / car.circle).min(car.grip / (speed * speed));
    let long = |metres: f32, side: f32| (0..4).all(|i| bend(3. + metres * i as f32) * side > 0.014);
    let (side, fast) = (car.now.drift, speed > most * 1.04);
    let begins = steer.abs() > 0.4 && speed > 14. && !fast && long(5., steer.signum());
    let drift = if side != 0. { long(speed * 0.08, side) } else { begins };
    let steer = if side != 0. { ((steer * side * 1.02 - 0.35) / 0.35 - 1.) * side } else { steer };
    let gas = match speed / most {
        share if share > 1.12 && !drift => -0.7,
        share if share > if drift { 1.1 } else { 1.04 } => 0.,
        _ => 1.,
    };
    Wish { gas, steer: steer.clamp(-1., 1.), drift, back: false }
}
