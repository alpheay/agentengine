//! The pages between the races: the garage, the result, and the podium.
use super::race::{self, Mode, Pilot, RULES};
use super::signs::time;
use super::state::{Choice, Command, GARAGE, PODIUM, State};
use super::view::RESULT;
use crate::kit::driver::Racer;
use crate::kit::icons;
use crate::kit::menus;
use agentengine_game::Pages;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Tone};

/// The names of what a time trial is worth, and how much slower than `par` of the track one may be for it.
pub const MEDALS: [(&str, f32, u32); 3] =
    [("Gold", 1., 0xf0a81cff), ("Silver", 1.06, 0x9aa7bdff), ("Bronze", 1.14, 0xc9773fff)];

/// 3 is gold, 0 is none.
pub fn medal(game: &State, seconds: f32) -> usize {
    let par = game.world.first::<super::course::Course>().map_or(0., |(_, course)| course.par);
    let par = par / RULES.classes[game.class()].speed;
    MEDALS.iter().position(|(_, share, _)| seconds <= par * share).map_or(0, |at| 3 - at)
}

/// A garage or a podium: put the cars there.
pub fn arrive(game: &mut State, start: &Start) -> Result<()> {
    let all: Vec<(String, Pilot)> = race::pilots(&game.world);
    let shown: Vec<(String, String)> = match game.menus.playing.as_str() {
        GARAGE => {
            let own = all.iter().filter(|(_, own)| own.order > 0);
            own.enumerate().map(|(i, (key, _))| (format!("place-{}", i + 1), key.clone())).collect()
        }
        PODIUM => {
            if game.cup.is_empty() {
                // Only while somebody works on the scene.
                game.cup = all.iter().map(|(key, _)| super::state::Score { pilot: key.clone(), points: 0 }).collect();
            }
            // Whoever is no better than fourth looks on from below.
            let mine = cup_place(game) - 1;
            let on = game.cup.iter().enumerate().filter(|(i, _)| *i < 3 || *i == mine);
            on.map(|(i, own)| (format!("podium.step-{}", (i + 1).min(4)), own.pilot.clone())).collect()
        }
        _ => return Ok(()),
    };
    for (i, (place, key)) in shown.into_iter().enumerate() {
        if game.world.find(&place).is_none() && game.menus.playing == GARAGE {
            // More drivers than the scene has plates.
            start.spawn(&mut game.world, "race/plate", &place, Vec3::new(5. * i as f32, 0., 0.))?;
        }
        let (Some(spot), Some((_, own))) = (game.world.find(&place), all.iter().find(|(name, _)| *name == key)) else {
            continue;
        };
        let car = start.spawn(&mut game.world, &own.prefab, &key, Vec3::ZERO)?;
        game.world.remove::<Body>(car);
        game.world.attach(car, Some(spot))?;
    }
    Ok(())
}

/// Each tick on these pages.
pub fn show(game: &mut State, step: &mut Step<Command>) {
    match game.menus.playing.as_str() {
        GARAGE => {
            // The camera goes to whoever is chosen, and the plate below them turns to and fro.
            let chosen = game.world.find(&game.choice.pilot).and_then(|car| game.world.parent(car));
            game.world.each::<&mut Rig>(|_, rig| rig.target = chosen.or(rig.target));
            if let Some(place) = chosen.and_then(|spot| game.world.get_mut::<Transform>(spot)) {
                let turn = 205. + 48. * real::sin(game.menus.played * 0.7);
                place.rotation = Quat::from_axis_angle(Vec3::UP, turn.to_radians());
            }
        }
        PODIUM => {
            let first = game.menus.played < step.seconds * 1.5;
            let place = cup_place(game);
            if first {
                step.sound(if place <= 3 { "win-big" } else { "lose" }, ());
                let class = game.class();
                let mut medals = step.kept::<Vec<u32>>("medals").unwrap_or_default();
                medals.resize(RULES.classes.len(), 0);
                let won = 4_u32.saturating_sub(place as u32);
                medals[class] = medals[class].max(won);
                step.keep("medals", medals);
                // This cup is over. "Continue" would lead back into its last race.
                step.delete_save(crate::kit::saves::AUTO);
            }
            if step.tick.0.is_multiple_of(24) {
                let at = game.world.find("podium").map_or(Vec3::ZERO, |podium| game.world.global(podium).origin);
                let side = game.random.range(-6., 5.);
                step.effect(&mut game.world, "confetti", at + Vec3::new(side as f32, 4.6, 2.));
            }
            // They hop for joy, the first one the highest.
            for (i, score) in game.cup.iter().take(3).enumerate() {
                let beat = game.menus.played * 5. + i as f64 * 0.9;
                let Some(place) = game.world.find(&score.pilot).and_then(|car| game.world.get_mut::<Transform>(car))
                else {
                    continue;
                };
                place.position.y = (real::sin(beat).max(0.) * [0.34, 0.2, 0.12][i]) as f32;
            }
        }
        _ => {}
    }
}

