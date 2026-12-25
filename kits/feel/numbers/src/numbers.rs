//! Harm as numbers that jump off whoever is hit, and bars over heads.
use super::health::{self, Health, Hit};
use agentengine_game::canvas::Align;
use agentengine_game::prelude::*;
use agentengine_game::{Spot, fonts};
use std::collections::BTreeMap;

/// How both look. `numbers = {}` on any entity, such as the camera, changes it for the whole game, and without one it is
/// this.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Numbers {
    /// Whether harm is written at all.
    pub on: bool,
    /// Of a middling blow, in steps of a picture 900 high. Hard blows are larger.
    #[reflect(min = 6, max = 100)]
    pub size: f32,
    /// Blows of one kind that come within so many ticks add up to one number.
    pub gather: u32,
    /// How many ticks a number is seen after its last blow.
    #[reflect(min = 1)]
    pub ticks: u32,
    /// By the kind of the blow. `other` is for all without a line here, and `friend` for the team that the camera belongs
    /// to, as told in `team`.
    pub colors: BTreeMap<String, Color>,
    /// The team of the player: what it loses has the color `friend`.
    pub team: String,
    /// Whether whoever was hit gets a [`Bar`].
    pub bars: bool,
}

impl Default for Numbers {
    fn default() -> Self {
        let colors = [
            ("other", 0xfff6e0ff),
            ("friend", 0xff5d4fff),
            ("fire", 0xffa336ff),
            ("ice", 0x8fdcffff),
            ("poison", 0xa8e650ff),
            ("magic", 0xc79bffff),
            ("heal", 0x7be87bff),
        ];
        Self {
            on: true,
            size: 38.,
            gather: 16,
            ticks: 44,
            colors: colors.map(|(name, color)| (name.to_owned(), Color::hex(color))).into(),
            team: "us".into(),
            bars: true,
        }
    }
}

/// A number in the air. [`show`] makes it, adds to it and takes it away.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Number {
    pub value: f32,
    pub kind: String,
    pub to: Option<Entity>,
    /// Where it began. In a flat world `z` is 0.
    pub at: Vec3,
    /// The ticks of the first and of the last blow in it.
    pub since: u64,
    pub last: u64,
    /// From 0 for a scratch to 1 for a hard or the last blow.
    pub hard: f32,
    /// To which side it goes, from -1 to 1.
    pub side: f32,
}

/// The health of somebody over the head. Whoever is hit gets one. `bar = { on = false }` in a scene is for a player who
/// has a larger one at the edge of the picture.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bar {
    pub on: bool,
    /// Over the place of the entity, in metres.
    pub height: f32,
    /// In metres. Far away it gets smaller, but not too small to be seen.
    #[reflect(min = 0)]
    pub width: f32,
    /// Without one it is green for the team of the player and red for others.
    pub color: Option<Color>,
    /// Also when nothing is lost.
    pub always: bool,
    /// The part that follows slowly, from 0 to 1.
    #[reflect(live)]
    pub late: f32,
    /// Ticks since it has last changed.
    #[reflect(live)]
    pub calm: u32,
}

impl Default for Bar {
    fn default() -> Self {
        Self { on: true, height: 2.1, width: 0.9, color: None, always: false, late: 1., calm: 1000 }
    }
}

/// For how many ticks a bar waits before the late part follows, how much of the whole it then loses in a tick, and how
/// long it stays after the last change.
const WAITS: u32 = 24;
const FOLLOWS: f32 = 0.018;
const STAYS: u32 = 420;

fn look(world: &World) -> Numbers {
    world.first::<Numbers>().map(|(_, look)| look.clone()).unwrap_or_default()
}

/// Take in these hits. Call it in every step, also without any, because it ends numbers and moves bars.
pub fn show(world: &mut World, tick: Tick, hits: &[Hit]) {
    let look = look(world);
    let old = |own: &Number| tick.0 > own.last + u64::from(look.ticks);
    let gone: Vec<Entity> = world.all::<Number>().filter(|(_, own)| old(own)).map(|(entity, _)| entity).collect();
    for entity in gone {
        world.despawn(entity);
    }
    for hit in hits.iter().filter(|hit| hit.is_hurt()) {
        let Some(to) = hit.blow.to.filter(|to| world.contains(*to)) else { continue };
        if look.bars && !world.has::<Bar>(to) {
            world.insert(to, Bar::default());
        }
        if look.on {
            let kind = &hit.blow.kind;
            let kind = if look.colors.contains_key(kind) { kind.as_str() } else { "" };
            let health = world.get::<Health>(to).cloned().unwrap_or_default();
            let hard = if hit.is_death() { 1. } else { (hit.taken / (health.most * 0.3).max(0.01)).min(1.) };
            // The last blow has its whole force, and not only the little that was left to take.
            let force = hit.blow.harm * health.takes.get(&hit.blow.kind).unwrap_or(&1.) - health.armour;
            let value = if hit.is_death() { hit.taken.max(force) } else { hit.taken };
            add(world, tick, &look, to, (value, kind, hard));
        }
    }
    world.each::<(&mut Bar, &Health)>(|_, (bar, health)| {
        let now = health.share();
        if bar.late < now {
            bar.late = now;
        }
        bar.calm = if health.calm == 0 || health.calm == 1 { 0 } else { bar.calm.saturating_add(1) };
        if bar.calm > WAITS {
            bar.late = (bar.late - FOLLOWS.max((bar.late - now) * 0.07)).max(now);
        }
    });
}

