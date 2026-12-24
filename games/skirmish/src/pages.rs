//! What the player clicks. The cells of the board are widgets too, so that mouse, keys, gamepad and tests all go
//! the same way.
use crate::board::{GOLD, GREEN, THEIRS, YOURS, foresee, view};
use crate::data::{Card, DATA, Ground, Target};
use crate::rules::{Act, Cell, Event, Side};
use crate::show::middle;
use crate::state::{Command, Intent, Over, Page, State};
use agentengine_game::Flat;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Device, Icon, Justify, Key, Length, Pad, Tone};

pub static THEME: Tuning<Theme> = Tuning::new("theme.toml", include_str!("../theme.toml"));

pub fn describe(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    match state.page {
        Page::Title => title(state, ui, send),
        Page::Battle => battle(state, ui, send),
    }
    match state.over {
        Some(Over::Settings) => settings(state, ui, send),
        Some(Over::Menu) => menu(ui, send),
        Some(Over::Piles) => piles(state, ui, send),
        None => {}
    }
}

fn stars(count: u32) -> String {
    let word = if count == 1 { "star" } else { "stars" };
    format!("{count} {word}")
}
fn star_row(ui: &mut Ui, count: u32, size: f64) {
    ui.gap(3).row(|ui| {
        for i in 0..3 {
            ui.width(size).color(if i < count { Tone::Accent } else { Tone::Color(Color::hex(0xffffff2a)) });
            ui.icon(Icon::Star);
        }
    });
}

fn title(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    ui.anchor(Anchor::Left).width(430).gap(12).id("title").panel(|ui| {
        ui.title("Skirmish");
        ui.paragraph("Three of yours, three of theirs, and a deck of cards.");
        ui.space(4);
        if let Some(kept) = &state.kept {
            let name = &DATA.board(kept.battle.board).name;
            let label = format!("Go on: {name}, round {}", kept.battle.round);
            if ui.primary().autofocus().id("continue").icon_before(Icon::Play).button(label).clicked() {
                send.push(Command::Continue);
            }
        }
        for (i, board) in DATA.boards.iter().enumerate() {
            let best = state.best.get(i).copied().unwrap_or_default();
            let open = i == 0 || state.best.get(i - 1).is_some_and(|best| best.stars > 0);
            if i == 0 && state.kept.is_none() {
                ui.autofocus();
            }
            let row = ui.id(format!("board-{}", i + 1)).enabled(open).height(66).clickable(&board.name, |ui| {
                ui.grow(1).gap(3).column(|ui| {
                    ui.strong().label(format!("{}. {}", i + 1, board.name));
                    ui.caption(if open { board.about.clone() } else { "Win the one before.".into() });
                });
                if open {
                    star_row(ui, best.stars, 18.);
                } else {
                    ui.width(18).color(Tone::Muted).icon(Icon::Lock);
                }
            });
            if row.clicked() {
                send.push(Command::Begin(i));
            }
        }
        ui.space(2);
        ui.gap(10).row(|ui| {
            if ui.grow(1).icon_before(Icon::Settings).button("Settings").clicked() {
                send.push(Command::Open(Over::Settings));
            }
            if ui.grow(1).button("Quit").clicked() {
                send.push(Command::Quit);
            }
        });
    });
}

fn settings(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let mut open = true;
    ui.modal("Settings", &mut open, |ui| {
        let mut taste = state.taste.clone();
        if ui.autofocus().slider("Sound", &mut taste.sound, 0.0..=1.0).changed() {
            send.push(Command::Sound(taste.sound));
        }
        if ui.step(0.25).unit(" x").slider("Speed of the animations", &mut taste.speed, 0.5..=4.0).changed() {
            send.push(Command::Speed(taste.speed));
        }
        // It would move away under the pointer while it is dragged.
        let sizes = [0.8, 0.9, 1., 1.12, 1.25];
        let mut size = sizes.iter().position(|size| *size >= taste.size - 0.01).unwrap_or(2);
        let names = ["Tiny", "Small", "Normal", "Large", "Largest"];
        if ui.dropdown("Size of the interface", &mut size, &names).changed() {
            send.push(Command::Size(sizes[size]));
        }
        if ui.toggle("Explain the first turn", &mut taste.lesson).changed() {
            send.push(Command::Lesson(taste.lesson));
        }
        ui.space(4);
        if ui.primary().button("Done").clicked() {
            ui.close();
        }
    });
    if !open {
        send.push(Command::Close);
    }
}