/// The place of the player in the cup.
pub fn cup_place(game: &State) -> usize {
    game.cup.iter().position(|score| score.pilot == game.choice.pilot).map_or(8, |at| at + 1)
}

pub fn ui(game: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    match game.menus.playing.as_str() {
        GARAGE => garage(game, ui, send),
        PODIUM if game.menus.played > 1.6 => podium(game, ui, send),
        _ if game.race.is_over() && game.race.after() > RESULT => result(game, ui, send),
        _ => {}
    }
}

fn garage(game: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let world = &game.world;
    let all: Vec<(String, Pilot)> = race::pilots(world).into_iter().filter(|(_, own)| own.order > 0).collect();
    let medals = ui.kept::<Vec<u32>>("medals").unwrap_or_default();
    let mut choice = game.choice.clone();
    let mut who = all.iter().position(|(key, _)| *key == choice.pilot).unwrap_or(0);
    let own = all[who].1.clone();

    ui.anchor(Anchor::Left).offset(34., 0.).width(410).gap(12).id("garage").panel(|ui| {
        let (title, about) = match choice.mode {
            Mode::Cup => ("Cup", "Four races against seven others."),
            Mode::Trial => ("Time trial", "Three laps alone against your best one."),
            Mode::Practice => ("Practice", "Drive as long as you like."),
        };
        ui.banner(title);
        ui.color(Tone::Muted).text_align(Align::Center).label(about);
        let names: Vec<&str> = all.iter().map(|(_, own)| own.name.as_str()).collect();
        ui.grow(1).dropdown("Driver", &mut who, &names);
        ui.color(Tone::Muted).paragraph(&own.text);
        let bars = [
            ("Speed", own.top, 0.9, 1.08),
            ("Start", own.pull, 0.8, 1.25),
            ("Grip", own.grip, 0.9, 1.12),
            ("Drift", own.drift, 0.7, 1.35),
        ];
        ui.gap(6).grid(4, |ui| {
            for (name, value, low, high) in bars {
                ui.gap(2).id(name).column(|ui| {
                    ui.caption(name);
                    let part = f64::from((value - low) / (high - low)).clamp(0.06, 1.);
                    let (color, sunken) = (own.color, ui.theme().colors.sunken);
                    ui.canvas(78., 12., |canvas, size| {
                        canvas.draw_rect(Rect2::new(Vec2::ZERO, size), sunken, true, -1., false);
                        let size = Vec2::new(size.x * part as f32, size.y);
                        canvas.draw_rect(Rect2::new(Vec2::ZERO, size), color, true, -1., false);
                    });
                });
            }
        });
        ui.divider();
        let names: Vec<&str> = RULES.classes.iter().map(|class| class.name.as_str()).collect();
        ui.tabs("class", &mut choice.class, &names);
        choice.class = choice.class.min(names.len() - 1);
        let class = &RULES.classes[choice.class];
        let open = is_open(&medals, choice.class);
        ui.gap(8).align(Align::Center).id("about").row(|ui| {
            if let Some((_, _, color)) = medals.get(choice.class).and_then(|own| MEDALS.get(3 - (*own).min(3) as usize))
            {
                icons::show(ui, "crown", 24., Color::hex(*color));
            }
            if open {
                ui.color(Tone::Muted).label(&class.text);
            } else {
                icons::show(ui, "lock", 20., ui.theme().colors.muted);
                let before = &RULES.classes[choice.class - 1].name;
                ui.color(Tone::Muted).label(format!("Be among the first three in {before}"));
            }
        });
        if choice.mode != Mode::Cup {
            let names: Vec<&str> = RULES.tracks.iter().map(|track| track.name.as_str()).collect();
            ui.dropdown("Track", &mut choice.track, &names);
        }
        ui.space(4);
        if ui
            .primary()
            .enabled(open)
            .autofocus()
            .button(if choice.mode == Mode::Cup { "Race" } else { "Drive" })
            .clicked()
        {
            send.push(Command::Go);
        }
        if ui.quiet().button("Back to the title").clicked() {
            send.push(Command::Menu(menus::Command::Title));
        }
    });
    choice.pilot = all[who].0.clone();
    if choice != game.choice {
        send.insert(0, Command::Choose(Choice { ..choice }));
    }
}

/// The next class opens with a place on the podium of the one before.
pub fn is_open(medals: &[u32], class: usize) -> bool {
    class == 0 || medals.get(class - 1).is_some_and(|medal| *medal > 0)
}

/// A name with its colour.
fn name(ui: &mut Ui, own: &Pilot, player: bool) {
    let color = own.color;
    ui.canvas(12., 20., |canvas, size| canvas.draw_rect(Rect2::new(Vec2::ZERO, size), color, true, -1., false));
    if player {
        ui.color(Tone::Accent).strong().label(format!("{} (you)", own.name));
    } else {
        ui.label(&own.name);
    }
}

