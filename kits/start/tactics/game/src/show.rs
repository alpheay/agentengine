//! What the player sees of a battle: a board of prefabs with everybody on it, and what happens, one thing after the
//! other. `seen` is the battle as far as it has been shown.
use super::files::{Field, Kind, LOOKS};
use super::rules::{Battle, Event, Ground, Side, Spot, Why, add, straight, way};
use crate::kit::grid::{self, Cell, Grid, OnGrid};
use crate::kit::health::{Blow, Health, Hit, Outcome, Voice};
use crate::kit::queue::{Moment, Queue, arc};
use crate::kit::{hit, moves, numbers};
use agentengine_game::math::real;
use agentengine_game::physics::{Character, Collider};
use agentengine_game::prelude::*;
use agentengine_game::{Rig, Turns};

/// How wide a cell is, and how high a step, in metres.
pub const SIDE: f32 = 2.;
pub const STEP: f32 = 0.8;
/// How high the camera looks, seen from the ground of the lowest cells.
const MIDDLE: f32 = -0.7;
/// Seconds from one cell to the next for whoever is pushed.
const PUSH: f64 = 0.16;

#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Show {
    pub queue: Queue<Event>,
    pub seen: Battle,
    /// What lies on which cell: a prefab of `mark`.
    pub marks: Vec<(String, Cell)>,
    /// How many quarters the camera has turned.
    pub turned: i32,
    /// Where it leans to.
    pub focus: Option<Vec3>,
    /// Where the camera goes, and for which room of the picture that was found.
    pub view: View,
    pub room: Option<(Room, i32)>,
    /// Nobody can be behind a page there.
    pub fits: bool,
    /// Ticks since the board was laid. At the beginning the camera is there at once.
    pub age: u32,
    /// From which piece on the dead still have to think. One of them does in each tick, so that no tick takes long.
    pub thinks: Option<usize>,
}

/// What the pages leave of the picture. The game sends it when the window or the pages change.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Room {
    /// How wide the picture is, in heights of it.
    pub wide: f32,
    /// What lies behind a page: the left, the upper, the right and the lower edge, in parts of the picture.
    pub taken: Vec<[f32; 4]>,
}

/// How far the camera is from the middle of the board, and how far beside and above it, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct View {
    pub far: f32,
    pub side: f32,
    pub up: f32,
}

/// Is struck down, or falls: it is seen for so many more ticks.
#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Leaves {
    pub ticks: u32,
    pub falls: bool,
    pub speed: f32,
}

/// Turns by so many degrees a second, such as the sails of a mill.
#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Sails {
    pub by: Vec3,
}

/// The middle of a cell, on its ground.
pub fn place(battle: &Battle, cell: Cell) -> Vec3 {
    let [x, y] = cell.map(|part| part as f32 + 0.5);
    let (wide, deep) = (battle.wide as f32, battle.deep() as f32);
    Vec3::new((x - wide / 2.) * SIDE, battle.spot(cell).height as f32 * STEP, (deep / 2. - y) * SIDE)
}
pub fn body(world: &World, who: usize) -> Option<Entity> {
    world.find(&format!("p{who}"))
}
pub fn kind(world: &World, name: &str) -> Kind {
    world.files::<Kind>().get(name).cloned().unwrap_or_default()
}
fn despawn(world: &mut World, name: &str) {
    if let Some(old) = world.find(name) {
        world.despawn(old);
    }
}

pub fn spin(world: &mut World) {
    world.each::<(&mut Transform, &Sails)>(|_, (place, own)| {
        for (axis, by) in [(Vec3::RIGHT, own.by.x), (Vec3::UP, own.by.y), (Vec3::BACK, own.by.z)] {
            *place = place.turned(axis, by / 60.);
        }
    });
}
/// Behind the title the camera only sways, so that ours stay on the left of the menu and theirs on the right.
pub fn pose(world: &mut World, seconds: f64) {
    spin(world);
    let yaw = 6. * real::sin(seconds * 0.2) as f32;
    world.each::<&mut Rig>(|_, rig| {
        (rig.side, rig.spin, rig.yaw, rig.distance, rig.pitch) = (Some(0.), 0., Some(yaw), Some(27.), Some(-11.));
        rig.offset = Vec3::UP * 1.4;
    });
}

impl Show {
    /// Something is still to be shown, or to be thought of.
    pub fn is_busy(&self) -> bool {
        self.queue.is_busy() || self.thinks.is_some()
    }

