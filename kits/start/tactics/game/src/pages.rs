//! What stands over the picture: signs over heads, the page of a battle, and how hard it is.
use super::files::{LEVELS, LOOKS};
use super::rules::{Aim, Battle, Event, Goal, Ground, LANTERN, Piece, Side, Why, add};
use super::show::{self, Room};
use super::state::{Act, Command, State};
use crate::kit::grid::Cell;
use crate::kit::prompts::Prompts;
use crate::kit::{icons, numbers};
use agentengine_game::canvas::{Align as Side2, Image};
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Icon};
use agentengine_game::{Device, Grip};

pub const HINTS: Prompts = Prompts::new(39.);
const OURS: Color = Color::hex(0x6cc4ffff);
const THEIRS: Color = Color::hex(0xff6a5aff);
pub const LIGHT: Color = Color::hex(0xffc95cff);
const DARK: Color = Color::hex(0x14101ce0);
const PAPER: Color = Color::hex(0xfff6e2ff);

impl State {
    /// Signs of the world, under the interface.
    pub fn signs(&self, frame: &mut Frame) {
        numbers::draw(&self.world, frame);
        let seen = &self.show.seen;
        // The arrows of what is announced, thin, and thick for whom the cursor is on.
        let busy = self.show.is_busy();
        let here = seen.at(self.choice.cursor);
        for (who, piece) in seen.side(Side::Them) {
            let Some(plan) = piece.plan else { continue };
            let moved = self.sight.moved.iter().find(|(one, _)| *one == who).map(|(_, cell)| *cell);
            let from = moved.unwrap_or(piece.cell);
            if plan == [0, 0] || busy {
                continue;
            }
            let strong = here == Some(who) || seen.at(add(from, plan)).is_some_and(|whom| Some(whom) == here);
            let color = Color::hex(0xff5a48ff).with_alpha(if strong { 1. } else { 0.62 });
            arrow(
                frame,
                show::place(seen, from),
                show::place(seen, add(from, plan)),
                0.9,
                color,
                if strong { 7. } else { 4. },
            );
        }
        // Where somebody lands who is pushed: on another cell, in the water, or against something.
        let [mut falls, mut bumps] = [Vec::new(), Vec::new()];
        if !busy {
            for (who, cell) in &self.sight.moved {
                arrow(
                    frame,
                    show::place(seen, seen.pieces[*who].cell),
                    show::place(seen, *cell),
                    0.5,
                    Color::WHITE,
                    6.,
                );
            }
            (falls, bumps) = (self.sight.falls.clone(), self.sight.bumps.clone());
        }
        for (who, cell) in falls {
            let to = show::place(seen, cell);
            arrow(frame, show::place(seen, seen.pieces[who].cell), to, 0.5, Color::WHITE, 6.);
            if let Some(at) = frame.at(to + Vec3::UP * 0.2) {
                let skull = Rect2::new(at - Vec2::new(19., 19.), Vec2::new(38., 38.));
                frame.rounded(skull.grow(4.), 23., DARK);
                icons::draw(&mut frame.canvas, "skull", skull, Color::WHITE);
            }
        }
        for (who, cell) in bumps {
            let moved = self.sight.moved.iter().find(|(one, _)| *one == who).map(|(_, cell)| *cell);
            let (from, to) =
                (show::place(seen, moved.unwrap_or(seen.pieces[who].cell)), show::place(seen, cell) + Vec3::UP * 0.9);
            if let Some(at) = frame.at(from.lerp(to, 0.5) + Vec3::UP * 0.5) {
                let boom = Rect2::new(at - Vec2::new(16., 16.), Vec2::new(32., 32.));
                frame.rounded(boom.grow(4.), 20., DARK);
                icons::draw(&mut frame.canvas, "boom", boom, Color::hex(0xffd34dff));
            }
        }
        let mut order = 0;
        let mut all: Vec<(f64, usize, u32)> = Vec::new();
        for (who, piece) in seen.pieces.iter().enumerate().filter(|(_, piece)| piece.is_here() && !piece.is_solid()) {
            order += u32::from(piece.side == Side::Them && piece.plan.is_some());
            let eye = frame.eye.map_or(0., |eye| eye.place.origin.distance_to(show::place(seen, piece.cell)));
            all.push((eye, who, order));
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, who, order) in all {
            self.sign(frame, who, order, busy);
        }
    }

