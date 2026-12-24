//! What the player sees over the scene, and from where.
use crate::foes::{Foe, Kind};
use crate::keeper::{PULSE, eye};
use crate::state::{Command, LAST, Phase, State};
use agentengine_game::canvas::Align;
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

const WARM: Color = Color::rgb(1., 0.66, 0.32);
const COLD: Color = Color::rgb(0.42, 1., 0.86);
const INK: Color = Color::rgb(0.03, 0.035, 0.05);

fn number(value: u32) -> String {
    let digits = value.to_string();
    let groups: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().filter_map(|part| std::str::from_utf8(part).ok()).collect();
    groups.join(" ")
}

impl State {
    pub fn show(&self, frame: &mut Frame) {
        let time = frame.time;
        if self.phase == Phase::Title {
            // It swings to and fro where nothing is in the way, and the fire stands beside the menu.
            let angle = real::sin(time * 0.11) * 0.55 - 0.35;
            let from = Vec3::new((real::sin(angle) * 11.) as f32, 3.1, (2. + real::cos(angle) * 11.) as f32);
            let aside = Vec3::new(-real::cos(angle) as f32, 0., real::sin(angle) as f32) * 3.4;
            return frame.look(from, Vec3::new(0., 2.7, 2.) + aside, 50.);
        }
        let Some((player, own)) = self.world.first::<crate::keeper::Player>() else { return };
        let look = &self.view;
        let now = [look.yaw, look.pitch, look.arm, look.side];
        let mut between = [0.; 4];
        for (i, value) in between.iter_mut().enumerate() {
            let mut way = now[i] - look.before[i];
            if i == 0 {
                way = agentengine_game::math::scalar::single::wrapf(way, -180., 180.);
            }
            *value = look.before[i] + way * frame.weight as f32;
        }
        let (mut from, ahead) = eye(frame.place(player).origin, between);
        let shake = f64::from(look.shake * look.shake) * 0.22;
        from += Vec3::new(real::sin(time * 71.) as f32, real::sin(time * 83. + 1.) as f32, 0.) * shake;
        frame.look(from, from + ahead * 10. + Vec3::UP * (real::sin(time * 59.) * shake), 62.);

        let size = frame.size;
        let red = self.hurt_mark as f64 / 26.;
        let low = (0.45 - f64::from(own.health) / 100.).max(0.);
        let edge = (red * 0.55 + low * (0.7 + 0.3 * real::sin(time * 5.))).min(0.8);
        if edge > 0.01 && self.phase != Phase::Won {
            for i in 0..14 {
                let inset = i as f32 * 9.;
                let color = Color::rgb(0.75, 0.05, 0.02).with_alpha(edge * 0.16 * (1. - i as f64 / 14.));
                frame.rect(Rect2 { position: Vec2::ZERO, size: Vec2::new(size.x, 130. - inset) }, color);
                frame.rect(
                    Rect2 { position: Vec2::new(0., size.y - 130. + inset), size: Vec2::new(size.x, 130. - inset) },
                    color,
                );
            }
        }
        if !self.is_played() {
            return;
        }

        // The middle: where it aims, whether it hit, and how hot the caster is.
        let middle = size * 0.5;
        let hot = Color::rgb(1., f64::from(0.85 - own.heat * 0.6), f64::from(0.6 - own.heat * 0.5));
        let gap = 7. + own.kick * 9.;
        let color = if own.jammed > 0 { Color::rgb(1., 0.3, 0.15) } else { Color::WHITE.with_alpha(0.85) };
        for way in [Vec2::new(1., 0.), Vec2::new(-1., 0.), Vec2::new(0., 1.), Vec2::new(0., -1.)] {
            frame.line(middle + way * f64::from(gap), middle + way * f64::from(gap + 8.), 2., color);
        }
        if self.hit_mark > 0 {
            for way in [Vec2::new(1., 1.), Vec2::new(-1., 1.), Vec2::new(1., -1.), Vec2::new(-1., -1.)] {
                frame.line(middle + way * 9., middle + way * 17., 3., WARM);
            }
        }
        if own.heat > 0.02 {
            let bar = Rect2 { position: middle + Vec2::new(-45., 42.), size: Vec2::new(90., 5.) };
            frame.rounded(bar, 2., INK.with_alpha(0.6));
            frame.rounded(Rect2 { size: Vec2::new(90. * own.heat.min(1.), 5.), ..bar }, 2., hot);
            if own.jammed > 0 {
                frame.text_centered("too hot", middle + Vec2::new(0., 52.), 18., hot);
            }
        }

        // Below: life, dash and pulse.
        let left = Vec2::new(48., size.y - 74.);
        frame.rounded(
            Rect2 { position: left - Vec2::new(8., 8.), size: Vec2::new(336., 34.) },
            9.,
            INK.with_alpha(0.7),
        );
        let life = (own.health / 100.).clamp(0., 1.);
        let blood = if life < 0.35 { Color::rgb(1., 0.28, 0.16) } else { WARM };
        if life > 0. {
            frame.rounded(Rect2 { position: left, size: Vec2::new(320. * life, 18.) }, 5., blood);
        }
        frame.text(&format!("{:.0}", own.health.ceil()), left + Vec2::new(344., -4.), 26., Color::WHITE);
        for (i, (name, wait, of)) in [("DASH", own.dash_in, 60), ("PULSE", own.pulse_in, PULSE)].into_iter().enumerate()
        {
            let at = left + Vec2::new(i as f32 * 104., -40.);
            let full = wait == 0;
            let bar = Rect2 { position: at + Vec2::new(0., 20.), size: Vec2::new(92., 4.) };
            frame.text(name, at, 15., Color::WHITE.with_alpha(if full { 0.95 } else { 0.4 }));
            frame.rounded(bar, 2., INK.with_alpha(0.7));
            let part = 1. - wait as f32 / of as f32;
            frame.rounded(
                Rect2 { size: Vec2::new(92. * part, 4.), ..bar },
                2.,
                if full { WARM } else { Color::WHITE.with_alpha(0.5) },
            );
        }
        if own.charge > 0 {
            let at = left + Vec2::new(0., -82.);
            frame.text("OVERCHARGE", at, 20., Color::rgb(1., 0.85, 0.3));
            let bar = Rect2 { position: at + Vec2::new(0., 26.), size: Vec2::new(196. * own.charge as f32 / 480., 5.) };
            frame.rounded(bar, 2., Color::rgb(1., 0.85, 0.3));
        }

        // Above: wave, score, who is left.
        let foes = self.world.all::<Foe>().count() + self.queue.len();
        let top = Vec2::new(48., 34.);
        frame.write(fonts::TITLE, &format!("Wave {} / {LAST}", self.wave.max(1)), top, 34., Color::WHITE, Align::Left);
        let below = match self.phase {
            Phase::Lull => "The fire heals you".to_owned(),
            _ if foes == 1 => "1 foe left".to_owned(),
            _ => format!("{foes} foes left"),
        };
        frame.text(&below, top + Vec2::new(0., 44.), 21., Color::WHITE.with_alpha(0.75));
        frame.text_right(&number(self.score), Vec2::new(size.x - 48., 32.), 38., Color::WHITE);
        if self.combo > 1 {
            let text = format!("x{} in a row", self.combo);
            let fade = (f64::from(self.combo_left) / 60.).min(1.);
            frame.text_right(&text, Vec2::new(size.x - 48., 78.), 22., WARM.with_alpha(fade));
        }
        if let Some((_, foe)) = self.world.all::<Foe>().find(|(_, foe)| foe.kind == Kind::Abbot) {
            let wide = 640.;
            let at = Vec2::new(middle.x - wide / 2., 92.);
            frame.write(fonts::TITLE, "The Drowned Abbot", Vec2::new(middle.x, 48.), 30., COLD, Align::Center);
            frame.rounded(
                Rect2 { position: at - Vec2::new(4., 4.), size: Vec2::new(wide + 8., 20.) },
                7.,
                INK.with_alpha(0.75),
            );
            frame.rounded(
                Rect2 { position: at, size: Vec2::new(wide * (foe.health / 1100.).clamp(0.01, 1.), 12.) },
                4.,
                COLD,
            );
        }
        // A word at the beginning of each phase.
        let (title, line) = match self.phase {
            Phase::Lull if self.wave == 0 => ("Night falls".to_owned(), "Something wakes below the abbey".to_owned()),
            Phase::Lull => (format!("Wave {} is over", self.wave), "Take a breath at the great fire".to_owned()),
            _ if self.wave == LAST => ("The last wave".to_owned(), "He has come for the fire himself".to_owned()),
            _ => (format!("Wave {}", self.wave), "They come through the gates".to_owned()),
        };
        let shown = f64::from(self.since) / 60.;
        let fade = (shown * 3.).min((3. - shown) * 2.).clamp(0., 1.);
        if fade > 0. {
            let at = Vec2::new(middle.x, size.y * 0.23);
            for (aside, color, soft) in [(Vec2::new(2., 3.), INK, INK), (Vec2::ZERO, Color::WHITE, WARM)] {
                frame.write(fonts::TITLE, &title, at + aside, 58., color.with_alpha(fade), Align::Center);
                frame.text_centered(&line, at + aside + Vec2::new(0., 70.), 24., soft.with_alpha(fade));
            }
        }
    }

