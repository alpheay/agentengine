//! The Slime King. He hops after the hero, and then runs against a wall. That makes him dizzy, and only then a jump on his
//! head counts. The angrier he is, the more there is to jump over. His numbers are in `assets/prefabs/thing/king.toml`, and
//! how much he takes is in `assets/modes.toml`.
use super::things;
use crate::kit::enemy_flat::EnemyFlat;
use crate::kit::health::{self, Blow, Hit};
use crate::kit::platformer;
use crate::kit::prompts::Prompts;
use agentengine_game::prelude::*;

const DT: f32 = Tick::DT as f32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Does {
    /// Until somebody comes.
    #[default]
    Waits,
    /// He draws himself together before he hops.
    Crouches,
    Hops,
    Lands,
    /// He is about to run.
    Warns,
    Runs,
    /// Now is the time.
    Dizzy,
    Hurt,
    Bursts,
}

#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct King {
    /// The hero wakes him from so far away, and from so far to both sides of his place he comes. Units.
    #[reflect(min = 1)]
    pub room: f32,
    /// How fast he runs, and how high he hops.
    #[reflect(min = 1)]
    pub speed: f32,
    #[reflect(min = 1)]
    pub height: f32,
    /// So often, before he runs.
    #[reflect(min = 1)]
    pub hops: u32,
    /// Seconds: how long he warns, and for how long he is dizzy.
    #[reflect(min = 0.1)]
    pub warns: f32,
    #[reflect(min = 0.5)]
    pub dizzy: f32,
    /// In points of a `health`.
    pub harm: f32,
    /// How high the picture is while he fights.
    #[reflect(min = 4)]
    pub view: f32,
    /// The prefab that he leaves behind.
    pub drops: String,
    #[reflect(live)]
    pub does: Does,
    /// Seconds.
    #[reflect(live)]
    pub since: f32,
    /// So often he was jumped on.
    #[reflect(live)]
    pub lost: u32,
    /// So many hops are left until he runs.
    #[reflect(live)]
    pub left: u32,
    /// -1 for left, 1 for right.
    #[reflect(live)]
    pub looks: f32,
    #[reflect(memory)]
    pub home: Option<Vec2>,
    /// How high the picture is without him.
    #[reflect(memory)]
    pub calm: Option<f32>,
    #[reflect(memory)]
    pub from: f32,
    #[reflect(memory)]
    pub to: f32,
}
impl Default for King {
    fn default() -> Self {
        Self {
            room: 12.,
            speed: 10.,
            height: 4.6,
            hops: 3,
            warns: 0.5,
            dizzy: 3.2,
            harm: 20.,
            view: 13.,
            drops: "thing/part".into(),
            does: Does::Waits,
            since: 0.,
            lost: 0,
            left: 0,
            looks: -1.,
            home: None,
            calm: None,
            from: 0.,
            to: 0.,
        }
    }
}

/// What the game wants to know of him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Wakes,
    Stomped,
    Gone,
}

impl King {
    fn begin(&mut self, does: Does) {
        (self.does, self.since) = (does, 0.);
    }
}