    /// What is said at the beginning of a battle, one line after the other: above the board and between the panels, with
    /// the face of whoever says it. Who has begun to play needs to see the board.
    fn speech(&self, ui: &mut Ui, wide: f32) {
        let seen = &self.show.seen;
        if seen.round > 1 || seen.pieces.iter().any(|piece| piece.side == self.mine() && (piece.walked || piece.struck))
        {
            return;
        }
        let mut left = self.talk - 1.;
        for say in &self.field.says {
            let long = 1.4 + say.text.chars().count() as f64 * 0.055;
            if (0. ..long).contains(&left) {
                let who = seen.pieces.iter().position(|piece| piece.is_here() && piece.kind == say.who);
                let Some(who) = who else { return };
                ui.anchor(Anchor::Top).id("says").max_width(wide).background(PAPER).radius(14).padding(7).gap(10);
                ui.align(Align::Center).row(|ui| {
                    ui.width(48).height(48).radius(9).image(&Image::new(format!("face:p{who}#3a4a63"), 128, 128));
                    // On one line if there is room.
                    let line = say.text.chars().count() as f32 * 9.6;
                    ui.width(line.min(wide - 90.)).color(Color::hex(0x2a2030ff)).paragraph(&say.text);
                    ui.space(6);
                });
                return;
            }
            left -= long + 0.2;
        }
    }

    /// Over one head: hearts, those that will be lost, and what one of the dead is about to do.
    fn sign(&self, frame: &mut Frame, who: usize, order: u32, busy: bool) {
        let piece = &self.show.seen.pieces[who];
        let show = show::kind(&self.world, &piece.kind).show;
        let Some(body) = show::body(&self.world, who) else { return };
        let Some(at) = frame.at(frame.place(body).origin + Vec3::UP * f64::from(show.height + 0.25)) else { return };
        let things = piece.side == Side::Nobody && piece.kind != LANTERN;
        let after = self.sight.after.get(who).copied().filter(|_| !busy).unwrap_or(piece.health);
        let now = self.sight.now.get(who).copied().filter(|_| !busy).unwrap_or(piece.health);
        // A crate shows its hearts only when it matters.
        if things && after >= piece.health && piece.health == piece.body.health && self.choice.cursor != piece.cell {
            return;
        }
        let color = match piece.side {
            Side::Us => OURS,
            Side::Them => THEIRS,
            Side::Nobody => LIGHT,
        };
        const WIDE: f32 = 15.;
        let most = piece.body.health.max(1);
        let size = Vec2::new(most as f32 * WIDE + 7., 17.);
        let corner = at - Vec2::new(size.x * 0.5, size.y);
        let chosen = piece.side == Side::Us && self.choice.who == Some(who) && !busy;
        if chosen {
            frame.rounded(Rect2::new(corner, size).grow(3.), 9., Color::WHITE);
        }
        frame.rounded(Rect2::new(corner, size), 6., DARK);
        let blink = 0.35 + 0.65 * real::sin(frame.time * 7.).abs();
        for n in 0..most {
            let pip = Rect2::new(corner + Vec2::new(5. + n as f32 * WIDE, 4.), Vec2::new(WIDE - 3., 9.));
            let tint = match n {
                n if n >= piece.health => Color::hex(0x4a4452ff),
                n if n >= now => Color::WHITE.with_alpha(blink),
                n if n >= after => Color::hex(0xffa040ff).with_alpha(blink),
                _ => color,
            };
            frame.rounded(pip, 3., tint);
        }
        if now <= 0 || after <= 0 {
            let skull = Rect2::new(corner + Vec2::new(size.x + 3., -4.), Vec2::new(25., 25.));
            icons::draw(
                &mut frame.canvas,
                "skull",
                skull,
                if now <= 0 { Color::WHITE } else { Color::hex(0xffa040ff) },
            );
        }
        if piece.side != Side::Them {
            return;
        }
        // What it does, and as the how manieth.
        let plate = Rect2::new(corner + Vec2::new(size.x * 0.5 - 29., -33.), Vec2::new(58., 29.));
        if piece.plan.is_some() {
            frame.rounded(plate, 8., Color::hex(0x8f1f1cf0));
            frame.write(
                fonts::TITLE,
                &order.to_string(),
                plate.position + Vec2::new(16., 5.),
                20.,
                Color::WHITE,
                Side2::Center,
            );
            icons::draw(
                &mut frame.canvas,
                &show.icon,
                Rect2::new(plate.position + Vec2::new(29., 3.), Vec2::new(23., 23.)),
                Color::WHITE,
            );
        }
    }

