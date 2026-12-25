//! Bees and crabs: they go to and fro, some come after the hero, and one can jump on all of them.
use super::state::TUNE;
use crate::kit::doors::Hurts;
use crate::kit::third_person::ThirdPerson;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// Somebody with a `character` who is flat when the hero comes down on it. What stings is its `hurts`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Foe {
    /// Where it goes and comes back from, seen from its place, in metres.
    pub to: Vec3,
    /// In metres per second.
    #[reflect(min = 0)]
    pub speed: f32,
    /// It comes after the hero who is so near to its way, in metres. 0 never does.
    #[reflect(min = 0)]
    pub hunts: f32,
    #[reflect(memory)]
    pub home: Option<Vec3>,
    #[reflect(memory)]
    pub back: bool,
    /// Ticks since somebody jumped on it.
    #[reflect(memory)]
    pub flat: u32,
}

/// Once in each step, before the physics. It tells where somebody was jumped on.
pub fn step<C>(world: &mut World, step: &mut Step<C>, hero: Entity) -> Vec<Vec3> {
    let mut squashed = Vec::new();
    if step.is_frozen(world) {
        return squashed;
    }
    let (feet, fast) = (world.global(hero).origin, world.get::<Character>(hero).map_or(0., |body| body.velocity.y));
    for entity in world.having::<(&Foe, &Character)>() {
        let Some(mut foe) = world.get::<Foe>(entity).cloned() else { continue };
        let at = world.global(entity).origin;
        let (home, away) = (*foe.home.get_or_insert(at), feet - at);
        let mut walk = Vec3::ZERO;
        if foe.flat > 0 {
            foe.flat += 1;
            if foe.flat > 34 {
                step.effect(world, "puff", at);
                world.despawn(entity);
                continue;
            }
        } else if fast < -0.5 && (0.35..1.45).contains(&away.y) && Vec2::new(away.x, away.z).length() < 1.1 {
            foe.flat = 1;
            world.remove::<Hurts>(entity);
            if let Some(animator) = world.get_mut::<Animator>(entity) {
                animator.play("squash", 0.);
            }
            hop(world, hero);
            squashed.push(at);
        } else {
            let mut goal = if foe.back { home } else { home + foe.to };
            foe.back ^= (goal - at).length() < 0.15;
            // As far as it hunts, and no farther.
            let near = home + foe.to * ((feet - home).dot(foe.to) / foe.to.dot(foe.to).max(0.1)).clamp(0., 1.);
            if (feet - near).length() < f64::from(foe.hunts) {
                goal = Vec3::new(feet.x, (feet.y + 0.1).max(home.y - 0.8), feet.z);
            }
            walk = (goal - at).limit_length(1.) * f64::from(foe.speed);
        }
        if let Some(own) = world.get_mut::<Character>(entity) {
            own.walk = walk;
        }
        world.insert(entity, foe);
    }
    squashed
}

/// Up again, higher with the button held, and with the jump in the air back.
fn hop(world: &mut World, hero: Entity) {
    let Some(own) = world.get_mut::<ThirdPerson>(hero) else { return };
    let legs = &mut own.legs;
    let height = if legs.notes.jump { TUNE.high_hop } else { TUNE.hop };
    legs.notes.air_jumps = legs.air_jumps;
    let pull = 2. * legs.height / (legs.rise * legs.rise);
    if let Some(body) = world.get_mut::<Character>(hero) {
        body.velocity.y = real::sqrt(f64::from(2. * pull * height)) as f32;
    }
}
