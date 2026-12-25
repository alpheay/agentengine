//! Somebody who knows the way: for `agentengine playtest`, and for the test that proves each island.
use super::state::State;
use crate::kit::doors::Hurts;
use crate::kit::platforms::{Falls, Glides, Spins, Swings};
use crate::kit::third_person::{ThirdPerson, Wish};
use agentengine_game::math::real;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

/// A way to the goal and past all stars, as a third map over an `island`: `a` to `z`, then `A` to `Z`. Over a hole a
/// letter means the platform that is there.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Guide {
    pub rows: String,
    /// The number of the place that comes next.
    #[reflect(memory)]
    pub next: usize,
}
pub const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The places of the guide on the ground, in their order.
fn way(world: &World) -> Vec<Vec3> {
    let Some((entity, guide)) = world.first::<Guide>() else { return Vec::new() };
    let (corner, rows) = (world.global(entity).origin, guide.rows.trim_matches('\n').lines().collect::<Vec<_>>());
    let place = |letter: char| {
        let (row, x) = rows.iter().enumerate().find_map(|(row, line)| Some((row, line.find(letter)?)))?;
        Some(corner + Vec3::new(x as f32 + 0.5, 0., row as f32 + 0.5 - rows.len() as f32) * 2.)
    };
    LETTERS.chars().map_while(place).collect()
}

/// Which place comes next: the one after the last where the hero stood, or the nearest to a flag that has brought the
/// hero back.
pub fn follow(world: &mut World, hero: Entity, is_back: bool) {
    let feet = world.global(hero).origin;
    let far: Vec<f64> = way(world).iter().map(|to| flat(place(world, *to, 0.) - feet).into()).collect();
    let nearest = (0..far.len()).min_by(|a, b| far[*a].total_cmp(&far[*b])).filter(|_| is_back);
    let stands = world.get::<Character>(hero).is_some_and(|body| body.on_ground);
    let here = far.iter().rposition(|far| *far < 0.8 && stands).map(|here| here + 1);
    let guide = world.first::<Guide>().map(|(guide, _)| guide);
    if let Some((next, guide)) = nearest.or(here).zip(guide.and_then(|guide| world.get_mut::<Guide>(guide))) {
        guide.next = next;
    }
}

/// What counts, and what a player would do.
pub fn playtest(game: &State, bot: &mut Bot) {
    bot.won(game.has_won());
    bot.lost(game.menus.is_over() && !game.has_won());
    bot.deaths(game.wounds);
    bot.value("coins", game.has("coin"));
    bot.value("stars", game.has("star"));
    if game.menus.playing.is_empty() {
        return bot.click("title/entries/play");
    }
    let (Some(hero), Some((_, guide))) = (game.hero(), game.world.first::<Guide>()) else { return };
    bot.player(hero, &game.world);
    bot.progress(guide.next as f64);
    bot.plan(|bot| {
        let (wish, view) = (wish(game, hero), View::of(&game.world));
        bot.push("right", wish.way.dot(view.along(Vec2::new(1., 0.))));
        bot.push("ahead", wish.way.dot(view.along(Vec2::new(0., 1.))));
        if wish.jump {
            bot.press("jump");
        }
    });
}

/// The stick and the button of somebody who waits until the platform is near and the saw is not.
pub fn wish(game: &State, hero: Entity) -> Wish {
    let (way, next) = (way(&game.world), game.world.first::<Guide>().map_or(0, |(_, guide)| guide.next));
    let last = way.get(next.max(1) - 1).copied().unwrap_or_default();
    let to = way.get(next).copied().filter(|to| is_free(game, hero, last, *to));
    let (way, jump) = go(game, hero, to.unwrap_or(last));
    Wish { way, jump, ..Wish::default() }
}

