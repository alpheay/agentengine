//! What bots know of the game, for `agentengine playtest` and for the tests that play it to its end: they go to the marks
//! of the tasks, open what can be opened, and fight whoever stands in the way.
use super::fight::Breakable;
use super::folk::{Coop, Hen};
use super::guardian::{Does as Frog, Guardian, Rock};
use super::maps::{Chamber, Door};
use super::state::State;
use super::works::{Chest, Gate, Kind, Stone, Trigger};
use crate::kit::dialogue::Doing as Speaks;
use crate::kit::enemy_flat::{Does, Doing, EnemyFlat, EnemyShot};
use crate::kit::health::Health;
use crate::kit::inventory::{Bag, Open};
use crate::kit::menus::{End, Page};
use crate::kit::pickup::{Pickup, Usable};
use crate::kit::quest::State as Quest;
use agentengine_game::math::Vec2i;
use agentengine_game::nav::Grid;
use agentengine_game::physics::{Filter2, Shape2 as Solid};
use agentengine_game::prelude::*;
use std::cell::RefCell;

/// What bots say when they are asked how heavy the bag is: 1 is light, 2 as it is meant, and 3 full of stones.
const BAG: &str = "2";

thread_local! {
    /// The last maps of cells, for they cost time and seldom change.
    static MAPS: RefCell<Vec<(String, Grid)>> = const { RefCell::new(Vec::new()) };
}

pub fn playtest(state: &State, bot: &mut Bot) {
    let world = &state.world;
    let steps: usize = state.quests.all.values().map(|own| own.done.len()).sum();
    let done = state.trip.done.iter().filter(|name| name.starts_with("temple")).count();
    let share =
        world.first::<Guardian>().and_then(|(it, _)| world.get::<Health>(it)).map_or(0., |own| 1. - own.share());
    let end = state.menus.outcome.as_ref().map(|own| own.end);
    bot.won(end == Some(End::Won));
    bot.deaths(state.falls);
    bot.progress(steps as f64 * 10. + done as f64 + state.trip.had.len().min(1) as f64 + f64::from(share) * 5.);
    if let Some(who) = state.player() {
        bot.player(who, world);
        bot.value("hearts", world.get::<Health>(who).map_or(0., |own| own.left() / 20.));
        bot.value("coins", world.get::<Bag>(who).map_or(0, |bag| bag.count("coin")));
    }
    bot.plan(|bot| {
        let plan = plan(state);
        bot.push("right", plan.walk.x);
        bot.push("up", plan.walk.y);
        plan.press.into_iter().for_each(|key| bot.press(&key));
        if !plan.click.is_empty() {
            bot.click(&plan.click);
        }
    });
}

/// What to do in this moment.
#[derive(Debug, Default)]
pub struct Plan {
    pub walk: Vec2,
    pub press: Option<String>,
    pub click: String,
}
impl Plan {
    fn press(key: &str) -> Self {
        Self { press: Some(key.into()), ..Self::default() }
    }
    fn walk(way: Vec2) -> Self {
        Self { walk: way.normalized(), ..Self::default() }
    }
    /// Slower at the end, for whoever decides seldom would run past it.
    fn near(off: Vec2) -> Self {
        Self { walk: (off * 0.45).limit_length(1.), ..Self::default() }
    }
    fn and(self, key: &str) -> Self {
        Self { press: Some(key.into()), ..self }
    }
    /// The same again and again, as with a sword.
    fn often(self, state: &State, key: &str) -> Self {
        if now(state, 0.6) { self.and(key) } else { self }
    }
}

/// In so many of all moments. A key that is always held is pressed only once.
fn now(state: &State, share: f64) -> bool {
    Random::new(state.trip.ticks / 4 + u64::from(state.falls) * 999).chance(share)
}

