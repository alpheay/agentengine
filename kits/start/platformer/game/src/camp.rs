//! The camp between the levels: a door for each of them, the ship that gets its parts back one by one, suits for those who
//! find many stars, and the lever that makes it easy or hard. The scene is `assets/scenes/camp.toml`.
use super::state::{Mode, Trip};
use super::things;
use crate::kit::menus::Menus;
use crate::kit::prompts::Prompts;
use crate::kit::saves::Progress;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// The parts of the ship as the levels have them, from the first to the last.
const PARTS: [&str; 8] = ["window", "door", "fin-left", "fin-right", "nose", "antenna", "tank", "engine"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Kind {
    /// `door-3` leads to the third level.
    #[default]
    Door,
    Suit,
    Lever,
    Ship,
}

/// A place in the camp where one can do something.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Place {
    pub kind: Kind,
    /// Of a suit: its file in `sprites/hero`, and how many stars open it.
    pub suit: String,
    pub stars: u32,
    /// So far above it its sign is.
    pub high: f32,
    #[reflect(live)]
    pub open: bool,
    /// A door to a level that nobody has won yet.
    #[reflect(live)]
    pub fresh: bool,
    #[reflect(live)]
    pub text: String,
}

/// A part that comes back to the ship.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Comes {
    /// Where from, as seen from its place, and for how many seconds.
    pub from: Vec2,
    pub seconds: f32,
}

/// The ship on its way home.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Flies {
    pub seconds: f32,
}

/// What the player wants to do at a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Play(String),
    Wear(String),
    Lever,
    Fly,
}

pub fn types(types: &mut Types) {
    types.add::<Place>().add::<Comes>().add::<Flies>();
}

/// The number at the end of a label: 3 for `door-3`.
pub fn number(world: &World, entity: Entity) -> usize {
    world.label(entity).rsplit('-').next().and_then(|number| number.parse().ok()).unwrap_or(1)
}

/// Somebody comes home: open the doors, and put together what there is of the ship. With `trip.news` a part is new.
pub fn arrive(world: &mut World, menus: &Menus, progress: &Progress, trip: &Trip) {
    let levels = menus.all();
    let count = trip.count();
    let mut at_door = None;
    for (entity, mut place) in world.all::<Place>().map(|(entity, place)| (entity, place.clone())).collect::<Vec<_>>() {
        match place.kind {
            Kind::Door => {
                let n = number(world, entity);
                let Some(level) = levels.get(n - 1) else { continue };
                let best = progress.levels.get(level.key()).cloned().unwrap_or_default();
                place.open = n == 1 || best.open;
                place.fresh = place.open && best.seconds.is_none();
                let stars = trip.stars.get(level.key()).map_or(0, |stars| stars.count_ones() as usize);
                place.text = match best.seconds {
                    _ if !place.open => "It opens when the door before it is done".into(),
                    Some(seconds) => format!("{}   {stars} of 3 stars   {}", level.name, clock(seconds)),
                    None => level.name.clone(),
                };
                for part in world.children(entity).to_vec() {
                    let label = world.label(part);
                    let Some(sprite) = world.get_mut::<Sprite>(part) else { continue };
                    if label.ends_with("lock") {
                        sprite.visible = !place.open;
                    } else if number_of(&label) > stars {
                        sprite.tint = Color::hex(0x1d2440b0);
                    }
                }
                if let Some(animation) = world.get_mut::<SpriteAnimation>(entity).filter(|_| place.open) {
                    animation.play("door");
                }
                // Beside the door that he came from, or the newest one.
                if place.open && trip.last.as_ref().is_none_or(|last| last == level.key()) {
                    at_door = world.get::<Transform2>(entity).map(|place| place.position);
                }
            }
            Kind::Suit => {
                place.open = count >= place.stars && place.suit != trip.suit;
                place.text =
                    if place.open { "Wear this suit".into() } else { format!("{count} of {} stars", place.stars) };
                if let Some(sprite) = world.get_mut::<Sprite>(entity) {
                    sprite.image = format!("sprites/hero/{}.webp", place.suit);
                    sprite.flash = Color::hex(if count >= place.stars { 0 } else { 0x26345af0 });
                    // The one that he wears is not here.
                    sprite.visible = place.suit != trip.suit;
                }
            }
            Kind::Lever => continue,
            Kind::Ship => {
                let has = |part: &str| {
                    let level = PARTS.iter().position(|name| part.ends_with(name)).and_then(|n| levels.get(n));
                    level.is_none_or(|level| progress.is_won(level.key()))
                };
                let missing = PARTS.iter().filter(|part| !has(part)).count();
                place.open = missing == 0;
                place.text = if place.open { "Fly home".into() } else { format!("{missing} parts are missing") };
                for part in world.children(entity).to_vec() {
                    let label = world.label(part);
                    let has = has(&label);
                    if let Some(sprite) = world.get_mut::<Sprite>(part) {
                        sprite.visible = has;
                    }
                }
            }
        }
        world.insert(entity, place);
    }
    set_lever(world, trip);
    let Some((hero, _)) = things::hero(world) else { return };
    if let (Some(at), Some(place)) = (at_door, world.get_mut::<Transform2>(hero)) {
        place.position = at + Vec2::new(0.85, 0.05);
    }
    let camera = world.first::<Camera2>().map(|(camera, _)| camera);
    if let (Some(at), Some(place)) = (at_door, camera.and_then(|camera| world.get_mut::<Transform2>(camera))) {
        place.position = at;
    }
    // The new part begins above his head.
    let news = trip.news.as_ref().and_then(|scene| levels.iter().position(|level| level.key() == scene));
    let Some((ship, name)) = place_of(world, Kind::Ship).zip(news.and_then(|n| PARTS.get(n))) else { return };
    let part = world.children(ship).iter().copied().find(|part| world.label(*part).ends_with(name));
    let home = world.get::<Transform2>(ship).map(|place| place.position);
    if let (Some(part), Some(home), Some(at)) = (part, home, at_door) {
        world.insert(part, Comes { from: at - home + Vec2::new(0.85, 0.), seconds: 0. });
    }
}

