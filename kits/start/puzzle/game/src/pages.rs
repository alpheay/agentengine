//! What stands over the game: the name of the level, steps and keys, and the page with all levels as small pictures.
use super::level::{self, Level};
use super::show::HINTS;
use super::state::{Command, State, TUNE};
use crate::kit::menus::{self, Page};
use crate::kit::saves::Progress;
use agentengine_game::canvas::Canvas;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Icon, Length, Response};

impl State {
    pub fn pages(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if self.menus.page == Page::Levels {
            self.levels_page(ui, send);
        } else {
            if !self.menus.is_open() && !self.menus.is_over() {
                self.signs(ui);
            }
            self.menus.ui(ui, send, Command::Menu);
        }
    }

    fn signs(&self, ui: &mut Ui) {
        let (level, room) = (self.file(), level::room(&self.world, &self.level));
        plate(ui, Anchor::TopLeft).id("level").gap(0).hud(|ui| {
            ui.caption(room.title);
            ui.heading(&level.title);
        });
        plate(ui, Anchor::TopRight).id("steps").gap(0).align(Align::End).hud(|ui| {
            ui.caption(format!("Three stars: {}", self.within(self.strictness().three)));
            ui.heading(format!("{} {}", self.steps, if self.steps == 1 { "step" } else { "steps" }));
        });
        // While it dances nobody needs a key.
        if self.now.is_won(&self.plan) {
            return;
        }
        let lost = self.now.is_lost(&self.plan);
        plate(ui, Anchor::Bottom).id("keys").gap(12).align(Align::Center).hud(|ui| {
            if !lost && !level.tells.is_empty() {
                ui.scope("tells", |ui| HINTS.line(ui, &level.tells));
            }
            if lost {
                HINTS.line(
                    ui,
                    if self.now.awake {
                        "Oh no, now the dog is awake! {undo} takes the step back."
                    } else {
                        "The battery is empty. {undo} takes a step back, {again} begins again."
                    },
                );
            } else {
                ui.gap(22).row(|ui| {
                    if self.steps == 0 {
                        HINTS.hint(ui, "right+up", "Walk and push");
                    }
                    HINTS.hint(ui, "undo", "Take back");
                    HINTS.hint(ui, "again", "Begin again");
                    HINTS.hint(ui, "hint", "Hint");
                });
            }
        });
    }

    /// All levels, room by room.
    fn levels_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let (progress, levels) = (Progress::of(ui), level::all(&self.world));
        let reached = |level: &Level| progress.levels.get(&level.title).cloned().unwrap_or_default();
        let won = levels.iter().filter(|(_, level)| reached(level).won > 0).count();
        // Here the keys begin: the level that is played, or the first one that waits.
        let here = levels.iter().position(|(_, level)| level.title == self.menus.playing);
        let here = here.or(levels.iter().position(|(_, level)| reached(level).won == 0)).unwrap_or(0);
        let stars: u32 = levels.iter().map(|(_, level)| reached(level).stars).sum();
        let size = ui.size();
        let wide = (size.x - 60.).min(1080.);
        ui.anchor(Anchor::Center).id("dim").canvas(size.x, size.y, |canvas, size| {
            canvas.draw_rect(Rect2::new(Vec2::ZERO, size), Color::hex(0x2a1f3cb0), true, 1., false);
        });
        // The level under the pointer or with the focus.
        let mut shown = "";
        ui.anchor(Anchor::Center).offset(0., 14.).id("levels").width(wide).max_height(size.y - 74.).panel(|ui| {
            let up = f64::from(ui.theme().space.padding) + 20.;
            ui.anchor(Anchor::Top).offset(0., -up).banner("Levels");
            ui.space(10);
            ui.gap(8).align(Align::Center).row(|ui| {
                for (i, ease) in TUNE.ease.iter().enumerate() {
                    if ui.selected(i == self.ease).button(&ease.name).clicked() {
                        send.push(Command::Ease(i));
                    }
                }
                ui.caption(&self.strictness().about);
                ui.spacer();
                ui.color(Color::hex(GOLD)).icon(Icon::Star);
                ui.strong().label(format!("{stars} of {}", levels.len() * 3));
            });
            ui.id("all").scroll(|ui| {
                ui.gap(8).padding(5).column(|ui| {
                    let mut from = 0;
                    while from < levels.len() {
                        let room = level::room(&self.world, &levels[from].0);
                        let same = |(name, _): &&(String, Level)| level::room(&self.world, name).title == room.title;
                        let many = levels[from..].iter().take_while(same).count();
                        ui.heading(&room.title);
                        let columns = ((wide - 40.) / 166.) as usize;
                        ui.id(&room.title).gap(10).grid(columns.max(2), |ui| {
                            for (i, (_, level)) in levels.iter().enumerate().skip(from).take(many) {
                                // Two may be left out, so that nobody is stuck in one.
                                if i == here {
                                    ui.autofocus();
                                }
                                let card = self.card(ui, i, level, room.color, i < won + 3, reached(level).stars);
                                if card.clicked() {
                                    send.push(Command::Menu(menus::Command::Play(level.title.clone())));
                                }
                                if card.hovered() || card.focused() && shown.is_empty() {
                                    shown = &level.title;
                                }
                            }
                        });
                        from += many;
                    }
                });
            });
            ui.gap(16).align(Align::Center).row(|ui| {
                if ui.id("back").min_width(150).icon_before(Icon::Left).button("Back").clicked() || ui.back() {
                    send.push(Command::Menu(menus::Command::Back));
                }
                ui.id("shown").strong().label(shown);
            });
        });
    }
    fn card(&self, ui: &mut Ui, i: usize, level: &Level, floor: Color, open: bool, stars: u32) -> Response {
        ui.id(&level.title).disabled(!open).width(158.).padding_xy(8, 8);
        ui.clickable(&level.title, |ui| {
            ui.width(Length::Grow(1.)).gap(4).align(Align::Center).column(|ui| {
                ui.canvas(132., 84., |canvas, size| small(&self.world, canvas, size, level, floor));
                ui.gap(3).align(Align::Center).row(|ui| {
                    ui.strong().label((i + 1).to_string());
                    ui.space(4);
                    for star in 0..if open { 3 } else { 0 } {
                        ui.color(Color::hex(if star < stars { GOLD } else { 0x7a6f8a55 }))
                            .text_size(17)
                            .icon(Icon::Star);
                    }
                    if !open {
                        ui.icon(Icon::Lock);
                    }
                });
            });
        })
    }
}