fn result(game: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let files = game.world.files::<Pilot>();
    let race = &game.race;
    let place = race.place();
    let trial = game.choice.mode != Mode::Cup;
    let best = race::player(&game.world).and_then(|player| race.best(game.world.get::<Racer>(player)));
    ui.anchor(Anchor::Right).offset(34., 0.).width(480).gap(8).id("result").panel(|ui| {
        if trial {
            let best = best.unwrap_or_default();
            let won = medal(game, best);
            ui.banner(if won > 0 { MEDALS[3 - won].0 } else { "No medal yet" });
            ui.space(4);
            ui.align(Align::Center).gap(14).row(|ui| {
                let color = if won > 0 { Color::hex(MEDALS[3 - won].2) } else { ui.theme().colors.sunken };
                icons::show(ui, "crown", 72., color);
                ui.column(|ui| {
                    ui.caption("Best lap");
                    ui.heading(time(f64::from(best)));
                });
            });
            let par = game.world.first::<super::course::Course>().map_or(0., |(_, course)| course.par);
            for (medal, share, color) in MEDALS {
                ui.id(medal).align(Align::Center).gap(10).row(|ui| {
                    icons::show(ui, "crown", 22., Color::hex(color));
                    ui.label(medal);
                    ui.spacer();
                    ui.label(time(f64::from(par * share / RULES.classes[game.class()].speed)));
                });
            }
        } else {
            ui.banner(match place {
                1 => "You win!".into(),
                2 | 3 => format!("On the podium: {}", ordinal(place)),
                _ => format!("You are {}", ordinal(place)),
            });
            ui.space(2);
            let cup = game.points();
            for (i, line) in race.results.iter().enumerate() {
                let own = files.get(&line.pilot).cloned().unwrap_or_default();
                let sum = cup.iter().find(|score| score.pilot == line.pilot).map_or(0, |score| score.points);
                ui.id(i).align(Align::Center).gap(10).row(|ui| {
                    ui.width(22).strong().label(format!("{}", i + 1));
                    name(ui, &own, line.player);
                    ui.spacer();
                    ui.color(Tone::Muted).label(time(line.seconds));
                    ui.width(36).color(Tone::Good).text_align(Align::End).label(format!("+{}", line.points));
                    ui.width(40).strong().text_align(Align::End).label(format!("{sum}"));
                });
            }
        }
        ui.space(6);
        let last = game.round + 1 >= RULES.tracks.len();
        let next = if trial {
            "Once more"
        } else if last {
            "To the podium"
        } else {
            "Next race"
        };
        if ui.id("next").primary().autofocus().button(next).clicked() {
            send.push(Command::Go);
        }
        // Behind the last race of a cup there is only the podium.
        if (trial || !last) && ui.quiet().button("Back to the garage").clicked() {
            send.push(Command::Menu(menus::Command::Play(GARAGE.into())));
        }
    });
}

fn podium(game: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let files = game.world.files::<Pilot>();
    let place = cup_place(game);
    let class = &RULES.classes[game.class()];
    ui.anchor(Anchor::Right).offset(34., 0.).width(400).gap(8).id("podium").panel(|ui| {
        ui.banner(match place {
            1 => format!("{} Cup is yours!", class.name),
            2 | 3 => format!("{} in the {} Cup", ordinal(place), class.name),
            _ => "Not this time".into(),
        });
        ui.space(2);
        for (i, line) in game.cup.iter().enumerate() {
            let own = files.get(&line.pilot).cloned().unwrap_or_default();
            ui.id(i).align(Align::Center).gap(10).row(|ui| {
                ui.width(22).strong().label(format!("{}", i + 1));
                name(ui, &own, line.pilot == game.choice.pilot);
                ui.spacer();
                ui.strong().label(format!("{}", line.points));
            });
        }
        ui.space(4);
        let next = RULES.classes.get(game.class() + 1);
        ui.color(Tone::Muted).paragraph(match (place, next) {
            (1..=3, Some(next)) => format!("{} is open now. {}.", next.name, next.text),
            (1..=3, None) => "There is no faster class. Now beat your own times.".into(),
            (4, _) => "One place from the podium. The next cup is yours.".into(),
            _ => "The first three open the next class. Drifts and coins make the difference.".into(),
        });
        if ui.primary().autofocus().button(if place <= 3 { "Go on" } else { "Try again" }).clicked() {
            send.push(Command::Go);
        }
        if ui.quiet().button("Back to the title").clicked() {
            send.push(Command::Menu(menus::Command::Title));
        }
    });
}

pub fn ordinal(place: usize) -> String {
    match place {
        1 => "1st".into(),
        2 => "2nd".into(),
        3 => "3rd".into(),
        _ => format!("{place}th"),
    }
}
