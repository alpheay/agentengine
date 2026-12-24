//! The board as entities, and what is drawn over them.
use crate::data::{DATA, Ground, Target};
use crate::rules::{Act, Battle, Cell, Event, Side};
use crate::show::{Tone, middle};
use crate::state::{Intent, Page, State};
use agentengine_game::canvas::Align;
use agentengine_game::fonts;
use agentengine_game::prelude::*;

pub const YOURS: Color = Color::hex(0x4fb3ffff);
pub const THEIRS: Color = Color::hex(0xff6a5cff);
pub const GOLD: Color = Color::hex(0xf5c052ff);
pub const GREEN: Color = Color::hex(0x7fd68bff);

/// Where the camera stands so that the board fits between the bars, whatever the size of the interface: its
/// middle, and how much it sees from top to bottom.
pub fn view(state: &State) -> (Vec2, f64) {
    let battle = &state.battle;
    let size = f64::from(state.taste.size);
    let (wide, high) = (1280. / size, 720. / size);
    // What is kept free above, below, on the left and on the right.
    let title = state.page == Page::Title;
    let (top, bottom, left, right) = if title { (20., 20., 470., 16.) } else { (58., 196., 226., 226.) };
    let cell = ((high - top - bottom) / (f64::from(battle.height) + 0.35))
        .min((wide - left - right) / (f64::from(battle.width) + 0.2));
    let middle = Vec2::new((battle.width - 1) as f32 * 0.5, (battle.height - 1) as f32 * 0.5);
    let away = Vec2::new(((right - left) * 0.5 / cell) as f32, ((top - bottom) * 0.5 / cell) as f32);
    (middle + away, high / cell)
}

fn prop(ground: Ground) -> Option<&'static str> {
    Some(match ground {
        Ground::Plain => return None,
        Ground::Water => "water",
        Ground::Rock => "rock",
        Ground::Wall => "wall",
        Ground::Fire => "fire",
        Ground::Thicket => "thicket",
    })
}

/// A new world for the battle of this state.
pub fn build(state: &State, start: &Start) -> Result<World> {
    let mut world = start.world();
    start.spawn(&mut world, "camera", "camera", ())?;
    let battle = &state.battle;
    let colors = DATA.board(battle.board).colors.map(|color| color.to_value());
    for cell in battle.cells() {
        let name = cell.name();
        let shade = (cell.x + cell.y).rem_euclid(2) as usize;
        let changes = json!({
            "at": middle(cell).to_array(),
            "shape2": {"fill": colors[shade]},
            "parts": {"lip": {"shape2": {"fill": colors[2]}}},
        });
        start.spawn(&mut world, "tile", &format!("tile {name}"), changes)?;
        start.spawn(&mut world, "mark", &format!("mark {name}"), middle(cell))?;
    }
    for (index, piece) in battle.pieces.iter().enumerate() {
        let (fill, edge) = match piece.side {
            Side::You => ("#3f9be6", "#1c4f80"),
            Side::They => ("#e35a4c", "#7d241c"),
        };
        let changes = json!({
            "at": middle(piece.at).to_array(),
            "parts": {"body": {"shape2": {"fill": fill, "edge": edge}}, "hat": {"shape2": {"fill": fill, "edge": edge}}},
        });
        start.spawn(&mut world, &DATA.kind(&piece.kind).art, &figure(battle, index), changes)?;
    }
    Ok(world)
}

/// `you 1`, `they 2`.
fn figure(battle: &Battle, piece: usize) -> String {
    let side = battle.pieces[piece].side;
    let before = battle.pieces[..piece].iter().filter(|other| other.side == side).count();
    format!("{} {}", if side == Side::You { "you" } else { "they" }, before + 1)
}

