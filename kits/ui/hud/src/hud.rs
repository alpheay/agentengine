//! What a player sees over the running game: hearts and bars, shots, a cross-hair, points, clocks, a small map, a
//! compass, messages, where harm came from, and what a key does here.
//!
//! [`Hud`] is one value in the state. In each tick the game says what there is, and what it does not name any more goes
//! away by itself. [`Hud::draw`] shows all of it. How it looks is in `assets/hud.toml`.
use super::{icons, prompts::Prompts};
use agentengine_game::canvas::{Align as Side, Canvas, Font, StyleBox};
use agentengine_game::math::real;
use agentengine_game::nav::NavMesh;
use agentengine_game::prelude::*;
use agentengine_game::{Eye, Frame, Spot, fonts};
use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::{PI, TAU};

pub static TABLE: Tuning<Table> =
    Tuning::new("assets/hud.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/hud.toml")));

/// Seconds until a part is there or gone.
const COMES: f64 = 0.16;
/// Seconds of the small jump of what has changed.
const JUMPS: f64 = 0.32;
/// Seconds before a bar shows no more what it has just lost.
const TRAILS: f64 = 0.45;
/// Seconds that the arc of a harm is seen, and that the edge of the window is red. In a fight with several foes a longer
/// one would never go away.
const HURTS: f64 = 1.1;
const REDDENS: f64 = 0.5;
/// Seconds of the sign that a shot has hit.
const HITS: f64 = 0.28;

/// `assets/hud.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Table {
    #[reflect(min = 0.2, max = 4)]
    pub size: f32,
    pub margin: f32,
    pub gap: f32,
    #[reflect(min = 0.5)]
    pub stays: f64,
    #[reflect(min = 1)]
    pub most: usize,
    pub colors: Colors,
    pub looks: BTreeMap<String, Look>,
    pub words: Words,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Colors {
    pub ground: Color,
    pub edge: Color,
    pub text: Color,
    pub soft: Color,
    pub good: Color,
    pub gold: Color,
    pub bad: Color,
    pub trail: Color,
    pub land: Color,
    pub wall: Color,
    pub way: Color,
}

/// The picture of a name, one of `flat/icons`, and its colour.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Look {
    pub icon: String,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Words {
    pub lap: String,
    /// The last one is for all that follow.
    pub places: Vec<String>,
    pub go: String,
    /// North, east, south and west.
    pub north: Vec<String>,
    pub metres: String,
}

/// Everything that is seen over the game. Call [`step`](Self::step) once in each tick, and then name what there is.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hud {
    /// Everything that stands at an edge, in the order in which it was named first.
    pub parts: Vec<Part>,
    pub cross: Cross,
    /// The ground on the map. Make it when a level begins: `hud.chart = Chart::rows(..)`.
    pub chart: Chart,
    /// Whose place is in the middle of the map, and how many metres it shows to each side.
    pub me: Option<Place>,
    pub range: f32,
    pub marks: Vec<Mark>,
    pub signs: Vec<Sign>,
    /// The first ones are seen, the others wait.
    pub messages: VecDeque<Message>,
    pub harms: Vec<Harm>,
    pub said: VecDeque<Line>,
    /// How much of a second passes in this tick, and how many have passed.
    pub tick: f64,
    pub time: f64,
    /// So much of the height stays free in the middle of the lower edge.
    #[reflect(added)]
    pub lift: f32,
}

/// A place in space or in a flat world, as `Vec3` or `Vec2`.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub enum Place {
    Space(Vec3),
    Flat(Vec2),
}

/// Something at an edge of the window. What it shows is in `now`, `of` and `more`; the other fields are its movement.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Part {
    pub name: String,
    pub kind: Kind,
    pub corner: Anchor,
    /// A picture of `flat/icons`. Empty is none.
    pub icon: String,
    pub color: Color,
    pub text: String,
    pub now: f64,
    pub of: Option<f64>,
    /// Of shots those in the bag, of a race all who take part, of a multiplier how long it lasts, from 0 to 1.
    pub more: Option<f64>,
    pub named: bool,
    /// From 0, gone, to 1.
    pub seen: f64,
    /// It has just changed: from 1 to 0.
    pub jump: f64,
    /// Follows `now`.
    pub shown: f64,
    /// Stays a moment at what was lost, then follows too.
    pub trail: f64,
    pub waits: f64,
    /// What a score has got since the last jump.
    pub gained: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Kind {
    Hearts,
    Bar,
    Boss,
    Shots,
    Count,
    Score,
    Times,
    Clock,
    Race,
    Starts,
    Compass,
    Map,
    Hint,
}

/// What is in the middle of the window.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Cross {
    pub named: bool,
    pub seen: f64,
    /// How far shots go apart, to each side in degrees, and what is shown of it.
    pub spread: f64,
    pub shown: f64,
    /// Somebody who can be hit is in it.
    pub on: bool,
    /// From 1 to 0 after a hit, and whether that was the last one.
    pub hit: f64,
    pub down: bool,
    /// From 0 to 1 while a weapon is loaded.
    pub loads: Option<f64>,
}

/// A place that the map, the compass and, if it shall, the window shows.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Mark {
    /// A name of `looks` in `assets/hud.toml`, or a picture of `flat/icons`.
    pub name: String,
    pub at: Place,
    pub was: Place,
    pub color: Option<Color>,
    pub text: String,
    /// Shown over the game too, at the edge if it is outside.
    pub pointed: bool,
    pub named: bool,
}

/// What a key does at a place in the world.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Sign {
    pub action: String,
    pub text: String,
    pub at: Place,
    pub was: Place,
    pub named: bool,
    pub seen: f64,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Message {
    pub text: String,
    pub icon: String,
    pub color: Color,
    /// Seconds since it was there first.
    pub age: f64,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Harm {
    pub from: Option<Place>,
    /// From 0 to 1.
    pub strength: f64,
    pub age: f64,
}

/// A subtitle.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Line {
    pub who: String,
    pub text: String,
    pub seconds: f64,
    pub age: f64,
}

/// The ground of a level from above, for the map. X goes right, and north is up.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Chart {
    /// Where one can walk: shapes without a corner that goes inwards.
    pub grounds: Vec<Vec<Vec2>>,
    pub walls: Vec<[Vec2; 2]>,
    /// The way of a race.
    pub way: Vec<Vec2>,
    pub wide: f32,
}

impl From<Vec3> for Place {
    fn from(at: Vec3) -> Self {
        Self::Space(at)
    }
}
impl From<Vec2> for Place {
    fn from(at: Vec2) -> Self {
        Self::Flat(at)
    }
}
impl Place {
    /// On the map, where Y goes down.
    fn on_map(self) -> Vec2 {
        match self {
            Self::Space(at) => Vec2::new(at.x, at.z),
            Self::Flat(at) => Vec2::new(at.x, -at.y),
        }
    }
    fn between(was: Self, now: Self, weight: f64) -> Self {
        match (was, now) {
            (Self::Space(a), Self::Space(b)) => Self::Space(a.lerp(b, weight)),
            (Self::Flat(a), Self::Flat(b)) => Self::Flat(a.lerp(b, weight)),
            _ => now,
        }
    }
    fn spot(self) -> Spot {
        match self {
            Self::Space(at) => at.into(),
            Self::Flat(at) => at.into(),
        }
    }
}

impl Chart {
    /// From the rows of a level, such as `plan.rows` of `level/plan`: `#` is a wall and a space nothing, everything else
    /// is ground. `corner` is the lower left one, so for a plan the place of its entity, and `cell` how wide a cell is.
    pub fn rows(rows: &str, cell: f32, corner: impl Into<Place>) -> Self {
        let rows: Vec<Vec<char>> = rows.trim_matches('\n').lines().map(|row| row.chars().collect()).collect();
        let high = rows.len();
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        let ground =
            |x: usize, y: usize| rows.get(y).and_then(|row| row.get(x)).is_some_and(|cell| !matches!(cell, '#' | ' '));
        let corner = corner.into().on_map();
        let at = |x: usize, y: usize| corner + Vec2::new(x as f32 * cell, (y as f32 - high as f32) * cell);
        let mut chart = Self::default();
        // Cells beside each other become one long piece.
        let mut runs = |many: usize, is: &dyn Fn(usize) -> bool, add: &mut dyn FnMut(&mut Self, usize, usize)| {
            let mut from = None;
            for i in 0..=many {
                match (i < many && is(i), from) {
                    (true, None) => from = Some(i),
                    (false, Some(start)) => {
                        add(&mut chart, start, i);
                        from = None;
                    }
                    _ => {}
                }
            }
        };
        for y in 0..high {
            runs(wide, &|x| ground(x, y), &mut |chart, a, b| {
                chart.grounds.push(vec![at(a, y), at(b, y), at(b, y + 1), at(a, y + 1)]);
            });
        }
        for y in 0..=high {
            let edge = |x: usize| (y > 0 && ground(x, y - 1)) != ground(x, y);
            runs(wide, &edge, &mut |chart, a, b| chart.walls.push([at(a, y), at(b, y)]));
        }
        for x in 0..=wide {
            let edge = |y: usize| (x > 0 && ground(x - 1, y)) != ground(x, y);
            runs(high, &edge, &mut |chart, a, b| chart.walls.push([at(x, a), at(x, b)]));
        }
        chart
    }

