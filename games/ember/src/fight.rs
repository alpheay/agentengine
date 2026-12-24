//! What flies, bursts and breaks.
use crate::foes::Foe;
use crate::keeper::{Player, on_ground, turn};
use crate::state::{Command, Flash, Gift, State};
use agentengine_game::physics::{Filter, Shape};
use agentengine_game::prelude::*;

/// A shot on its way.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Bolt {
    /// Of the player.
    pub mine: bool,
    pub damage: f32,
    pub velocity: Vec3,
    /// Ticks until it is out.
    pub left: u32,
}

/// Bursts after two shots.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Barrel {
    pub hits: u32,
    /// Ticks until it bursts.
    pub fuse: Option<u32>,
}

/// Breaks, and sometimes there is something in it.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Urn {}

const WARM: Color = Color::rgb(1., 0.6, 0.24);
const COLD: Color = Color::rgb(0.35, 1., 0.84);

impl State {
    pub fn shoot(&mut self, step: &mut Step<Command>, feet: Vec3, own: &mut Player) {
        let place = self.aimed(feet, own);
        let muzzle = place.position + place.rotation * Vec3::new(0., 0.06, -0.52);
        let chest = feet + Vec3::UP * 1.34;
        let solid = Filter::on(["default", "prop", "foe"]);
        let way = muzzle - chest;
        let start = if self.physics.ray(chest, way, way.length() as f32, &solid).is_some() { chest } else { muzzle };
        let count = if own.charge > 0 { 3 } else { 1 };
        for i in 0..count {
            let aim = (own.aim - start).normalized();
            let spread = turn((i as f32 - (count - 1) as f32 / 2.) * 4., 0.);
            let Some(bolt) = step.spawn(&mut self.world, "bolt", "", start) else { return };
            if let Some(bolt) = self.world.get_mut::<Bolt>(bolt) {
                bolt.velocity = spread * aim * 40.;
            }
        }
        let flash = step.effect(&mut self.world, "muzzle_flash", muzzle);
        self.world.insert(flash, Transform { position: muzzle, ..place });
        self.light(step, muzzle, WARM, 5., 5);
        own.reload = if own.charge > 0 { 9 } else { 11 };
        own.kick = 1.;
        if own.charge == 0 {
            own.heat += 0.105;
            if own.heat >= 1. {
                (own.heat, own.jammed) = (1., 85);
                step.sound("hurt", muzzle).pitch = 0.5;
                step.effect(&mut self.world, "smoke", muzzle);
            }
        }
        let pitch = 0.85 + self.random.unit() as f32 * 0.2;
        step.sound("shoot", muzzle).pitch = pitch;
    }

    /// Throw everything in front away. It hardly hurts, but it gives room.
    pub fn pulse(&mut self, step: &mut Step<Command>, feet: Vec3, ahead: Vec3) {
        let middle = feet + Vec3::UP * 0.9;
        let reach = Transform::at(middle + ahead * 1.8);
        let near = self.physics.overlap(&Shape::Ball { radius: 3. }, &reach, &Filter::on(["prop", "foe", "debris"]));
        for entity in near {
            let Some(at) = self.world.get::<Transform>(entity).map(|place| place.position) else { continue };
            let way = (on_ground(at - feet).normalized() + Vec3::UP * 0.45).normalized();
            if self.world.has::<Foe>(entity) {
                self.hurt(step, entity, 6., way * 11.);
            } else {
                let mass = self.world.get::<Body>(entity).map_or(1., |body| f64::from(body.mass));
                self.physics.hit_at(entity, way * (10. * mass), at + Vec3::UP * 0.15);
            }
        }
        // It sends back what flies.
        let mut turned = 0;
        self.world.each::<(&Transform, &mut Bolt)>(|_, (place, bolt)| {
            if !bolt.mine && place.position.distance_to(reach.position) < 3.4 {
                (bolt.mine, bolt.velocity, bolt.damage, bolt.left) = (true, bolt.velocity * -2.4, 25., 90);
                turned += 1;
            }
        });
        self.score += turned * 25;
        let ring = step.effect(&mut self.world, "dust", feet + ahead * 1.2);
        if let Some(emitter) = self.world.get_mut::<Emitter>(ring) {
            emitter.scale = 2.;
        }
        self.light(step, middle + ahead, WARM, 9., 12);
        self.view.shake = self.view.shake.max(0.3);
        step.sound("whoosh", middle).pitch = 0.7;
        step.sound("explosion", middle).volume = 0.25;
    }

