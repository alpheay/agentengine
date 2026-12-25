//! What the pages have beside those of `assets/menus.toml`: the choice of a hero on the title, and the fire.
use super::hero::{self, Choice, Hero, RULES};
use super::state::{Command, State};
use crate::kit::enemy::Level;
use crate::kit::icons;
use crate::kit::menus::Page;
use crate::kit::prompts::Prompts;
use agentengine_game::prelude::*;
use agentengine_game::ui::Tone;

const LEVELS: [Level; 3] = [Level::Easy, Level::Normal, Level::Hard];
const HINTS: Prompts = Prompts::new(26.);
/// The keys on the title, in two rows.
const KEYS: [&[(&str, &str)]; 2] = [
    &[("right+ahead", "Walk"), ("sprint", "Run"), ("dodge", "Dodge"), ("use", "Use")],
    &[("strike", "Strike"), ("heavy", "Hard"), ("block", "Block"), ("lock", "Look at a foe")],
];

impl State {
    pub fn pages(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if self.rests && !self.menus.is_paused() {
            return self.fire_page(ui, send);
        }
        self.menus.ui(ui, send, Command::Menu);
        if self.menus.page == Page::Title && self.menus.goes.is_none() && self.menus.asks.is_none() {
            self.choice_page(ui, send);
        }
    }

    /// Who goes down, and how hard it is.
    fn choice_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let mut choice = self.choice.clone();
        let all = hero::all(&self.world);
        // In a small window there is no room for all of them in one row.
        let is_small = ui.size().x < 1150.;
        ui.anchor(Anchor::BottomRight).id("choice").width(if is_small { 480 } else { 700 }).gap(8).panel(|ui| {
            if is_small {
                ui.row(|ui| choose_hero(ui, &all, &mut choice));
                ui.row(|ui| choose_level(ui, &mut choice));
            } else {
                ui.row(|ui| {
                    choose_hero(ui, &all, &mut choice);
                    ui.space(24);
                    choose_level(ui, &mut choice);
                });
            }
            if let Some((_, hero)) = all.iter().find(|(name, _)| *name == choice.hero) {
                // Room for two lines always, or the panel jumps when another one is chosen.
                let text = format!("{} {}", hero.text, choice.ease().text);
                ui.min_height(38).color(Tone::Muted).text_size(13).paragraph(text);
            }
            if ui.size().y >= 560. {
                for (row, keys) in KEYS.iter().enumerate() {
                    ui.id(format!("keys-{row}")).gap(14).row(|ui| {
                        for (key, does) in *keys {
                            ui.color(Tone::Muted).text_size(13);
                            HINTS.hint(ui, key, does);
                        }
                    });
                }
            }
        });
        if choice != self.choice {
            send.push(Command::Choose(choice));
        }
    }

    /// The one who was chosen steps into the light.
    pub fn show_choice(&mut self, step: &mut Step<Command>) {
        for (name, _) in hero::all(&self.world) {
            let Some(who) = self.world.find(&name) else { continue };
            let chosen = name == self.choice.hero;
            if chosen {
                crate::kit::moves::play(&mut self.world, step, who, &["cheer", "taunt"], 0.2);
            }
            let at = self.world.global(who).origin;
            if let Some(light) = self.world.find("chosen").filter(|_| chosen)
                && let Some(place) = self.world.get_mut::<Transform>(light)
            {
                (place.position.x, place.position.z) = (at.x, at.z);
            }
        }
    }

    /// What the gold is for. The fire has healed him already.
    fn fire_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::Center).id("fire").width(520).gap(10).panel(|ui| {
            ui.heading("The fire");
            ui.color(Tone::Muted).label(format!("You are whole again. Gold: {}", self.run.gold));
            ui.divider();
            for one in &RULES.get().upgrades {
                let price = self.run.price(one);
                ui.row(|ui| {
                    icons::show(ui, &one.icon, 28., Color::hex(0xe8dcc4ff));
                    ui.grow(1).gap(2).column(|ui| {
                        ui.strong().label(&one.label);
                        ui.color(Tone::Muted).caption(&one.text);
                    });
                    let label = price.map_or("All bought".into(), |price| format!("{price} gold"));
                    ui.id(&one.name).width(130).enabled(price.is_some_and(|price| price <= self.run.gold));
                    if ui.button(label).clicked() {
                        send.push(Command::Buy(one.name.clone()));
                    }
                });
            }
            ui.divider();
            if ui.id("rise").primary().autofocus().button("Go on").clicked() || ui.back() {
                send.push(Command::Rise);
            }
        });
    }
}

fn choose_hero(ui: &mut Ui, all: &[(String, Hero)], choice: &mut Choice) {
    for (name, hero) in all {
        ui.grow(1).id(name);
        let chosen = *name == choice.hero;
        if ui.selectable(&hero.name, chosen).clicked() {
            choice.hero.clone_from(name);
            if chosen {
                // Enter once more goes down with him.
                ui.focus("title/entries/play");
            }
        }
    }
}

fn choose_level(ui: &mut Ui, choice: &mut Choice) {
    for level in LEVELS {
        let ease = Choice { level, ..Choice::default() }.ease();
        ui.grow(1).id(&ease.name);
        if ui.selectable(&ease.name, level == choice.level).clicked() {
            choice.level = level;
        }
    }
}