/// What a player does who knows the way.
pub fn plan(state: &State) -> Plan {
    let world = &state.world;
    if let Some(plan) = shuts(state) {
        return plan;
    }
    if state.menus.playing.is_empty() {
        return Plan { click: "title/entries/play".into(), ..Plan::default() };
    }
    if state.menus.page == Page::End {
        return Plan { click: "end/buttons/retry".into(), ..Plan::default() };
    }
    if state.menus.is_open() || state.trip.goes.is_some() {
        return Plan::default();
    }
    if let Some(now) = state.dialogue.now.as_ref().filter(|_| state.dialogue.holds()) {
        // A person reads, and does not press all the time.
        let reads = now.doing == Speaks::Goes || self::now(state, 0.5);
        let key = match now.doing {
            Speaks::Asks if state.quests.all.is_empty() => BAG,
            Speaks::Asks => "1",
            _ => "talk_next",
        };
        return if reads { Plan::default() } else { Plan::press(key) };
    }
    let Some((who, at)) = state.stands() else { return Plan::default() };
    let share = world.get::<Health>(who).map_or(1., Health::share);
    let bag = world.get::<Bag>(who).cloned().unwrap_or_default();
    if share < 0.4 {
        let foods = ["riceball", "soup", "potion", "milk", "fish"];
        let place = |name: &str| bag.quick.iter().position(|own| own == name && bag.count(name) > 0);
        if let Some(place) = foods.into_iter().find_map(place) {
            return if now(state, 0.5) { Plan::press(&format!("quick-{}", place + 1)) } else { Plan::default() };
        }
    }
    let fight = guardian(state, at, &bag).or_else(|| dodges(state, at)).or_else(|| fights(state, at));
    if let Some(plan) = fight {
        return plan;
    }
    let map = cells(state);
    if let Some(plan) = opens(state, at, &bag, &map) {
        return plan;
    }
    if let Some(plan) = hens(state, at, &map) {
        return plan;
    }
    // Doors want to be walked into, and all others to be talked to.
    let marks = state.quests.marks.iter().filter(|mark| !world.has::<Hen>(mark.at));
    // People first, for behind a door is only another one, and whoever is at home does all there before he goes out again.
    let far = |it: Entity| {
        let to = world.get::<Door>(it).map(|door| door.to.split('/').next().unwrap_or_default().to_owned());
        let out = to.map_or(0., |to| {
            [("wood", 300.), ("temple", 400.)].iter().find(|own| own.0 == to).map_or(200., |own| own.1)
        });
        (state.place(it) - at).length() + out
    };
    let mark = marks.min_by(|a, b| far(a.at).total_cmp(&far(b.at)));
    let Some(mark) = mark else { return Plan::default() };
    let to = state.place(mark.at);
    match world.get::<Door>(mark.at) {
        Some(door) if (to - at).dot(door.way.orthogonal()).abs() < 0.35 && (to - at).length() < 1.7 => {
            Plan::walk(door.way)
        }
        // The last step before a door is a slow one, or a late hand goes to and fro before it.
        Some(door) if (to - door.way - at).length() < 1.2 => Plan::near(to - door.way - at),
        Some(door) => walk(state, &map, at, to - door.way),
        None => uses(state, &map, at, mark.at),
    }
}

/// A page that a wrong key has opened is shut again, and not played with.
fn shuts(state: &State) -> Option<Plan> {
    let bag = state.player().and_then(|who| state.world.get::<Bag>(who));
    let key = match state.menus.page {
        Page::Game if state.quests.open => "journal",
        Page::Game if bag.is_some_and(|own| own.open != Open::Shut) => "bag",
        Page::Game | Page::Title | Page::End => return None,
        _ => "escape",
    };
    // The game stands still behind a page, but the page has a clock of its own.
    let beats = state.trip.ticks / 16 + (state.menus.time * 4.) as u64;
    Some(if beats % 3 == 1 { Plan::press(key) } else { Plan::default() })
}