    /// Where somebody can walk, from the navigation of the scene.
    pub fn mesh(mesh: &NavMesh) -> Self {
        let map = |at: Vec3| Place::Space(at).on_map();
        let grounds = mesh.shapes().into_iter().map(|shape| shape.into_iter().map(map).collect()).collect();
        Self { grounds, walls: mesh.edges().iter().map(|line| line.map(map)).collect(), ..Self::default() }
    }

    /// The way of a race through these places, so many metres wide, and back to the first one.
    pub fn way(places: impl IntoIterator<Item = impl Into<Place>>, wide: f32) -> Self {
        let mut way: Vec<Vec2> = places.into_iter().map(|at| at.into().on_map()).collect();
        way.extend(way.first().copied());
        Self { way, wide, ..Self::default() }
    }
}

impl Part {
    /// Another corner or edge than usual.
    pub fn at(&mut self, corner: Anchor) -> &mut Self {
        self.corner = corner;
        self
    }
    /// A picture of `flat/icons`.
    pub fn icon(&mut self, name: &str) -> &mut Self {
        set(&mut self.icon, name);
        self
    }
    pub fn color(&mut self, color: Color) -> &mut Self {
        self.color = color;
        self
    }
    /// A few words in it or beside it.
    pub fn text(&mut self, text: &str) -> &mut Self {
        set(&mut self.text, text);
        self
    }

    /// Show another value. A part that comes new begins there.
    fn show(&mut self, now: f64) {
        if self.seen <= 0. {
            (self.now, self.shown, self.trail, self.jump) = (now, now, now, 0.);
        } else if self.now != now {
            if now < self.now {
                self.waits = TRAILS;
            }
            (self.now, self.jump) = (now, 1.);
        }
    }

    fn step(&mut self, seconds: f64) {
        self.seen = toward(self.seen, f64::from(u8::from(self.named)), seconds / COMES);
        self.named = false;
        self.jump = (self.jump - seconds / JUMPS).max(0.);
        self.shown = follow(self.shown, self.now, seconds, 9.);
        self.waits = (self.waits - seconds).max(0.);
        if self.trail < self.shown {
            self.trail = self.shown;
        } else if self.waits <= 0. {
            self.trail = follow(self.trail, self.shown, seconds, 6.);
        }
        if self.jump <= 0. {
            self.gained = 0.;
        }
    }
}

impl Mark {
    pub fn color(&mut self, color: Color) -> &mut Self {
        self.color = Some(color);
        self
    }
    /// A name for it, where it is shown over the game.
    pub fn text(&mut self, text: &str) -> &mut Self {
        set(&mut self.text, text);
        self
    }
    /// Show it over the game too, with how far away it is, and at the edge of the window when it is outside: for the
    /// next goal.
    pub fn point(&mut self) -> &mut Self {
        self.pointed = true;
        self
    }
}

impl Cross {
    /// Whether somebody who can be hit is in it: then it has another colour.
    pub fn on(&mut self, on: bool) -> &mut Self {
        self.on = on;
        self
    }
    /// How far the weapon is loaded, from 0 to 1, for a ring around it. `None` while it is not being loaded.
    pub fn loads(&mut self, part: Option<f64>) -> &mut Self {
        self.loads = part;
        self
    }
}

impl Hud {
    /// Once in each tick while the game runs, before anything is named. While it is paused, call neither this nor the
    /// others, and all stands still.
    pub fn step(&mut self, seconds: f64) {
        self.tick = seconds;
        self.time += seconds;
        self.parts.iter_mut().for_each(|part| part.step(seconds));
        let cross = &mut self.cross;
        cross.seen = toward(cross.seen, f64::from(u8::from(cross.named)), seconds / COMES);
        // It opens at once and closes slowly, as an arm calms down.
        cross.shown = follow(cross.shown, cross.spread, seconds, if cross.spread > cross.shown { 40. } else { 12. });
        cross.hit = (cross.hit - seconds / HITS).max(0.);
        (cross.named, cross.on, cross.loads) = (false, false, None);

        self.marks.retain(|mark| mark.named);
        self.marks.iter_mut().for_each(|mark| mark.named = false);
        for sign in &mut self.signs {
            sign.seen = toward(sign.seen, f64::from(u8::from(sign.named)), seconds / COMES);
            sign.named = false;
        }
        self.signs.retain(|sign| sign.seen > 0.);
        (self.me, self.lift) = (None, 0.);

        let (stays, most) = (TABLE.stays, TABLE.most);
        // Those who wait are not shown for less time, but not for longer than needed either.
        let faster = if self.messages.len() > most { 1.6 } else { 1. };
        self.messages.iter_mut().take(most).for_each(|message| message.age += seconds * faster);
        self.messages.retain(|message| message.age < stays);
        self.harms.iter_mut().for_each(|harm| harm.age += seconds);
        self.harms.retain(|harm| harm.age < HURTS);
        if let Some(line) = self.said.front_mut() {
            line.age += seconds;
            if line.age >= line.seconds {
                self.said.pop_front();
            }
        }
    }

    fn part(&mut self, name: &str, kind: Kind, corner: Anchor, now: f64) -> &mut Part {
        let i = self.parts.iter().position(|part| part.name == name && part.kind == kind).unwrap_or_else(|| {
            let (icon, color) = look(name);
            self.parts.push(Part {
                name: name.into(),
                kind,
                corner,
                icon,
                color,
                text: String::new(),
                now,
                of: None,
                more: None,
                named: false,
                seen: 0.,
                jump: 0.,
                shown: now,
                trail: now,
                waits: 0.,
                gained: 0.,
            });
            self.parts.len() - 1
        });
        let part = &mut self.parts[i];
        part.named = true;
        part.show(now);
        part
    }

