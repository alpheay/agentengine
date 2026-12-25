//! Somebody who plays the game: follows the story, shoots what it sees, and fetches what it needs. For the bots of
//! `agentengine playtest`, for the tests, and to look at it: `agentengine run "set pilot true; step 3600"`.
use super::arms::{self, Arms, Draw, Station};
use super::cues::{self, Cue};
use super::state::{Command, State, machines};
use crate::kit::boss::{self, Boss};
use crate::kit::doors::{Hurts, Opens};
use crate::kit::enemy::Enemy;
use crate::kit::first_person;
use crate::kit::health::Health;
use crate::kit::menus::{End, Page};
use crate::kit::pickup::Pickup;
use crate::kit::shoot::{self, Mode};
use agentengine_game::math::real;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

/// What to do in this moment.
#[derive(Default)]
struct Plan {
    aim: Option<Vec3>,
    shoot: bool,
    reload: bool,
    hand: bool,
    jump: bool,
    /// The weapon with this place.
    draw: Option<u32>,
    /// A way over the ground, or steps to the right and ahead.
    way: Vec<Vec3>,
    steps: Vec2,
}

/// For `agentengine playtest`: what counts, and the plan with keys, which each bot follows as well as it can.
pub fn play(game: &State, bot: &mut Bot) {
    let ends = game.menus.outcome.as_ref().map(|outcome| outcome.end);
    bot.won(ends == Some(End::Won));
    bot.lost(ends.is_some_and(|end| end != End::Won));
    bot.score(game.run.score);
    let over = game.world.all::<Cue>().filter(|(_, cue)| cue.now.over).count();
    bot.progress(over as f64 + f64::from(game.run.fallen) * 0.01 + f64::from(game.run.wave));
    if game.menus.playing.is_empty() {
        bot.click("title/entries/play");
        return;
    }
    let Some(player) = game.player().filter(|_| game.menus.page == Page::Game) else { return };
    bot.player(player, &game.world);
    bot.value("health", game.world.get::<Health>(player).map_or(0., Health::left));
    bot.plan(|bot| {
        let plan = plan(game, player);
        let presses = [(plan.shoot, "shoot"), (plan.reload, "reload"), (plan.hand, "use"), (plan.jump, "jump")];
        presses.iter().filter(|(is, _)| *is).for_each(|(_, key)| bot.press(key));
        if let Some(place) = plan.draw {
            bot.press(&format!("weapon-{place}"));
        }
        if let Some(at) = plan.aim {
            bot.aim(at);
        }
        if plan.way.is_empty() {
            bot.push("right", plan.steps.x);
            bot.push("ahead", plan.steps.y);
        } else {
            bot.follow(plan.way);
        }
    });
}

/// The same plan as commands, for `State::pilot`. It turns no faster than a hand can.
pub fn fly(game: &State) -> Vec<Command> {
    let (Some(player), Some(eye)) = (game.player(), Eye::of(&game.world)) else { return Vec::new() };
    let plan = plan(game, player);
    let (from, here) = (eye.place.origin, game.world.global(player).origin);
    let next = plan.way.iter().copied().find(|at| flat(*at - here).length() > 0.5);
    let ahead = next.map(|at| Vec3::new(at.x, from.y, at.z));
    let mut send = Vec::new();
    let mut turned = 0.;
    if let Some(at) = plan.aim.or(ahead) {
        let (yaw, pitch) = angles(at - from);
        let (own_yaw, own_pitch) = angles(eye.ahead());
        let yaw = (yaw - own_yaw + 540.).rem_euclid(360.) - 180.;
        turned = yaw.abs() + (pitch - own_pitch).abs();
        send.push(Command::Look(Gaze {
            yaw: (yaw * 0.3).clamp(-9., 9.) as f32,
            pitch: ((pitch - own_pitch) * 0.3).clamp(-6., 6.) as f32,
            ..Gaze::default()
        }));
    }
    let way = match next {
        Some(at) => flat(at - here).normalized(),
        // The steps are seen from where the player looks.
        None => (eye.place.basis * Vec3::new(plan.steps.x, 0., -plan.steps.y)).limit_length(1.),
    };
    send.push(Command::Move(first_person::Wish { way, jump: plan.jump, ..first_person::Wish::default() }));
    // No finger is quicker than that.
    let shoots = shoot::Wish { shoot: plan.shoot && turned < 6. && game.menus.played % 0.3 < 0.2, reload: plan.reload };
    send.push(Command::Shoot(shoots));
    send.extend(plan.draw.map(|place| Command::Draw(Draw::Place(place))));
    if plan.hand && turned < 30. {
        send.push(Command::Use);
    }
    send
}