    pub fn battle_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let seen = &self.show.seen;
        let busy = self.show.is_busy();
        // With larger texts, or in a narrow window, there is less room, and the board has to stay in sight.
        let size = ui.size();
        let wide = (size.x * 0.295).clamp(240., 330.);
        let room = self.room(size, wide, LOOKS.bottom);
        if room != self.choice.room {
            send.push(Command::Room(room));
        }
        self.speech(ui, size.x - 2. * wide - 96.);
        ui.anchor(Anchor::TopLeft).id("above").width(wide).gap(16).align(Align::Stretch).column(|ui| {
            ui.id("goal").padding_xy(18, 12).gap(5).panel(|ui| {
                ui.heading(&self.field.name);
                ui.label(self.goal_words(&self.battle.goal));
                ui.align(Align::Center).gap(8).row(|ui| {
                    icons::show(ui, "hourglass", 22., ui.theme().colors.text);
                    ui.label(format!("Round {} of {}", seen.round, seen.rounds));
                    ui.spacer();
                    ui.gap(if size.x < 1100. { 1 } else { 8 }).row(|ui| {
                        for piece in seen.pieces.iter().filter(|piece| piece.kind == LANTERN) {
                            let color = if piece.is_here() { Color::hex(0xe07a10ff) } else { Color::hex(0x00000033) };
                            icons::show(ui, "fire", 24., color);
                        }
                    });
                });
                // Until the player has done it once, in whatever battle.
                if !self.turned {
                    tell(ui, "{left} {turn} turn the board");
                }
            });
            // Below it, and not over the board: a hint stays until the player has done what it says.
            let hint = self.field.hints.get(self.hint).filter(|_| seen.won.is_none() && !busy);
            if let Some(hint) = hint {
                ui.id("hint").padding_xy(18, 12).gap(8).panel(|ui| {
                    hint.text.lines().for_each(|line| tell(ui, &self.with_keys(line, &ui.grip())));
                });
            }
        });
        // The company. All of the buttons have keys, which move the cursor on the board otherwise.
        let ours = || seen.pieces.iter().enumerate().filter(|(_, piece)| piece.side == self.mine());
        // Beside the button for the end of the round. Smaller ones have no name. Beside a hand of cards they are a pile.
        let hand = LOOKS.bottom > 0.;
        let small = hand || size.x < 270. + 168. * ours().count() as f32;
        let cards = |ui: &mut Ui| ours().for_each(|(who, piece)| self.card(ui, send, who, piece, small));
        ui.anchor(Anchor::BottomLeft).id("company").no_focus().gap(if small { 5 } else { 8 });
        if hand {
            ui.column(cards)
        } else {
            ui.row(cards)
        }
        self.about(ui, wide);
        ui.anchor(Anchor::BottomRight).id("round").no_focus().gap(8).align(Align::End).column(|ui| {
            if busy || seen.won.is_some() {
                return;
            }
            if self.can_undo() {
                let label = if self.walks.is_empty() {
                    format!("Rewind the round ({})", self.rewinds)
                } else {
                    "Take back".into()
                };
                ui.id("undo").icon_before(Icon::Undo);
                if ui.button(label).clicked() {
                    send.push(Command::Undo);
                }
            }
            let done = !seen.pieces.iter().any(|piece| self.is_ready(piece));
            ui.id("end").min_width(200);
            if done || self.choice.sure {
                ui.primary();
            }
            if ui.button(if self.choice.sure { "Yes, end the round" } else { "End the round" }).clicked() {
                send.push(Command::End);
            }
        });
        self.words(ui, busy);
    }

    /// Where the pages below lie, for the camera, which keeps everybody out of there. They are not measured, because one
    /// that comes and goes would move the picture each time. A new page needs its place here. For a wide one below, such as
    /// a hand of cards, `bottom` in `assets/board.toml` is enough: then the company stands in a pile to the left of it.
    pub fn room(&self, size: Vec2, wide: f32, bottom: f32) -> Room {
        const EDGE: f32 = 24.;
        let ours = self.battle.pieces.iter().filter(|piece| piece.side == self.mine()).count() as f32;
        let (card, high) = match size.x < 270. + 168. * ours {
            _ if bottom > 0. => (124., ours * 63.),
            true => (ours * 124., 58.),
            false => (ours * 156., 76.),
        };
        // The longest hint, on lines as wide as its panel.
        let lines = |text: &str| -> f32 {
            text.lines().map(|line| (line.chars().count() as f32 * 9. / (wide - 36.)).ceil()).sum()
        };
        let hint = self.field.hints.iter().map(|hint| lines(&hint.text) * 25. + 48.).fold(0., f32::max);
        let hint = hint + if self.turned { 0. } else { 44. };
        let low = size.y - if bottom > 0. { bottom * size.y } else { 92. } - EDGE;
        let boxes = [
            [0., 0., EDGE + wide, 136. + hint],
            [size.x - EDGE - wide, 0., size.x, 136.],
            [0., size.y - EDGE - high, EDGE + card, size.y],
            // Two buttons, one over the other.
            [size.x - EDGE - 210., size.y - EDGE - 92., size.x, size.y],
            // What a click does.
            [size.x * 0.5 - 200., low - 40., size.x * 0.5 + 200., low],
            [0., size.y * (1. - bottom), size.x, size.y],
        ];
        // Not finer than half of a hundredth, or each pixel of a window that is pulled larger would count.
        let part = |all: f32, one: f32| (one / all * 200.).round() / 200.;
        let taken = boxes.iter().map(|[left, top, right, bottom]| {
            [part(size.x, *left), part(size.y, *top), part(size.x, *right), part(size.y, *bottom)]
        });
        Room { wide: (size.x / size.y * 50.).round() / 50., taken: taken.collect() }
    }

    /// The card of a hero: the living face, hearts, and what is still to do.
    fn card(&self, ui: &mut Ui, send: &mut Vec<Command>, who: usize, piece: &Piece, small: bool) {
        let kind = show::kind(&self.world, &piece.kind);
        let (chosen, here) = (self.choice.who == Some(who), piece.is_here());
        ui.id(&piece.kind).selected(chosen).enabled(here).padding(7);
        let card = ui.clickable(&kind.name, |ui| {
            ui.gap(9).align(Align::Center).row(|ui| {
                let face = if here { format!("face:p{who}#3a4a63") } else { String::new() };
                if here {
                    let side = if small { 44 } else { 62 };
                    ui.width(side).height(side).radius(8).image(&Image::new(face, 128, 128));
                }
                ui.gap(3).column(|ui| {
                    if !small {
                        ui.strong().label(&kind.name);
                    }
                    ui.gap(if small { 1 } else { 3 }).row(|ui| {
                        for n in 0..piece.body.health {
                            let color = if n < piece.health { Color::hex(0xe5484dff) } else { Color::hex(0x00000044) };
                            icons::show(ui, "heart", if small { 14. } else { 17. }, color);
                        }
                    });
                    ui.gap(6).row(|ui| {
                        let ink = ui.theme().colors.text;
                        let can = |can: bool| if can && here { ink } else { ink.with_alpha(0.2) };
                        icons::show(ui, "boot", 20., can(!piece.walked));
                        if piece.strike.aim != Aim::Nothing {
                            icons::show(ui, &kind.show.icon, 20., can(!piece.struck));
                        }
                    });
                });
            });
        });
        if card.clicked() {
            send.push(Command::Hero(who));
        }
    }

    /// Who or what is under the cursor.
    fn about(&self, ui: &mut Ui, wide: f32) {
        let seen = &self.show.seen;
        let cell = self.choice.cursor;
        let spot = seen.spot(cell);
        let Some(piece) = seen.at(cell).map(|who| &seen.pieces[who]) else {
            let text = match spot {
                _ if spot.fire > 0 => "Fire: 1 harm to whoever stands here when the round ends.",
                _ if seen.next().any(|piece| piece.cell == cell) => {
                    "One more of the dead comes up here when the round ends. Whoever stands on it keeps it down, for 1 heart."
                }
                _ if spot.exit => "Here you have to stand.",
                _ => ground_words(spot.ground),
            };
            if !text.is_empty() {
                ui.anchor(Anchor::TopRight).id("about").width(wide).padding_xy(16, 10).panel(|ui| ui.paragraph(text));
            }
            return;
        };
        let kind = show::kind(&self.world, &piece.kind);
        ui.anchor(Anchor::TopRight).id("about").width(wide).padding_xy(16, 12).gap(6).panel(|ui| {
            ui.align(Align::Center).gap(8).row(|ui| {
                ui.heading(&kind.name);
                ui.spacer();
                if piece.strike.harm > 0 {
                    icons::show(ui, &kind.show.icon, 24., ui.theme().colors.text);
                    ui.strong().label(piece.strike.harm.to_string());
                }
                if piece.body.steps > 0 {
                    icons::show(ui, "boot", 24., ui.theme().colors.text);
                    ui.strong().label(piece.body.steps.to_string());
                }
            });
            ui.paragraph(&kind.about);
        });
    }

    /// In the middle below: what to do now, or what a click does.
    fn words(&self, ui: &mut Ui, busy: bool) {
        let does = match &self.sight.act {
            _ if self.choice.sure => "Somebody has done nothing yet. End the round all the same?".into(),
            _ if busy => "{fast} Faster".into(),
            Act::Nothing => self.sight.says.clone(),
            Act::Choose(who) => format!("{{choose}} Choose {}", self.name(*who)),
            Act::Walk(_) => "{choose} Walk here".into(),
            Act::Strike(_) => format!("{{choose}} {}", self.sight.says),
        };
        if !does.is_empty() {
            let does = self.with_keys(&does, &ui.grip());
            let high = if LOOKS.bottom > 0. { LOOKS.bottom * ui.size().y } else { 92. };
            ui.anchor(Anchor::Bottom)
                .offset(0., high)
                .id("does")
                .background(PAPER)
                .radius(12)
                .padding_xy(14, 5)
                .hud(|ui| HINTS.line(ui, &does));
        }
    }
    /// Whoever plays with keys sees a key, and not the mouse, though both do the same.
    pub fn with_keys(&self, text: &str, grip: &Grip) -> String {
        let is_key = |source: &&String| !source.starts_with("mouse") && !source.starts_with("pad");
        match grip.bound("choose").iter().find(is_key) {
            Some(key) if self.choice.keys && grip.device != Device::Pad => {
                text.replace("{choose}", &format!("{{{key}}}"))
            }
            _ => text.into(),
        }
    }
    pub fn name(&self, who: usize) -> String {
        show::kind(&self.world, &self.battle.pieces[who].kind).name
    }
    /// What a strike does to each whom it meets, and why it takes more or less than it usually does. `then` is the battle
    /// after it.
    pub fn strike_words(&self, who: usize, to: Cell, then: &Battle) -> String {
        let (battle, hits) = (&self.battle, self.battle.hits(who, to));
        let mut told = Vec::new();
        for (other, piece) in battle.pieces.iter().enumerate().filter(|(_, piece)| piece.is_here() && !piece.is_solid())
        {
            let (name, lost) = (self.name(other), piece.health - then.pieces[other].health);
            let (mut why, mut bumps, mut stopped) = (Vec::new(), 0, false);
            let mut falls = None;
            for event in &then.told {
                match event {
                    Event::Hurt { who: whom, by, .. } if *whom == other && *by == Some(who) => {
                        let push = hits.iter().find(|(cell, _)| *cell == piece.cell).map_or([0, 0], |(_, way)| *way);
                        let reasons = battle.reasons(who, other, push).into_iter().filter(|(more, _)| *more != 0);
                        why.extend(reasons.map(|(more, word)| format!("{more:+} {word}")));
                    }
                    Event::Hurt { who: whom, harm, why: Why::Bump, .. } if *whom == other => bumps += harm,
                    Event::Stopped { who: whom, .. } if *whom == other => stopped = true,
                    Event::Fell { who: whom, to } if *whom == other => falls = Some(battle.spot(*to).ground),
                    _ => {}
                }
            }
            if bumps > 0 {
                why.push(if bumps == lost { "by the push".into() } else { format!("+{bumps} by the push") });
            }
            let why = if why.is_empty() { String::new() } else { format!(" ({})", why.join(", ")) };
            told.push(match falls {
                Some(Ground::Water) => format!("{name} falls into the water"),
                Some(Ground::Lava) => format!("{name} falls into the lava"),
                Some(_) => format!("{name} falls off the board"),
                None if lost < 0 => format!("{name} gets up once more"),
                None if lost > 0 && !then.pieces[other].is_here() && piece.side == Side::Nobody => {
                    format!("{name} breaks{why}")
                }
                None if lost > 0 && !then.pieces[other].is_here() => format!("{name} is beaten{why}"),
                None if lost > 0 => format!("{name} loses {lost}{why}"),
                None if stopped => format!("{name} loses nothing: shield or armour"),
                None if then.pieces[other].cell != piece.cell && other != who => format!("{name} is pushed"),
                None => continue,
            });
        }
        told.truncate(3);
        if told.is_empty() { "Strike here".into() } else { told.join(", ") }
    }
    pub fn goal_words(&self, goal: &Goal) -> String {
        let name = |kind: &str| show::kind(&self.world, kind).name.replacen("The ", "the ", 1);
        match goal {
            Goal::Defeat => "Defeat all of the dead".into(),
            Goal::Fell(kind) => format!("Beat {}", name(kind)),
            Goal::Hold => "Hold out until the last round is over".into(),
            Goal::Protect(kind) => format!("Keep this standing: {}", name(kind)),
            Goal::Reach(count) => format!("Bring {count} heroes onto the green rings"),
            Goal::Escort(kind) => format!("Bring {} onto a green ring", name(kind)),
        }
    }

    /// How hard it is, for the settings and wherever else the player can choose it.
    pub fn hard_rows(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.id("hard-rows").gap(6).column(|ui| {
            ui.strong().label("How hard?");
            ui.gap(6).row(|ui| {
                for (n, level) in LEVELS.levels.iter().enumerate() {
                    if ui.selectable(&level.name, n == self.hard).clicked() {
                        send.push(Command::Level(n));
                    }
                }
            });
            ui.caption(&self.level().about);
        });
    }
}