    /// So many hearts of so many, also halves: `hud.hearts(health.left() / 20., health.most / 20.)`.
    pub fn hearts(&mut self, now: f32, most: f32) -> &mut Part {
        let part = self.part("heart", Kind::Hearts, Anchor::TopLeft, now.max(0.).into());
        part.of = Some(most.ceil().clamp(1., 60.).into());
        part
    }
    /// A bar from 0 to 1. `health`, `guard`, `stamina`, `mana`, `air` and `fuel` have a picture and a colour, for others say
    /// `.icon("leaf").color(..)`.
    pub fn bar(&mut self, name: &str, share: f32) -> &mut Part {
        self.part(name, Kind::Bar, Anchor::TopLeft, share.clamp(0., 1.).into())
    }
    /// The large bar of somebody who has a name.
    pub fn boss(&mut self, name: &str, share: f32) -> &mut Part {
        let part = self.part("boss", Kind::Boss, Anchor::Top, share.clamp(0., 1.).into());
        part.text(name)
    }
    /// Shots in the weapon, how many go into it, and how many there are besides.
    pub fn shots(&mut self, now: u32, of: u32, spare: Option<u32>) -> &mut Part {
        let part = self.part("shots", Kind::Shots, Anchor::BottomRight, now.into());
        (part.of, part.more) = (Some(of.into()), spare.map(f64::from));
        part
    }
    /// So many of something, with its picture: `hud.count("coin", 12, None)`, `hud.count("star", 3, Some(10))`.
    pub fn count(&mut self, name: &str, now: u32, of: Option<u32>) -> &mut Part {
        let part = self.part(name, Kind::Count, Anchor::TopLeft, now.into());
        part.of = of.map(f64::from);
        part
    }
    /// Points, which count up and jump.
    pub fn score(&mut self, points: f64) -> &mut Part {
        let before = self.parts.iter().find(|part| part.kind == Kind::Score).map_or(points, |part| part.now);
        let part = self.part("score", Kind::Score, Anchor::TopRight, points);
        if points > before {
            part.gained += points - before;
        }
        part
    }
    /// How many times points count, and how much of the time for it is left, from 0 to 1. Below 2 it is not shown.
    pub fn times(&mut self, times: u32, left: f32) {
        if times > 1 {
            self.part("times", Kind::Times, Anchor::TopRight, times.into()).more = Some(left.clamp(0., 1.).into());
        }
    }
    /// Seconds that have passed.
    pub fn clock(&mut self, seconds: f64) -> &mut Part {
        let part = self.part("clock", Kind::Clock, Anchor::Top, 0.);
        (part.shown, part.of) = (seconds.max(0.), None);
        part
    }
    /// Seconds that are left. The last ten are red and beat.
    pub fn countdown(&mut self, seconds: f64) -> &mut Part {
        let left = seconds.max(0.).ceil();
        let part = self.part("clock", Kind::Clock, Anchor::Top, left);
        (part.shown, part.of) = (left, Some(10.));
        if left > 10. {
            part.jump = 0.;
        }
        part
    }
    /// Large numbers before a start: 3, 2, 1 and `Go!`, which is there until a second after zero. Call it with the
    /// seconds that are left, also below zero.
    pub fn starts(&mut self, seconds: f64) {
        if seconds > -1. {
            self.part("starts", Kind::Starts, Anchor::Center, seconds.ceil().max(0.)).shown = seconds;
        }
    }
    /// The lap and the place in a race, both beginning at 1.
    pub fn race(&mut self, lap: u32, laps: u32, place: u32, all: u32) -> &mut Part {
        let part = self.part("race", Kind::Race, Anchor::TopLeft, place.into());
        (part.of, part.more) = (Some(all.into()), Some(f64::from(laps)));
        part.text(&format!("{} / {laps}", lap.clamp(1, laps.max(1))))
    }
    /// The ground around somebody, so many metres to each side. In space the direction of the view is up.
    pub fn map(&mut self, me: impl Into<Place>, range: f32) -> &mut Part {
        (self.me, self.range) = (Some(me.into()), range.max(1.));
        self.part("map", Kind::Map, Anchor::BottomLeft, 0.)
    }
    /// Where north is, and all marks.
    pub fn compass(&mut self, me: impl Into<Place>) -> &mut Part {
        self.me = Some(me.into());
        self.part("compass", Kind::Compass, Anchor::Top, 0.)
    }
    /// In each tick: such a part of the height of the window stays free in the middle of the lower edge, for something
    /// that is not of this piece, such as the bar of a boss: `hud.lift(boss::room(&self.world))`.
    pub fn lift(&mut self, part: f32) {
        self.lift = part.clamp(0., 0.5);
    }
    /// Where the player is, for the metres below the marks of a game that shows neither a map nor a compass. Otherwise
    /// they count from the eye, which is too much for one high above.
    pub fn me(&mut self, me: impl Into<Place>) {
        self.me = Some(me.into());
    }
    /// A place on the map and the compass, in each tick. The name is one of `looks` in `assets/hud.toml`, such as `goal`
    /// and `foe`, or a picture of `flat/icons`. With any other name it is a dot.
    pub fn mark(&mut self, name: &str, at: impl Into<Place>) -> &mut Mark {
        let at = at.into();
        // One of the tick before with this name moves on. They come in the same order.
        let i = self.marks.iter().position(|mark| !mark.named && mark.name == name).unwrap_or_else(|| {
            let (name, text) = (name.into(), String::new());
            self.marks.push(Mark { name, at, was: at, color: None, text, pointed: false, named: false });
            self.marks.len() - 1
        });
        let mark = &mut self.marks[i];
        (mark.was, mark.at, mark.named) = (mark.at, at, true);
        mark
    }
    /// What a key does now, at the lower edge: `hud.hint("jump", "Fly")`. The key is the one that the player has.
    pub fn hint(&mut self, action: &str, text: &str) -> &mut Part {
        self.part(action, Kind::Hint, Anchor::Bottom, 0.).text(text)
    }
    /// The same above something in the world: `hud.sign(place, "use", "Open")`. Without an action only the text.
    pub fn sign(&mut self, at: impl Into<Place>, action: &str, text: &str) {
        let (at, text) = (at.into(), text.trim());
        match self.signs.iter_mut().find(|sign| sign.action == action && sign.text == text) {
            Some(sign) => (sign.was, sign.at, sign.named) = (if sign.seen > 0. { sign.at } else { at }, at, true),
            None => {
                let (action, text) = (action.into(), text.into());
                self.signs.push(Sign { action, text, at, was: at, named: true, seen: 0.01 });
            }
        }
    }

    /// The cross-hair. `spread` is how far shots go apart to each side, in degrees: 0 is a small one.
    pub fn crosshair(&mut self, spread: f32) -> &mut Cross {
        (self.cross.named, self.cross.spread) = (true, spread.max(0.).into());
        &mut self.cross
    }
    /// Once, when a shot or a blow has struck. With `down` it was the last one, and the sign is red.
    pub fn hit(&mut self, down: bool) {
        (self.cross.hit, self.cross.down) = (1., down);
    }
    /// Once, when the player was hurt: how badly, from 0 to 1, and from where. The edge of the window gets red, and an arc
    /// shows the direction.
    pub fn hurt(&mut self, strength: f32, from: Option<Place>) {
        self.harms.push(Harm { from, strength: strength.clamp(0.1, 1.).into(), age: 0. });
        if self.harms.len() > 8 {
            self.harms.remove(0);
        }
    }
    /// Once: a message that goes away by itself. Several wait for each other. The name is that of a picture, or empty.
    pub fn say(&mut self, name: &str, text: &str) {
        let (icon, color) = look(name);
        self.messages.push_back(Message { text: text.into(), icon, color, age: 0. });
        self.messages.truncate(24);
    }
    /// Once: a subtitle, with the name of who speaks, if there is one. It stays for `seconds`, and 0 is as long as one needs
    /// to read it.
    pub fn speaks(&mut self, who: &str, text: &str, seconds: f64) {
        let reads = 1.2 + text.chars().count() as f64 / 15.;
        let seconds = if seconds > 0. { seconds } else { reads };
        self.said.push_back(Line { who: who.into(), text: text.into(), seconds, age: 0. });
    }
    /// End all subtitles, for a scene that is skipped.
    pub fn silence(&mut self) {
        self.said.clear();
    }
}

fn set(old: &mut String, new: &str) {
    if old != new {
        new.clone_into(old);
    }
}
/// The picture and the colour of a name.
fn look(name: &str) -> (String, Color) {
    match TABLE.looks.get(name) {
        Some(look) => (look.icon.clone(), look.color),
        None if icons::NAMES.contains(&name) => (name.into(), TABLE.colors.text),
        None => (String::new(), TABLE.colors.text),
    }
}
fn toward(from: f64, to: f64, by: f64) -> f64 {
    if from < to { (from + by).min(to) } else { (from - by).max(to) }
}
/// Nearer by a part that is the same in each second.
fn follow(from: f64, to: f64, seconds: f64, speed: f64) -> f64 {
    let next = from + (to - from) * (seconds * speed).min(1.);
    // Close enough. A step smaller than this is not seen.
    if (to - next).abs() < 0.0005 * to.abs().max(1.) { to } else { next }
}
fn smooth(part: f64) -> f64 {
    let part = part.clamp(0., 1.);
    part * part * (3. - 2. * part)
}

// How it is drawn. Everything is in units of the interface, from the upper left corner of what is being drawn.

struct Pen<'a, 'b> {
    frame: &'a mut Frame<'b>,
    from: Vec2,
    /// One unit in those of the canvas.
    unit: f32,
}

