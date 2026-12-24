//! Who comes out of the gates, and what they do.
use crate::keeper::{Player, facing, on_ground, turn};
use crate::state::{Command, State};
use agentengine_game::nav::Goal;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Kind {
    /// Runs up and strikes.
    #[default]
    Husk,
    /// Keeps its distance and throws.
    Spitter,
    /// Slow. Its blow shakes the ground.
    Brute,
    /// The last one.
    Abbot,
}

/// What somebody does, with the ticks that are left of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Act {
    /// On the way to the player, or to a place from where to throw.
    #[default]
    Hunt,
    /// Lifts the arm. The player can see what comes.
    Wind(u32),
    Strike(u32),
    Rest(u32),
    /// Was hit.
    Reel(u32),
}

#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Foe {
    pub kind: Kind,
    pub health: f32,
    pub damage: f32,
    /// From how far away it strikes or throws, in metres.
    pub reach: f32,
    /// Ticks from lifting the arm to the blow.
    pub wind: u32,
    pub score: u32,
    pub act: Act,
    /// Ticks until it can throw again, or thinks again about where to stand.
    pub throw_in: u32,
    pub think_in: u32,
    /// Ticks for which it still glows from a hit.
    pub glow: u32,
    /// Of the abbot: how often it has called others.
    pub calls: u32,
}

/// Within the four gates.
const GATES: [Vec3; 4] =
    [Vec3::new(8., 2.4, -23.5), Vec3::new(-23.5, 0., 11.), Vec3::new(23.5, 0., 1.), Vec3::new(-5., 0., 23.5)];

impl State {
    /// Somebody new in one of the gates, not the one next to the player.
    pub fn arrive(&mut self, step: &mut Step<Command>, kind: Kind) {
        let feet = self.player().map_or(Vec3::ZERO, |(_, feet, _)| feet);
        let far: Vec<Vec3> = GATES.into_iter().filter(|gate| gate.distance_to(feet) > 9.).collect();
        let Some(gate) = self.random.pick(&far).copied() else { return };
        let at = gate + Vec3::new(self.random.range(-1., 1.) as f32, 0.02, self.random.range(-1., 1.) as f32);
        let prefab = match kind {
            Kind::Husk => "husk",
            Kind::Spitter => "spitter",
            Kind::Brute => "brute",
            Kind::Abbot => "abbot",
        };
        let place = Transform { rotation: facing(-gate), ..Transform::at(at) };
        let Some(who) = step.spawn(&mut self.world, prefab, prefab, place) else { return };
        if let Some(walker) = self.world.get_mut::<Walker>(who) {
            walker.speed *= 1. + 0.05 * self.wave.saturating_sub(1) as f32;
        }
        if let Some(foe) = self.world.get_mut::<Foe>(who) {
            foe.throw_in = 60;
            // Later ones are tougher and faster.
            let more = self.wave.saturating_sub(1) as f32;
            if kind != Kind::Abbot {
                foe.health *= 1. + 0.12 * more;
                foe.wind = (foe.wind as f32 * (1. - 0.05 * more)) as u32;
            }
        }
    }

    pub fn foes(&mut self, step: &mut Step<Command>) {
        let Some((player, feet, _)) = self.player() else { return };
        // On a crate or a wall nobody can walk to the player: then they come as near as they can.
        let ground = self.navigation.mesh.nearest(feet).filter(|at| at.distance_to(feet) < 0.5);
        let ground = ground.filter(|at| self.navigation.mesh.reachable(Vec3::new(0., 0., 5.), *at).is_ok());
        self.stood = ground.unwrap_or(self.stood);
        let chase = if ground.is_some() { Goal::from(player) } else { self.stood.into() };
        for me in self.world.having::<(&Foe, &Transform, &Walker)>() {
            let (Some(mut foe), Some(place)) =
                (self.world.get::<Foe>(me).cloned(), self.world.get::<Transform>(me).copied())
            else {
                continue;
            };
            let size = f64::from(place.scale.y);
            let to = feet - place.position;
            let (far, high) = (on_ground(to).length(), f64::from(to.y));
            let eyes = place.position + Vec3::UP * (1.6 * size);
            let sees = || {
                let way = feet + Vec3::UP * 1.2 - eyes;
                self.physics.ray(eyes, way, way.length() as f32, &Filter::on("default")).is_none()
            };
            foe.throw_in = foe.throw_in.saturating_sub(1);
            foe.think_in = foe.think_in.saturating_sub(1);
            foe.glow = foe.glow.saturating_sub(1);
            let near = far < f64::from(foe.reach) && high.abs() < 1.4 * size;
            let mut goal = None;
            let mut stop = true;
            foe.act = match foe.act {
                _ if !self.is_played() => Act::Hunt,
                Act::Hunt => {
                    stop = false;
                    match foe.kind {
                        Kind::Spitter => {
                            let clear = far < f64::from(foe.reach) && sees();
                            if foe.think_in == 0 {
                                foe.think_in = 45;
                                goal = Some(self.stand(place.position, feet, player, clear));
                            }
                            if clear && foe.throw_in == 0 { Act::Wind(foe.wind) } else { Act::Hunt }
                        }
                        Kind::Abbot if foe.throw_in == 0 && far > 5. && sees() => Act::Wind(foe.wind + 20),
                        _ => {
                            goal = Some(chase);
                            if near { Act::Wind(foe.wind) } else { Act::Hunt }
                        }
                    }
                }
                Act::Wind(0) => {
                    self.strike(step, me, &mut foe, &place, feet);
                    Act::Strike(14)
                }
                Act::Strike(0) => Act::Rest(if foe.kind == Kind::Husk { 26 } else { 40 }),
                Act::Rest(0) | Act::Reel(0) => Act::Hunt,
                Act::Wind(left) => Act::Wind(left - 1),
                Act::Strike(left) => Act::Strike(left - 1),
                Act::Rest(left) => Act::Rest(left - 1),
                Act::Reel(left) => Act::Reel(left - 1),
            };
            if let Some(walker) = self.world.get_mut::<Walker>(me) {
                match goal {
                    _ if stop => walker.stop(),
                    Some(goal) => walker.go(goal),
                    None if walker.goal.is_none() && foe.kind != Kind::Spitter => walker.go(chase),
                    None => {}
                }
            }
            self.pose(me, &foe, &place, feet);
            self.world.insert(me, foe);
        }
    }