/// Into the arms and into the coop, as long as it goes well.
fn hens(state: &State, at: Vec2, map: &Grid) -> Option<Plan> {
    let world = &state.world;
    state.quests.all.get("hens").filter(|own| own.state == Quest::Open && own.since < 120.)?;
    let coop = state.place(world.first::<Coop>()?.0);
    let hens: Vec<(Entity, &Hen)> = world.all::<Hen>().filter(|(_, own)| !own.home).collect();
    if hens.iter().any(|(_, own)| own.held) {
        let there = (coop - at).length() < 0.9;
        return Some(if there { Plan::default().often(state, "use") } else { walk(state, map, at, coop) });
    }
    let far = |it: &Entity| (state.place(*it) - at).length();
    let near = hens.into_iter().map(|(it, _)| it).min_by(|a, b| far(a).total_cmp(&far(b)))?;
    Some(uses(state, map, at, near))
}

/// Go near it and use it.
fn uses(state: &State, map: &Grid, at: Vec2, it: Entity) -> Plan {
    let own = state.world.get::<Usable>(it).cloned().unwrap_or_default();
    let middle = state.place(it) + Vec2::new(own.at.x, own.at.y);
    if (middle - at).length() < f64::from(own.reach) * 0.7 {
        return if now(state, 0.5) { Plan::press("use") } else { Plan::default() };
    }
    walk(state, map, at, middle)
}

/// Along the way to the free cell that is nearest to it. Spikes want patience.
fn walk(state: &State, map: &Grid, at: Vec2, to: Vec2) -> Plan {
    let Some(way) = way(map, at, to) else { return Plan::near(to - at) };
    let is_spikes = |place: Vec2| map.cost(map.cell_at(place)) == 9;
    let soon = way.iter().take(3).any(|place| (*place - at).length() < 1.3 && is_spikes(*place));
    let part = (state.trip.ticks as f64 * Tick::DT) % 2.67;
    if soon && !is_spikes(at) && (0.95..2.6).contains(&part) {
        return Plan::default();
    }
    // To a place a little ahead on the line between two corners, and slower before a corner: whoever is late runs past it.
    let [one, two, ..] = way[..] else { return Plan::near(to - at) };
    let turns = way.get(2).is_some_and(|three| (two - one).normalized().dot((*three - two).normalized()) < 0.8);
    let pace = if turns { ((two - at).length() * 0.5).clamp(0.3, 1.) } else { 1. };
    let line = (two - one).normalized();
    let ahead = (at - one).dot(line).max(0.) + 0.9;
    let go = (if ahead < (two - one).length() { one + line * ahead - at } else { two - at }).normalized();
    // Around whoever stands in the way.
    let people = state.world.all::<Character2>().map(|(it, _)| state.place(it) - at);
    let ahead = people.filter(|off| off.length() > 0.01 && off.length() < 1. && off.normalized().dot(go) > 0.6);
    let turn = ahead.map(|off| if off.cross(go) < 0. { -1.1 } else { 1.1 }).next();
    Plan { walk: go.rotated(turn.unwrap_or(0.)) * pace, ..Plan::default() }
}

/// The middles of the cells from here to there, or to a cell beside it.
fn way(map: &Grid, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
    let (from, to) = (free(map, from, None)?, map.cell_at(to));
    let goal = free(map, map.center(to), Some(from))?;
    let cells = map.path(from, goal).ok()?;
    Some(map.smooth(&cells).into_iter().map(|cell| map.center(cell)).collect())
}
/// The nearest cell where somebody can stand, and that can be reached.
fn free(map: &Grid, at: Vec2, from: Option<Vec2i>) -> Option<Vec2i> {
    let middle = map.cell_at(at);
    let near = (-2..=2).flat_map(|x| (-2..=2).map(move |y| Vec2i::new(middle.x + x, middle.y + y)));
    let near = near.filter(|cell| map.is_free(*cell) && from.is_none_or(|from| map.is_reachable(from, *cell)));
    near.min_by(|a, b| (map.center(*a) - at).length().total_cmp(&(map.center(*b) - at).length()))
}

