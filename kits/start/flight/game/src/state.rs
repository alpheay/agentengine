//! The game: what it knows, what changes it, and in which order a tick goes.
use super::course::{Course, Slides};
use super::race::{Flyer, Pilot, RULES, Race};
use super::view;
use crate::kit::flight::Wish;
use crate::kit::hud::Hud;
use crate::kit::menus::{self, Menus, Outcome, Page};
use crate::kit::{ambience, engines};
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Length};
use std::cell::Cell;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub menus: Menus,
    pub hud: Hud,
    pub race: Race,
    /// What the player has chosen: a class of `assets/rules.toml`, and to fly alone.
    pub class: usize,
    pub free: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Class(usize),
    Menu(menus::Command),
}

impl Game for State {
    const NAME: &str = "flight";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Slipstream".into();
        settings.quick_effects = true;
        settings.tables.push(&RULES);
        settings.overlays.push("way".into());
        let keys = &mut settings.bindings;
        keys.group("Flying");
        // The engine always gives all it has, so W and S are free for up and down.
        keys.axis("steer", ["a/d", "left/right", "pad left x"]).label("steer", "Left/Right");
        keys.axis("climb", ["s/w", "down/up", "pad left y"]).label("climb", "Down/Up");
        keys.axis("roll", ["q/e", "pad left shoulder/pad right shoulder"]).label("roll", "Roll left/Roll right");
        keys.axis("throttle", ["ctrl/none", "mouse right/none", "pad left trigger/pad right trigger"])
            .label("throttle", "Brake/");
        keys.action("boost", ["space", "shift", "mouse left", "pad south", "pad right trigger"])
            .label("boost", "Boost");
        menus::settings(settings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
        types.files::<Pilot>("pilots").add::<Flyer>().add::<Slides>().add_maker::<Course>();
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let mut own = Self {
            world: start.load(start.scene.as_ref().unwrap_or(&menus::TABLE.scene))?,
            physics: Physics::new(),
            menus,
            hud: Hud::default(),
            race: Race::default(),
            class: start.kept("class").unwrap_or(0),
            free: false,
        };
        own.arrive(start)?;
        Ok(own)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => {
                    look.turn(&mut self.world);
                    self.race.hand = 1.;
                }
                Command::Class(class) => {
                    self.class = (*class).min(RULES.classes.len() - 1);
                    step.keep("class", self.class);
                }
                // Both of them choose a course first.
                Command::Menu(menus::Command::Entry(name)) => {
                    self.free = name == "free";
                    self.menus.obey(&menus::Command::Open(Page::Levels), step);
                }
                Command::Menu(command) => self.menus.obey(command, step),
            }
        }
        if self.menus.step(&mut self.world, step)
            && let Err(fault) = self.arrive(&mut step.start(0, None))
        {
            step.fault(fault);
        }
        // Behind the title and the result they fly on.
        if self.menus.is_paused() && self.menus.page != Page::End && !self.menus.playing.is_empty() {
            return;
        }
        self.hud.step(step.seconds);
        self.race.step(&mut self.world, step, &mut self.physics);
        if self.race.is_over(&self.world) && !self.menus.is_over() {
            self.finish(step);
        }
        engines::step(&mut self.world, step);
        ambience::step(&mut self.world, step);
        view::step(self, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) || self.race.is_over(&self.world) {
            return;
        }
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        send.extend(Gaze::read(&self.world, input).filter(|_| self.race.clock >= 0.).map(Command::Look));
    }
    fn mouse(&self) -> Mouse {
        if self.menus.is_open() { Mouse::Visible } else { Mouse::Captured }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        if !self.menus.is_open() {
            view::draw(self, frame);
            self.hud.draw(frame);
        }
    }
    /// The pages are those of `system/menus`. That of the courses asks how hard it shall be, too.
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let chosen = Cell::new(None);
        let classes = |ui: &mut Ui| {
            if self.free {
                return;
            }
            ui.gap(10).align(Align::Center).id("class").row(|ui| {
                for (i, class) in RULES.classes.iter().enumerate() {
                    if ui.selected(i == self.class).min_width(96).button(&class.name).clicked() {
                        chosen.set(Some(i));
                    }
                }
                ui.width(Length::Grow(1.)).label(&RULES.classes[self.class].about);
            });
        };
        self.menus.ui_below(ui, send, Command::Menu, &classes);
        send.extend(chosen.get().map(Command::Class));
    }

    /// One race on the first course, or on that of `agentengine playtest --scene belt`. Only the last place is lost.
    fn playtest(&self, bot: &mut Bot) {
        let (over, place) = (self.race.is_over(&self.world), self.race.place());
        bot.won(over && place <= 3);
        bot.lost(over && place > 3);
        let Some((player, flyer)) = self.race.player.zip(self.race.flyer(&self.world)) else {
            let title = self.menus.page == Page::Title;
            return bot.plan(|bot| bot.click(if title { "title/entries/race" } else { "levels/all/valley" }));
        };
        bot.progress(flyer.way);
        bot.value("place", place as f64);
        bot.value("missed", flyer.missed);
        bot.value("crashes", flyer.crashes);
        bot.value("seconds", self.race.clock);
        bot.plan(|bot| {
            let wish = self.race.wish(&self.world, player, Vec2::ZERO, true).unwrap_or_default();
            bot.push("steer", wish.turn.y());
            bot.push("climb", wish.turn.x());
            if wish.boost {
                bot.press("boost");
            }
        });
    }
}

impl State {
    /// Another scene is there: put everybody into it.
    fn arrive(&mut self, start: &mut Start) -> Result<()> {
        (self.physics, self.hud) = (Physics::new(), Hud::default());
        let plays = !self.menus.playing.is_empty();
        self.race = Race::begin(start, &mut self.world, self.class, self.free && plays, plays)?;
        self.race.best = start.kept(&self.race.key());
        view::arrive(self);
        Ok(())
    }

    /// Over the line. The first three have done it, and the last one tries again.
    fn finish(&mut self, step: &mut Step<Command>) {
        let Some((player, flyer)) = self.race.player.zip(self.race.flyer(&self.world)) else { return };
        let place = self.race.place();
        let outcome = Outcome::new()
            .title(["First!", "Second", "Third", "Last"][(place - 1).min(3)])
            .text(self.race.gaps(&self.world))
            .time(self.race.clock)
            .count_of("Rings in the middle", flyer.perfect, self.race.rings.len() as u32 * self.race.laps)
            .count("Close calls", flyer.near);
        step.stinger(if place <= 3 { "won" } else { "lost" });
        if place <= 3 {
            let at = self.world.global(player).origin;
            step.effect(&mut self.world, "confetti", at);
            self.menus.win(step, outcome.stars(4 - place as u32));
        } else {
            self.menus.lose(step, outcome);
        }
    }
}