    /// Where a spitter wants to stand: in sight of the player, but not near.
    fn stand(&self, own: Vec3, feet: Vec3, player: Entity, clear: bool) -> Goal {
        let far = own.distance_to(feet);
        if clear && (8. ..15.).contains(&far) {
            return own.into();
        }
        let ground = &self.navigation.mesh;
        let places = (0..12).filter_map(|i| {
            let way = turn(i as f32 * 30., 0.) * Vec3::FORWARD;
            [10.5, 13.].into_iter().find_map(|reach| ground.nearest(feet + way * reach)).filter(|at| {
                let (eyes, way) = (*at + Vec3::UP * 1.6, feet + Vec3::UP * 1.2 - *at - Vec3::UP * 1.6);
                at.distance_to(feet) > 7.
                    && ground.reachable(own, *at).is_ok()
                    && self.physics.ray(eyes, way, way.length() as f32, &Filter::on("default")).is_none()
            })
        });
        let best = places.min_by(|a, b| a.distance_to(own).total_cmp(&b.distance_to(own)));
        best.map_or(player.into(), Into::into)
    }

    /// The moment of the blow.
    fn strike(&mut self, step: &mut Step<Command>, me: Entity, foe: &mut Foe, place: &Transform, feet: Vec3) {
        let to = feet - place.position;
        let (far, way) = (on_ground(to).length(), on_ground(to).normalized());
        match foe.kind {
            Kind::Husk => {
                step.sound("whoosh", place.position).pitch = 1.5;
                if let Some(character) = self.world.get_mut::<Character>(me) {
                    character.velocity += way * 4.;
                }
                if far < f64::from(foe.reach) + 0.35 && to.y.abs() < 1.3 && place.forward().dot(way) > 0.3 {
                    self.wound(step, foe.damage, way * 4.);
                }
            }
            Kind::Spitter => {
                foe.throw_in = 80 + self.random.whole(0, 60) as u32;
                self.throw(step, place, feet, 0., foe.damage);
            }
            Kind::Brute | Kind::Abbot if foe.throw_in > 0 || foe.kind == Kind::Brute || far <= 5. => {
                // A blow to the ground. Who is in the air feels nothing.
                let at = place.position + way * (1.2 * f64::from(place.scale.y));
                step.sound("explosion", at).pitch = 0.7;
                self.physics.explode(at - Vec3::UP * 0.3, foe.reach * 1.4, 70.);
                let dust = step.effect(&mut self.world, "dust", at);
                if let Some(emitter) = self.world.get_mut::<Emitter>(dust) {
                    emitter.scale = 3.;
                }
                self.light(step, at + Vec3::UP * 0.4, Color::rgb(0.35, 1., 0.84), 8., 14);
                self.view.shake = self.view.shake.max(0.55);
                let ground = self.world.first::<Player>().and_then(|(e, _)| self.world.get::<Character>(e));
                let stands = ground.is_some_and(|character| character.on_ground);
                if at.distance_to(feet) < f64::from(foe.reach) && stands {
                    self.wound(step, foe.damage, way * 6. + Vec3::UP * 3.);
                }
            }
            _ => {
                foe.throw_in = 230;
                for i in -3..=3 {
                    self.throw(step, place, feet, i as f32 * 11., foe.damage * 0.5);
                }
            }
        }
    }