/// He moves, and hurts who touches him. `most` is what he takes. The name in the picture and the rest are up to the game.
pub fn step<C>(world: &mut World, step: &mut Step<C>, most: u32, hits: &mut Vec<Hit>) -> Option<What> {
    let (hero, middle) = things::hero(world)?;
    let (entity, mut own) = world.all::<King>().map(|(entity, own)| (entity, own.clone())).next()?;
    let mut at = world.get::<Transform2>(entity)?.position;
    let home = *own.home.get_or_insert(at);
    let mut told = None;
    // From 0 to 2.
    let anger = (own.lost * 3 / most.max(1)).min(2);
    let warns = own.warns * (1. - anger as f32 * 0.18);
    let (left, right) = (home.x - own.room, home.x + own.room);
    let is_far = (middle.x - home.x).abs() > own.room + 5.;
    let before = own.since;
    own.since += DT;
    let now = own.since;
    match own.does {
        Does::Waits => {
            if (middle.x - home.x).abs() < own.room - 1. {
                told = Some(What::Wakes);
                own.left = own.hops;
                own.begin(Does::Crouches);
                step.sound("howl", at).pitch = 0.7;
            }
        }
        Does::Crouches | Does::Warns => {
            own.looks = if middle.x < at.x { -1. } else { 1. };
            let runs = own.does == Does::Warns;
            if now < warns * if runs { 1.7 } else { 1. } {
                // Not yet.
            } else if runs {
                own.begin(Does::Runs);
                step.sound("whoosh", at).pitch = 0.6;
            } else if is_far && (at.x - home.x).abs() < 0.1 {
                own.begin(Does::Waits);
            } else {
                own.from = at.x;
                own.to = if is_far { home.x } else { middle.x.clamp(left, right) };
                own.begin(Does::Hops);
                step.sound("cork", at).pitch = 0.5;
            }
        }
        Does::Hops => {
            let part = (now / (0.95 - anger as f32 * 0.08)).min(1.);
            at = Vec2::new(own.from + (own.to - own.from) * part, home.y + own.height * 4. * part * (1. - part));
            if part >= 1. {
                own.left = own.left.saturating_sub(1);
                own.begin(Does::Lands);
                step.shake(world, 0.35, at);
                step.sound("thud", at).pitch = 0.6;
                step.sound("splash", at).pitch = 0.6;
                step.effect(world, "king-lands", at);
                if anger > 0 {
                    waves(world, step, at);
                }
                let small = world.all::<EnemyFlat>().count();
                if anger > 1 && small < 3 {
                    drop_slime(world, step, at, own.looks);
                }
            }
        }
        Does::Lands if now > 0.4 => own.begin(if own.left > 0 { Does::Crouches } else { Does::Warns }),
        Does::Runs => {
            let goal = if own.looks < 0. { left } else { right };
            let speed = own.speed * (1. + anger as f32 * 0.12) * (now / 0.3).min(1.);
            at.x += (speed * DT).min((goal - at.x).abs()) * own.looks;
            if step.tick.0.is_multiple_of(9) {
                step.effect(world, "enemy-flat-dust", at - Vec2::new(own.looks, 0.));
            }
            if (goal - at.x).abs() < 0.05 {
                own.begin(Does::Dizzy);
                step.shake(world, 0.6, at);
                step.sound("hit-heavy", at);
                step.sound("thud-stone", at).pitch = 0.7;
                step.effect(world, "bricks", at + Vec2::new(own.looks * 1.4, 1.4));
            }
        }
        Does::Dizzy if now > own.dizzy => {
            own.left = own.hops;
            own.begin(Does::Crouches);
        }
        Does::Hurt if now > 0.75 => {
            own.left = own.hops;
            own.begin(if own.lost >= most { Does::Bursts } else { Does::Crouches });
        }
        Does::Bursts if before < 0.3 && now >= 0.3 => {
            step.effect(world, "king-bursts", at + Vec2::new(0., 1.2));
            step.sound("splash", at).pitch = 0.5;
            step.sound("explosion-small", at);
            step.shake(world, 0.8, at);
        }
        Does::Bursts if now > 0.9 => {
            let place = Transform2::at(at + Vec2::new(0., 1.3));
            step.spawn(world, &own.drops, "part", place);
            step.effect(world, "star-taken", place.position);
            world.despawn(entity);
            return Some(What::Gone);
        }
        _ => {}
    }

    // His head is where it is only while he is not flat.
    let high = if own.does == Does::Dizzy { 2.3 } else { 1.9 };
    let (off, feet) = (middle - at, middle.y - 0.65 - at.y);
    let touches = off.x.abs() < 1.55 && feet < high && off.y > -0.6;
    let falls = world.get::<Character2>(hero).is_some_and(|body| body.velocity.y < 1.);
    if touches && !matches!(own.does, Does::Hurt | Does::Bursts) {
        if feet > high - 1.1 && falls {
            let counts = own.does == Does::Dizzy;
            platformer::bounce(world, hero, if counts { 4. } else { 3. });
            step.effect(world, "enemy-flat-star", at + Vec2::new(off.x, high));
            if counts {
                own.lost += 1;
                own.begin(Does::Hurt);
                step.sound("punch", at);
                step.sound("splash", at).pitch = 0.8;
                step.freeze(world, 5);
                step.shake(world, 0.4, at);
                told = Some(What::Stomped);
            } else {
                step.sound("cork", at).pitch = 0.8;
            }
        } else if own.does != Does::Dizzy && own.does != Does::Waits {
            let side = if off.x < 0. { -1. } else { 1. };
            let push = Vec3::new(side * 9., 8., 0.);
            let place = Vec3::new(middle.x, middle.y, 0.);
            hits.push(health::hurt(world, Blow { to: Some(hero), harm: own.harm, at: place, push, ..Blow::default() }));
        }
    }
    // There has to be room for him in the picture.
    world.each::<&mut Camera2>(|_, camera| {
        let calm = *own.calm.get_or_insert(camera.height);
        camera.height += (if own.does == Does::Waits { calm } else { own.view } - camera.height) * 0.03;
    });
    show(world, entity, &own);
    if let Some(place) = world.get_mut::<Transform2>(entity) {
        place.position = at;
    }
    if let Some(king) = world.get_mut::<King>(entity) {
        *king = own;
    }
    told
}