/// A plate below signs, like the panels of the pages. Letters right on the picture get lost over snow and walls.
fn plate(ui: &mut Ui, anchor: Anchor) -> &mut Ui {
    ui.anchor(anchor).background(Color::hex(0xfff6e4ec)).radius(14).padding_xy(16, 10)
}

const GOLD: u32 = 0xe89a12ff;

/// The map of a level as a small picture. It needs no file, so a new level has one at once.
fn small(world: &World, canvas: &mut Canvas, size: Vec2, level: &Level, floor: Color) {
    let Ok((plan, now)) = level.plan(0) else { return };
    let (wide, high) = plan.size();
    // Without the walls around it.
    let side = (size.x / (wide - 2) as f32).min(size.y / (high - 2) as f32);
    let corner = size * 0.5 - Vec2::new(wide as f32, high as f32) * f64::from(side * 0.5);
    let middle = |at: usize| corner + Vec2::new((at % wide) as f32 + 0.5, (at / wide) as f32 + 0.5) * f64::from(side);
    let mut square = |at: usize, part: f32, color: Color| {
        let half = Vec2::new(side, side) * f64::from(part * 0.5);
        canvas.draw_rect(Rect2::new(middle(at) - half, half * 2.), color, true, 1., false);
    };
    let color = |kind: char| level::thing(world, kind).map_or(Color::WHITE, |thing| thing.color);
    for (at, ground) in plan.cells.iter().enumerate().filter(|(at, _)| plan.is_inside(at % wide, at / wide)) {
        let tone = if (at % wide + at / wide) % 2 == 0 { 1. } else { 0.92 };
        square(at, 1.02, if ground.ice { Color::hex(0xc4e9fcff) } else { floor } * tone);
        if ground.solid {
            square(at, 1.02, Color::hex(if ground.quiet { 0x9a7fd0ff } else { 0x8a6450ff }));
        }
        if let Some(kind) = ground.mark {
            square(at, 0.86, color(kind));
            square(at, 0.6, floor);
        }
        for (what, part) in [(ground.button, 0.4), (ground.door, 0.8)] {
            if let Some(what) = what {
                square(
                    at,
                    part,
                    Color::hex(match what {
                        '(' => 0xe9503fff,
                        '[' => 0x3f8fe9ff,
                        _ => 0xf2c037ff,
                    }),
                );
            }
        }
        if ground.socket {
            square(at, 0.5, Color::hex(0x35c795ff));
        }
    }
    for at in &now.rugs {
        square((*at).into(), 0.8, Color::hex(0xd8574aff));
    }
    for (at, kind) in now.things.iter().zip(&plan.kinds) {
        square((*at).into(), 0.72, Color::hex(0x2c2433ff));
        square((*at).into(), 0.56, color(*kind));
    }
    for (at, color) in now.robots.iter().zip([0xffb62eff, 0xf4f4f8ff]) {
        canvas.draw_circle(middle((*at).into()), side * 0.42, Color::hex(0x2c2433ff), true, 1., true);
        canvas.draw_circle(middle((*at).into()), side * 0.32, Color::hex(color), true, 1., true);
    }
}