    pub fn bolts(&mut self, step: &mut Step<Command>) {
        let mut flying = Vec::new();
        self.world.each::<(&mut Transform, &mut Bolt)>(|entity, (place, bolt)| {
            flying.push((entity, *place, bolt.clone()));
            bolt.left = bolt.left.saturating_sub(1);
            place.position += bolt.velocity * step.seconds;
        });
        for (entity, from, bolt) in flying {
            let who = if bolt.mine { ["default", "prop", "foe"] } else { ["default", "prop", "player"] };
            let shape = Shape::Ball { radius: if bolt.mine { 0.09 } else { 0.13 } };
            let hit = self.physics.cast(&shape, &from, bolt.velocity * step.seconds, &Filter::on(who));
            if hit.is_none() && bolt.left > 0 {
                continue;
            }
            self.world.despawn(entity);
            let Some(hit) = hit else { continue };
            let color = if bolt.mine { WARM } else { COLD };
            let sparks = step.effect(&mut self.world, "sparks", hit.point + hit.normal * 0.05);
            if let Some(emitter) = self.world.get_mut::<Emitter>(sparks) {
                emitter.tint = color;
            }
            self.light(step, hit.point + hit.normal * 0.2, color, 3., 8);
            let way = bolt.velocity.normalized();
            if self.world.has::<Foe>(hit.entity) {
                self.hit_mark = 9;
                self.hurt(step, hit.entity, bolt.damage, on_ground(way) * 2.5);
                step.sound("hit", hit.point).pitch = 1.3;
            } else if self.world.has::<Player>(hit.entity) {
                self.wound(step, bolt.damage, on_ground(way) * 3.);
            } else if self.world.has::<Urn>(hit.entity) {
                self.shatter(step, hit.entity, way * 4.);
            } else {
                if self.world.has::<Body>(hit.entity) {
                    self.physics.hit_at(hit.entity, way * 45., hit.point);
                }
                if bolt.mine
                    && let Some(barrel) = self.world.get_mut::<Barrel>(hit.entity)
                {
                    self.hit_mark = 9;
                    barrel.hits += 1;
                    if barrel.hits >= 2 {
                        barrel.fuse.get_or_insert(6);
                    }
                }
                let sound = step.sound("hit", hit.point);
                (sound.volume, sound.pitch) = (0.35, 0.8);
            }
        }
    }

    pub fn barrels(&mut self, step: &mut Step<Command>) {
        let mut over = Vec::new();
        self.world.each::<(&Transform, &mut Barrel)>(|entity, (place, barrel)| {
            if let Some(fuse) = &mut barrel.fuse {
                *fuse = fuse.saturating_sub(1);
                if *fuse == 0 {
                    over.push((entity, place.position));
                }
            }
        });
        for (entity, at) in over {
            self.world.despawn(entity);
            self.explode(step, at);
        }
    }

