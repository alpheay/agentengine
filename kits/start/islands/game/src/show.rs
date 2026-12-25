//! What one sees and hears when something has happened, and the signs over the game.
use super::places::Tip;
use super::state::{Command, State};
use crate::kit::health::Health;
use crate::kit::moves;
use crate::kit::platforms::Done;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

impl State {
    pub fn show(&mut self, step: &mut Step<Command>, hero: Entity, done: &Done, squashed: &[Vec3]) {
        let feet = self.world.global(hero).origin;
        for prize in &done.taken {
            match prize.kind.as_str() {
                "star" => {
                    step.effect(&mut self.world, "confetti", prize.at);
                    step.stinger("found");
                    step.rumble(0.4, 0.2);
                    self.face(hero, "happy");
                }
                "heart" => _ = step.effect_for(&mut self.world, "healing", feet, 1.2),
                _ => _ = step.effect(&mut self.world, "coin", prize.at),
            }
        }
        for at in squashed {
            step.effect(&mut self.world, "stars", *at + Vec3::UP * 0.6);
            step.sound("hit", *at).pitch = 1.3;
            step.shake(&mut self.world, 0.16, *at);
            step.rumble(0.3, 0.1);
        }
        for (spring, _) in &done.thrown {
            let at = self.world.global(*spring).origin;
            step.effect(&mut self.world, "puff", at + Vec3::UP * 0.3);
            self.face(hero, "surprised");
        }
        for _ in &done.returned {
            step.effect(&mut self.world, "puff", feet);
            step.sound("whoosh", feet);
            self.face(hero, "sad");
        }
        for (flag, _) in &done.reached {
            let at = self.world.global(*flag).origin + Vec3::UP * 2.4;
            step.effect(&mut self.world, "confetti", at);
            self.face(hero, "happy");
            if done.won.is_some() {
                step.stinger("won");
                moves::play(&mut self.world, step, hero, &["dance", "cheer"], 0.2);
            } else if self.rush.is_none() {
                self.menus.saves.checkpoint(step);
            }
        }
        // Behind the title the hero is glad.
        let now = |(at, _): &(u64, &str)| self.menus.playing.is_empty() && step.tick.0 % 600 == *at;
        if let Some((_, what)) = [(120, "wave"), (420, "dance")].into_iter().find(now) {
            moves::play(&mut self.world, step, hero, &[what, "cheer"], 0.2);
        }
        self.mark(hero, feet);
    }

    /// The robot has a face. Another hero may have none.
    fn face(&mut self, hero: Entity, what: &str) {
        if let Some(own) = self.world.get_mut::<Animator>(hero).filter(|own| own.layers.contains_key("face")) {
            own.play_on("face", what, 0.1);
        }
    }

    /// The round shadow lies right below the hero, on whatever is there.
    fn mark(&mut self, hero: Entity, feet: Vec3) {
        let own = Filter { still: true, ..Filter::all() };
        let below = self.physics.ray(feet + Vec3::UP * 0.3, Vec3::DOWN, 30., &own);
        let high = below.map_or(-100., |hit| hit.point.y - feet.y);
        if let Some(mark) = self.world.find("hero.mark").filter(|mark| self.world.parent(*mark) == Some(hero)) {
            self.world.insert(mark, Transform { position: Vec3::UP * f64::from(high), ..Transform::default() });
        }
    }

    /// Everything over the game. What is not named any more goes away by itself.
    pub fn signs(&mut self, hero: Entity) {
        let (coins, stars) = (self.has("coin"), self.has("star"));
        let feet = self.world.global(hero).origin;
        let is_lost = self.menus.is_over() && !self.has_won();
        let hud = &mut self.hud;
        if let Some(run) = &self.rush {
            hud.countdown(run.left.max(0.));
            hud.score(run.score);
        } else if let Some(health) = self.world.get::<Health>(hero) {
            // Whoever has fallen with the last heart stands at the flag again, but it is over.
            hud.hearts(if is_lost { 0. } else { health.left() }, health.most);
        }
        hud.count("coin", coins, None);
        hud.count("star", stars, Some(3));
        // One tip at a time, and none that is behind the hero, where it would cover them.
        let ahead = View::of(&self.world).along(Vec2::new(0., 1.));
        let tips = self.world.all::<Tip>().map(|(entity, tip)| (self.world.global(entity).origin - feet, tip));
        let near = tips.filter(|(way, tip)| way.length() < f64::from(tip.reach) && way.dot(ahead) > 0.4);
        if let Some((way, tip)) = near.min_by(|a, b| a.0.length().total_cmp(&b.0.length())) {
            hud.sign(feet + way, &tip.key, &tip.text);
        }
    }
}