/// Which cells are free. A game that nobody plays never asks.
fn cells(state: &State) -> Grid {
    let world = &state.world;
    let open = world.all::<Gate>().filter(|(_, gate)| gate.open).count();
    let shown = world.all::<Chest>().filter(|(_, own)| own.when.is_empty()).count();
    let laid: u32 = world.all::<super::works::Bridge>().map(|(_, own)| own.ticks).sum();
    let stones: Vec<Vec2> = world.all::<Stone>().map(|(it, _)| state.place(it)).collect();
    let party = state.dialogue.story.is(world, "party");
    // What has just opened is open for the physics one tick later: so none is older than half a second.
    let name = format!("{} {open} {shown} {laid} {stones:?} {party} {}", state.trip.map, state.trip.ticks / 32);
    MAPS.with_borrow_mut(|maps| {
        if let Some((_, map)) = maps.iter().find(|(own, _)| *own == name) {
            return map.clone();
        }
        let map = look(state);
        if maps.len() > 8 {
            maps.remove(0);
        }
        maps.push((name, map.clone()));
        map
    })
}
fn look(state: &State) -> Grid {
    let land = state.world.find("land").and_then(|land| state.world.get::<Tilemap>(land));
    let Some((land, [x0, y0, x1, y1])) = land.and_then(|land| Some((land, land.bounds()?))) else {
        return Grid::new(1, 1);
    };
    let mut map = Grid::new(x1 - x0 + 1, y1 - y0 + 1).with_origin(Vec2::new(x0 as f32, y0 as f32)).with_radius(0.3);
    let filter = Filter2::all().still();
    for cell in map.cells().collect::<Vec<_>>() {
        let middle = map.center(cell);
        let place = Transform2 { position: middle + Vec2::new(0., 0.08), ..Transform2::default() };
        let tile = land.get(0, land.cell_at(middle)).map(|tile| tile.to_string()).unwrap_or_default();
        let stands = !state.physics.overlap(&Solid::Ball { radius: 0.4 }, &place, &filter).is_empty();
        if stands || tile == "lava" {
            map.block(cell);
        } else if tile == "spikes" {
            map.set_cost(cell, 9);
        }
    }
    map
}

/// Away from what flies and from who is about to strike.
fn dodges(state: &State, at: Vec2) -> Option<Plan> {
    let world = &state.world;
    let me = at + Vec2::new(0., 0.35);
    let shot = world.all::<EnemyShot>().find(|(it, shot)| {
        let off = me - state.place(*it);
        off.length() < 1.9 && shot.velocity.normalized().dot(off.normalized()) > 0.85
    });
    shot.map(|(_, shot)| Plan::walk(shot.velocity.orthogonal()).and("dash"))
}

/// Whoever is near and awake.
fn fights(state: &State, at: Vec2) -> Option<Plan> {
    let world = &state.world;
    let room = world.all::<Chamber>().find(|(it, _)| world.label(*it) == state.trip.room);
    let inside = |place: Vec2| {
        room.as_ref().is_none_or(|(it, room)| {
            let off = place - state.place(*it);
            off.x.abs() < room.size.x * 0.5 && off.y.abs() < room.size.y * 0.5
        })
    };
    let far = if room.is_some() { 9. } else { 3.4 };
    let foes = world.all::<EnemyFlat>().filter(|(it, _)| world.get::<Health>(*it).is_some_and(|own| !own.is_down()));
    let foes = foes.map(|(it, foe)| (foe, state.place(it))).filter(|(_, place)| inside(*place));
    let near = foes.min_by(|a, b| (a.1 - at).length().total_cmp(&(b.1 - at).length()));
    let (foe, place) = near.filter(|(_, place)| (*place - at).length() < far)?;
    let (off, map) = (place - at, cells(state));
    let (ward, far) = (off.normalized(), off.length());
    if way(&map, at, place).and_then(|way| way.last().copied()).is_none_or(|end| (end - place).length() > 1.6) {
        // On the other side of the lava. Whoever has a bow shoots back.
        let bag = state.player().and_then(|who| world.get::<Bag>(who))?;
        let shoots = bag.worn.contains_key("bow") && bag.count("arrows") > 0 && foe.does == Does::Shoots;
        return shoots.then(|| Plan { walk: ward * 0.2, ..Plan::default() }.often(state, "shoot"));
    }
    let begins = matches!(foe.doing, Doing::Warns | Doing::Acts);
    // Those who run stop only at a wall: out of their line. Those who strike have short arms: back.
    let side = if (state.falls + state.trip.ticks as u32 / 128).is_multiple_of(2) { -1. } else { 1. };
    let away = match foe.does {
        Does::Charges | Does::Swoops | Does::Hops => (ward.orthogonal() * side - ward * 0.3, 4.),
        _ => (-ward + ward.orthogonal() * side * 0.5, f64::from(foe.reach) + 1.4),
    };
    Some(if begins && foe.does != Does::Shoots && far < away.1 {
        let plan = Plan::walk(away.0);
        if far < 2. { plan.and("dash") } else { plan }
    } else if far < 2. {
        // Turned to it, and not into it.
        Plan { walk: ward * if far > 1.4 { 0.5 } else { 0.1 }, ..Plan::default() }.often(state, "strike")
    } else {
        walk(state, &map, at, place)
    })
}