impl Pen<'_, '_> {
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.from + Vec2::new(x, y) * f64::from(self.unit)
    }
    fn canvas(&mut self) -> &mut Canvas {
        &mut self.frame.canvas
    }
    fn wide(&self, font: Font, text: &str, size: f32) -> f32 {
        self.frame.width_of(font, text, size * self.unit) / self.unit
    }
    fn plate(&mut self, [x, y, wide, high]: [f32; 4], radius: f32, color: Color) {
        let rect = Rect2::new(self.at(x, y), Vec2::new(wide.max(0.), high.max(0.)) * f64::from(self.unit));
        let radius = radius.min(wide * 0.5).min(high * 0.5).max(0.) * self.unit;
        self.canvas().draw_style_box(&StyleBox { fill: color, radius: [radius; 4], ..StyleBox::default() }, rect);
    }
    fn icon(&mut self, name: &str, x: f32, y: f32, size: f32, color: Color) {
        let side = Vec2::splat(size * self.unit);
        let rect = Rect2::new(self.at(x, y) - side * 0.5, side);
        icons::draw(self.canvas(), name, rect, color);
    }
    /// The sign of a [`Mark`]. Without a picture it is a dot, because a mark that is not there helps nobody.
    fn sign(&mut self, name: &str, [x, y]: [f32; 2], size: f32, color: Color) {
        if name.is_empty() || icons::NAMES.contains(&name) {
            return self.icon(name, x, y, size, color);
        }
        let (at, radius) = (self.at(x, y), size * 0.3 * self.unit);
        self.canvas().draw_circle(at, radius, color, true, -1., true);
    }
    /// `y` is the middle of the letters. `edge` is how wide the dark one around them is.
    fn text(&mut self, (font, text): (Font, &str), [x, y]: [f32; 2], size: f32, color: Color, side: Side, edge: f32) {
        let pixels = (size * self.unit).round().clamp(1., 500.);
        let base = self.at(x, y) + Vec2::new(0., pixels * 0.355);
        let (at, wide) = match side {
            Side::Left => (base, -1.),
            Side::Center => (base - Vec2::new(4000., 0.), 8000.),
            Side::Right => (base - Vec2::new(8000., 0.), 8000.),
        };
        if edge > 0. {
            let line = (edge * 3.6 * self.unit).round().max(1.) as u16;
            let dark = TABLE.colors.edge;
            self.canvas().draw_string_outline(font, at, text, side, wide, pixels as u16, line, dark);
        }
        self.canvas().draw_string(font, at, text, side, wide, pixels as u16, color);
    }
    /// Corners on the canvas, with smooth edges.
    fn shape(&mut self, corners: &[Vec2], color: Color) {
        self.canvas().draw_colored_polygon(corners, color, &[], None);
        let mut around = corners.to_vec();
        around.extend(&corners[..2]);
        self.canvas().draw_polyline(&around, color, 1.2, true);
    }
    fn line(&mut self, from: Vec2, to: Vec2, wide: f32, color: Color) {
        let wide = wide * self.unit;
        self.canvas().draw_line(from, to, color, wide, true);
    }
}

const TEXT: Font = fonts::TEXT;
const TITLE: Font = fonts::TITLE;
/// The side of the map, and how many corners its circle has.
const MAP: f32 = 176.;
const ROUND: usize = 40;

impl Hud {
    /// Everything, over the scene and below the interface. Call it in `draw`, and leave it out while a page is open.
    pub fn draw(&self, frame: &mut Frame) {
        let window = frame.size;
        let mut pen = Pen { unit: frame.unit * TABLE.size, from: Vec2::ZERO, frame };
        self.draw_harms(&mut pen);
        self.draw_signs(&mut pen);
        self.draw_marks(&mut pen);
        self.draw_cross(&mut pen);

        // Everything gets a little smaller if there is more than the window has room for.
        let sizes = self.sizes(&pen);
        let needs = self.needs(&sizes);
        let room = window / f64::from(pen.unit);
        pen.unit *= (room.x / needs.x).min(room.y / needs.y).clamp(0.35, 1.);
        let sizes = self.sizes(&pen);

        let (unit, margin, gap) = (pen.unit, TABLE.margin, TABLE.gap);
        // What stands in the middle below begins higher.
        let lift = (self.lift * window.y / unit - margin + gap).max(0.);
        let mut ends = [[0_f32; 3]; 3];
        for (row, corners) in CORNERS.iter().enumerate() {
            for (column, corner) in corners.iter().enumerate() {
                let own = || self.parts.iter().zip(&sizes).filter(|(part, _)| part.corner == *corner && part.seen > 0.);
                let all: f32 = own().map(|(part, size)| (size.y + gap) * smooth(part.seen) as f32).sum();
                let all = if (row, column) == (2, 1) { all + lift } else { all };
                let high = window.y / unit;
                let mut y = [margin, (high - all) * 0.5, high - margin - all + gap][row];
                for (part, size) in own() {
                    let seen = smooth(part.seen);
                    // It comes from its edge.
                    let away = (1. - seen) as f32 * 26.;
                    let (dx, dy) = [(-away, 0.), (0., [-away, 0., away][row]), (away, 0.)][column];
                    let wide = window.x / unit;
                    let x = [margin, (wide - size.x) * 0.5, wide - margin - size.x][column];
                    pen.from = Vec2::new(x + dx, y + dy) * f64::from(unit);
                    pen.canvas().group(Color::WHITE.with_alpha(seen), None);
                    self.draw_part(&mut pen, part, *size, column);
                    pen.canvas().end_group();
                    y += (size.y + gap) * seen as f32;
                }
                ends[row][column] = all;
            }
        }
        self.draw_messages(&mut pen, margin + ends[0][2]);
        // What is said stands between the lower corners, or above them if that is too narrow.
        let low =
            |one: &(&Part, &Vec2)| matches!(one.0.corner, Anchor::BottomLeft | Anchor::BottomRight) && one.0.seen > 0.;
        let side = self.parts.iter().zip(&sizes).filter(low).map(|(_, size)| size.x + gap * 2.).fold(0., f32::max);
        let room = window.x / unit - (margin + side) * 2.;
        let (above, room) = match room {
            room if room >= 380. => (ends[2][1], room),
            _ => (ends[2].into_iter().fold(0., f32::max), room + side * 2.),
        };
        self.draw_line(&mut pen, margin + above, room);
        self.draw_start(&mut pen);
    }

    /// How large each part is.
    fn sizes(&self, pen: &Pen) -> Vec<Vec2> {
        let across = pen.frame.size.x / pen.unit;
        let size = |part: &Part| match part.kind {
            Kind::Hearts => {
                let many = part.of.unwrap_or(1.) as f32;
                Vec2::new(many.min(10.) * 33., (many / 10.).ceil() * 31.)
            }
            Kind::Bar => Vec2::new(240., 30.),
            Kind::Boss => Vec2::new((across * 0.42).min(500.), 48.),
            Kind::Shots => Vec2::new(172., 66.),
            Kind::Count => {
                Vec2::new(pen.wide(TITLE, &counted(part), 21.) + if part.icon.is_empty() { 28. } else { 58. }, 38.)
            }
            Kind::Score => Vec2::new(pen.wide(TITLE, &thousands(part.shown), 42.), 46.),
            Kind::Times => Vec2::new(66., 36.),
            Kind::Clock => Vec2::new(pen.wide(TITLE, &clock(part.shown), 26.).max(62.) + 32., 40.),
            Kind::Race => {
                let (place, all) = placed(part);
                Vec2::new((pen.wide(TITLE, &place, 44.) + pen.wide(TITLE, &all, 21.) + 41.).max(130.), 82.)
            }
            Kind::Compass => Vec2::new((across * 0.4).min(440.), 50.),
            Kind::Map => Vec2::splat(MAP),
            Kind::Hint => {
                let keys: f32 = HINT.signs(&pen.frame.grip(), &part.name).iter().map(|sign| sign.wide(HINT.size)).sum();
                Vec2::new(keys + pen.wide(TEXT, &part.text, 19.) + 40., 48.)
            }
            Kind::Starts => Vec2::ZERO,
        };
        self.parts.iter().map(size).collect()
    }

    /// The smallest window that has room for all of it.
    fn needs(&self, sizes: &[Vec2]) -> Vec2 {
        let (margin, gap) = (TABLE.margin, TABLE.gap);
        let mut wide = [[0_f32; 3]; 3];
        let mut high = [[0_f32; 3]; 3];
        for (part, size) in self.parts.iter().zip(sizes).filter(|(part, _)| part.seen > 0.) {
            let find =
                |row: usize| CORNERS[row].iter().position(|corner| *corner == part.corner).map(|column| (row, column));
            let Some((row, column)) = (0..3).find_map(find) else { continue };
            wide[row][column] = wide[row][column].max(size.x);
            high[row][column] += size.y + gap;
        }
        high[0][2] += self.messages.len().min(TABLE.most) as f32 * 46.;
        if !self.said.is_empty() {
            high[2][1] += 70.;
        }
        let across = |row: &[f32; 3]| {
            // What is in the middle stays there, however wide the sides are.
            let side = row[0].max(row[2]);
            if row[1] > 0. { row[1] + (side + if side > 0. { gap } else { 0. }) * 2. } else { row[0] + row[2] + gap }
        };
        let down = |column: usize| (0..3).map(|row| high[row][column]).sum::<f32>();
        let most = |all: [f32; 3]| all.into_iter().fold(0., f32::max) + margin * 2.;
        Vec2::new(most([0, 1, 2].map(|row| across(&wide[row]))), most([0, 1, 2].map(down)))
    }

