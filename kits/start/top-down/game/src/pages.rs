//! What the player sees over the picture: the signs at the edges, the names of the days, and the cards to choose from.
use super::camp::TUNE;
use super::nights::{EVENING, GUST, LEVELS, Phase, TABLE};
use super::ranger::GIFTS;
use super::state::{Command, State};
use super::wild::Deadwood;
use crate::kit::enemy::Enemy;
use crate::kit::health::Health;
use crate::kit::pickup::{self, Usable};
use crate::kit::{icons, moves};
use agentengine_game::canvas::Align as Side;
use agentengine_game::fonts;
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Length};

const GOLD: Color = Color::hex(0xffc65cff);

fn is_shot(command: &Command) -> bool {
    matches!(command, Command::Shoot)
}

impl State {
    /// The signs of this tick.
    pub fn show(&mut self, step: &mut Step<Command>) {
        let Some(who) = self.player() else { return };
        let (Some(health), at) = (self.world.get::<Health>(who).cloned(), self.at(Some(who))) else { return };
        let (run, fuel, is_night) = (&self.run, self.fuel(), self.is_night());
        let left = self.foes_left();
        // How far a mark is away counts from the ranger, not from the eye above him.
        self.hud.me(at);
        self.hud.bar("health", health.share()).text(&format!("{:.0}", health.left()));
        self.hud.bar("fuel", fuel);
        self.hud.count("log", run.wood, None);
        self.hud.count("leaf", run.herbs, None);
        self.hud.bar("storm", run.storm).at(Anchor::BottomLeft);
        let ready = 1. - run.ember as f32 / (TUNE.get().ember.rest * 60.);
        self.hud.bar("ember", ready.clamp(0., 1.)).at(Anchor::BottomLeft);
        if run.phase == Phase::Night {
            self.hud.count("skull", left as u32, None).at(Anchor::TopRight);
        }
        let nights = TABLE.get().nights.len() as u32;
        if !run.endless {
            self.hud.count(if is_night { "moon" } else { "sun" }, run.night, Some(nights)).at(Anchor::TopRight);
        }
        if run.phase == Phase::Day {
            self.hud.countdown(f64::from(TUNE.get().day.lasts) - f64::from(run.ticks) * Tick::DT);
        }
        if let Some(it) = pickup::nearest(&self.world, who).filter(|_| run.chops.is_none())
            && let Some(own) = self.world.get::<Usable>(it)
        {
            let text = own.text.clone();
            // Over the crown of a tree, or nobody would see what he chops.
            let up = if self.world.has::<Deadwood>(it) { 2. } else { 0.8 };
            self.hud.sign(pickup::middle(&self.world, it) + Vec3::UP * up, "use", &text);
        }
        if run.phase == Phase::Day
            && let Some(find) = self.find()
        {
            let place = self.at(Some(find));
            self.hud.mark("find", place + Vec3::UP * 1.4).point();
        }
        let evening = ((TUNE.get().day.lasts - EVENING) * 60.) as u32;
        let is_late = is_night || run.phase == Phase::Day && run.ticks > evening;
        if (at.length() > 14. && is_late) || fuel < 0.3 {
            self.hud.mark("fire", self.at(self.world.find("fire")) + Vec3::UP * 1.6).point();
        }
        if health.share() < 0.4 && run.herbs > 0 {
            self.hud.hint("drink", "Eat a herb");
        } else if let Some((key, does)) = self.teach(step, who) {
            self.hud.hint(key, does);
        }
    }

    /// The first minutes explain themselves: one thing after the other, each until it was done.
    fn teach(&mut self, step: &Step<Command>, who: Entity) -> Option<(&'static str, &'static str)> {
        let near = self.foes().filter(|(_, away)| away.length() < 13.).count();
        let (run, is_day) = (&self.run, self.run.phase == Phase::Day);
        let walks = self.world.get::<Character>(who).is_some_and(|own| own.velocity.length() > 1.);
        let rolls = ["dodge", "dodge_back", "dodge_left", "dodge_right"]
            .iter()
            .any(|name| moves::shows(&self.world, who, name));
        // The key, what it does, whether it is time for it, and whether the player does it.
        let (key, does, is_time, is_done) = match run.lesson {
            0 => ("right+ahead", "Walk", true, walks),
            1 => ("shoot", "Hold to draw the bow, and let it shoot", true, step.commands.iter().any(is_shot)),
            2 => ("dodge", "Roll: nothing hurts you", true, rolls),
            3 => ("use", "Hold to chop the dead trees", is_day && self.is_at_tree(), run.chops.is_some()),
            4 => ("ember", "Throw embers at a pack", near > 1, run.ember > 0),
            5 => ("storm", "Storm of arrows", run.storm >= 1. && near > 0, run.falls.is_some()),
            // Whoever knows all is only told when it would help.
            _ => ("storm", "Storm of arrows", run.storm >= 1. && near > 4, false),
        };
        if is_done {
            self.run.tried += 1;
            if self.run.tried > 10 {
                (self.run.lesson, self.run.tried) = (self.run.lesson + 1, 0);
            }
        }
        // Who only looks on, needs none of it.
        (is_time && self.run.pilot == 0).then_some((key, does))
    }

    /// Who still fights against the camp, and how far it is from the ranger to him.
    fn foes(&self) -> impl Iterator<Item = (Entity, Vec3)> {
        let at = self.at(self.player());
        let living =
            |who: &Entity| self.world.get::<Health>(*who).is_some_and(|own| !own.is_down() && own.team != "us");
        self.world.all::<Enemy>().map(|(who, _)| who).filter(living).map(move |who| (who, self.at(Some(who)) - at))
    }