/// The great frog: away when he leaps, near when he rests, and the bow when he takes a breath.
fn guardian(state: &State, at: Vec2, bag: &Bag) -> Option<Plan> {
    let world = &state.world;
    let (it, own) = world.first::<Guardian>()?;
    if matches!(own.does, Frog::Sleeps | Frog::Listens) {
        return None;
    }
    let rock = world.all::<Rock>().map(|(it, _)| state.place(it)).find(|place| (*place - at).length() < 1.);
    if let Some(rock) = rock {
        return Some(Plan::walk(at - rock));
    }
    let shot = dodges(state, at);
    if shot.is_some() {
        return shot;
    }
    let off = state.place(it) + Vec2::new(0., 0.7) - at;
    Some(match own.does {
        Frog::Crouches | Frog::Leaps => {
            let (away, middle) = (at - own.to, own.middle.unwrap_or(own.to) - at);
            let runs = away.length() < 2.8;
            if runs { Plan::walk(away.normalized() + middle.normalized() * 0.5) } else { Plan::default() }
        }
        Frog::Puffs if bag.count("arrows") > 0 && off.length() < 9. => Plan::walk(off).often(state, "shoot"),
        Frog::Puffs | Frog::Calls if off.length() < 5. => Plan::walk(-off),
        Frog::Puffs | Frog::Calls => Plan::default(),
        _ if off.length() < 2.2 => Plan::walk(off).often(state, "strike"),
        _ => Plan::walk(off),
    })
}