    fn draw_part(&self, pen: &mut Pen, part: &Part, size: Vec2, column: usize) {
        let colors = &TABLE.colors;
        let grows = 1. + part.jump * part.jump * 0.28;
        let beat = real::sin(self.time * 9.) * 0.5 + 0.5;
        // From which side a text without a plate is written.
        let (side, x) = [(Side::Left, 0.), (Side::Center, size.x * 0.5), (Side::Right, size.x)][column];
        match part.kind {
            Kind::Hearts => {
                for i in 0..part.of.unwrap_or(1.) as usize {
                    let (x, y) = ((i % 10) as f32 * 33. + 15., (i / 10) as f32 * 31. + 15.);
                    // Halves, and never none for somebody who is still up.
                    let full = |points: f64| ((points - i as f64).clamp(0., 1.) * 2. - 0.02).ceil() * 0.5;
                    let (now, before) = (full(part.now), full(part.trail));
                    let changes = now != before || (part.now - 0.01).floor() as usize == i;
                    let low = part.now <= 1. && i == 0;
                    let grown = if changes { grows as f32 } else { 1. } + if low { beat as f32 * 0.12 } else { 0. };
                    let side = 30. * grown;
                    pen.icon(&part.icon, x, y, side * 1.2, colors.edge);
                    pen.icon(&part.icon, x, y, side, Color::hex(0x4a5168ff));
                    for (share, color) in [(before, colors.trail), (now, part.color)] {
                        if share <= 0. {
                            continue;
                        }
                        let half = Vec2::splat(side * 0.5 * pen.unit);
                        let clip = Rect2::new(pen.at(x, y) - half, Vec2::new(half.x * 2. * share as f32, half.y * 2.));
                        pen.canvas().clip((share < 1.).then_some(clip));
                        pen.icon(&part.icon, x, y, side, color);
                        pen.canvas().clip(None);
                    }
                }
            }
            Kind::Bar => {
                let low = part.now < 0.25;
                let color = if low { mix(part.color, Color::WHITE, beat * 0.45) } else { part.color };
                let left = if part.icon.is_empty() { 0. } else { 27. };
                draw_bar(pen, [left, 6., size.x - left, 18.], part, color);
                if !part.icon.is_empty() {
                    pen.plate([0., 0., 30., 30.], 15., colors.ground.with_alpha(0.86));
                    pen.icon(&part.icon, 15., 15., 20. * grows as f32, color);
                }
                if !part.text.is_empty() {
                    pen.text((TEXT, &part.text), [size.x - 9., 15.], 13., colors.text, Side::Right, 1.5);
                }
            }
            Kind::Boss => {
                let middle = size.x * 0.5;
                pen.text((TITLE, &part.text), [middle, 11.], 21., colors.text, Side::Center, 2.);
                let color = if part.icon.is_empty() && part.color == colors.text { colors.bad } else { part.color };
                draw_bar(pen, [0., 28., size.x, 18.], part, color);
            }
            Kind::Shots => self.draw_shots(pen, part, size, beat),
            Kind::Count => {
                pen.plate([0., 0., size.x, size.y], 19., colors.ground);
                let left = if part.icon.is_empty() { 14. } else { 44. };
                pen.icon(&part.icon, 24., size.y * 0.5, 25. * (1. + part.jump as f32 * 0.35), part.color);
                let color = mix(colors.text, part.color, part.jump);
                pen.text((TITLE, &counted(part)), [left, size.y * 0.5], 21., color, Side::Left, 0.);
            }
            Kind::Score => {
                let text = thousands(part.shown);
                let color = mix(colors.text, colors.gold, part.jump);
                let y = size.y * 0.5;
                pen.text((TITLE, &text), [x, y], 42. * grows as f32, color, side, 2.5);
                if part.gained > 0. {
                    let gained = format!("+{}", thousands(part.gained));
                    let rises = (1. - part.jump as f32) * 8.;
                    // The number itself is larger while it jumps.
                    let more = size.x * (grows as f32 - 1.);
                    let (side, x) = [
                        (Side::Left, size.x + more + 16.),
                        (Side::Left, size.x + more / 2. + 16.),
                        (Side::Right, -more - 16.),
                    ][column];
                    let color = colors.gold.with_alpha(smooth(part.jump * 2.));
                    pen.text((TITLE, &gained), [x, y - rises], 22., color, side, 2.);
                }
            }
            Kind::Times => {
                let left = part.more.unwrap_or(1.);
                let color = if left < 0.3 { mix(colors.gold, Color::WHITE, beat * 0.6) } else { colors.gold };
                let grow = part.jump as f32 * 5.;
                pen.plate([-grow, -grow, size.x + grow * 2., size.y + grow * 2.], 11. + grow, color);
                let dark = Color::hex(0x231a08ff);
                pen.text(
                    (TITLE, &format!("x{:.0}", part.now)),
                    [size.x * 0.5, 15.],
                    23. * grows as f32,
                    dark,
                    Side::Center,
                    0.,
                );
                pen.plate([9., 28., size.x - 18., 4.], 2., dark.with_alpha(0.3));
                pen.plate([9., 28., (size.x - 18.) * left as f32, 4.], 2., dark);
            }
            Kind::Clock => {
                let last = part.of.is_some_and(|last| part.now <= last);
                pen.plate([0., 0., size.x, size.y], 20., colors.ground);
                let color = if last { mix(colors.bad, Color::WHITE, part.jump * 0.7) } else { colors.text };
                let grown = if last { grows as f32 } else { 1. };
                pen.text(
                    (TITLE, &clock(part.shown)),
                    [size.x * 0.5, size.y * 0.5],
                    26. * grown,
                    color,
                    Side::Center,
                    0.,
                );
            }
            Kind::Race => {
                let (place, all) = placed(part);
                let color = if part.now <= 1. { colors.gold } else { colors.text };
                pen.plate([0., 0., size.x, size.y], 14., colors.ground);
                let first = pen.wide(TITLE, &place, 44. * grows as f32);
                pen.text((TITLE, &place), [16., 27.], 44. * grows as f32, color, Side::Left, 0.);
                pen.text((TITLE, &all), [first + 25., 35.], 21., colors.soft, Side::Left, 0.);
                let lap = format!("{} {}", TABLE.words.lap, part.text);
                pen.text((TEXT, &lap), [16., 64.], 19., colors.text, Side::Left, 0.);
            }
            Kind::Compass => self.draw_compass(pen, size),
            Kind::Map => self.draw_map(pen),
            Kind::Hint => {
                pen.plate([0., 0., size.x, size.y], 14., colors.ground);
                let signs = HINT.signs(&pen.frame.grip(), &part.name);
                let (at, high) = (pen.at(10., 4.), HINT.size * pen.unit);
                let keys = super::prompts::draw(pen.canvas(), &signs, at, high) / pen.unit;
                pen.text((TEXT, &part.text), [keys + 20., size.y * 0.5], 19., colors.text, Side::Left, 0.);
            }
            Kind::Starts => {}
        }
    }

    fn draw_shots(&self, pen: &mut Pen, part: &Part, size: Vec2, beat: f64) {
        let colors = &TABLE.colors;
        let of = part.of.unwrap_or(1.).max(1.);
        let color = match part.now / of {
            share if share <= 0. => mix(colors.bad, Color::WHITE, beat * 0.4),
            share if share <= 0.25 => colors.gold,
            _ => colors.text,
        };
        pen.plate([0., 0., size.x, size.y], 14., colors.ground);
        let kick = part.jump as f32 * 2.;
        let spare = part.more.map(|spare| format!("{spare:.0}"));
        let x = if spare.is_some() { size.x * 0.54 } else { size.x * 0.5 };
        let side = if spare.is_some() { Side::Right } else { Side::Center };
        pen.text((TITLE, &format!("{:.0}", part.now)), [x, 25. - kick], 38., color, side, 0.);
        if let Some(spare) = spare {
            pen.plate([x + 9., 16., 2., 20.], 1., colors.soft.with_alpha(0.4));
            pen.text((TITLE, &spare), [x + 20., 28.], 21., colors.soft, Side::Left, 0.);
        }
        // One stroke for each shot, or a bar for many. While the weapon is loaded they come back.
        let (left, wide) = (14., size.x - 28.);
        let there = self.cross.loads.map_or(part.now, |loads| part.now.max(of * loads));
        let color = if self.cross.loads.is_some() { colors.soft } else { color };
        if of <= 40. {
            let step = wide / of as f32;
            for i in 0..of as usize {
                let seen = if (i as f64) < there { color } else { colors.text.with_alpha(0.2) };
                pen.plate([left + i as f32 * step, 48., (step - 2.).max(1.), 8.], 2., seen);
            }
        } else {
            pen.plate([left, 49., wide, 6.], 3., colors.text.with_alpha(0.2));
            pen.plate([left, 49., wide * (there / of) as f32, 6.], 3., color);
        }
    }