fn menu(ui: &mut Ui, send: &mut Vec<Command>) {
    let mut open = true;
    ui.modal("Pause", &mut open, |ui| {
        if ui.primary().autofocus().button("Go on").clicked() {
            ui.close();
        }
        if ui.button("Settings").clicked() {
            send.push(Command::Open(Over::Settings));
        }
        if ui.button("Save and leave").clicked() {
            send.push(Command::Title);
        }
    });
    if !open {
        send.push(Command::Close);
    }
}

/// All cards of the player, by where they are now.
fn piles(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let mut open = true;
    let cards = &state.battle.you;
    ui.max_width(860).width(860).modal("Your cards", &mut open, |ui| {
        ui.caption("The order in the deck is secret. When it is empty, the used cards are shuffled into it.");
        for (name, pile) in [("To draw", &cards.deck), ("Used", &cards.used)] {
            ui.gap(8).id(name).column(|ui| {
                ui.strong().label(format!("{name}: {}", pile.len()));
                let mut sorted = pile.clone();
                sorted.sort();
                sorted.dedup();
                ui.gap(8).wrap().row(|ui| {
                    if sorted.is_empty() {
                        ui.caption("nothing");
                    }
                    for card in &sorted {
                        let count = pile.iter().filter(|other| *other == card).count();
                        let what = DATA.card(card);
                        ui.id(card).width(192).height(86).padding(10).gap(3).panel(|ui| {
                            ui.gap(6).row(|ui| {
                                ui.width(18).color(tone(what)).icon(what.icon.unwrap_or(Icon::Star));
                                ui.grow(1).strong().label(&what.name);
                                ui.color(Tone::Muted).label(format!("{count} x"));
                            });
                            ui.text_size(11.5).paragraph(what.text(None));
                        });
                    }
                });
            });
        }
        if ui.primary().autofocus().button("Back").clicked() {
            ui.close();
        }
    });
    if !open {
        send.push(Command::Close);
    }
}

fn tone(card: &Card) -> Tone {
    Tone::Color(match card.target {
        Target::Enemy => THEIRS,
        Target::Friend => GREEN,
        Target::Walk => YOURS,
        _ => GOLD,
    })
}

const CARD: [f64; 2] = [124., 164.];

/// Narrower when there are many or the interface is large, so that the hand fits between its neighbours.
fn wide(ui: &Ui, cards: usize) -> f64 {
    ((ui.size().x() - 404.) / cards.max(1) as f64 - 8.).clamp(80., CARD[0])
}

fn face(ui: &mut Ui, card: &Card, strength: Option<i32>) {
    ui.fill().gap(5).column(|ui| {
        ui.gap(4).align(Align::Center).row(|ui| {
            ui.grow(1).strong().text_size(15).label(&card.name);
            ui.color(GOLD).badge(card.cost.to_string());
        });
        ui.align_self(Align::Center).width(40).color(tone(card)).icon(card.icon.unwrap_or(Icon::Star));
        ui.text_size(11.5).paragraph(card.text(strength));
    });
}

fn battle(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let ended = state.ended();
    cells(state, ui, send);
    top(state, ui, send);
    left(state, ui);
    right(state, ui, send);
    hand(state, ui, send);
    if let Some((note, _)) = &state.note {
        ui.anchor(Anchor::Bottom).offset(0, 206).padding_xy(16, 8).id("note").panel(|ui| {
            ui.color(Tone::Warn).label(note);
        });
    }
    if let Some(flying) = state.show.flying.as_ref().filter(|flying| flying.side == Side::You) {
        let (center, height) = view(state);
        let size = ui.size();
        let to = Flat::new(center, height, size).to_canvas(flying.to);
        let part = f64::from((flying.age / 0.35).min(1.));
        let part = part * part * (3. - 2. * part);
        let place = (flying.from as f64 - (flying.of.max(1) - 1) as f64 * 0.5) * (wide(ui, flying.of) + 8.);
        let from = Vec2::new((size.x() * 0.5 + place) as f32, (size.y() - CARD[1] * 0.5 - 30.) as f32);
        let at = from.lerp(to, part);
        let (wide, high) = (wide(ui, flying.of) * (1. - 0.6 * part), CARD[1] * (1. - 0.6 * part));
        let margin = f64::from(ui.theme().space.margin);
        let card = DATA.card(&flying.name);
        ui.anchor(Anchor::TopLeft).offset(at.x() - wide * 0.5 - margin, at.y() - high * 0.5 - margin);
        ui.width(wide).height(high).padding(8).id("flying").panel(|ui| {
            ui.fill().align(Align::Center).justify(Justify::Center).column(|ui| {
                ui.width(34).color(tone(card)).icon(card.icon.unwrap_or(Icon::Star));
            });
        });
    }
    if ended {
        end(state, ui, send);
    } else if state.over.is_none() {
        // Escape puts the card back first, and opens the menu when there is nothing to put back.
        if ui.back() {
            let holds = state.aim.card.is_some() || state.aim.piece.is_some();
            send.push(if holds { Command::Cancel } else { Command::Open(Over::Menu) });
        }
    }
}