/// Levers, crystals, chests, locks, and the two stones.
fn opens(state: &State, at: Vec2, bag: &Bag, map: &Grid) -> Option<Plan> {
    let world = &state.world;
    // How far to walk, if one can come there. As the crow flies would send a bot to and fro on both sides of a wall.
    let far = |it: Entity| {
        let (place, way) = (state.place(it), way(map, at, state.place(it))?);
        let arm = if world.has::<Usable>(it) || world.has::<Breakable>(it) { 1.7 } else { 0.9 };
        let near = way.last().is_none_or(|end| (*end - place).length() < arm);
        near.then(|| way.windows(2).map(|two| (two[1] - two[0]).length()).sum::<f64>() + (place - at).length() * 0.01)
    };
    let nearest = |all: &mut dyn Iterator<Item = Entity>, most: f64| {
        let all = all.filter_map(|it| far(it).map(|far| (it, far))).filter(|(_, far)| *far < most);
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(it, _)| it)
    };
    let levers = world.all::<Trigger>().filter(|(_, own)| own.kind == Kind::Lever && !own.on).map(|(it, _)| it);
    let chests =
        world.all::<Chest>().filter(|(it, _)| world.get::<Usable>(*it).is_some_and(|own| own.on)).map(|(it, _)| it);
    let locks = world.all::<Gate>().filter(|(_, own)| !own.open && bag.count(&own.lock) > 0).map(|(it, _)| it);
    if let Some(it) = nearest(&mut levers.chain(chests).chain(locks), 999.) {
        return Some(uses(state, map, at, it));
    }
    // What lies there, and what may lie in jars when the arrows are out.
    if let Some(it) = nearest(&mut world.all::<Pickup>().map(|(it, _)| it), 12.) {
        return Some(walk(state, map, at, state.place(it)));
    }
    if bag.worn.contains_key("bow") && bag.count("arrows") == 0 {
        let jar = state.place(nearest(&mut world.all::<Breakable>().map(|(it, _)| it), 999.)?);
        let near = (jar - at).length() < 1.3;
        return Some(if near { Plan::walk(jar - at).often(state, "strike") } else { walk(state, map, at, jar) });
    }
    // A crystal rings from far away.
    let crystals = world.all::<Trigger>().filter(|(_, own)| own.kind == Kind::Crystal && !own.on).map(|(it, _)| it);
    let shoots = bag.worn.contains_key("bow") && bag.count("arrows") > 0;
    let from = free(map, at, None)?;
    let stand = |it: Entity| {
        let below = (2..9).map(|down| map.cell_at(state.place(it) - Vec2::new(0., down as f32)));
        below.into_iter().find(|cell| map.is_free(*cell) && map.is_reachable(from, *cell)).map(|cell| map.center(cell))
    };
    if let Some(stand) = crystals.filter(|_| shoots).find_map(stand) {
        let there = (stand - at).length() < 0.35;
        return Some(if there {
            Plan { walk: Vec2::new(0., 0.4), ..Plan::default() }.often(state, "shoot")
        } else {
            walk(state, map, at, stand)
        });
    }
    stones(state, at, map).or_else(|| hidden(state, at, map))
}

/// Up, to the side, and up again: so both stones come to their plates.
fn stones(state: &State, at: Vec2, map: &Grid) -> Option<Plan> {
    let world = &state.world;
    let plates = world.all::<Trigger>().filter(|(_, own)| own.kind == Kind::Plate).map(|(it, _)| state.place(it));
    let plates: Vec<Vec2> = plates.collect();
    for (it, own) in world.all::<Stone>() {
        let place = state.place(it) + Vec2::new(0., 0.5);
        let plate = plates.iter().min_by(|a, b| (**a - place).length().total_cmp(&(**b - place).length()));
        let Some(plate) = plate.filter(|plate| (**plate - place).length() > 0.6) else { continue };
        let off = *plate - place;
        let push = if off.y > 1.4 || off.x.abs() < 0.4 { Vec2::new(0., 1.) } else { Vec2::new(off.x.signum(), 0.) };
        let stand = place - push;
        if !map.is_free(map.cell_at(stand)) || way(map, at, stand).is_none() {
            continue;
        }
        let off = at + Vec2::new(0., 0.12) - stand;
        return Some(if own.to.is_some() {
            Plan::default()
        } else if off.length() < 0.42 && off.dot(push.orthogonal()).abs() < 0.22 {
            Plan::walk(push)
        } else if off.length() < 1.3 {
            Plan::near(-off)
        } else {
            walk(state, map, at, stand)
        });
    }
    None
}

/// Into a room where something appears once nobody is left in it.
fn hidden(state: &State, at: Vec2, map: &Grid) -> Option<Plan> {
    let mut rooms = state
        .world
        .all::<Usable>()
        .filter(|(it, own)| !own.on && state.world.has::<Chest>(*it))
        .map(|(it, _)| state.place(it));
    let place = rooms.find(|place| {
        way(map, at, *place).is_some_and(|way| way.last().is_none_or(|end| (*end - *place).length() < 1.7))
    })?;
    Some(walk(state, map, at, place))
}