/// The lever stands as the game is now.
pub fn set_lever(world: &mut World, trip: &Trip) {
    let numbers = trip.numbers();
    world.each::<(&mut Place, &mut Sprite)>(|_, (place, sprite)| {
        if place.kind == Kind::Lever {
            place.open = true;
            place.text = format!("{}: {} hearts, {} tries", numbers.name, numbers.hearts, numbers.tries);
            let frame = match trip.mode {
                Mode::Easy => "lever-left",
                Mode::Normal => "lever",
                Mode::Hard => "lever-right",
            };
            sprite.frame = frame.into();
        }
    });
}

fn number_of(label: &str) -> usize {
    label.rsplit('-').next().and_then(|number| number.parse().ok()).unwrap_or(0)
}
fn clock(seconds: f64) -> String {
    format!("{}:{:04.1}", (seconds / 60.) as u32, seconds % 60.)
}
fn place_of(world: &World, kind: Kind) -> Option<Entity> {
    world.all::<Place>().find(|(_, place)| place.kind == kind).map(|(entity, _)| entity)
}

/// The nearest place that the hero can reach.
fn near(world: &World) -> Option<(Entity, Place)> {
    let (_, middle) = things::hero(world)?;
    let far = |entity: Entity| {
        let off = (world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position) - middle).abs();
        if off.y < 1.6 { off.x } else { f32::INFINITY }
    };
    let (entity, place) = world.all::<Place>().min_by(|a, b| far(a.0).total_cmp(&far(b.0)))?;
    let reach = if place.kind == Kind::Ship { 1.8 } else { 0.95 };
    (far(entity) < reach).then(|| (entity, place.clone()))
}

/// What the key does here.
pub fn act(world: &World, menus: &Menus) -> Option<Act> {
    let (entity, place) = near(world).filter(|(_, place)| place.open)?;
    Some(match place.kind {
        Kind::Door => Act::Play(menus.all().get(number(world, entity) - 1)?.key().to_owned()),
        Kind::Suit => Act::Wear(place.suit),
        Kind::Lever => Act::Lever,
        Kind::Ship => Act::Fly,
    })
}