    fn throw(&mut self, step: &mut Step<Command>, place: &Transform, feet: Vec3, aside: f32, damage: f32) {
        let size = f64::from(place.scale.y);
        let from = place.position + Vec3::UP * (1.75 * size) + place.forward() * (0.5 * size);
        // It aims at where the player will be, but not quite.
        let speed = self.world.first::<Player>().and_then(|(entity, _)| self.world.get::<Character>(entity));
        let speed = on_ground(speed.map_or(Vec3::ZERO, |character| character.velocity));
        let target = feet + Vec3::UP * 1.1 + speed * (from.distance_to(feet) / 13. * 0.5);
        let Some(orb) = step.spawn(&mut self.world, "orb", "", from) else { return };
        if let Some(bolt) = self.world.get_mut::<crate::fight::Bolt>(orb) {
            bolt.velocity = turn(aside, 0.) * (target - from).normalized() * 13.;
            bolt.damage = damage;
        }
        let sound = step.sound("shoot", from);
        (sound.pitch, sound.volume) = (0.45, 0.8);
    }

    /// Turn to the player, and lift the arms.
    fn pose(&mut self, me: Entity, foe: &Foe, place: &Transform, feet: Vec3) {
        let walks = self.world.get::<Character>(me).map_or(Vec3::ZERO, |character| on_ground(character.velocity));
        let to = on_ground(feet - place.position);
        let way = if foe.act == Act::Hunt && walks.length() > 0.5 { walks } else { to };
        if let Some(own) = self.world.get_mut::<Transform>(me)
            && way.length() > 0.1
        {
            own.rotation = own.rotation.slerp(facing(way), 0.16);
        }
        let size = f64::from(place.scale.y);
        let hand = |x: f32, y: f32, z: f32| place.position + place.rotation * (Vec3::new(x, y, z) * size);
        let hurt = foe.glow as f32 / 8.;
        let Some(animator) = self.world.get_mut::<Animator>(me) else { return };
        animator.look_at("head", feet + Vec3::UP * 1.5);
        let both = matches!(foe.kind, Kind::Spitter | Kind::Abbot);
        let mut glow = 0.05;
        match foe.act {
            Act::Wind(left) => {
                let part = 1. - left as f32 / foe.wind.max(1) as f32;
                glow += part * 0.5;
                animator.reach("hand.r", hand(0.28, 1.5 + part * 0.5, 0.12 - part * 0.1)).fade = 0.12;
                if both {
                    animator.reach("hand.l", hand(-0.28, 1.5 + part * 0.5, -0.1)).fade = 0.12;
                }
            }
            Act::Strike(left) => {
                let part = 1. - left as f32 / 14.;
                animator.reach("hand.r", hand(0.1 - part * 0.2, 1.7 - part * 1.1, -0.62)).fade = 0.03;
                if both {
                    animator.reach("hand.l", hand(-0.12, 1.5 - part * 0.5, -0.6)).fade = 0.03;
                }
            }
            _ => {
                animator.release("hand.r").release("hand.l");
            }
        }
        if let Some(material) = self.world.get_mut::<Material>(me) {
            material.energy = glow + hurt * 1.6;
        }
    }

    /// Somebody is hit.
    pub fn hurt(&mut self, step: &mut Step<Command>, who: Entity, damage: f32, push: Vec3) {
        let Some(mut foe) = self.world.get::<Foe>(who).cloned() else { return };
        let at = self.world.global(who).origin;
        foe.health -= damage;
        foe.glow = 8;
        let heavy = match foe.kind {
            Kind::Husk | Kind::Spitter => 1.,
            Kind::Brute => 0.3,
            Kind::Abbot => 0.05,
        };
        if let Some(character) = self.world.get_mut::<Character>(who) {
            character.velocity += push * heavy;
        }
        if heavy == 1. {
            foe.act = Act::Reel(if push.length() > 6. { 36 } else { 9 });
        }
        if foe.kind == Kind::Abbot && foe.calls < 2 && foe.health < 1100. * (1. - 0.33 * (foe.calls + 1) as f32) {
            foe.calls += 1;
            self.queue.extend([Kind::Husk; 4]);
            self.next_in = 20;
            step.sound("power", at).pitch = 0.4;
        }
        if foe.health > 0. {
            self.world.insert(who, foe);
            return;
        }
        let size = self.world.get::<Transform>(who).map_or(1., |place| f64::from(place.scale.y));
        let color = self.world.get::<Material>(who).map_or(Color::BLACK, |material| material.color);
        self.world.despawn(who);
        self.kills += 1;
        self.combo += 1;
        self.combo_left = 240;
        self.score += foe.score * self.combo.min(5);
        let middle = at + Vec3::UP * (1.1 * size);
        self.shards(step, middle, if foe.kind == Kind::Husk { 7 } else { 9 }, push * 0.6, color, 0.7);
        self.burst(step, middle, Color::rgb(0.35, 1., 0.84), 6. * size as f32);
        step.sound("explosion", middle).pitch = 1.7;
        step.sound("coin", ()).pitch = 0.7 + 0.12 * self.combo.min(5) as f32;
        self.leave_gift(step, at + Vec3::UP * 0.7);
        if foe.kind == Kind::Abbot {
            self.queue.clear();
            for other in self.world.having::<&Foe>() {
                self.hurt(step, other, 1000., Vec3::UP * 4.);
            }
        }
    }
}