/// Where something is in so many seconds. What glides, goes around or hangs on a chain goes by the clock.
fn soon(world: &World, what: Entity, seconds: f32) -> Vec3 {
    let at = world.global(what).origin;
    let time = |ticks: u64, later: f32| (ticks as f64 * Tick::DT) as f32 - later;
    if let Some(own) = world.get::<Glides>(what) {
        let now = time(own.ticks, own.later);
        return at + own.shift(now + seconds).0 - own.shift(now).0;
    }
    if let Some((hub, own)) =
        world.parent(what).and_then(|hub| Some((world.global(hub).origin, world.get::<Spins>(hub)?)))
    {
        return hub + (at - hub).rotated(Vec3::UP, f64::from(own.by.y * seconds).to_radians());
    }
    let chain = world.parent(what).and_then(|chain| Some((world.global(chain), world.get::<Swings>(chain)?)));
    chain.map_or(at, |(hub, own)| {
        let now = time(own.ticks, own.later);
        let angle = |time: f32| real::sin(f64::from(time / own.seconds) * std::f64::consts::TAU);
        let turn = f64::from(own.angle) * (angle(now + seconds) - angle(now));
        hub.origin + (at - hub.origin).rotated((hub.basis * Vec3::new(0., 0., 1.)).normalized(), turn.to_radians())
    })
}
/// The platform that belongs to a place of the way.
fn platform(world: &World, place: Vec3) -> Option<Entity> {
    // The clouds far below glide too, but nobody can stand on them.
    let glides = world.all::<Glides>().filter(|(entity, _)| world.has::<Collider>(*entity));
    let mut all = glides.map(|(it, own)| (it, own.home)).chain(world.all::<Falls>().map(|(it, own)| (it, own.home)));
    let home = |(it, home): &(Entity, Option<Transform>)| home.map_or(world.global(*it).origin, |home| home.position);
    all.find(|own| flat(home(own) - place) < 1.05).map(|(entity, _)| entity)
}
/// Where a place of the way is in so many seconds, with the platform that belongs there.
fn place(world: &World, place: Vec3, seconds: f32) -> Vec3 {
    platform(world, place).map_or(place, |entity| soon(world, entity, seconds))
}
/// Where somebody meets a place who goes there now, and how far that is.
fn meet(world: &World, feet: Vec3, to: Vec3, run: f32) -> (Vec3, f32) {
    let at = (0..4).fold(place(world, to, 0.), |at, _| place(world, to, flat(at - feet) / run));
    (at, flat(at - feet))
}
fn flat(way: Vec3) -> f32 {
    Vec2::new(way.x, way.z).length() as f32
}
/// How high the ground below a place is, from so far above it to so far below.
fn ground(game: &State, at: Vec3, up: f64, down: f32) -> Option<f32> {
    let still = Filter { still: true, ..Filter::all() };
    game.physics.ray(at + Vec3::UP * up, Vec3::DOWN, up as f32 + down, &still).map(|hit| hit.point.y)
}

fn is_free(game: &State, hero: Entity, last: Vec3, to: Vec3) -> bool {
    let (world, feet, run) = (&game.world, game.world.global(hero).origin, 5.2);
    let (at, far) = meet(world, feet, to, run);
    // How far the platform of a place goes, and how far up. A cloud only floats a little.
    let goes = |place: Vec3| {
        let stops = platform(world, place).and_then(|own| world.get::<Glides>(own)).map(|own| &own.stops);
        stops.into_iter().flatten().fold(Vec3::ZERO, |most, stop| most.max(stop.abs()))
    };
    let at = Vec3::new(at.x, feet.y, at.z);
    let up = ground(game, at, 9., 40.).unwrap_or(-9.) - feet.y;
    // Two jumps are about 6 metres far and 4 high, and from higher up it goes farther. Over a spring only one is left.
    let own = world.get::<Character>(hero).zip(world.get::<ThirdPerson>(hero));
    let hops = own.is_some_and(|(body, own)| !body.on_ground && body.velocity.y < 7. && !own.legs.notes.jumping);
    let has_left = flat(feet - place(world, last, 0.)) > 1.;
    let reach = if hops && !has_left { 3.5 } else { 6.1 };
    let is_far = goes(to).length() + goes(last).length() > 2. && far > reach + (-up).clamp(0., 5.) * 0.35;
    if is_far || goes(last).y > 1. && up > 4. {
        return false;
    }
    let is_hurt = |(hurts, _): (Entity, &Hurts)| {
        (0..=(far / run * 20.) as u32 + 5).map(|part| part as f32 / 20.).any(|time| {
            let away = soon(world, hurts, time) - feet.lerp(at, f64::from((time * run / far.max(0.1)).min(1.)));
            flat(away) < 0.9 && (-1.2..2.2).contains(&away.y)
        })
    };
    // Whoever has set out does not turn back.
    has_left || !world.all::<Hurts>().any(is_hurt)
}

/// Which way to push the stick, and whether to hold the button, to get to a place.
fn go(game: &State, hero: Entity, to: Vec3) -> (Vec3, bool) {
    let own = game.world.get::<Character>(hero).zip(game.world.get::<ThirdPerson>(hero));
    let Some((body, ThirdPerson { legs, .. })) = own else { return (Vec3::ZERO, false) };
    let feet = game.world.global(hero).origin;
    let (to, far) = meet(&game.world, feet, to, legs.run);
    let ahead = Vec3::new(to.x - feet.x, 0., to.z - feet.z).normalized();
    let way = ahead * f64::from(far / 0.5).min(1.);
    if body.on_ground {
        // At an edge, or before a step.
        let next = ground(game, feet + ahead * 0.62, 2.6, 0.75);
        return (way, far > 0.6 && next.is_none_or(|high| high > feet.y + 0.35) && !legs.notes.jump);
    }
    if body.velocity.y > 0.5 {
        return (way, legs.notes.jumping);
    }
    // Falling: is it far enough? Otherwise the second jump.
    let high = feet.y - ground(game, Vec3::new(to.x, feet.y, to.z), 9., 40.).unwrap_or(to.y);
    let weight = 2. * legs.height / (legs.fall * legs.fall);
    let time = body.velocity.y / weight + real::sqrt(f64::from(2. * high / weight).max(0.)) as f32;
    let short = high < 0.1 || time * legs.run < far - 0.7;
    (way, short && far > 0.5 && legs.notes.air_jumps > 0 && !legs.notes.jump)
}