/// A new part flies to its place. `true` when it is there.
pub fn comes<C>(world: &mut World, step: &mut Step<C>) -> bool {
    const LONG: f32 = 1.6;
    let Some((part, mut comes)) = world.first::<Comes>().map(|(part, comes)| (part, comes.clone())) else {
        return false;
    };
    comes.seconds += step.seconds as f32;
    // It waits until the picture is open.
    let way = ((comes.seconds - 1.5) / LONG).clamp(0., 1.);
    let way = way * way * (3. - 2. * way);
    let up = Vec2::new(0., 4. * way * (1. - way) * 2.4);
    if let Some(place) = world.get_mut::<Transform2>(part) {
        place.position = comes.from * f64::from(1. - way) + up;
        place.degrees = (1. - way) * -360.;
    }
    if way < 1. {
        world.insert(part, comes);
        return false;
    }
    world.remove::<Comes>(part);
    let at = world.parent(part).and_then(|ship| world.get::<Transform2>(ship)).map_or(Vec2::ZERO, |ship| ship.position);
    let at = at + Vec2::new(0., 1.6);
    step.effect(world, "star-taken", at);
    step.effect(world, "confetti", at);
    step.sound("hammer", at);
    step.sound("level-up", ());
    step.shake(world, 0.3, at);
    true
}

/// Everybody on board.
pub fn fly(world: &mut World) {
    let Some(ship) = place_of(world, Kind::Ship) else { return };
    world.insert(ship, Flies::default());
    world.remove::<Place>(ship);
    if let Some((hero, _)) = things::hero(world) {
        world.despawn(hero);
    }
    for part in world.children(ship).to_vec() {
        if let Some(emitter) = world.get_mut::<Emitter>(part) {
            emitter.on = true;
        }
    }
}

/// The ship goes up, faster and faster. `true` when nobody sees it any more.
pub fn flies<C>(world: &mut World, step: &mut Step<C>) -> bool {
    let Some((ship, mut own)) = world.first::<Flies>().map(|(ship, own)| (ship, own.clone())) else { return false };
    let before = own.seconds;
    own.seconds += step.seconds as f32;
    let up = (own.seconds - 1.2).max(0.);
    if let Some(place) = world.get_mut::<Transform2>(ship) {
        place.position.y += up * 5. * step.seconds as f32;
        // It trembles before it goes.
        place.degrees = if step.tick.0 % 4 < 2 { 0.7 } else { -0.7 } * (1.6 - own.seconds).clamp(0., 1.);
    }
    let at = world.get::<Transform2>(ship).map_or(Vec2::ZERO, |place| place.position);
    step.shake(world, 0.05, at);
    if step.tick.0.is_multiple_of(20) {
        step.sound("rumble", at);
    }
    let after = own.seconds;
    world.insert(ship, own);
    before < 4. && after >= 4.
}

/// The numbers of the doors, an arrow over the newest one, and what one can do here.
pub fn draw(world: &World, frame: &mut Frame) {
    const HINTS: Prompts = Prompts::new(40.);
    let near = near(world);
    for (door, place) in world.all::<Place>().filter(|(_, place)| place.kind == Kind::Door) {
        let at = world.get::<Transform2>(door).map_or(Vec2::ZERO, |place| place.position);
        let is_near = near.as_ref().is_some_and(|(other, _)| *other == door);
        if let Some(tip) = frame.at(at + Vec2::new(0., 3.)).filter(|_| place.fresh && !is_near) {
            let tip = tip - Vec2::new(0., 8. + real::sin(frame.time * 5.) as f32 * 6.);
            for (size, ink) in [(27., 0x353541ff), (18., 0xffcf4dff)] {
                let low = tip + Vec2::new(0., (size - 18.) * 0.8);
                let corners = [low - Vec2::new(size, size * 1.1), low + Vec2::new(size, -size * 1.1), low];
                frame.canvas.draw_colored_polygon(&corners, Color::hex(ink), &[], None);
            }
        }
        if let Some(at) = frame.at(at + Vec2::new(0., 1.72)) {
            let ink = if place.open { Color::WHITE } else { Color::hex(0xffffffb0) };
            frame.text_centered(&number(world, door).to_string(), at - Vec2::new(0., 12.), 26., ink);
        }
    }
    if let Some((entity, place)) = near {
        let at = world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        HINTS.sign(frame, at + Vec2::new(0., place.high), if place.open { "use" } else { "" }, &place.text);
    }
}