/// Give every entity the look that fits to the state.
pub fn dress(state: &mut State, step: &mut Step<crate::state::Command>) {
    let (center, height) = view(state);
    let marks = marks(state);
    let State { world, battle, show, .. } = state;
    world.each::<(&mut Camera2, &mut Transform2)>(|_, (camera, place)| {
        (camera.height, place.position) = (height as f32, center);
    });
    for (cell, mark) in battle.cells().zip(marks) {
        let name = cell.name();
        if let Some(shape) = world.find(&format!("mark {name}")).and_then(|entity| world.get_mut::<Shape2>(entity)) {
            shape.fill = mark.fill;
            shape.edge = mark.edge;
        }
        // What stands on the ground comes and goes with it.
        let wanted = prop(show.grounds[battle.index(cell)]);
        let prop = format!("ground {name}");
        let there = world.find(&prop);
        let is = there.and_then(|entity| world.get::<Prop>(entity)).map(|prop| prop.kind.clone());
        if is.as_deref() != wanted {
            if let Some(entity) = there {
                world.despawn(entity);
            }
            if let Some(kind) = wanted {
                let changes = json!({"at": middle(cell).to_array(), "prop": {"kind": kind}});
                step.spawn(world, kind, &prop, changes);
            }
        }
    }
    let chosen = state.aim.piece;
    for (index, figure_now) in show.figures.iter().enumerate() {
        let Some(entity) = world.find(&figure(battle, index)) else { continue };
        let kind = DATA.kind(&battle.pieces[index].kind);
        let gone = 1. - figure_now.faint;
        // Breathing, a little different for each.
        let breath = 1. + 0.018 * ((step.time * 2.6 + index as f64 * 1.7).sin() as f32);
        let up = if chosen == Some(index) { 0.05 * (step.time * 5.).sin().abs() as f32 } else { 0. };
        if let Some(place) = world.get_mut::<Transform2>(entity) {
            place.position = figure_now.at + Vec2::new(0., up - 0.05);
            let side = if figure_now.left { -1. } else { 1. };
            place.scale = Vec2::new(side * gone * kind.size, gone * kind.size * breath);
        }
    }
}

/// Which prefab stands on a cell.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Prop {
    pub kind: String,
}

#[derive(Clone, Copy)]
struct Mark {
    fill: Color,
    edge: Color,
}

/// The colour of each cell: where somebody can go, and what a card can do.
fn marks(state: &State) -> Vec<Mark> {
    let battle = &state.battle;
    let clear = Color::hex(0xffffff00);
    let mut marks = vec![Mark { fill: clear, edge: clear }; battle.tiles.len()];
    if !state.ready() || state.over.is_some() || state.show.turn == Side::They {
        return marks;
    }
    let mut paint = |cells: &[Cell], color: Color, strong: bool| {
        for cell in cells {
            let mark = &mut marks[battle.index(*cell)];
            mark.fill = color.with_alpha(if strong { 0.42 } else { 0.16 });
            mark.edge = color.with_alpha(if strong { 0.95 } else { 0. });
        }
    };
    let under = state.aim.at.and_then(|at| battle.who(at));
    let card = state.aim.card.or(state.aim.near).and_then(|card| battle.you.hand.get(card));
    if let Some(card) = card {
        let card = DATA.card(card);
        let color = match card.target {
            Target::Enemy => THEIRS,
            Target::Friend => GREEN,
            Target::Walk => YOURS,
            _ => GOLD,
        };
        // As far as the chosen one gets, faintly.
        if let Some(piece) = state.aim.piece.map(|piece| &battle.pieces[piece]).filter(|piece| piece.alive())
            && card.target == Target::Enemy
        {
            let reach = if card.reach > 0 { card.reach } else { DATA.kind(&piece.kind).reach };
            let near = |cell: &Cell| cell.far(piece.at) <= reach && *cell != piece.at && battle.sees(piece.at, *cell);
            paint(&battle.cells().filter(near).collect::<Vec<_>>(), color, false);
        }
        for (piece, _) in battle.side(Side::You) {
            if card.target != Target::Walk || state.aim.piece == Some(piece) {
                paint(&battle.targets(&DATA, card, piece), color, true);
            }
        }
    } else if let Some(enemy) = under.filter(|piece| battle.pieces[*piece].side == Side::They) {
        // Where it can get in one turn, and whom it can hit from there.
        let kind = DATA.kind(&battle.pieces[enemy].kind);
        let mut from = battle.reachable(enemy, kind.speed);
        from.push(battle.pieces[enemy].at);
        let hit = |cell: &Cell| from.iter().any(|from| from.far(*cell) <= kind.reach && battle.sees(*from, *cell));
        paint(&battle.cells().filter(hit).collect::<Vec<_>>(), THEIRS, false);
        let whom: Vec<Cell> = battle.side(Side::You).map(|(_, own)| own.at).filter(hit).collect();
        paint(&whom, THEIRS, true);
    } else {
        let looked = under.filter(|piece| state.aim.piece != Some(*piece));
        for (piece, strong) in [(state.aim.piece, true), (looked, false)] {
            let Some(piece) = piece.filter(|piece| battle.pieces[*piece].alive()) else { continue };
            if !battle.pieces[piece].moved && battle.energy >= DATA.rules.move_cost {
                paint(&battle.reachable(piece, DATA.kind(&battle.pieces[piece].kind).speed), YOURS, strong);
            }
        }
    }
    if let Some(piece) = state.aim.piece.filter(|piece| battle.pieces[*piece].alive()) {
        marks[battle.index(battle.pieces[piece].at)] = Mark { fill: GOLD.with_alpha(0.3), edge: GOLD };
    }
    marks
}

