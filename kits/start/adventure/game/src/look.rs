//! What is seen over the world: hearts, signs, pages, and what bots know of the game.
use super::guardian::{Does, Guardian};
use super::maps::{NAMES, Place};
use super::state::{Command, State};
use crate::kit::health::Health;
use crate::kit::inventory::{self, Bag};
use crate::kit::quest::{self, Quest, Quests, Sign};
use crate::kit::{enemy_flat, numbers, pickup, shop};
use agentengine_game::Cursors;
use agentengine_game::prelude::*;
use agentengine_game::ui::Align;

pub static THEME: Tuning<Theme> = Tuning::new("assets/ui/letter.toml", include_str!("../assets/ui/letter.toml"));
pub static CURSORS: Tuning<Cursors> =
    Tuning::new("assets/ui/cursors-pixel.toml", include_str!("../assets/ui/cursors-pixel.toml"));

impl State {
    /// Whatever stands in the corners, named again in each tick.
    pub fn show(&mut self, _step: &mut Step<Command>) {
        let Some((who, _)) = self.stands() else { return };
        let boss = self.world.first::<Guardian>().filter(|(_, own)| !matches!(own.does, Does::Sleeps | Does::Listens));
        let boss = boss.and_then(|(it, _)| self.world.get::<Health>(it)).map(Health::share);
        if self.waits() || self.menus.is_over() {
            return;
        }
        let (hud, mut food) = (&mut self.hud, None);
        if let Some(own) = self.world.get::<Health>(who) {
            hud.hearts(own.left() / 20., own.most / 20.);
            let eats = |name: &String| ["riceball", "soup", "milk", "fish", "potion", "cake"].contains(&name.as_str());
            let bag = self.world.get::<Bag>(who).filter(|_| own.share() < 0.6 && !self.trip.knows.contains("quick"));
            food = bag.and_then(|bag| bag.quick.iter().position(|name| eats(name) && bag.count(name) > 0));
        }
        if let Some(bag) = self.world.get::<Bag>(who) {
            hud.count("coin", bag.count("coin"), None).at(Anchor::TopLeft);
            if bag.worn.contains_key("bow") {
                hud.count("arrows", bag.count("arrows"), None).at(Anchor::TopLeft).icon("bow");
            }
            let keys = bag.count("key");
            if keys > 0 {
                hud.count("key", keys, None).at(Anchor::TopLeft);
            }
        }
        if let Some(share) = boss {
            hud.boss("The guardian", share);
        }
        if let Some(place) = food {
            self.show_key(&format!("quick-{}", place + 1), "Eat");
        }
    }
}

pub fn draw(state: &State, frame: &mut Frame) {
    if state.menus.playing.is_empty() || state.menus.is_open() {
        return;
    }
    let holds = state.dialogue.holds();
    enemy_flat::draw(&state.world, frame);
    numbers::draw(&state.world, frame);
    if !holds {
        notes(state).draw(&state.world, frame);
        state.hud.draw(frame);
    }
    state.dialogue.draw(&state.world, frame);
    let hero = state.stands().and_then(|(_, at)| frame.at(at + Vec2::new(0., 0.5)));
    state.trip.cover.draw_around(frame, hero);
}

/// What of the tasks is seen now. The story stays in the corner, small tasks only for a while: the journal has them all.
/// Somebody who has one to give has a sign over the head for whoever is near.
fn notes(state: &State) -> Quests {
    let mut notes = state.quests.clone();
    let hero = state.stands().map_or(Vec2::ZERO, |(_, at)| at);
    notes.marks.retain(|mark| mark.sign != Sign::New || (state.place(mark.at) - hero).length() < 10.);
    if !notes.open {
        let files = state.world.files::<Quest>();
        let story = |name: &String| files.get(name).is_none_or(|quest| quest.giver.is_empty());
        // In a room it would lie over a corner of it.
        notes.all.retain(|name, own| own.since < 8. || story(name) && state.trip.room.is_empty());
    }
    notes
}

pub fn ui(state: &State, ui: &mut Ui, send: &mut Vec<Command>) {
    let menus = &state.menus;
    if !menus.playing.is_empty() && !menus.is_open() && !menus.is_over() {
        let world = &state.world;
        let (mut hand, mut trade) = (Vec::new(), Vec::new());
        let holds = state.dialogue.holds();
        if !holds && !shop::is_open(world) {
            let mut notes = notes(state);
            if !notes.open && notes.all.values().any(|own| own.state == quest::State::Open) {
                ui.hud(|ui| {
                    let list = ui.anchor(Anchor::TopRight).width(312).background(Color::hex(0x0e131fa8)).radius(14);
                    list.padding_xy(16, 11).id("tasks").column(|ui| ui.on_picture().column(|ui| notes.list(world, ui)));
                });
                notes.all.clear();
            }
            send.extend(notes.ui(world, ui).into_iter().map(Command::Task));
            let place = world.first::<Place>().filter(|_| state.trip.names > 0. && notes.notices.is_empty());
            if let Some((_, place)) = place.filter(|_| !inventory::is_open(world) && !notes.open) {
                let there = (state.trip.names.min(NAMES - state.trip.names) / 0.35).clamp(0., 1.);
                let down = 200. * there * (2. - there) - 110.;
                ui.hud(|ui| {
                    let name = ui.anchor(Anchor::Top).offset(0., down).align(Align::Center).gap(4);
                    name.id("place").column(|ui| {
                        ui.banner(&place.name);
                        ui.background(Color::hex(0x0e131fa8)).radius(14).padding_xy(14, 5).row(|ui| {
                            ui.color(Color::WHITE).strong().text_size(17).label(&place.text);
                        });
                    });
                });
            }
            inventory::ui(world, ui, &mut hand);
            if !inventory::is_open(world) && !state.quests.holds() && state.trip.goes.is_none() {
                if let Some(who) = state.player() {
                    pickup::prompt(world, who, ui);
                }
                inventory::bar(world, ui, &mut hand);
            }
        }
        shop::ui(world, ui, &mut trade);
        send.extend(hand.into_iter().map(Command::Bag));
        send.extend(trade.into_iter().map(Command::Trade));
        send.extend(state.dialogue.ui(world, ui).into_iter().map(Command::Talk));
    }
    menus.ui(ui, send, Command::Menu);
}