    pub fn menus(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let end = |ui: &mut Ui, send: &mut Vec<Command>, title: &str, text: &str, again: &str| {
            ui.anchor(Anchor::Center).width(420).id("end").panel(|ui| {
                ui.title(title);
                ui.paragraph(text);
                ui.label(format!("Score {}   Best {}", number(self.score), number(self.best)));
                ui.label(format!("{} foes beaten", self.kills));
                ui.space(8);
                if ui.primary().id("again").button(again).clicked() {
                    send.push(Command::Begin);
                }
                if ui.button("Quit").clicked() {
                    send.push(Command::Quit);
                }
            });
        };
        match self.phase {
            Phase::Title => {
                ui.anchor(Anchor::Left).offset(70, 0).width(430).id("title").panel(|ui| {
                    ui.text_size(76).title("Ember");
                    ui.paragraph(
                        "The abbey is drowned, and its dead are cold. Keep the last fire until dawn: six waves.",
                    );
                    ui.space(6);
                    if ui.primary().autofocus().button("Begin").clicked() {
                        send.push(Command::Begin);
                    }
                    if ui.button("Quit").clicked() {
                        send.push(Command::Quit);
                    }
                    ui.space(6);
                    ui.caption("WASD walk, mouse look, left button shoot");
                    ui.caption("Space jump, Shift dash, right button pulse");
                    ui.caption("A pulse pushes foes away and sends their shots back.");
                    ui.caption("Shoot the red barrels. Mind the heat.");
                });
            }
            Phase::Dead if self.since > 50 => {
                end(ui, send, "The fire is out", &format!("You fell in wave {}.", self.wave), "Once more");
            }
            Phase::Won if self.since > 100 => end(ui, send, "Dawn", "The fire still burns.", "Another night"),
            _ if self.paused => {
                ui.anchor(Anchor::Center).width(340).id("pause").panel(|ui| {
                    ui.heading("Paused");
                    if ui.primary().button("Go on").clicked() || ui.back() {
                        send.push(Command::Pause);
                    }
                    if ui.button("Begin again").clicked() {
                        send.push(Command::Begin);
                    }
                    if ui.button("Quit").clicked() {
                        send.push(Command::Quit);
                    }
                });
            }
            _ => {}
        }
    }
}
