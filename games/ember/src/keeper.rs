//! Whom the player moves: walking, dashing, the caster in both hands, and the camera behind.
use crate::state::{Command, Phase, State};
use agentengine_game::physics::{Filter, Shape};
use agentengine_game::prelude::*;

#[derive(Clone, Debug, Reflect, Component)]
#[reflect(default)]
pub struct Player {
    pub health: f32,
    /// Of the caster, from 0 to 1. At 1 it jams.
    pub heat: f32,
    pub jammed: u32,
    /// Ticks until the next shot, dash and pulse.
    pub reload: u32,
    pub dash_in: u32,
    pub pulse_in: u32,
    /// Ticks that a dash still lasts. Nothing hurts meanwhile.
    pub dash: u32,
    pub dash_to: Vec3,
    /// Ticks of three shots at once.
    pub charge: u32,
    /// Ticks for which the caster stays up, how far up it is, and how hard it kicks.
    pub ready: u32,
    pub raised: f32,
    pub kick: f32,
    /// What is in the middle of the picture.
    pub aim: Vec3,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            health: 100.,
            heat: 0.,
            jammed: 0,
            reload: 0,
            dash_in: 0,
            pulse_in: 0,
            dash: 0,
            dash_to: Vec3::ZERO,
            charge: 0,
            ready: 0,
            raised: 0.,
            kick: 0.,
            aim: Vec3::ZERO,
        }
    }
}

/// The caster in the hands of the player.
#[derive(Clone, Default, Reflect, Component)]
#[reflect(default)]
pub struct Weapon {}

/// What the player wants in this tick.
#[derive(Default)]
pub struct Wish {
    pub walk: Vec2,
    pub jump: bool,
    pub dash: bool,
    pub fire: bool,
    pub pulse: bool,
}

const ARM: f32 = 3.7;
const SIDE: f32 = 0.62;
pub const PULSE: u32 = 200;