/// One widget for each cell, over the pictures of the world.
fn cells(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let (center, height) = view(state);
    let flat = Flat::new(center, height, ui.size());
    let margin = f64::from(ui.theme().space.margin);
    let mut looked = None;
    let by_mouse = ui.device() == Device::Mouse;
    ui.scope("board", |ui| {
        // From the upper row down, as somebody reads.
        for y in (0..state.battle.height).rev() {
            for x in 0..state.battle.width {
                let cell = Cell::new(x, y);
                let at = flat.to_canvas(middle(cell) + Vec2::new(-0.5, 0.5));
                let who = state.battle.who(cell);
                let label = match who {
                    Some(piece) => {
                        let piece = &state.battle.pieces[piece];
                        let whose = if piece.side == Side::You { "your" } else { "their" };
                        format!("{whose} {} {}", piece.kind, piece.health)
                    }
                    None => match state.battle.ground(cell) {
                        Ground::Plain => "free".into(),
                        ground => format!("{ground:?}").to_lowercase(),
                    },
                };
                if state.battle.side(Side::You).next().is_some_and(|(_, piece)| piece.at == cell) {
                    ui.autofocus();
                }
                let own = ui
                    .anchor(Anchor::TopLeft)
                    .offset(at.x() - margin, at.y() - margin)
                    .width(flat.scale)
                    .height(flat.scale)
                    .id(cell.name())
                    .hotspot(label);
                if own.clicked() {
                    send.push(Command::Use(cell));
                }
                if if by_mouse { own.hovered() } else { own.focused() } {
                    looked = Some(cell);
                }
            }
        }
    });
    if looked != state.aim.at {
        send.push(Command::Look(looked));
    }
}

fn top(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let board = DATA.board(state.battle.board);
    ui.anchor(Anchor::TopLeft).offset(0, -8).id("where").on_picture().column(|ui| {
        ui.gap(0);
        ui.heading_font().text_size(22).label(&board.name);
        let night = DATA.rules.night;
        let round = state.show.round;
        let cold =
            if round >= night { ", and it is cold".into() } else { format!(", the cold comes in round {night}") };
        ui.caption(format!("Round {round}{cold}"));
    });
    ui.anchor(Anchor::TopRight).offset(0, -8).gap(8).id("tools").row(|ui| {
        let undo = state.ready() && !state.past.is_empty();
        if ui.enabled(undo).icon_before(Icon::Left).tip("Take back the last act of this turn").button("Undo").clicked()
        {
            send.push(Command::Undo);
        }
        if ui.icon_before(Icon::Menu).button("Menu").clicked() {
            send.push(Command::Open(Over::Menu));
        }
    });
}

/// Who is looked at.
fn left(state: &State, ui: &mut Ui) {
    let battle = &state.battle;
    let under = state.aim.at.and_then(|at| battle.who(at));
    if let Some(piece) = under.or(state.aim.piece).filter(|piece| battle.pieces[*piece].alive()) {
        let own = &battle.pieces[piece];
        let kind = DATA.kind(&own.kind);
        ui.anchor(Anchor::TopLeft).offset(-8, 62).width(206).padding(14).gap(6).id("piece").panel(|ui| {
            ui.color(if own.side == Side::You { YOURS } else { THEIRS }).strong().text_size(20).label(&kind.name);
            ui.text_size(13).paragraph(&kind.about);
            let mut line = |icon: Icon, name: &str, value: String| {
                ui.gap(8).align(Align::Center).row(|ui| {
                    ui.width(16).color(Tone::Muted).icon(icon);
                    ui.grow(1).color(Tone::Muted).text_size(14).label(name);
                    ui.strong().text_size(14).label(value);
                });
            };
            line(Icon::Heart, "Health", format!("{} of {}", own.health, kind.health));
            if own.shield > 0 {
                line(Icon::Shield, "Shield", own.shield.to_string());
            }
            line(Icon::Sword, "Strength", kind.strength.to_string());
            line(Icon::Target, "Reach", kind.reach.to_string());
            let walks = if own.moved && own.side == Side::You { "done".into() } else { kind.speed.to_string() };
            line(Icon::Right, "Walks", walks);
        });
    }
}