    fn draw_compass(&self, pen: &mut Pen, size: Vec2) {
        /// So many degrees are seen to each side.
        const SEEN: f64 = 65.;
        let colors = &TABLE.colors;
        let (Some(me), turn) = (self.me, heading(pen.frame.eye.as_ref())) else { return };
        let (middle, high) = (size.x * 0.5, 34.);
        // It fades to both sides.
        let ground = |part: f64| colors.ground.with_alpha(f64::from(colors.ground.a) * smooth(part));
        for (a, b, from, to) in [(0., 0.22, 0., 1.), (0.22, 0.78, 1., 1.), (0.78, 1., 1., 0.)] {
            let corners =
                [pen.at(size.x * a, 0.), pen.at(size.x * b, 0.), pen.at(size.x * b, high), pen.at(size.x * a, high)];
            let tints = [ground(from), ground(to), ground(to), ground(from)];
            pen.canvas().draw_primitive(&corners, &tints, &[], None);
        }
        let place = |angle: f64| {
            (angle.abs() < SEEN).then(|| (middle * (1. + (angle / SEEN) as f32), smooth((SEEN - angle.abs()) / 22.)))
        };
        for i in 0..24 {
            let Some((x, seen)) = place(turned(f64::from(i) * 15. - turn.to_degrees())) else { continue };
            if i % 6 == 0 {
                let name = TABLE.words.north.get(i as usize / 6).map_or("", String::as_str);
                let color = if i == 0 { colors.bad } else { colors.text };
                pen.text((TITLE, name), [x, high * 0.5], 21., color.with_alpha(seen), Side::Center, 0.);
            } else {
                let long = if i % 3 == 0 { 13. } else { 8. };
                pen.plate([x - 1., (high - long) * 0.5, 2., long], 1., colors.soft.with_alpha(seen * 0.7));
            }
        }
        for mark in &self.marks {
            let way = Place::between(mark.was, mark.at, pen.frame.weight).on_map() - me.on_map();
            let angle = turned((real::atan2(way.x.into(), (-way.y).into()) - turn).to_degrees());
            // What is outside waits at the side where one has to turn.
            let (x, seen) = place(angle.clamp(-SEEN + 7., SEEN - 7.)).unwrap_or((middle, 1.));
            let (icon, color) = mark.look();
            let size = if angle.abs() < SEEN - 7. { 22. } else { 16. };
            pen.sign(icon, [x, high], size + 6., colors.edge.with_alpha(seen));
            pen.sign(icon, [x, high], size, color.with_alpha(seen.max(0.55)));
        }
        let (tip, half) = (pen.at(middle, 5.), 5. * pen.unit);
        let arrow = [tip, tip + Vec2::new(-half, -half * 1.6), tip + Vec2::new(half, -half * 1.6)];
        pen.shape(&arrow, colors.gold);
    }

    fn draw_map(&self, pen: &mut Pen) {
        let Some(me) = self.me else { return };
        let colors = &TABLE.colors;
        let radius = MAP * 0.5;
        let middle = pen.at(radius, radius);
        let inner = (radius - 5.) * pen.unit;
        let (edge, unit) = (radius * pen.unit, pen.unit);
        pen.canvas().draw_circle(middle, edge, colors.ground, true, -1., true);
        let turn = heading(pen.frame.eye.as_ref());
        let (sin, cos) = (real::sin(turn), real::cos(turn));
        let scale = f64::from(inner) / f64::from(self.range.max(1.));
        let place = |at: Vec2| {
            let (x, y) = (f64::from(at.x - me.on_map().x) * scale, f64::from(at.y - me.on_map().y) * scale);
            Vec2::new((x * cos + y * sin) as f32, (y * cos - x * sin) as f32)
        };
        for shape in &self.chart.grounds {
            let shape = cut(shape.iter().map(|corner| place(*corner)).collect(), inner);
            if shape.len() > 2 {
                let shape: Vec<Vec2> = shape.into_iter().map(|corner| corner + middle).collect();
                pen.canvas().draw_colored_polygon(&shape, colors.land, &[], None);
            }
        }
        let line = |pen: &mut Pen, from: Vec2, to: Vec2, wide: f32, color: Color| {
            if let Some([from, to]) = cut_line(place(from), place(to), inner) {
                pen.line(from + middle, to + middle, wide, color);
            }
        };
        let wide = (self.chart.wide * scale as f32 / pen.unit).clamp(2.5, 24.);
        self.chart.way.windows(2).for_each(|ends| line(pen, ends[0], ends[1], wide, colors.way));
        for turn in &self.chart.way {
            let (at, half) = (place(*turn), wide * 0.5 * unit);
            if at.length() + f64::from(half) < f64::from(inner) {
                pen.canvas().draw_circle(at + middle, half, colors.way, true, -1., true);
            }
        }
        self.chart.walls.iter().for_each(|[from, to]| line(pen, *from, *to, 1.6, colors.wall));

        pen.canvas().draw_arc(middle, edge - 1.5, 0., TAU, 64, colors.wall, 2.5, true);
        let rim = |angle: f64| middle + Vec2::from_angle(angle) * f64::from(inner);
        // North.
        let north = rim(-turn - PI * 0.5);
        pen.canvas().draw_circle(north, 9.5 * unit, Color::hex(0x141a28ff), true, -1., true);
        let name = TABLE.words.north.first().map_or("", String::as_str);
        let from = std::mem::replace(&mut pen.from, north);
        pen.text((TITLE, name), [0., 0.], 14., colors.text, Side::Center, 0.);
        for mark in &self.marks {
            let at = place(Place::between(mark.was, mark.at, pen.frame.weight).on_map());
            let far = at.length() > f64::from(inner);
            // A foe far away is nobody's business. A goal is shown at the edge.
            if far && !mark.pointed {
                continue;
            }
            pen.from = middle + if far { at.normalized() * f64::from(inner) } else { at };
            let (icon, color) = mark.look();
            pen.sign(icon, [0., 0.], 24., colors.edge);
            pen.sign(icon, [0., 0.], 18., color);
        }
        pen.from = from;
        // The player, who looks up.
        let (side, dark) = (pen.unit, colors.edge);
        let arrow = |large: f32| {
            [[0., -9.], [6.5, 7.], [0., 3.5], [-6.5, 7.]]
                .map(|[x, y]: [f32; 2]| middle + Vec2::new(x * large, y * large) * f64::from(side))
        };
        pen.shape(&arrow(1.45), dark);
        pen.shape(&arrow(1.), colors.gold);
    }