/// To the left and up, in degrees.
fn angles(way: Vec3) -> (f64, f64) {
    let (x, y, z) = (f64::from(way.x), f64::from(way.y), f64::from(way.z));
    (real::atan2(-x, -z).to_degrees(), real::atan2(y, flat(way).length()).to_degrees())
}
fn flat(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

fn plan(game: &State, player: Entity) -> Plan {
    let mut plan = Plan::default();
    let world = &game.world;
    // In the air no wave of the foreman hurts.
    plan.jump = world.all::<Boss>().any(|(_, boss)| boss.now.doing == boss::Doing::Attacks);
    let here = world.global(player).origin;
    let eye = here + Vec3::UP * 1.6;
    let health = world.get::<Health>(player).map_or(0., Health::left);
    let far = |at: Vec3| at.distance_to(here);
    let is_seen = |at: Vec3| {
        let way = at - eye;
        game.physics.ray(eye, way, (way.length() as f32 - 0.35).max(0.), &Filter::all().still()).is_none()
    };
    let foes = machines(world).filter(|(one, _)| world.has::<Enemy>(*one)).map(|(_, at)| at + Vec3::UP * 0.9);
    let foe = foes.filter(|at| is_seen(*at)).min_by(|a, b| far(*a).total_cmp(&far(*b)));
    let gun = arms::in_hand(world).map(|(_, own, gun)| (own.place, gun));
    if let Some(foe) = foe {
        // A pistol shoots once for each press, so its trigger has to be let go in between.
        let ready = gun.is_some_and(|(_, gun)| gun.mode == Mode::Automatic || !gun.now.held);
        (plan.aim, plan.shoot) = (Some(foe), ready);
        plan.draw = choose(world, far(foe)).filter(|place| gun.is_none_or(|(own, _)| own != *place));
    } else {
        plan.reload = gun.is_some_and(|(_, gun)| gun.shots * 2 < gun.magazine);
    }
    // Something that helps, if it is needed and near.
    let helps = |what: &str| match what {
        "repair" => health < 75.,
        "ammo" => foe.is_none() && arms::has_room(world),
        _ => true,
    };
    let things = world.all::<Pickup>().filter(|(_, own)| helps(&own.what)).map(|(one, _)| world.global(one).origin);
    let things = things.filter(|at| far(*at) < 9. && (at.y - here.y).abs() < 1. && is_seen(*at + Vec3::UP * 0.6));
    // A station on a wall, as soon as it is badly needed.
    let needs = |what: &str| {
        if what == "repair" { health < 55. } else { arms::is_low(world, if foe.is_none() { 0.6 } else { 0.2 }) }
    };
    let stations = world.all::<Station>().filter(|(_, own)| own.waits <= 0. && needs(&own.gives));
    let stations = stations.map(|(one, _)| world.global(one).origin).filter(|at| (at.y - here.y).abs() < 2.);
    let stations = stations.filter(|at| far(*at) < 45. && is_open(game, here, *at));
    let nearest = |some: &mut dyn Iterator<Item = Vec3>| some.min_by(|a, b| far(*a).total_cmp(&far(*b)));
    let station = nearest(&mut stations.into_iter());
    let thing = nearest(&mut things.into_iter()).or(station);
    // Behind a rail or a crate it is not hit from here, so that it goes on while it shoots.
    let is_clear = |foe: Vec3| is_seen(foe - Vec3::UP * 0.5) && is_seen(foe + Vec3::UP * 0.6);
    let stands = foe.filter(|foe| (thing.is_none() && is_clear(*foe)) || far(*foe) < 5.);
    if let Some(foe) = stands {
        // In a fight it keeps moving: to the side, and away from who is near.
        let (turns, near) = if world.first::<Boss>().is_some() { (4., 12.) } else { (1.7, 6.) };
        let side = if ((game.menus.played / turns) as u32).is_multiple_of(2) { 0.8 } else { -0.8 };
        plan.steps = Vec2::new(
            side,
            if far(foe) < near {
                -1.
            } else if far(foe) > near + 8. {
                0.6
            } else {
                0.
            },
        );
        return plan;
    }
    let things = world.get::<Arms>(player).map(|own| own.things.clone()).unwrap_or_default();
    let machine = machines(world).map(|(_, at)| at).min_by(|a, b| far(*a).total_cmp(&far(*b)));
    let goal = thing.or(machine).or_else(|| cues::next(world, &things));
    if let Some(goal) = goal {
        if far(goal) < 2.4 {
            plan.hand = true;
            let looks = plan.aim.filter(|_| Some(goal) != station);
            plan.aim = looks.or(Some(if station == Some(goal) { goal } else { goal + Vec3::UP }));
        }
        plan.way = match game.navigation.mesh.path(here, goal) {
            Ok(path) => path.points().collect(),
            Err(_) => vec![goal],
        };
        // It waits before beams until they are off, but never in them.
        let ahead =
            plan.way.iter().find(|at| far(**at) > 0.5).map_or(here, |at| here + flat(*at - here).normalized() * 2.);
        let beams = world.all::<Opens>().filter(|(one, own)| own.open < 0.99 && world.has::<Hurts>(*one));
        let mut beams = beams.map(|(one, _)| world.global(one).origin);
        if beams.any(|at| flat(at - ahead).length() < 1. && flat(at - here).length() > 1.1) {
            plan.way = vec![here];
        }
    }
    plan
}

/// Whether there is a way without a locked door.
fn is_open(game: &State, from: Vec3, to: Vec3) -> bool {
    let Ok(path) = game.navigation.mesh.path(from, to) else { return false };
    let points: Vec<Vec3> = path.points().collect();
    let locked = game.world.all::<Opens>().filter(|(_, own)| !own.key.is_empty());
    let mut locked = locked.map(|(one, _)| flat(game.world.global(one).origin));
    !locked.any(|door| {
        points.windows(2).any(|part| {
            let (from, way) = (flat(part[0]), flat(part[1] - part[0]));
            let share = ((door - from).dot(way) / way.length_squared().max(0.01)).clamp(0., 1.);
            (from + way * share).distance_to(door) < 1.5
        })
    })
}

/// The shotgun for who is near, the rifle for all others, and the pistol if nothing else has shots.
fn choose(world: &World, far: f64) -> Option<u32> {
    let all = arms::all(world);
    let order: [u32; 4] = if far < 7. { [2, 3, 5, 1] } else { [3, 5, 1, 2] };
    order
        .into_iter()
        .find(|place| all.iter().any(|(_, _, own, gun)| own.place == *place && gun.shots + gun.spare.unwrap_or(99) > 0))
}