    /// Arrows at the edge of the window tell from where the next ones come.
    pub fn draw_far_foes(&self, frame: &mut Frame) {
        if !self.is_night() || !self.run.cards.is_empty() {
            return;
        }
        let (size, middle) = (frame.size, frame.size * 0.5);
        let inner = Rect2::new(Vec2::splat(20.), size - Vec2::splat(40.));
        let mut far: Vec<Vec3> = self
            .foes()
            .filter(|(who, _)| !frame.at(self.at(Some(*who)) + Vec3::UP * 0.6).is_some_and(|at| inner.has_point(at)))
            .map(|(_, away)| away)
            .collect();
        far.sort_by(|one, other| one.length().total_cmp(&other.length()));
        for away in far.into_iter().take(6) {
            // North is up in the picture. From the middle to the edge, a little inside of it.
            let way = Vec2::new(away.x, away.z).normalized();
            let room = middle - Vec2::splat(34.);
            let at = middle + way * (room.x() / way.x().abs().max(1e-6)).min(room.y() / way.y().abs().max(1e-6));
            let near = (1.3 - away.length() / 45.).clamp(0.35, 1.);
            let side = Vec2::new(-way.y, way.x);
            for (large, color) in [(1.35, Color::hex(0x0e131fff)), (1., Color::hex(0xff6a62ff))] {
                let shape = [way * 15., side * 11. - way * 8., way * -3., side * -11. - way * 8.];
                let shape = shape.map(|corner| at + corner * (large * (0.75 + 0.5 * near)));
                frame.canvas.draw_colored_polygon(&shape, color.with_alpha(near), &[], None);
            }
        }
    }

    /// The name of a day and of a night when it begins. Behind cards it is dark, and over them stands what they are for.
    pub fn draw_page(&self, frame: &mut Frame) {
        let size = frame.size;
        if self.run.gust > 0 {
            // White comes fast, and goes slowly.
            let part = f64::from(self.run.gust) / f64::from(GUST) * 3.;
            let seen = if part < 1. { part * part } else { ((3. - part) * 0.5).powi(2) };
            frame.rect(Rect2::new(Vec2::ZERO, size), Color::hex(0xe9f1fbff).with_alpha(seen));
        }
        if self.run.cards.is_empty() {
            let name = match self.run.phase {
                Phase::Day => format!("Day {}", self.run.night),
                Phase::Night if self.run.endless => "The long night".into(),
                Phase::Night => self.run.night().name,
                Phase::Dawn if self.run.is_last() => "The first snow".into(),
                Phase::Dawn => "You have made it".into(),
                Phase::Dusk => return,
            };
            let seconds = f64::from(self.run.ticks) * Tick::DT;
            let seen = (seconds * 2.).min((3.2 - seconds) * 1.5).clamp(0., 1.);
            let at = Vec2::new(size.x * 0.5, size.y * 0.24);
            for (off, color) in [(3., Color::hex(0x0b0d14ff)), (0., Color::hex(0xfff3d6ff))] {
                let color = color.with_alpha(seen);
                frame.write(fonts::TITLE, &name, at + Vec2::splat(off), 68., color, Side::Center);
            }
            return;
        }
        let seen = (f64::from(self.run.lie) / 12.).min(1.);
        frame.rect(Rect2::new(Vec2::ZERO, size), Color::hex(0x0b0d14ff).with_alpha(0.72 * seen));
        let (title, text) = if self.run.level.is_empty() {
            ("How hard shall it be?", "It can only be chosen now.")
        } else {
            ("Choose one", "It stays with you to the end.")
        };
        let top = Vec2::new(size.x * 0.5, size.y * 0.5 - 270.);
        frame.write(fonts::TITLE, title, top, 54., GOLD, Side::Center);
        frame.write(fonts::TEXT, text, top + Vec2::new(0., 70.), 24., Color::hex(0xe8dcc2ff), Side::Center);
    }

    /// Three cards beside each other.
    pub fn cards(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if self.run.cards.is_empty() {
            return;
        }
        ui.anchor(Anchor::Center).offset(0., 30.).id("cards").gap(22).row(|ui| {
            for (index, name) in self.run.cards.iter().enumerate() {
                let (icon, text, of) = self.card(name);
                let card = ui.id(index).width(250).height(290).padding(20);
                let chosen = card.clickable(name, |ui| {
                    ui.width(Length::Grow(1.)).align(Align::Center).gap(12).column(|ui| {
                        icons::show(ui, &icon, 84., GOLD);
                        ui.heading(name);
                        ui.height(74).text_align(Align::Center).paragraph(&text);
                        if let Some((has, most)) = of.filter(|(_, most)| *most > 1) {
                            ui.label(format!("{} of {most}", has + 1));
                        }
                    });
                });
                if chosen.clicked() {
                    send.push(Command::Pick(index as u32));
                }
            }
        });
    }

    /// The picture and the text of a card, and how often one has it already.
    fn card(&self, name: &str) -> (String, String, Option<(u32, u32)>) {
        if let Some(level) = LEVELS.get().levels.iter().find(|level| level.name == name) {
            return (level.icon.clone(), level.text.clone(), None);
        }
        let gift = GIFTS.get().gifts.iter().find(|gift| gift.name == name);
        let has = self.run.gifts.iter().filter(|own| *own == name).count() as u32;
        gift.map_or_else(Default::default, |gift| (gift.icon.clone(), gift.text.clone(), Some((has, gift.most))))
    }
}