    /// A new world with the light, the board and everybody on it.
    pub fn open(start: &Start, field: &Field, battle: &Battle) -> Result<(World, Self)> {
        let mut world = start.world();
        start.spawn(&mut world, &format!("light-{}", field.light), "sky", json!({"sky": {"halo": 0.45}}))?;
        start.spawn(&mut world, &format!("far/{}", field.below), "far", ())?;
        start.spawn(&mut world, &format!("ambience-{}", field.sounds), "sounds", ())?;
        let digits = battle.cells().map(|cell| char::from_digit(battle.spot(cell).height as u32, 10).unwrap_or('0'));
        let mut rows: Vec<String> =
            digits.collect::<Vec<_>>().chunks(battle.wide.max(1) as usize).map(|row| row.iter().collect()).collect();
        rows.reverse();
        let letters = (0..10).map(|n| (n.to_string(), grid::Ground { cost: 1, height: n as f32 * STEP })).collect();
        let board = world.spawn("board");
        let corner = Vec3::new(battle.wide as f32 / -2. * SIDE, 0., battle.deep() as f32 / 2. * SIDE);
        world.with(board, Transform::at(corner));
        world.with(board, Grid { rows: rows.join("\n"), cell: SIDE, letters, ..Grid::default() });
        let mut random = Random::new(5);
        for cell in battle.cells().filter(|cell| battle.spot(*cell).ground != Ground::Nothing) {
            let at = place(battle, cell);
            let edge = 1. - (at.x.abs() / battle.wide as f32).max(at.z.abs() / battle.deep() as f32);
            if random.chance(0.45)
                && let Some(prefab) = random.pick(&LOOKS.under)
            {
                let turn = Transform::at(Vec3::new(at.x, -2.6, at.z)).turned(Vec3::RIGHT, 180.);
                let mut turn = turn.turned(Vec3::UP, random.range(0., 360.) as f32);
                turn.scale = Vec3::new(1.3 + edge * 1.3, 0.7 + edge * 2.4, 1.3 + edge * 1.3);
                start.spawn(&mut world, prefab, "", turn)?;
            }
        }
        let middle = world.spawn("middle");
        world.with(middle, Transform::at(Vec3::UP * f64::from(MIDDLE)));
        let far = battle.wide.max(battle.deep()) as f32 * LOOKS.far;
        let side = if battle.rounds > 0 { -1.2 } else { 0. };
        let rig = json!({"target": "middle", "distance": far, "side": side, "height": 0, "yaw": LOOKS.yaw, "pitch": LOOKS.pitch});
        start.spawn(&mut world, "table-camera", "camera", json!({ "rig": rig }))?;
        let mut show = Self::default();
        show.lay(start, &mut world, battle)?;
        // Whoever comes later is read now, far below and for two ticks, and not in the middle of the battle.
        for (_, piece) in &battle.later {
            for prefab in kind(&world, &piece.kind).prefab {
                let one = start.spawn(&mut world, &prefab, "", Vec3::UP * -90.)?;
                world.insert(one, Leaves { ticks: 2, ..Leaves::default() });
            }
        }
        Ok((world, show))
    }