/// Write that somebody was healed by so many points.
pub fn heal(world: &mut World, tick: Tick, to: Entity, points: f32) {
    let look = look(world);
    if look.on && points >= 0.5 && world.contains(to) {
        add(world, tick, &look, to, (points, "heal", 0.3));
    }
}

const SIDES: [f32; 4] = [-0.45, 0.75, 0.05, -1.1];

fn add(world: &mut World, tick: Tick, look: &Numbers, to: Entity, (value, kind, hard): (f32, &str, f32)) {
    let same = |own: &Number| own.to == Some(to) && own.kind == kind && tick.0 <= own.last + u64::from(look.gather);
    let known = world.all::<Number>().find(|(_, own)| same(own)).map(|(entity, _)| entity);
    if let Some(own) = known.and_then(|known| world.get_mut::<Number>(known)) {
        own.value += value;
        own.last = tick.0;
        own.hard = (own.hard + hard * 0.5).max(hard).min(1.);
        return;
    }
    // One after the other goes to another side, so that they can all be read.
    let before = world.all::<Number>().filter(|(_, own)| own.to == Some(to)).max_by_key(|(_, own)| own.since);
    let before = before.and_then(|(_, own)| SIDES.iter().position(|side| *side == own.side));
    let side = SIDES[before.map_or(tick.0 as usize, |before| before + 1) % SIDES.len()];
    let flat = world.has::<Transform2>(to);
    // Over the bar, or both could not be read.
    let up = world.get::<Bar>(to).map_or(2.1, |bar| f64::from(bar.height)) + if flat { 0. } else { 0.16 };
    let at = if flat { health::middle(world, to) } else { world.global(to).origin };
    let number = world.spawn_unnamed();
    world.insert(
        number,
        Number {
            value,
            kind: kind.into(),
            to: Some(to),
            at: at + Vec3::UP * up,
            since: tick.0,
            last: tick.0,
            hard,
            side,
        },
    );
}

/// In `draw` of the game, before its own panels: `numbers::draw(&self.world, frame);`
pub fn draw(world: &World, frame: &mut Frame) {
    let look = look(world);
    let mine = |entity: Entity| {
        world.get::<Health>(entity).is_some_and(|health| !health.team.is_empty() && health.team == look.team)
    };
    let mut bars: Vec<(f64, Entity)> = Vec::new();
    let eye = frame.eye.map(|eye| eye.place.origin);
    for (entity, _) in world.all::<Bar>() {
        bars.push((eye.map_or(0., |eye| eye.distance_to(world.global(entity).origin)), entity));
    }
    // The nearest last, on top of the others.
    bars.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    for (_, entity) in bars {
        draw_bar(world, frame, entity, mine(entity));
    }
    for (_, number) in world.all::<Number>() {
        let color = match number.kind.as_str() {
            "" if number.to.is_some_and(mine) => "friend",
            "" => "other",
            kind => kind,
        };
        draw_number(frame, &look, number, look.colors.get(color).copied().unwrap_or(Color::WHITE));
    }
}

/// So many canvas pixels is a metre there.
fn metre(frame: &Frame, at: Spot) -> Option<(Vec2, f32)> {
    let here = frame.at(at)?;
    let over = match at {
        Spot::Space(at) => frame.at(at + Vec3::UP * 0.5),
        Spot::Flat(at) => frame.at(at + Vec2::new(0., 0.5)).or_else(|| frame.at(at - Vec2::new(0., 0.5))),
    };
    Some((here, over.map_or(60., |over| (over - here).length() as f32 * 2.).max(1.)))
}