    /// The red edge of the window, and arcs that show from where harm came.
    fn draw_harms(&self, pen: &mut Pen) {
        let window = pen.frame.size;
        let colors = &TABLE.colors;
        let left = |harm: &Harm| smooth(1. - harm.age / HURTS);
        let edge = |harm: &Harm| smooth(1. - harm.age / REDDENS) * (0.22 + harm.strength * 0.38);
        let strong = self.harms.iter().map(edge).fold(0., f64::max);
        if strong > 0. {
            let (red, none) = (colors.bad.with_alpha(strong), colors.bad.with_alpha(0.));
            let deep = window.y * 0.1;
            let (o, i) =
                (Rect2::new(Vec2::ZERO, window), Rect2::new(Vec2::splat(deep), window - Vec2::splat(deep * 2.)));
            let corners = |rect: Rect2| {
                let (a, b) = (rect.position, rect.position + rect.size);
                [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)]
            };
            let (outer, inner) = (corners(o), corners(i));
            for k in 0..4 {
                let next = (k + 1) % 4;
                let shape = [outer[k], outer[next], inner[next], inner[k]];
                pen.canvas().draw_primitive(&shape, &[red, red, none, none], &[], None);
            }
        }
        for harm in &self.harms {
            let Some(angle) = harm.from.and_then(|from| self.side_of(pen.frame, from)) else { continue };
            let (seen, middle) = (left(harm), window * 0.5);
            let radius = f64::from((112. + 10. * (1. - seen as f32)) * pen.unit);
            let thick = f64::from((7. + 8. * harm.strength as f32) * pen.unit);
            const PARTS: usize = 14;
            // Thick in its middle, and pointed at both ends.
            let at = |i: usize, out: f64| {
                let part = i as f64 / PARTS as f64 * 2. - 1.;
                middle + Vec2::from_angle(angle + part * 0.5) * (radius + out * thick * (1. - part * part))
            };
            for (grown, color) in [(1.5, colors.edge.with_alpha(seen * 0.6)), (1., colors.bad.with_alpha(seen))] {
                for i in 0..PARTS {
                    let shape = [at(i, 0.), at(i, grown), at(i + 1, grown), at(i + 1, 0.)];
                    pen.canvas().draw_colored_polygon(&shape, color, &[], None);
                }
            }
        }
    }

    /// The angle on the window at which a place lies, seen from its middle.
    fn side_of(&self, frame: &Frame, place: Place) -> Option<f64> {
        let way = match (place, &frame.eye) {
            (Place::Space(at), Some(eye)) => {
                let way = eye.place.basis.inverse() * (at - eye.place.origin);
                // Ahead is up, and behind is down.
                Vec2::new(way.x, way.z)
            }
            (Place::Flat(_), _) => place.on_map() - self.me?.on_map(),
            _ => return None,
        };
        (way.length() > 0.001).then(|| real::atan2(way.y.into(), way.x.into()))
    }

    fn draw_signs(&self, pen: &mut Pen) {
        for sign in &self.signs {
            let at = Place::between(sign.was, sign.at, pen.frame.weight).spot();
            let size = 40. * pen.unit * (0.6 + 0.4 * smooth(sign.seen) as f32);
            pen.canvas().group(Color::WHITE.with_alpha(smooth(sign.seen)), None);
            Prompts::new(size).sign(pen.frame, at, &sign.action, &sign.text);
            pen.canvas().end_group();
        }
    }

    fn draw_marks(&self, pen: &mut Pen) {
        let (window, unit, colors) = (pen.frame.size, pen.unit, &TABLE.colors);
        for mark in self.marks.iter().filter(|mark| mark.pointed) {
            let at = Place::between(mark.was, mark.at, pen.frame.weight);
            let half = window * 0.5 - Vec2::splat(52. * pen.unit);
            let seen = pen.frame.at(at.spot());
            let inside = seen.filter(|seen| {
                let way = *seen - window * 0.5;
                way.x.abs() < half.x && way.y.abs() < half.y
            });
            let (spot, angle) = match (inside, self.angle_to(pen.frame, at, seen)) {
                (Some(spot), _) => (spot, None),
                (None, angle) => {
                    // On an ellipse, so that it does not hide in a corner behind something else.
                    let way = Vec2::from_angle(angle);
                    (window * 0.5 + Vec2::new(way.x * half.x, way.y * half.y), Some(angle))
                }
            };
            let (icon, color) = mark.look();
            pen.from = spot;
            if let Some(angle) = angle {
                let tip = |turn: f64, far: f32| spot + Vec2::from_angle(angle + turn) * f64::from(far * pen.unit);
                let arrow = [tip(0., 33.), tip(0.42, 23.), tip(-0.42, 23.)];
                pen.shape(&arrow, color);
            }
            pen.canvas().draw_circle(spot, 20. * unit, colors.ground, true, -1., true);
            pen.canvas().draw_arc(spot, 20. * unit, 0., TAU, 40, color, 2. * unit, true);
            pen.sign(icon, [0., 0.], 24., color);
            let metres = match (at, &pen.frame.eye, self.me) {
                (Place::Space(at), Some(eye), None) => Some((at - eye.place.origin).length()),
                (at, _, Some(me)) => Some(apart(at, me)),
                _ => None,
            };
            let mut text = mark.text.clone();
            if let Some(metres) = metres.filter(|_| angle.is_none()) {
                let gap = if text.is_empty() { "" } else { "  " };
                text += &format!("{gap}{metres:.0} {}", TABLE.words.metres);
            }
            if angle.is_none() && !text.is_empty() {
                let wide = pen.wide(TEXT, &text, 14.) + 16.;
                pen.plate([-wide * 0.5, 24., wide, 21.], 10., colors.ground);
                pen.text((TEXT, &text), [0., 34.5], 14., colors.text, Side::Center, 0.);
            }
        }
    }

    /// Where on the window something lies that is outside of it.
    fn angle_to(&self, frame: &Frame, place: Place, seen: Option<Vec2>) -> f64 {
        let way = match (seen, place, &frame.eye) {
            (Some(seen), ..) => seen - frame.size * 0.5,
            (None, Place::Space(at), Some(eye)) => {
                // Behind the eye: at the side to which it is nearer to turn. Straight below stand words and keys.
                let way = eye.place.basis.inverse() * (at - eye.place.origin);
                Vec2::new(way.x, way.z.abs().min(way.x.abs() * 0.5))
            }
            _ => Vec2::new(0., 1.),
        };
        real::atan2(way.y.into(), way.x.into())
    }

    fn draw_cross(&self, pen: &mut Pen) {
        let cross = &self.cross;
        if cross.seen <= 0. && cross.hit <= 0. {
            return;
        }
        let colors = &TABLE.colors;
        let (middle, unit) = (pen.frame.size * 0.5, pen.unit);
        let gap = match &pen.frame.eye {
            Some(Eye { lens, .. }) if lens.ortho.is_none() => {
                let half = real::tan(f64::from(lens.fov).to_radians() * 0.5);
                (real::tan(cross.shown.min(60.).to_radians()) / half * f64::from(middle.y)) as f32
            }
            _ => cross.shown as f32 * 8. * unit,
        };
        pen.canvas().group(Color::WHITE.with_alpha(smooth(cross.seen)), None);
        let color = if cross.on { colors.bad } else { colors.text };
        for (grown, tint) in [(1.6, colors.edge.with_alpha(0.55)), (0., color)] {
            for turn in 0..4 {
                let way = Vec2::from_angle(f64::from(turn) * PI * 0.5);
                let from = f64::from(gap + 5. * unit - grown * unit);
                let to = f64::from(gap + 14. * unit + grown * unit);
                pen.line(middle + way * from, middle + way * to, 2.2 + grown * 2., tint);
            }
            pen.canvas().draw_circle(middle, (1.7 + grown) * unit, tint, true, -1., true);
        }
        if let Some(loads) = cross.loads {
            let radius = 30. * unit;
            let start = -PI * 0.5;
            pen.canvas().draw_arc(middle, radius, 0., TAU, 48, colors.ground, 6. * unit, true);
            let end = start + TAU * loads.clamp(0.001, 1.);
            pen.canvas().draw_arc(middle, radius, start, end, 48, colors.text, 3.4 * unit, true);
        }
        pen.canvas().end_group();
        if cross.hit > 0. {
            let tint = if cross.down { colors.bad } else { colors.text };
            let seen = smooth(cross.hit * 1.8);
            // It springs open, and a last one is larger.
            let out = f64::from(unit) * (1. + (1. - cross.hit) * 0.5) * if cross.down { 1.35 } else { 1. };
            for (grown, tint) in [(1.6, colors.edge.with_alpha(seen * 0.7)), (0., tint.with_alpha(seen))] {
                for turn in 0..4 {
                    let way = Vec2::from_angle((f64::from(turn) + 0.5) * PI * 0.5);
                    pen.line(
                        middle + way * (9. - grown) * out,
                        middle + way * (20. + grown) * out,
                        2.8 + grown as f32 * 2.,
                        tint,
                    );
                }
            }
        }
    }

    fn draw_messages(&self, pen: &mut Pen, below: f32) {
        let colors = &TABLE.colors;
        let mut y = below;
        for message in self.messages.iter().take(TABLE.most) {
            let (comes, goes) = (smooth(message.age / 0.2), smooth((TABLE.stays - message.age) / 0.28));
            let left = if message.icon.is_empty() { 16. } else { 44. };
            let wide = left + pen.wide(TEXT, &message.text, 18.) + 18.;
            let away = (1. - comes) as f32 * 60.;
            let x = pen.frame.size.x / pen.unit - TABLE.margin - wide + away;
            pen.from = Vec2::new(x, y) * f64::from(pen.unit);
            pen.canvas().group(Color::WHITE.with_alpha(comes * goes), None);
            pen.plate([0., 0., wide, 38.], 12., colors.ground);
            pen.icon(&message.icon, 24., 19., 24. * jump(message.age / 0.35) as f32, message.color);
            pen.text((TEXT, &message.text), [left, 19.], 18., colors.text, Side::Left, 0.);
            pen.canvas().end_group();
            y += 46. * goes as f32;
        }
    }

    fn draw_line(&self, pen: &mut Pen, above: f32, room: f32) {
        let Some(line) = self.said.front() else { return };
        let colors = &TABLE.colors;
        const SIZE: f32 = 21.;
        let room = (room - 40.).min(620.);
        let who = if line.who.is_empty() { String::new() } else { format!("{}: ", line.who) };
        // The name stands before the first line.
        let (mut lines, mut left) = (vec![String::new()], pen.wide(TITLE, &who, SIZE));
        let named = left;
        for word in line.text.split_whitespace() {
            let last = lines.last_mut().expect("there is always one");
            let longer = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
            if left + pen.wide(TEXT, &longer, SIZE) > room && !last.is_empty() {
                lines.push(word.into());
                left = 0.;
            } else {
                *last = longer;
            }
        }
        let before = |i: usize| if i == 0 { named } else { 0. };
        let widths: Vec<f32> =
            lines.iter().enumerate().map(|(i, line)| before(i) + pen.wide(TEXT, line, SIZE)).collect();
        let wide = widths.iter().copied().fold(0., f32::max) + 36.;
        let high = lines.len() as f32 * 28. + 16.;
        let seen = smooth(line.age / 0.15).min(smooth((line.seconds - line.age) / 0.15));
        let window = pen.frame.size / f64::from(pen.unit);
        pen.from = Vec2::new((window.x - wide) * 0.5, window.y - above - high) * f64::from(pen.unit);
        pen.canvas().group(Color::WHITE.with_alpha(seen), None);
        pen.plate([0., 0., wide, high], 12., colors.ground);
        for (i, line) in lines.iter().enumerate() {
            let (x, y) = ((wide - widths[i]) * 0.5, 22. + i as f32 * 28.);
            if i == 0 {
                pen.text((TITLE, &who), [x, y], SIZE, colors.gold, Side::Left, 0.);
            }
            pen.text((TEXT, line), [x + before(i), y], SIZE, colors.text, Side::Left, 0.);
        }
        pen.canvas().end_group();
    }

    fn draw_start(&self, pen: &mut Pen) {
        let Some(part) = self.parts.iter().find(|part| part.kind == Kind::Starts && part.seen >= 1.) else { return };
        let left = part.shown;
        let (text, large, seen) = if left > 0. {
            // Each number falls into its place and fades before the next one.
            let gone = left.ceil() - left;
            (format!("{:.0}", left.ceil()), 1. + (1. - smooth(gone / 0.22)) * 0.7, 1. - smooth((gone - 0.7) / 0.3))
        } else {
            (TABLE.words.go.clone(), 0.9 + jump(-left / 0.3) * 0.2, 1. - smooth((-left - 0.6) / 0.35))
        };
        pen.from = pen.frame.size * 0.5;
        pen.canvas().group(Color::WHITE.with_alpha(seen), None);
        let color = if left > 0. { TABLE.colors.text } else { TABLE.colors.good };
        pen.text((TITLE, &text), [0., -90.], 130. * large as f32, color, Side::Center, 5.);
        pen.canvas().end_group();
    }
}