    /// Show this battle at once: at its beginning, and after something was taken back.
    pub fn lay(&mut self, start: &Start, world: &mut World, battle: &Battle) -> Result<()> {
        self.queue.clear();
        (self.focus, self.thinks) = (None, None);
        for (gone, _) in world.all::<Leaves>().map(|(one, own)| (one, own.ticks)).collect::<Vec<_>>() {
            world.despawn(gone);
        }
        let old = std::mem::replace(&mut self.seen, Battle { told: Vec::new(), ..battle.clone() });
        for (at, cell) in battle.cells().enumerate() {
            let (new, old) = (battle.spots[at], old.spots.get(at).copied());
            if old.is_none_or(|old| old.ground != new.ground) {
                tile(start, world, battle, cell, new)?;
            }
            if old.map_or(0, |old| old.fire).min(1) != new.fire.min(1) {
                flames(start, world, battle, cell, new.fire > 0)?;
            }
        }
        for who in 0..old.pieces.len().max(battle.pieces.len()) {
            let before = old.pieces.get(who).filter(|piece| piece.is_here());
            let after = battle.pieces.get(who).filter(|piece| piece.is_here());
            match (before.and_then(|_| body(world, who)), after) {
                (Some(old), None) => drop(world.despawn(old)),
                (None, Some(_)) => stand(start, world, battle, who)?,
                (Some(one), Some(piece)) => {
                    if let Some(own) = world.get_mut::<OnGrid>(one) {
                        (own.cell, own.looks) = (Some(piece.cell), piece.looks);
                    }
                    if let Some(own) = world.get_mut::<Health>(one) {
                        own.lost = own.most - piece.health as f32;
                    }
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// Show later what has happened in `battle`.
    pub fn tell(&mut self, world: &World, battle: &mut Battle) {
        // Seconds until the next one acts, so that everybody sees what the last one has done.
        let mut rest = 0.;
        for event in std::mem::take(&mut battle.told) {
            let seconds = match &event {
                // The dead all go at nearly the same time, and so does whoever is on a board without rounds.
                Event::Walked { who, path } if battle.pieces[*who].side == Side::Us && battle.rounds > 0 => {
                    path.len() as f64 * LOOKS.walk
                }
                Event::Walked { .. } => 0.3,
                Event::Struck { who, to, .. } => {
                    let (piece, kind) = (&battle.pieces[*who], kind(world, &battle.pieces[*who].kind).show);
                    let far = way(piece.cell, *to).map(i32::abs).iter().sum::<i32>();
                    kind.after + if kind.shot.is_empty() { 0. } else { 0.09 * f64::from(far) }
                }
                Event::Pushed { .. } => 0.18,
                Event::Bumped { .. } => 0.1,
                Event::Fell { .. } => 0.45,
                Event::Burst { .. } => 0.12,
                Event::Burns { .. } | Event::Burnt { .. } => 0.03,
                Event::Rose { .. } => 0.35,
                Event::Again { .. } => 1.4,
                Event::Round { .. } => 0.8,
                // Time to be glad.
                Event::Over { won } => {
                    if *won {
                        2.2
                    } else {
                        1.1
                    }
                }
                Event::Hurt { .. } | Event::Stopped { .. } | Event::Plans { .. } => 0.,
            };
            let acts = matches!(
                event,
                Event::Walked { .. }
                    | Event::Struck { .. }
                    | Event::Round { .. }
                    | Event::Again { .. }
                    | Event::Over { .. }
            );
            if acts {
                self.queue.pause(std::mem::take(&mut rest));
            }
            rest = match &event {
                Event::Plans { .. } => rest,
                // Whoever comes up needs time to get out of the ground.
                Event::Rose { .. } => 1.1,
                Event::Walked { who, .. } if battle.pieces[*who].side == Side::Them => LOOKS.rest,
                _ if acts => 0.05,
                _ => f64::max(rest, LOOKS.rest),
            };
            self.queue.push(event, seconds);
        }
        self.queue.pause(rest);
    }

    /// The nearest place for the camera from which nobody on any cell is behind a page or outside of the picture. It
    /// begins with the place of `assets/board.toml`, and goes back and aside only as far as it has to.
    fn fit(&self, room: &Room, lens: f32) -> Option<View> {
        // With the sign over the head.
        const TALL: [f64; 2] = [0., 2.6];
        const HALF: f64 = 0.55;
        let yaw = f64::from(LOOKS.yaw + self.turned as f32 * 90.).to_radians();
        let (yaw, pitch) = ([real::sin(yaw), real::cos(yaw)], f64::from(LOOKS.pitch).to_radians());
        let pitch = [real::sin(pitch), real::cos(pitch)];
        let half = real::tan(f64::from(lens).to_radians() * 0.5);
        // Everybody who could stand there, as the camera sees it from the middle of the board: to the right, up, and
        // towards the camera.
        let seen = &self.seen;
        let cells = seen.cells().filter(|cell| !seen.spot(*cell).ground.is_deadly());
        let points: Vec<[[f64; 3]; 2]> = cells
            .map(|cell| {
                TALL.map(|high| {
                    let at = place(seen, cell) + Vec3::UP * (high - f64::from(MIDDLE));
                    let (right, back) = (at.x() * yaw[1] - at.z() * yaw[0], at.x() * yaw[0] + at.z() * yaw[1]);
                    [right, at.y() * pitch[1] + back * pitch[0], back * pitch[1] - at.y() * pitch[0]]
                })
            })
            .collect();
        let wide = f64::from(room.wide.max(0.5));
        let fits = |view: View| {
            let up = f64::from(view.up);
            let on_picture = |[x, y, z]: [f64; 3]| {
                let deep = (f64::from(view.far) - z - up * pitch[0]).max(1.) * half * 2.;
                [(x - f64::from(view.side)) / deep / wide + 0.5, 0.5 - (y - up * pitch[1]) / deep, HALF / deep / wide]
            };
            points.iter().all(|[foot, head]| {
                let ([x, low, side], [_, high, _]) = (on_picture(*foot), on_picture(*head));
                let free = |[left, top, right, bottom]: [f32; 4]| {
                    x + side < f64::from(left)
                        || x - side > f64::from(right)
                        || low < f64::from(top)
                        || high > f64::from(bottom)
                };
                x - side > 0.01 && x + side < 0.99 && high > 0. && low < 0.97 && room.taken.iter().all(|one| free(*one))
            })
        };
        let near = seen.wide.max(seen.deep()) as f32 * LOOKS.far;
        let mut asides: Vec<[f32; 2]> =
            (-12..=12).flat_map(|x| (-8..=8).map(move |y| [x as f32 * 0.5, y as f32 * 0.5])).collect();
        asides.sort_by(|a, b| (a[0].abs() + a[1].abs()).total_cmp(&(b[0].abs() + b[1].abs())));
        let ways = (0..48).flat_map(|n| asides.iter().map(move |aside| (1. + n as f32 * 0.025, aside)));
        ways.map(|(more, [side, up])| View { far: near * more, side: side - 1.2, up: *up }).find(|view| fits(*view))
    }

    /// One tick of everything that moves. `room` is what the pages leave of the picture.
    pub fn step<C>(&mut self, world: &mut World, step: &mut Step<C>, fast: bool, room: &Room) {
        self.queue.speed = if fast { LOOKS.fast } else { 1. };
        let hurry = if fast { LOOKS.fast * 0.8 } else { 1. };
        world.each::<&mut OnGrid>(|_, one| {
            // Who is pushed goes quicker than who walks. In the middle of a cell the share of the way stays the same.
            let pushed = one.way.carried && !one.way.cells.is_empty();
            let seconds = (if pushed { PUSH } else { LOOKS.walk } / hurry) as f32;
            one.way.time *= seconds / one.seconds.max(0.001);
            one.seconds = seconds;
        });
        world.each::<&mut Animator>(|_, own| {
            // Walking has its pace by the way it goes. Coming out of the ground takes the movement 3.6 seconds.
            let hurry = if fast && own.state != "ground" { LOOKS.fast } else { 1. };
            own.speed = hurry * if own.state == "spawn" { 2.5 } else { 1. };
        });
        let mut now = Vec::new();
        self.queue.play(step.seconds, |event, moment| now.push((event.clone(), moment)));
        let mut hits = Vec::new();
        for (event, moment) in now {
            self.act(world, step, &event, moment, &mut hits);
        }
        hit::show(world, step, &hits);
        numbers::show(world, step.tick, &hits);
        if !self.is_busy() {
            self.focus = None;
        }
        for one in world.having::<&Leaves>() {
            let own = world.get_mut::<Leaves>(one).expect("it has one");
            (own.ticks, own.speed) = (own.ticks.saturating_sub(1), own.speed + 0.35);
            let (left, falls, speed) = (own.ticks, own.falls, own.speed);
            if let Some(place) = world.get_mut::<Transform>(one) {
                // The struck ones get small, at the end.
                place.position.y -= if falls { speed / 60. } else { 0. };
                if left < 14 {
                    place.scale *= 0.78;
                }
            }
            if left == 0 {
                world.despawn(one);
            }
        }
        spin(world);
        grid::show(world, step);
        // On a board without rounds nobody stands behind a page for long.
        let near = self.seen.wide.max(self.seen.deep()) as f32 * LOOKS.far;
        if self.seen.rounds == 0 {
            self.view = View { far: near, ..View::default() };
        } else if self.room.as_ref().is_none_or(|(old, turned)| old != room || *turned != self.turned) {
            let lens = world.all::<Camera>().next().map_or(28., |(_, camera)| camera.fov);
            let view = self.fit(room, lens);
            (self.fits, self.view) = (view.is_some(), view.unwrap_or(View { far: near * 1.5, side: -1.2, up: 0. }));
            self.room = Some((room.clone(), self.turned));
        }
        self.age += 1;
        let part = if self.age < 20 { 1. } else { 0.07 };
        let (yaw, focus, view) = (LOOKS.yaw + self.turned as f32 * 90., self.focus, self.view);
        let far = view.far;
        world.each::<&mut Rig>(|_, rig| {
            rig.pitch = Some(LOOKS.pitch);
            rig.side = rig.side.map(|now| now + (view.side - now) * part);
            rig.height = rig.height.map(|now| now + (view.up - now) * part);
            // The shorter way round: the rig counts from -180 to 180 degrees, and `turned` does not.
            rig.yaw = rig.yaw.map(|now| now + ((yaw - now + 180.).rem_euclid(360.) - 180.) * 0.12);
            rig.offset = focus.map_or(Vec3::ZERO, |at| at * 0.35);
            // Nearer for a blow.
            let far = if focus.is_some() { far * (1. - LOOKS.lean) } else { far };
            // ROAD {
            // And to see the road with all of its lanterns.
            let far = if self.seen.won.is_some() && self.seen.rounds == 0 { far * 0.75 } else { far };
            // ROAD }
            rig.distance = rig.distance.map(|now| now + (far - now) * part);
        });
    }

    fn act<C>(&mut self, world: &mut World, step: &mut Step<C>, event: &Event, moment: Moment, hits: &mut Vec<Hit>) {
        let Moment { share, begins, ends } = moment;
        let start = step.start(0, None);
        let old = self.seen.clone();
        let at = |cell: Cell| place(&old, cell);
        match event {
            Event::Walked { who, path } if begins => {
                if let Some(one) = body(world, *who) {
                    grid::walk(world, one, path);
                }
                let last = path[path.len() - 1];
                let before = if path.len() > 1 { path[path.len() - 2] } else { self.seen.pieces[*who].cell };
                let piece = &mut self.seen.pieces[*who];
                (piece.cell, piece.looks, piece.walked) = (last, way(before, last), true);
            }
            Event::Struck { who, to, cells } => {
                let piece = self.seen.pieces[*who].clone();
                let show = kind(world, &piece.kind).show;
                let (from, target) = (at(piece.cell) + Vec3::UP * 1.2, at(*to) + Vec3::UP * 0.9);
                let one = body(world, *who);
                if begins {
                    let piece = &mut self.seen.pieces[*who];
                    if *to != piece.cell {
                        piece.looks = straight(way(piece.cell, *to));
                    }
                    (piece.walked, piece.struck, piece.plan) = (true, true, None);
                    self.focus = Some((from + target) * 0.5);
                    if let Some(one) = one {
                        grid::look_at(world, one, *to);
                        let done = moves::play(world, step, one, &[&show.clip, "strike"], 0.08);
                        if !show.clip.is_empty() && done != Some(&show.clip) {
                            let cause = format!("the figure of `{}` has no movement `{}`", piece.kind, show.clip);
                            let fix = "take a `clip` that its graph in `assets/animations` has";
                            step.fault(Fault::new(cause).at(format!("assets/kinds/{}.toml", piece.kind), 0).fix(fix));
                        }
                        if let Some(cry) = world.get::<Voice>(one).and_then(|voice| voice.of("strike")) {
                            step.sound(&cry, from).volume = 0.6;
                        }
                    }
                }
                let whole = show.after
                    + if show.shot.is_empty() {
                        0.
                    } else {
                        0.09 * f64::from(way(piece.cell, *to).map(i32::abs).iter().sum::<i32>())
                    };
                let flown = ((share * whole - show.after) / (whole - show.after).max(0.001)).clamp(0., 1.);
                // A swing is heard a little before it hits, a bow when it lets go.
                let heard = if show.shot.is_empty() { 0.55 } else { 0.98 } * show.after / whole;
                let before = share - step.seconds * self.queue.speed / whole;
                if !show.sound.is_empty() && share >= heard && before < heard {
                    step.sound(&show.sound, from);
                }
                if !show.shot.is_empty() && share * whole >= show.after {
                    let high = 0.5 + (target - from).length() * 0.16;
                    let on_way = |part: f64| from.lerp(target, part) + Vec3::UP * (arc(part) * high);
                    let shot = world.find("shot").or_else(|| step.spawn(world, &show.shot, "shot", on_way(flown)));
                    if let Some(place) = shot.and_then(|shot| world.get_mut::<Transform>(shot)) {
                        *place = Transform {
                            scale: place.scale,
                            ..Transform::at(on_way(flown)).look_at(on_way(flown + 0.05))
                        };
                    }
                }
                if ends {
                    despawn(world, "shot");
                    if !show.lands.is_empty() {
                        step.sound(&show.lands, target);
                    }
                    if !show.effect.is_empty() {
                        for cell in cells {
                            step.effect(world, &show.effect, at(*cell) + Vec3::UP * 0.1);
                        }
                        step.shake(world, 0.2, ());
                    }
                }
            }
            Event::Hurt { who, harm, left, why, by } => {
                self.seen.pieces[*who].health = *left;
                let Some(one) = body(world, *who) else { return };
                let piece = &self.seen.pieces[*who];
                let show = kind(world, &piece.kind).show;
                if let Some(own) = world.get_mut::<Health>(one) {
                    own.lost = own.most - *left as f32;
                }
                let from = by.map_or(piece.cell, |by| self.seen.pieces[by].cell);
                let push = place(&self.seen, piece.cell) - place(&self.seen, from);
                let blow = Blow {
                    to: Some(one),
                    by: by.and_then(|by| body(world, by)),
                    harm: *harm as f32,
                    kind: if *why == Why::Fire { "fire".into() } else { String::new() },
                    at: at(piece.cell) + Vec3::UP * f64::from(show.height * 0.5),
                    push: Vec3::new(push.x, 0., push.z).normalized() * 2.,
                };
                let outcome = if *left == 0 && piece.body.again == 0 { Outcome::Died } else { Outcome::Hurt };
                hits.push(Hit { blow, outcome, taken: *harm as f32, ..Hit::default() });
                if *left == 0 && !piece.body.bursts && piece.body.again == 0 {
                    let somebody = piece.side != Side::Nobody;
                    self.leave(world, step, *who, if somebody { 84 } else { 1 }, false);
                    if !somebody {
                        step.effect(world, &show.effect, at(self.seen.pieces[*who].cell) + Vec3::UP * 0.5);
                        step.sound(&show.lands, at(self.seen.pieces[*who].cell));
                    }
                }
            }
            Event::Stopped { who, by } => {
                let piece = &self.seen.pieces[*who];
                let push = (at(piece.cell) - at(self.seen.pieces[*by].cell)).normalized() * 2.;
                let blow = Blow { to: body(world, *who), at: at(piece.cell) + Vec3::UP, push, ..Blow::default() };
                hits.push(Hit { blow, outcome: Outcome::Blocked, ..Hit::default() });
            }
            Event::Pushed { who, to } if begins => {
                self.seen.pieces[*who].cell = *to;
                self.shove(world, *who, *to);
                step.sound("roll", at(*to)).volume = 0.5;
            }
            Event::Bumped { who, at: other } if begins => {
                let side = way(self.seen.pieces[*who].cell, *other);
                if let Some(one) = body(world, *who) {
                    let looks = world.get::<OnGrid>(one).map(|own| own.looks);
                    grid::bump(world, one, side);
                    // It was pushed, so it does not turn for it.
                    world.get_mut::<OnGrid>(one).zip(looks).into_iter().for_each(|(own, looks)| own.looks = looks);
                }
                step.sound("thud", at(*other));
            }
            Event::Fell { who, to } if begins => {
                self.seen.pieces[*who].health = 0;
                self.focus = Some(at(*to));
                if let Some(cry) =
                    body(world, *who).and_then(|one| world.get::<Voice>(one)).and_then(|own| own.of("die"))
                {
                    step.sound(&cry, at(*to));
                }
                self.shove(world, *who, *to);
            }
            Event::Fell { who, to } if ends => {
                self.leave(world, step, *who, 70, true);
                if self.seen.spot(*to).ground == Ground::Water {
                    step.effect(world, "splash", at(*to) - Vec3::UP * 0.3);
                    step.sound("splash", at(*to));
                }
            }
            Event::Burst { who, .. } if begins => {
                let (cell, show) = (self.seen.pieces[*who].cell, kind(world, &self.seen.pieces[*who].kind).show);
                self.focus = Some(at(cell));
                self.leave(world, step, *who, 1, false);
                step.effect(world, &show.effect, at(cell) + Vec3::UP * 0.6);
                step.sound(&show.lands, at(cell));
                step.shake(world, 0.6, at(cell));
            }
            Event::Burns { cell } if begins => {
                let index = (cell[1] * self.seen.wide + cell[0]) as usize;
                self.seen.spots[index].fire = 1;
                step.sound("fireball", at(*cell)).volume = 0.35;
                let _ = flames(&start, world, &self.seen, *cell, true);
            }
            Event::Burnt { cell, ground } if begins => {
                let spot = Spot { ground: *ground, fire: 0, ..self.seen.spot(*cell) };
                let index = (cell[1] * self.seen.wide + cell[0]) as usize;
                self.seen.spots[index] = spot;
                let _ = flames(&start, world, &self.seen, *cell, false);
                let _ = tile(&start, world, &self.seen, *cell, spot);
            }
            Event::Rose { who, piece } if begins => {
                self.seen.pieces.resize(*who, Default::default());
                self.seen.pieces.push(piece.clone());
                let cell = piece.cell;
                self.focus = Some(place(&self.seen, cell));
                let _ = stand(&start, world, &self.seen, *who);
                if let Some(one) = body(world, *who) {
                    moves::play(world, step, one, &["spawn", "rise"], 0.);
                }
                step.effect(world, "dust", place(&self.seen, cell));
                step.sound("dig", place(&self.seen, cell));
            }
            Event::Again { who, left } if begins => {
                let piece = &mut self.seen.pieces[*who];
                (piece.health, piece.plan, piece.body.again) = (*left, None, piece.body.again - 1);
                let cell = piece.cell;
                self.focus = Some(at(cell));
                if let Some(one) = body(world, *who) {
                    moves::play(world, step, one, &["spawn", "rise", "taunt"], 0.1);
                    if let Some(own) = world.get_mut::<Health>(one) {
                        own.lost = own.most - *left as f32;
                    }
                }
                step.effect(world, "lightning", at(cell));
                step.sound("lightning", at(cell));
                step.shake(world, 0.5, at(cell));
            }
            Event::Plans { who, plan, looks } => {
                let piece = &mut self.seen.pieces[*who];
                (piece.plan, piece.looks) = (*plan, *looks);
                let to = add(piece.cell, *looks);
                if let Some(one) = body(world, *who) {
                    grid::look_at(world, one, to);
                }
            }
            Event::Round { number } if begins => {
                self.focus = None;
                self.seen.round = *number;
                step.sound("tab", ());
                self.seen.later.retain(|(round, _)| *round > *number);
                for piece in &mut self.seen.pieces {
                    (piece.walked, piece.struck) = (false, false);
                }
            }
            Event::Over { won } if begins => {
                self.focus = None;
                self.seen.won = Some(*won);
                if *won {
                    step.sound("win", ());
                }
                let side = if *won { Side::Us } else { Side::Them };
                let glad: Vec<Entity> = self.seen.side(side).filter_map(|(who, _)| body(world, who)).collect();
                for one in glad {
                    moves::play(world, step, one, &["cheer", "taunt"], 0.15);
                }
            }
            _ => {}
        }
    }

    /// Somebody is pushed into a cell, quickly.
    fn shove(&self, world: &mut World, who: usize, to: Cell) {
        let Some(one) = body(world, who) else { return };
        if let Some(own) = world.get_mut::<OnGrid>(one) {
            own.seconds = (PUSH / self.queue.speed.max(1.)) as f32;
        }
        grid::send(world, one, &[to], true);
    }

    /// Somebody is no longer on the board. Its figure is seen for a while.
    fn leave<C>(&mut self, world: &mut World, step: &Step<C>, who: usize, ticks: u32, falls: bool) {
        let _ = step;
        self.seen.pieces[who].health = 0;
        if let Some(one) = body(world, who) {
            world.remove::<OnGrid>(one);
            world.insert(one, Leaves { ticks, falls, speed: 0. });
            world.rename(one, "");
        }
    }

    /// Lay these marks on the cells, in place of those that are there.
    pub fn mark(&mut self, start: &Start, world: &mut World, mut wanted: Vec<(String, Cell)>) {
        wanted.sort();
        wanted.dedup();
        if wanted == self.marks {
            return;
        }
        let name = |(mark, [x, y]): &(String, Cell)| format!("mark-{mark}-{x}-{y}");
        for old in self.marks.iter().filter(|old| !wanted.contains(old)) {
            despawn(world, &name(old));
        }
        for new in wanted.iter().filter(|new| !self.marks.contains(new)) {
            let at = place(&self.seen, new.1);
            let _ = start.spawn(world, &format!("mark/{}", new.0), &name(new), at);
        }
        self.marks = wanted;
    }
}

/// The ground of a cell, with something small on it.
fn tile(start: &Start, world: &mut World, battle: &Battle, cell: Cell, spot: Spot) -> Result<()> {
    let [x, y] = cell;
    despawn(world, &format!("cell-{x}-{y}"));
    despawn(world, &format!("small-{x}-{y}"));
    if spot.ground == Ground::Nothing {
        return Ok(());
    }
    let (name, at) = (format!("{:?}", spot.ground).to_lowercase(), place(battle, cell));
    start.spawn(world, &format!("ground/{name}"), &format!("cell-{x}-{y}"), at)?;
    let mut random = Random::new((x * 131 + y * 17 + 3) as u64);
    if let Some(prefab) = LOOKS.small.get(&name).filter(|_| random.chance(LOOKS.often)).and_then(|all| random.pick(all))
    {
        let mut off = |far: f64| if random.chance(0.5) { far } else { -far } + random.range(-0.12, 0.12);
        let mut spot = Transform::at(at + Vec3::new(off(0.68) as f32, 0., off(0.68) as f32));
        spot.scale = Vec3::splat(0.55);
        start.spawn(world, prefab, &format!("small-{x}-{y}"), spot)?;
    }
    Ok(())
}

fn flames(start: &Start, world: &mut World, battle: &Battle, cell: Cell, on: bool) -> Result<()> {
    let name = format!("fire-{}-{}", cell[0], cell[1]);
    match world.find(&name) {
        Some(old) if !on => drop(world.despawn(old)),
        None if on => drop(start.spawn(world, "ground/fire", &name, place(battle, cell))?),
        _ => {}
    }
    Ok(())
}

/// Put somebody or something of the battle into the world, as `p0`, `p1` ..
fn stand(start: &Start, world: &mut World, battle: &Battle, who: usize) -> Result<()> {
    let piece = &battle.pieces[who];
    let kind = kind(world, &piece.kind);
    let Some(prefab) = kind.prefab.get(who % kind.prefab.len().max(1)) else {
        return Err(Fault::new("no prefab stands for it")
            .at(format!("assets/kinds/{}.toml", piece.kind), 0)
            .fix("write `prefab = [\"skeleton\"]`, with a name of `assets/prefabs`"));
    };
    let one = start.spawn(world, prefab, &format!("p{who}"), &kind.show.look)?;
    let lives = piece.side != Side::Nobody;
    let [x, y] = piece.looks;
    let mut at = Transform::at(place(battle, piece.cell));
    at.scale = world.get::<Transform>(one).map_or(Vec3::ONE, |old| old.scale);
    at.rotation = world.get::<Transform>(one).map_or(at.rotation, |old| old.rotation);
    if lives {
        at = at.look_at(at.position + Vec3::new(x as f32, 0., -y as f32));
    } else if kind.show.loose {
        at = at.turned(Vec3::UP, who as f32 * 97.);
    }
    world.with(one, at);
    // The rules of the board say where it goes, and no physics.
    world.remove::<Character>(one);
    world.remove::<Collider>(one);
    world.remove::<Turns>(one);
    world.insert(
        one,
        OnGrid {
            cell: Some(piece.cell),
            looks: piece.looks,
            solid: false,
            seconds: LOOKS.walk as f32,
            hop: 0.,
            turns: lives,
            ..OnGrid::default()
        },
    );
    if piece.body.health > 0 {
        let team = if piece.side == Side::Us { "us" } else { "them" };
        let most = piece.body.health as f32;
        world.insert(one, Health { lost: most - piece.health as f32, ..Health::new(most, team) });
    }
    if lives {
        world.insert(one, Voice(kind.show.voice.clone()));
        let base =
            start.spawn(world, if piece.side == Side::Us { "base/us" } else { "base/them" }, "", Vec3::UP * 0.03)?;
        let _ = world.attach(base, Some(one));
    }
    Ok(())
}

/// The cell under the pointer: that of the figure which the ray meets, or else of the ground.
pub fn pick(world: &World, battle: &Battle, (from, along): (Vec3, Vec3)) -> Option<Cell> {
    let mut best: Option<(f64, Cell)> = None;
    let mut offer = |far: f64, cell: Cell| {
        if far > 0. && best.is_none_or(|(old, _)| far < old) {
            best = Some((far, cell));
        }
    };
    for cell in battle.cells().filter(|cell| battle.spot(*cell).ground != Ground::Nothing) {
        let top = place(battle, cell);
        let far = (top.y() - from.y()) / along.y();
        let off = from + along * far - top;
        if off.x().abs().max(off.z().abs()) <= f64::from(SIDE) / 2. {
            offer(far, cell);
        }
    }
    for piece in battle.pieces.iter().filter(|piece| piece.is_here()) {
        let foot = place(battle, piece.cell);
        for part in 1..=4 {
            let middle = foot + Vec3::UP * (f64::from(kind(world, &piece.kind).show.height) * 0.22 * f64::from(part));
            let far = (middle - from).dot(along) / along.dot(along);
            if (from + along * far - middle).length() < 0.42 {
                offer(far, piece.cell);
            }
        }
    }
    best.map(|(_, cell)| cell)
}