pub fn turn(yaw: f32, pitch: f32) -> Quat {
    Quat::from_axis_angle(Vec3::UP, f64::from(yaw).to_radians())
        * Quat::from_axis_angle(Vec3::RIGHT, f64::from(pitch).to_radians())
}
/// The rotation that looks along a direction on the ground.
pub fn facing(way: Vec3) -> Quat {
    Transform::at(Vec3::ZERO).look_at(Vec3::new(way.x, 0., way.z)).rotation
}
pub fn on_ground(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

/// The eye, and the direction in which it looks.
pub fn eye(feet: Vec3, [yaw, pitch, arm, side]: [f32; 4]) -> (Vec3, Vec3) {
    let turned = turn(yaw, pitch);
    let ahead = turned * Vec3::FORWARD;
    (feet + Vec3::UP * 1.62 + turned * Vec3::RIGHT * f64::from(side) - ahead * f64::from(arm), ahead)
}

impl State {
    pub fn player(&self) -> Option<(Entity, Vec3, Player)> {
        let (entity, player) = self.world.first::<Player>()?;
        Some((entity, self.world.get::<Transform>(entity)?.position, player.clone()))
    }

    /// Read the wishes: walk, jump, dash, shoot, push.
    pub fn steer(&mut self, step: &mut Step<Command>, wish: Wish) {
        let Some((me, feet, mut own)) = self.player() else { return };
        let look = self.view;
        let (from, ahead) = eye(feet, [look.yaw, look.pitch, look.arm, look.side]);
        // What lies between the camera and the player does not count.
        let start = from + ahead * f64::from(look.arm);
        let seen = self.physics.ray(start, ahead, 80., &Filter::on(["default", "prop", "foe"]));
        own.aim = seen.map_or(start + ahead * 80., |hit| hit.point);

        for left in [&mut own.reload, &mut own.dash_in, &mut own.pulse_in, &mut own.dash, &mut own.charge] {
            *left = left.saturating_sub(1);
        }
        own.ready = own.ready.saturating_sub(1);
        own.kick *= 0.82;
        own.heat = (own.heat - if own.jammed > 0 { 0.012 } else { 0.006 }).max(0.);
        if own.jammed > 0 {
            own.jammed -= 1;
            if own.jammed == 0 {
                step.sound("click", feet).pitch = 1.4;
            }
        }
        if !self.is_played() {
            own.ready = 0;
        }
        if self.phase == Phase::Lull && feet.distance_to(Vec3::new(0., 0., 2.)) < 4.6 {
            own.health = (own.health + 0.14).min(100.);
        }

        let level = turn(look.yaw, 0.);
        let walk = level * Vec3::new(wish.walk.x, 0., -wish.walk.y);
        let ground = self.world.get::<Character>(me).is_some_and(|character| character.on_ground);
        if wish.dash && own.dash_in == 0 && self.is_played() {
            let way = if walk.length() > 0.1 { walk.normalized() } else { level * Vec3::new(0., 0., 1.) };
            (own.dash, own.dash_in, own.dash_to) = (11, 60, way);
            step.sound("whoosh", feet).pitch = 1.3;
            step.effect(&mut self.world, "dust", feet);
        }
        if wish.fire && self.is_played() {
            own.ready = 55;
            if own.reload == 0 && own.jammed == 0 {
                self.shoot(step, feet, &mut own);
            }
        }
        if wish.pulse && own.pulse_in == 0 && self.is_played() {
            own.pulse_in = PULSE;
            own.ready = 30;
            self.pulse(step, feet, level * Vec3::FORWARD);
        }
        let up = own.ready > 0;
        own.raised = (own.raised + if up { 0.2 } else { -0.06 }).clamp(0., 1.);

        let played = self.is_played();
        if let Some(character) = self.world.get_mut::<Character>(me) {
            if own.dash > 0 {
                (character.walk, character.acceleration, character.air_acceleration) = (own.dash_to * 14., 400., 400.);
            } else {
                let speed = if !played {
                    0.
                } else if up {
                    4.7
                } else {
                    6.
                };
                character.walk = walk * speed;
                (character.acceleration, character.air_acceleration) = (55., 16.);
            }
            if wish.jump && ground {
                character.jump = 5.6;
                step.sound("jump", feet).volume = 0.6;
            }
        }
        // The legs go where it walks, as far as the hips can turn away from the aim.
        let target = if up {
            let aim = level * Vec3::FORWARD;
            if walk.length() > 0.1 && walk.normalized().dot(aim) > -0.2 { aim * 1.1 + walk.normalized() } else { aim }
        } else {
            walk
        };
        if target.length() > 0.1
            && let Some(place) = self.world.get_mut::<Transform>(me)
        {
            place.rotation = place.rotation.slerp(facing(target), if up { 0.35 } else { 0.2 });
        }
        if self.world.get::<Animator>(me).is_some_and(|animator| animator.has_fired("footstep")) && ground {
            step.sound("step", feet).volume = 0.35;
        }
        self.world.insert(me, own);
    }
    /// Where the caster is when it is up.
    pub fn aimed(&self, feet: Vec3, own: &Player) -> Transform {
        let turned = turn(self.view.yaw, self.view.pitch);
        let at = feet + Vec3::UP * 1.34 + turned * Vec3::new(0.17, 0.02, -0.4 + own.kick * 0.1);
        let mut place = Transform::at(at);
        if own.aim.distance_to(at) > 1. {
            place = place.look_at(own.aim);
        } else {
            place.rotation = turned;
        }
        place
    }

    /// Put the caster before the body, and both hands to it. After everybody has moved, so that nothing lags behind.
    pub fn hold_weapon(&mut self, step: &mut Step<Command>) {
        let Some((me, feet, own)) = self.player() else { return };
        let Some((weapon, _)) = self.world.first::<Weapon>() else { return };
        let body = self.world.get::<Transform>(me).map_or(Quat::IDENTITY, |place| place.rotation);
        let aimed = self.aimed(feet, &own);
        let low = Transform {
            position: feet + body * Vec3::new(0.16, 1.0, -0.3),
            rotation: body * turn(38., -28.),
            scale: Vec3::ONE,
        };
        let part = f64::from(own.raised * own.raised * (3. - 2. * own.raised));
        let mut place = low.between(&aimed, part);
        place.rotation *= Quat::from_axis_angle(Vec3::RIGHT, f64::from(own.kick) * 0.16);
        self.world.insert(weapon, place);
        let grip = |x, y, z| place.position + place.rotation * Vec3::new(x, y, z);
        let (right, left) = (grip(0.01, -0.04, 0.07), grip(-0.04, -0.02, -0.24));
        if let Some(animator) = self.world.get_mut::<Animator>(me) {
            animator.reach("hand.r", right).bend = Some(body * Vec3::new(0.7, -1., 0.3));
            animator.reach("hand.l", left).bend = Some(body * Vec3::new(-0.7, -1., 0.2));
            if own.raised > 0.5 {
                animator.look_at("head", own.aim);
            } else {
                animator.release("head");
            }
        }
        step.animate(&mut self.world);
    }

    /// The camera goes with the player and stays on this side of the walls.
    pub fn follow(&mut self) {
        let Some((me, feet, _)) = self.player() else { return };
        let look = &mut self.view;
        let before = [look.yaw, look.pitch, look.arm, look.side];
        let turned = turn(look.yaw, look.pitch);
        let head = Transform::at(feet + Vec3::UP * 1.62);
        let walls = Filter::on(["default", "veil"]);
        let ball = Shape::Ball { radius: 0.22 };
        let free = |from: &Transform, way: Vec3| {
            self.physics.cast(&ball, from, way, &walls).map_or(way.length() as f32, |hit| hit.distance)
        };
        let side = free(&head, turned * Vec3::RIGHT * f64::from(SIDE));
        let shoulder = Transform::at(head.position + turned * Vec3::RIGHT * f64::from(side));
        let arm = free(&shoulder, turned * Vec3::FORWARD * -f64::from(ARM));
        // In at once, out slowly.
        look.side = if side < look.side { side } else { look.side + (side - look.side) * 0.12 };
        look.arm = if arm < look.arm { arm } else { look.arm + (arm - look.arm) * 0.08 };
        look.shake = (look.shake - 0.035).max(0.);
        // Too near to see anything but its back.
        let close = look.arm < 1.1;
        if close != self.world.has::<Hidden>(me) {
            if close {
                self.world.insert(me, Hidden);
            } else {
                self.world.remove::<Hidden>(me);
            }
        }
        look.before = before;
    }

    /// Somebody hits the player.
    pub fn wound(&mut self, step: &mut Step<Command>, damage: f32, push: Vec3) {
        if !self.is_played() {
            return;
        }
        let Some((me, feet, mut own)) = self.player() else { return };
        if own.dash > 0 {
            return;
        }
        own.health = (own.health - damage).max(0.);
        self.hurt_mark = 26;
        self.view.shake = (self.view.shake + damage * 0.025).min(1.);
        step.sound("hurt", feet + Vec3::UP);
        if let Some(character) = self.world.get_mut::<Character>(me) {
            character.velocity += push;
        }
        let over = own.health <= 0.;
        self.world.insert(me, own);
        if over {
            self.best = self.best.max(self.score);
            self.enter(Phase::Dead);
            step.sound("lose", ());
            step.log(json!({"dead_in_wave": self.wave, "score": self.score}));
            self.burst(step, feet + Vec3::UP, Color::html("#ff9a3c"), 14.);
        }
    }
}