fn draw_bar(world: &World, frame: &mut Frame, entity: Entity, mine: bool) {
    let (Some(bar), Some(health)) = (world.get::<Bar>(entity), world.get::<Health>(entity)) else { return };
    let share = health.share();
    let empty = share <= 0. && bar.late <= share + 0.001;
    let whole = share >= 1. && bar.late >= 1.;
    if !bar.on || !bar.always && (whole || bar.calm > STAYS) || empty && bar.calm > WAITS {
        return;
    }
    let spot: Spot = if world.has::<Transform2>(entity) {
        let place = frame.place2(entity).position;
        (place + Vec2::new(0., bar.height)).into()
    } else {
        (frame.place(entity).origin + Vec3::UP * f64::from(bar.height)).into()
    };
    let Some((at, metre)) = metre(frame, spot) else { return };
    let fades = if bar.always { 1. } else { ((STAYS - bar.calm.min(STAYS)) as f32 / 40.).min(1.) };
    let fades = if empty { 1. - bar.calm as f32 / WAITS as f32 } else { fades };
    let wide = (metre * bar.width).clamp(44., 150.);
    let high = (wide * 0.1).clamp(6., 11.);
    // It jumps a little when it is hit.
    let jumps = (1. - bar.calm as f32 / 8.).max(0.);
    let (wide, high) = (wide * (1. + jumps * 0.08), high * (1. + jumps * 0.35));
    let corner = at - Vec2::new(wide, high) * 0.5;
    let part = |share: f32| Rect2::new(corner, Vec2::new((wide * share.clamp(0., 1.)).max(0.), high));
    let edge = (high * 0.24).max(1.5);
    let around = Vec2::new(edge, edge);
    let rounded = Rect2::new(corner - around, Vec2::new(wide, high) + around * 2.);
    let of = |color: u32, alpha: f32| Color::hex(color).with_alpha(f64::from(alpha * fades));
    frame.rounded(rounded, high * 0.45 + edge, of(0x0d1016ff, 0.82));
    if bar.late > share {
        frame.rounded(part(bar.late), high * 0.4, of(0xfff0cfff, 0.95));
    }
    let color = bar.color.unwrap_or(Color::hex(if mine { 0x6fdc6fff } else { 0xe5483dff }));
    if share > 0. {
        frame.rounded(part(share), high * 0.4, color.with_alpha(f64::from(color.a * fades)));
        let shine = Rect2::new(
            corner + Vec2::new(high * 0.3, high * 0.14),
            Vec2::new((wide * share - high * 0.6).max(0.), high * 0.26),
        );
        frame.rounded(shine, high * 0.13, of(0xffffffff, 0.32));
    }
}

fn draw_number(frame: &mut Frame, look: &Numbers, own: &Number, color: Color) {
    let spot: Spot = if frame.eye.is_some() { own.at.into() } else { Vec2::new(own.at.x, own.at.y).into() };
    // A shield or an armour can take all of it, and "0" says nothing that the hit has not shown.
    let Some((at, metre)) = metre(frame, spot).filter(|_| own.value >= 0.05) else { return };
    let age = |since: u64| (frame.tick.0.saturating_sub(since)) as f32 + frame.weight as f32;
    let (whole, last) = (age(own.since), age(own.last));
    let left = (look.ticks as f32 - last).max(0.);
    // Up out of the body in a small arc, quick at first, and larger for a moment with each blow in it.
    let way = 1. - (1. - (whole / 26.).min(1.)).powi(3);
    let near = (metre / 90.).clamp(0.75, 1.3);
    let jumps = if last < 3. { 0.6 + last / 3. * 0.75 } else { 1.35 - ((last - 3.) / 7.).min(1.) * 0.35 };
    let size = look.size * near * (0.8 + own.hard * 0.75) * jumps;
    let fades = (left / 12.).min(1.);
    let place = at + Vec2::new(own.side * 64. * way, -way * 44. - whole * 0.25) * f64::from(near);
    let text = if own.value < 1. { format!("{:.1}", own.value) } else { format!("{:.0}", own.value) };
    let text = if own.kind == "heal" { format!("+{text}") } else { text };
    let outline = (size * 0.2).max(4.) as u16;
    let wide = size * 6.;
    let from = place - Vec2::new(wide * 0.5, 0.);
    let dark = Color::hex(0x14100cff).with_alpha(f64::from(fades) * 0.92);
    let font = fonts::TITLE;
    frame.canvas.draw_string_outline(font, from, &text, Align::Center, wide, size as u16, outline, dark);
    frame.canvas.draw_string(font, from, &text, Align::Center, wide, size as u16, color.with_alpha(f64::from(fades)));
}

pub fn types(types: &mut Types) {
    types.add::<Numbers>().add::<Number>().add::<Bar>();
}