impl Mark {
    fn look(&self) -> (&str, Color) {
        let known = TABLE.looks.get(&self.name);
        let color = self.color.or(known.map(|look| look.color)).unwrap_or(TABLE.colors.text);
        (known.map_or(self.name.as_str(), |look| look.icon.as_str()), color)
    }
}

const CORNERS: [[Anchor; 3]; 3] = [
    [Anchor::TopLeft, Anchor::Top, Anchor::TopRight],
    [Anchor::Left, Anchor::Center, Anchor::Right],
    [Anchor::BottomLeft, Anchor::Bottom, Anchor::BottomRight],
];
const HINT: Prompts = Prompts::new(40.);

/// The dark ground, what was lost, and what is there.
fn draw_bar(pen: &mut Pen, [x, y, wide, high]: [f32; 4], part: &Part, color: Color) {
    let colors = &TABLE.colors;
    // It shakes a little when it gets less.
    let x = x + if part.now < part.trail { (real::sin(part.jump * 24.) * part.jump * 3.) as f32 } else { 0. };
    let ground = colors.ground.with_alpha((f64::from(colors.ground.a) * 1.25).min(1.));
    pen.plate([x, y, wide, high], high * 0.5, ground);
    let (x, y, wide, high) = (x + 3., y + 3., wide - 6., high - 6.);
    let long = |share: f64| if share <= 0. { 0. } else { (wide * share as f32).max(high) };
    pen.plate([x, y, long(part.trail), high], high * 0.5, colors.trail);
    pen.plate([x, y, long(part.shown), high], high * 0.5, mix(color, Color::WHITE, part.jump * 0.35));
    let light = long(part.shown) - high * 0.6;
    pen.plate([x + high * 0.3, y + high * 0.16, light, high * 0.26], high, Color::WHITE.with_alpha(0.28));
}

/// Which way the eye looks, from north to the east, in radians.
fn heading(eye: Option<&Eye>) -> f64 {
    let Some(eye) = eye else { return 0. };
    let ahead = -eye.place.basis.z();
    // From straight above, up on the window is what counts.
    let ahead = if ahead.x.abs() + ahead.z.abs() < 0.05 { eye.place.basis.y() } else { ahead };
    real::atan2(ahead.x.into(), (-ahead.z).into())
}
/// From -180 to 180.
fn turned(degrees: f64) -> f64 {
    (degrees + 180.).rem_euclid(360.) - 180.
}
fn apart(a: Place, b: Place) -> f64 {
    match (a, b) {
        (Place::Space(a), Place::Space(b)) => (a - b).length(),
        (a, b) => (a.on_map() - b.on_map()).length(),
    }
}

/// What of a shape without inner corners lies in a circle around zero.
fn cut(mut shape: Vec<Vec2>, radius: f32) -> Vec<Vec2> {
    let radius = f64::from(radius);
    if shape.iter().all(|corner| corner.length() <= radius) {
        return shape;
    }
    for i in 0..ROUND {
        let away = Vec2::from_angle(i as f64 / ROUND as f64 * TAU);
        let out = |at: Vec2| at.dot(away) - radius;
        if shape.iter().all(|corner| out(*corner) <= 0.) {
            continue;
        }
        let mut left = Vec::with_capacity(shape.len() + 1);
        for k in 0..shape.len() {
            let (a, b) = (shape[k], shape[(k + 1) % shape.len()]);
            if out(a) <= 0. {
                left.push(a);
            }
            if (out(a) <= 0.) != (out(b) <= 0.) {
                left.push(a.lerp(b, out(a) / (out(a) - out(b))));
            }
        }
        shape = left;
    }
    shape
}
/// The same for a line.
fn cut_line(from: Vec2, to: Vec2, radius: f32) -> Option<[Vec2; 2]> {
    let (way, radius) = (to - from, f64::from(radius));
    let (a, b, c) = (way.length_squared(), from.dot(way), from.length_squared() - radius * radius);
    let under = b * b - a * c;
    if a <= 0. || under <= 0. {
        return None;
    }
    let root = real::sqrt(under);
    let (start, end) = (((-b - root) / a).max(0.), ((-b + root) / a).min(1.));
    (start < end).then(|| [from + way * start, from + way * end])
}

fn mix(from: Color, to: Color, part: f64) -> Color {
    let part = part.clamp(0., 1.) as f32;
    let between = |a: f32, b: f32| a + (b - a) * part;
    Color::new(between(from.r, to.r), between(from.g, to.g), between(from.b, to.b), between(from.a, to.a))
}
/// From 0 past 1 and back.
fn jump(part: f64) -> f64 {
    let left = part.clamp(0., 1.) - 1.;
    1. + left * left * (2.9 * left + 1.9)
}
fn counted(part: &Part) -> String {
    let now = format!("{:.0}", part.now);
    let all = part.of.map_or(now.clone(), |of| format!("{now} / {of:.0}"));
    if part.text.is_empty() { all } else { format!("{all} {}", part.text) }
}
/// The place in a race, and of how many.
fn placed(part: &Part) -> (String, String) {
    let places = &TABLE.words.places;
    let name = places.get((part.now as usize).saturating_sub(1)).or(places.last()).map_or("{n}", String::as_str);
    (name.replace("{n}", &format!("{:.0}", part.now)), format!("/ {:.0}", part.of.unwrap_or(1.)))
}
/// With a small gap after each three digits.
fn thousands(points: f64) -> String {
    let digits = format!("{:.0}", points.abs().round());
    let mut out = String::from(if points < 0. { "-" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{2009}');
        }
        out.push(digit);
    }
    out
}
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}
