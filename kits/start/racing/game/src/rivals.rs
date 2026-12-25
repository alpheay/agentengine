//! The others: `move/driver` drives them. This file makes persons of them, who make mistakes, wait a little for the
//! player and catch up a little, and use what they have found.
use super::items::{self, Item};
use super::race::{Class, Entrant, Pilot, RULES};
use crate::kit::car::Car;
use crate::kit::driver::{Driver, Racer};
use agentengine_game::prelude::*;

/// What goes wrong for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Slip {
    #[default]
    None,
    /// Brakes too late, and gets carried out of the curve.
    Late,
    /// Looks at the birds.
    Dreams,
    /// Goes to the other side of the road.
    Strays,
}

/// How far ahead somebody has to be for all of `band`, in metres.
const FAR: f32 = 70.;

/// Once in each tick, before `driver::step`. `player` is how far the player is, if they are still in the race.
pub fn step(world: &mut World, random: &mut Random, class: &Class, player: Option<f32>, clock: f64, seconds: f64) {
    let pilots = world.files::<Pilot>();
    for entity in world.having::<(&Driver, &Entrant)>() {
        let Some(way) = world.get::<Racer>(entity).map(|racer| racer.way) else { continue };
        let Some(mut own) = world.get::<Entrant>(entity).cloned() else { continue };
        let pilot = pilots.get(&own.pilot).cloned().unwrap_or_default();

        if clock > 0. {
            own.slips -= seconds;
            own.calm -= seconds;
        }
        if own.slips <= 0. {
            own.slip = Slip::None;
        }
        if own.calm <= 0. {
            own.calm = random.range(0.6, 1.6) * class.mistakes;
            (own.slip, own.slips) = match random.whole(0, 2) {
                0 => (Slip::Late, 1.8),
                1 => (Slip::Dreams, 1.4),
                _ => (Slip::Strays, 2.2),
            };
        }

        // Whoever is far ahead of the player takes it easy, and whoever is far behind tries harder.
        let ahead = player.map_or(0., |player| ((way - player) / FAR).clamp(-1., 1.));
        let waits = 1. - ahead * class.band;
        let better = match own.slip {
            Slip::Late => 0.22,
            Slip::Dreams => -0.25,
            Slip::None | Slip::Strays => 0.,
        };
        if let Some(driver) = world.get_mut::<Driver>(entity) {
            driver.on = clock >= own.late;
            driver.skill = (class.skill + pilot.skill + own.form - ahead * class.band * 0.6 + better).clamp(0.4, 1.15);
            driver.lane = if own.slip == Slip::Strays { -pilot.lane.signum() } else { pilot.lane };
        }
        if let Some(car) = world.get_mut::<Car>(entity) {
            if own.late == 0. && (0. ..seconds).contains(&clock) {
                car.boost(1.1);
            }
            car.top = own.top * waits * (1. + own.coins.min(RULES.coins) as f32 * RULES.coin_speed);
        }
        world.insert(entity, own);
    }
}

/// Those of the computer who use what they have now.
pub fn use_items(world: &World) -> Vec<Entity> {
    let all = world.all::<Driver>().map(|(who, _)| who);
    all.filter(|who| {
        let (Some(own), Some(racer), Some(car)) =
            (world.get::<Entrant>(*who), world.get::<Racer>(*who), world.get::<Car>(*who))
        else {
            return false;
        };
        // A tyre only with somebody to hit, and speed where there is room for it.
        match own.item.filter(|_| own.waits <= 0.) {
            Some(Item::Tyre) => {
                items::next_ahead(world, *who, racer.way).is_some_and(|(_, far)| (6. ..38.).contains(&far))
            }
            Some(Item::Turbo) => car.now.steer.abs() < 0.3 && car.now.boost <= 0.,
            Some(Item::Bubble) => true,
            None => false,
        }
    })
    .collect()
}