/// The lesson, and what a click would do.
fn right(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    ui.anchor(Anchor::TopRight).offset(-8, 62).width(206).gap(10).column(|ui| {
        lesson(state, ui, send);
        if let Some(flying) = state.show.flying.as_ref().filter(|flying| flying.side == Side::They) {
            let card = DATA.card(&flying.name);
            ui.width(CARD[0] + 40.).height(CARD[1] + 34.).padding(14).align_self(Align::End).id("played").panel(|ui| {
                ui.color(THEIRS).caption("They play");
                face(ui, card, None);
            });
        }
        let text = foretell(state);
        if let Some((first, rest)) = text.split_first() {
            ui.width(206).padding(14).gap(6).id("forecast").panel(|ui| {
                ui.strong().paragraph(first);
                for line in rest {
                    ui.text_size(13).paragraph(line);
                }
            });
        }
    });
}

/// In words, what a click would do.
fn foretell(state: &State) -> Vec<String> {
    let battle = &state.battle;
    if !state.ready() || state.over.is_some() || !state.show.idle() {
        return Vec::new();
    }
    let name = |piece: usize| DATA.kind(&battle.pieces[piece].kind).name.clone();
    let Some((act, after, events)) = foresee(state) else {
        let ground = state.aim.at.map(|at| battle.ground(at));
        let about = match ground {
            Some(Ground::Water) => "Water takes two steps, and no fire burns in it.",
            Some(Ground::Rock) => "Nobody gets through a rock, and no arrow does.",
            Some(Ground::Wall) => "A wall stops everybody. It falls down after a while.",
            Some(Ground::Fire) => "Whoever stands in the fire at the end of a turn burns.",
            Some(Ground::Thicket) => "A thicket takes a part of every hit.",
            _ => "",
        };
        let Some(at) = state.aim.at else { return Vec::new() };
        return match state.intent(at) {
            _ if battle.who(at).is_none() && !about.is_empty() && state.aim.card.is_none() => {
                vec![format!("{:?}", battle.ground(at)), about.into()]
            }
            Intent::Nothing(why) if state.aim.card.is_some() || state.aim.piece.is_some() => vec![why.into()],
            _ => Vec::new(),
        };
    };
    let mut lines = match act {
        Act::Walk { piece, .. } => {
            vec!["Walk".into(), format!("The {} walks here for {} energy.", name(piece), DATA.rules.move_cost)]
        }
        Act::Play { card, piece, .. } => {
            let what = DATA.card(&battle.you.hand[card]);
            let who = if matches!(what.target, Target::None | Target::Friend) { String::new() } else { name(piece) };
            vec![what.name.clone(), if who.is_empty() { what.text(None) } else { format!("Played by the {who}.") }]
        }
        Act::End => Vec::new(),
    };
    for (index, (before, now)) in battle.pieces.iter().zip(&after.pieces).enumerate() {
        let lost = before.health - now.health.max(0);
        if lost > 0 {
            let rest = if now.alive() { format!("{} left", now.health) } else { "and falls".into() };
            lines.push(format!("{} loses {lost}, {rest}.", name(index)));
        } else if lost < 0 {
            lines.push(format!("{} gets {} back.", name(index), -lost));
        }
        if now.shield != before.shield {
            lines.push(format!("Shield of {}: {} to {}.", name(index), before.shield, now.shield));
        }
    }
    if events.iter().any(|event| matches!(event, Event::Pushed { crash: true, .. })) {
        lines.push("It crashes into something.".into());
    }
    lines
}