/// A sentence with keys in it that breaks into lines.
fn tell(ui: &mut Ui, line: &str) {
    if !line.contains('{') {
        return ui.paragraph(line);
    }
    ui.wrap().gap(5).align(Align::Center).row(|ui| {
        for (n, part) in line.split(['{', '}']).enumerate() {
            match n % 2 {
                1 => HINTS.show(ui, part),
                _ => part.split_whitespace().for_each(|word| ui.label(word)),
            }
        }
    });
}
fn ground_words(ground: Ground) -> &'static str {
    use Ground::*;
    match ground {
        Tall => "Tall grass. Fire runs through it.",
        Ice => "Ice. Whoever is pushed slides on.",
        Planks => "A bridge. After a fire it is gone.",
        Water | Lava => "Whoever is pushed in is gone.",
        _ => "",
    }
}

/// An arrow over the ground, higher for a longer way.
fn arrow(frame: &mut Frame, from: Vec3, to: Vec3, up: f64, color: Color, width: f32) {
    let far = from.distance_to(to);
    let high = up + far * 0.13;
    let spot = |part: f64| from.lerp(to, part) + Vec3::UP * (0.35 + 4. * part * (1. - part) * high);
    let line: Vec<Vec2> = (2..=20).filter_map(|n| frame.at(spot(f64::from(n) / 20. * 0.93))).collect();
    let (Some(tip), Some(last)) = (frame.at(spot(0.97)), line.last().copied()) else { return };
    let along = (tip - *line.get(line.len().saturating_sub(4)).unwrap_or(&last)).normalized();
    let across = Vec2::new(-along.y, along.x) * f64::from(width) * 1.7;
    let neck = tip - along * f64::from(width) * 2.6;
    let shade = Color::hex(0x00000070);
    frame.canvas.draw_polyline(&line, shade, width + 3., true);
    frame.canvas.draw_polyline(&line, color, width, true);
    frame.canvas.draw_colored_polygon(
        &[tip + along * f64::from(width), neck + across, neck - across],
        color,
        &[],
        None,
    );
}