/// What would happen on the cell under the pointer, on a copy.
pub fn foresee(state: &State) -> Option<(Act, Battle, Vec<Event>)> {
    if !state.ready() || state.over.is_some() || !state.show.idle() {
        return None;
    }
    let Intent::Act(act) = state.intent(state.aim.at?) else { return None };
    let mut after = state.battle.clone();
    let events = after.act(&DATA, &act).ok()?;
    Some((act, after, events))
}

pub fn draw(state: &State, frame: &mut Frame) {
    let battle = &state.battle;
    let seen = foresee(state);
    let pulse = 0.55 + 0.45 * (frame.time * 6.).sin();
    let mut over = frame.over();
    if let Some((act, after, events)) = &seen {
        match act {
            Act::Walk { .. } | Act::Play { .. } => {
                for event in events {
                    match event {
                        Event::Walked { way, .. } => {
                            for pair in way.windows(2) {
                                over.line(middle(pair[0]), middle(pair[1]), 0.06, Color::hex(0xe8f4ffff));
                            }
                            over.ring(middle(way[way.len() - 1]), 0.3, 0.05, Color::WHITE.with_alpha(0.9));
                        }
                        Event::Struck { by, target, .. } => {
                            let (from, to) = (middle(battle.pieces[*by].at), middle(battle.pieces[*target].at));
                            let way = (to - from).normalized();
                            over.line(from + way * 0.42, to - way * 0.42, 0.06, THEIRS);
                            over.ring(to, 0.44, 0.05, THEIRS);
                        }
                        Event::Pushed { piece, to, crash } => {
                            let from = middle(battle.pieces[*piece].at);
                            over.line(from, middle(*to), 0.05, GOLD);
                            over.ring(middle(*to), 0.3, 0.05, if *crash { THEIRS } else { GOLD });
                        }
                        _ => {}
                    }
                }
            }
            Act::End => {}
        }
        let _ = after;
    }
    for (index, figure) in state.show.figures.iter().enumerate() {
        if figure.faint > 0. {
            continue;
        }
        let kind = DATA.kind(&battle.pieces[index].kind);
        let most = kind.health.max(figure.health).max(1);
        let at = figure.at + Vec2::new(0., 0.41);
        let (wide, high) = (0.72, 0.1);
        if figure.flash > 0. {
            over.circle(figure.at, 0.42, Color::WHITE.with_alpha(0.55 * f64::from(figure.flash)));
        }
        over.rounded(at, Vec2::new(wide + 0.05, high + 0.05), 0.06, Color::hex(0x0b1014d8));
        let part = |health: i32| wide * health.max(0) as f32 / most as f32;
        let mut bar = |from: i32, to: i32, color: Color| {
            let (a, b) = (part(from), part(to));
            if b > a {
                let middle = at + Vec2::new((a + b - wide) * 0.5, 0.);
                over.rounded(middle, Vec2::new(b - a, high), 0.03, color);
            }
        };
        let color = if battle.pieces[index].side == Side::You { YOURS } else { THEIRS };
        let next = seen.as_ref().map_or(figure.health, |(_, after, _)| after.pieces[index].health.max(0));
        bar(0, figure.health.min(next), color);
        bar(next, figure.health, Color::WHITE.with_alpha(pulse));
        bar(figure.health, next, GREEN.with_alpha(pulse));
        for i in 1..most {
            let x = at.x - wide * 0.5 + part(i);
            over.line(Vec2::new(x, at.y - 0.05), Vec2::new(x, at.y + 0.05), 0.012, Color::hex(0x0b1014aa));
        }
        let shield = seen.as_ref().map_or(figure.shield, |(_, after, _)| after.pieces[index].shield);
        if shield > 0 || figure.shield > 0 {
            let alpha = if shield == figure.shield { 1. } else { pulse };
            let at = figure.at + Vec2::new(0.34, -0.28);
            over.circle(at, 0.15, Color::hex(0x0b1014ff));
            over.circle(at, 0.125, Color::hex(0xbfe3ffff).with_alpha(alpha));
            over.text(&shield.to_string(), at, 0.2, Color::hex(0x10202cff));
        }
        if seen.is_some() && next < figure.health {
            let text = if next == 0 { "falls".into() } else { format!("-{}", figure.health - next) };
            over.text(&text, figure.at + Vec2::new(0., 0.66), 0.26, Color::WHITE);
        }
    }
    if let Some(bolt) = &state.show.bolt {
        let at = |part: f32| {
            let arc = Vec2::new(0., 0.5 * (1. - (2. * part - 1.) * (2. * part - 1.)));
            bolt.from.lerp(bolt.to, f64::from(part)) + arc
        };
        over.line(at((bolt.part - 0.18).max(0.)), at(bolt.part), 0.07, Color::hex(0xfff1c9ff));
        over.circle(at(bolt.part), 0.08, Color::WHITE);
    }
    for float in &state.show.floats {
        let color = match float.tone {
            Tone::Bad => Color::hex(0xff9d90ff),
            Tone::Good => Color::hex(0xb6f5bfff),
            Tone::Shield => Color::hex(0xcfeaffff),
            Tone::Plain => Color::WHITE,
        };
        let alpha = f64::from((2.4 - 2.2 * float.age).clamp(0., 1.));
        let at = float.at + Vec2::new(0., 0.5 * float.age.sqrt());
        over.text(&float.text, at + Vec2::new(0.015, -0.02), 0.32, Color::BLACK.with_alpha(0.7 * alpha));
        over.text(&float.text, at, 0.32, color.with_alpha(alpha));
    }
    if state.page == Page::Battle
        && let Some((side, age)) = state.show.banner
    {
        let alpha = f64::from((age * 8.).min(1.) * ((1.3 - age) * 5.).clamp(0., 1.));
        let (text, color) = match side {
            Side::You => ("Your turn", YOURS),
            Side::They => ("Their turn", THEIRS),
        };
        let slide = 60. * (1. - (age * 6.).min(1.)).powi(2);
        let y = frame.size.y * 0.36;
        let band = Rect2 { position: Vec2::new(0., y), size: Vec2::new(frame.size.x, 92.) };
        frame.rect(band, Color::hex(0x0b1014ff).with_alpha(0.72 * alpha));
        let line = Rect2 { position: Vec2::new(0., y + 88.), size: Vec2::new(frame.size.x, 4.) };
        frame.rect(line, color.with_alpha(alpha));
        let at = Vec2::new(frame.size.x * 0.5 - slide, y + 18.);
        frame.write(fonts::TITLE, text, at, 50., Color::WHITE.with_alpha(alpha), Align::Center);
    }
}