/// What to do now, over his head, until somebody has done it.
pub fn draw(world: &World, frame: &mut Frame) {
    const HINTS: Prompts = Prompts::new(46.);
    if let Some((king, _)) = world.first::<King>().filter(|(_, own)| own.does == Does::Dizzy && own.lost == 0) {
        let at = world.get::<Transform2>(king).map_or(Vec2::ZERO, |place| place.position);
        HINTS.sign(frame, at + Vec2::new(0., 4.1), "jump", "On his head!");
    }
}

/// One to each side, along the ground.
fn waves<C>(world: &mut World, step: &mut Step<C>, at: Vec2) {
    for side in [-1., 1.] {
        let place = Transform2::at(at + Vec2::new(side * 1.3, 0.35));
        let Some(wave) = step.spawn(world, "thing/wave", "wave", place) else { continue };
        if let Some(shot) = world.get_mut::<crate::kit::enemy_flat::EnemyShot>(wave) {
            shot.velocity.x *= side;
        }
        if let Some(sprite) = world.get_mut::<Sprite>(wave) {
            sprite.flip_x = side < 0.;
        }
    }
}

/// A drop of him goes its own ways.
fn drop_slime<C>(world: &mut World, step: &mut Step<C>, at: Vec2, side: f32) {
    let Some(slime) = step.spawn(world, "foes-flat/slime", "drop", Transform2::at(at + Vec2::new(0., 2.2))) else {
        return;
    };
    if let Some(body) = world.get_mut::<Character2>(slime) {
        body.velocity = Vec2::new(side * -5., 9.);
    }
}

fn show(world: &mut World, entity: Entity, own: &King) {
    if let Some(sprite) = world.get_mut::<Sprite>(entity) {
        sprite.flip_x = own.looks < 0.;
        let red = own.does == Does::Warns && ((own.since * 14.) as u32).is_multiple_of(2);
        let white = own.does == Does::Hurt && own.since < 0.09;
        sprite.flash = Color::hex(if white {
            0xffffffc0
        } else if red {
            0xff4a2e60
        } else {
            0
        });
    }
    if let Some(animation) = world.get_mut::<SpriteAnimation>(entity) {
        let clip = match own.does {
            Does::Waits => "idle",
            Does::Crouches | Does::Warns => "crouch",
            Does::Hops if own.since < 0.5 => "jump",
            Does::Hops => "fall",
            Does::Lands => "land",
            Does::Runs => "charge",
            Does::Dizzy => "dizzy",
            Does::Hurt => "hurt",
            Does::Bursts => "die",
        };
        animation.play(clip);
    }
}