fn hand(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let ready = state.ready();
    let battle = &state.battle;
    ui.anchor(Anchor::BottomLeft).offset(0, -6).gap(8).width(150).id("purse").on_picture().column(|ui| {
        let most = battle.army(&DATA, Side::You).energy;
        let left = if state.show.turn == Side::You && ready { battle.energy } else { 0 };
        ui.caption("Energy");
        ui.gap(5).id("energy").row(|ui| {
            for i in 0..most.max(left) {
                ui.width(26).color(if i < left { Tone::Accent } else { Tone::Color(Color::hex(0xffffff2a)) });
                ui.icon(Icon::Bolt);
            }
        });
        let deck = format!("Deck {}, used {}", battle.you.deck.len(), battle.you.used.len());
        if ui.id("piles").text_size(14).tip("See all your cards").button(deck).clicked() {
            send.push(Command::Open(Over::Piles));
        }
    });
    let mut near = None;
    let wide = wide(ui, state.show.hand.len());
    ui.anchor(Anchor::Bottom).offset(0, -10).gap(8).align(Align::End).id("hand").row(|ui| {
        let strength = state.aim.piece.map(|piece| DATA.kind(&battle.pieces[piece].kind).strength);
        for (i, held) in state.show.hand.iter().enumerate() {
            let card = DATA.card(&held.name);
            let chosen = state.aim.card == Some(i);
            let come = 1. - (held.age * 4.).min(1.);
            let up = if chosen {
                -22.
            } else if state.aim.near == Some(i) {
                -8.
            } else {
                0.
            };
            let own = ui
                .id(i + 1)
                .width(wide)
                .height(CARD[1])
                .padding(10)
                .offset(-420. * f64::from(come * come), up + 60. * f64::from(come))
                .selected(chosen)
                .enabled(ready && battle.energy >= card.cost)
                .clickable(&card.name, |ui| face(ui, card, strength));
            if own.clicked() {
                send.push(Command::Card(i));
            }
            if own.hovered() || (own.focused() && ui.device() != Device::Mouse) {
                near = Some(i);
            }
        }
    });
    if near != state.aim.near {
        send.push(Command::Near(near));
    }
    ui.anchor(Anchor::BottomRight).offset(0, -6).gap(8).width(170).align(Align::Stretch).id("turn").column(|ui| {
        ui.gap(4).justify(Justify::End).on_picture().column(|ui| {
            ui.prompt(Key::Char('e'), Pad::Y, "end the turn");
            ui.prompt(Key::Char('z'), Pad::X, "undo");
            ui.prompt(Key::Char('r'), Pad::RightShoulder, "next card");
        });
        let nothing = battle.energy == 0;
        if nothing {
            ui.primary();
        }
        if ui.enabled(ready).height(48).id("end").button(if ready { "End turn" } else { "They play" }).clicked() {
            send.push(Command::End);
        }
    });
}

fn lesson(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let Some(now) = state.lesson.filter(|_| state.ready() && state.show.idle()) else { return };
    let click = match ui.device() {
        Device::Mouse => "Click",
        Device::Keyboard => "Go with the arrow keys and press Enter on",
        Device::Gamepad => "Go with the stick and press A on",
    };
    let text = match now {
        0 => format!("The blue ones are yours. {click} the archer, in the second row."),
        1 => format!("It can walk to the blue cells, for one energy. {click} one near the enemies."),
        2 => format!("Now choose a card. {click} Strike, below the board."),
        3 => "Red cells are in its reach. Look at an enemy to see what the card would do, and confirm it. Undo takes it back.".into(),
        _ => "Play on while there is energy, and guard who stands in front. Then end your turn.".into(),
    };
    ui.width(206).padding(14).gap(8).id("lesson").panel(|ui| {
        ui.color(Tone::Accent).strong().label(format!("First turn, {} of 5", now + 1));
        ui.text_size(14).paragraph(text);
        if ui.quiet().text_size(13).height(30).button("Skip the lesson").clicked() {
            send.push(Command::Skip);
        }
    });
}

fn end(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let won = state.battle.over == Some(Side::You);
    let mut open = true;
    let board = state.battle.board;
    ui.width(420).id("end").modal(if won { "Victory" } else { "Defeat" }, &mut open, |ui| {
        let (count, points) = state.score();
        if won {
            ui.align_self(Align::Center);
            star_row(ui, count, 54.);
            ui.paragraph(format!("{}: who still stands counts. {points} points.", stars(count)));
        } else {
            ui.paragraph("All three are down. Keep the weak ones behind the warden, and guard before you end a turn.");
        }
        let mut line = |name: &str, value: String| {
            ui.width(Length::Part(1.)).row(|ui| {
                ui.grow(1).color(Tone::Muted).label(name);
                ui.strong().label(value);
            });
        };
        line("Rounds", state.battle.round.to_string());
        line("Damage done", state.tally.damage.to_string());
        line("Cards played", state.tally.cards.to_string());
        if let Some(best) = state.best.get(board).filter(|best| best.points > 0) {
            line("Best so far", format!("{} points", best.points));
        }
        ui.space(4);
        let next = won && board + 1 < DATA.boards.len();
        if next && ui.primary().autofocus().button("Next board").clicked() {
            send.push(Command::Begin(board + 1));
        }
        if !next {
            ui.primary().autofocus();
        }
        if ui.button("Play again").clicked() {
            send.push(Command::Begin(board));
        }
        if ui.button("To the title").clicked() {
            send.push(Command::Title);
        }
    });
    if !open {
        send.push(Command::Title);
    }
}