    /// Everybody and everything near suffers, and other barrels follow.
    pub fn explode(&mut self, step: &mut Step<Command>, at: Vec3) {
        const REACH: f64 = 5.2;
        let blast = step.effect(&mut self.world, "explosion", at);
        if let Some(emitter) = self.world.get_mut::<Emitter>(blast) {
            emitter.scale = 1.5;
        }
        self.light(step, at + Vec3::UP, WARM, 26., 26);
        step.sound("explosion", at);
        self.physics.explode(at - Vec3::UP * 0.4, REACH as f32 * 1.3, 130.);
        for entity in self.world.having::<(&Foe, &Transform)>() {
            let Some(place) = self.world.get::<Transform>(entity) else { continue };
            let way = place.position + Vec3::UP * 0.9 - at;
            if way.length() < REACH {
                let part = 1. - way.length() / REACH * 0.65;
                self.hurt(
                    step,
                    entity,
                    (95. * part) as f32,
                    (on_ground(way).normalized() + Vec3::UP * 0.6) * (12. * part),
                );
            }
        }
        for urn in self.world.having::<(&Urn, &Transform)>() {
            let way = self.world.global(urn).origin - at;
            if way.length() < REACH * 0.8 {
                self.shatter(step, urn, way.normalized() * 6.);
            }
        }
        let middle = |entity: Entity, world: &World| world.global(entity).origin;
        for entity in self.world.having::<(&Barrel, &Transform)>() {
            if middle(entity, &self.world).distance_to(at) < REACH
                && let Some(barrel) = self.world.get_mut::<Barrel>(entity)
            {
                barrel.fuse.get_or_insert(14);
            }
        }
        if let Some((_, feet, _)) = self.player() {
            let way = feet + Vec3::UP * 0.9 - at;
            let part = 1. - way.length() / REACH;
            self.view.shake = self.view.shake.max((1.3 - way.length() / 18.).clamp(0., 1.) as f32);
            if part > 0. {
                self.wound(step, (45. * part) as f32, (on_ground(way).normalized() + Vec3::UP * 0.5) * (9. * part));
            }
        }
    }

    pub fn shatter(&mut self, step: &mut Step<Command>, urn: Entity, push: Vec3) {
        let at = self.world.global(urn).origin;
        self.world.despawn(urn);
        step.sound("hit", at).pitch = 1.8;
        step.effect(&mut self.world, "dust", at);
        self.shards(step, at, 6, push, Color::html("#5c3421"), 0.);
        if self.random.chance(0.4) {
            step.spawn(&mut self.world, "heart", "", at + Vec3::UP * 0.4);
        }
    }

    pub fn shards(&mut self, step: &mut Step<Command>, at: Vec3, count: u32, push: Vec3, color: Color, energy: f32) {
        for _ in 0..count {
            let way = self.random.direction();
            let Some(shard) = step.spawn(&mut self.world, "shard", "", at + way * 0.25) else { return };
            if let Some(body) = self.world.get_mut::<Body>(shard) {
                body.velocity = push + way * 2.6 + Vec3::UP * 1.8;
                body.spin = way * 500.;
            }
            if let Some(material) = self.world.get_mut::<Material>(shard) {
                (material.color, material.energy) = (color, energy);
            }
        }
    }

    pub fn light(&mut self, step: &mut Step<Command>, at: Vec3, color: Color, energy: f32, ticks: u32) {
        let Some(flash) = step.spawn(&mut self.world, "flash", "", at) else { return };
        self.world.insert(flash, Flash { left: ticks, of: ticks, energy });
        if let Some(light) = self.world.get_mut::<Light>(flash) {
            (light.color, light.energy) = (color, energy);
        }
    }
    /// Sparks and light, for somebody who comes or goes.
    pub fn burst(&mut self, step: &mut Step<Command>, at: Vec3, color: Color, energy: f32) {
        for name in ["sparks", "magic"] {
            let effect = step.effect(&mut self.world, name, at);
            if let Some(emitter) = self.world.get_mut::<Emitter>(effect) {
                (emitter.tint, emitter.scale) = (color, 1.4);
            }
        }
        self.light(step, at, color, energy, 20);
    }

    /// Sometimes a foe leaves something.
    pub fn leave_gift(&mut self, step: &mut Step<Command>, at: Vec3) {
        let weak = self.player().is_some_and(|(_, _, own)| own.health < 45.);
        let kind = if self.random.chance(if weak { 0.3 } else { 0.13 }) {
            Gift::Heart
        } else if self.random.chance(0.07) {
            Gift::Charge
        } else {
            return;
        };
        step.spawn(&mut self.world, if kind == Gift::Heart { "heart" } else { "charge" }, "", at);
    }
}
