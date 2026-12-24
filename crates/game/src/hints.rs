//! What a scene asks for and the code of the game does not do. Nothing breaks then, and nothing moves, which is hard to
//! find for somebody who does not know the one line that is missing.
use crate::game::{Game, Ran};
use crate::library::Library;
use agentengine_animation::{Animator, Attached};
use agentengine_core::Fault;
use agentengine_nav::Walker;
#[cfg(feature = "physics")]
use agentengine_physics::BodyKind;
use agentengine_reflect::closest;
use agentengine_sprite::{Camera2, SpriteAnimation};
use agentengine_world::{Component, Transform2, World};

/// How many ticks pass from one look to the next.
const OFTEN: u64 = 120;

/// Called after each tick. `ran` is what this and the ticks before have called: a pause is no mistake.
pub fn look<G: Game>(game: &mut G, ran: Ran, tick: u64, library: &Library, warnings: &mut Vec<Fault>) {
    // Not after the first tick, which can be about a button of the title alone.
    if cfg!(feature = "packaged") || tick % OFTEN != 2 {
        return;
    }
    let mut hint = |cause: &str, fix: &str| warnings.push(Fault::new(cause).fix(fix));
    let Some(world) = game.world() else {
        if tick == 2 && agentengine_reflect::find(game, "world").is_ok() {
            hint(
                "the state has a `world`, but its entities cannot be seen",
                "write `fn world(&self) -> Option<&World> { Some(&self.world) }` in `impl Game`",
            );
        }
        return;
    };
    for (missing, cause, fix) in missing(world, ran) {
        if missing {
            hint(cause, fix);
        }
    }
    figures(world, library, warnings);
    let moves = has::<Animator>(world) || has::<SpriteAnimation>(world) || has::<Camera2>(world);
    if moves && game.world_mut().is_none() {
        let cause = "figures, sprites and cameras stand still, because nobody may change the world";
        let fix = "write `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` in `impl Game`";
        warnings.push(Fault::new(cause).fix(fix));
    }
}

/// What a scene says about a figure and its model does not have.
fn figures(world: &World, library: &Library, warnings: &mut Vec<Fault>) {
    for (entity, animator) in world.all::<Animator>().filter(|(_, animator)| !animator.problem.is_empty()) {
        warnings.push(Fault::new(format!("figure `{}`: {}", world.label(entity), animator.problem)));
    }
    for (entity, attached) in world.all::<Attached>() {
        let name = world.label(entity);
        #[cfg(feature = "physics")]
        if world.get::<agentengine_physics::Body>(entity).is_some_and(|body| body.kind == BodyKind::Dynamic) {
            let fix = "leave `body` out while it is held, and insert it when it is let go";
            warnings.push(Fault::new(format!("`{name}` has a `body` that falls, and hangs on a bone")).fix(fix));
        }
        let Some(animator) = world.parent(entity).and_then(|figure| world.get::<Animator>(figure)) else {
            let fix = "make it a part of the entity with the `animator`";
            warnings.push(Fault::new(format!("`{name}` is `attached` to something without a figure")).fix(fix));
            continue;
        };
        let figures = library.figures();
        let Some(rig) = figures.rig(&animator.model) else { continue };
        if rig.skeleton.find(&attached.bone).is_none() {
            let bones = rig.skeleton.bones.iter().map(|bone| &*bone.name);
            let advice = closest(&attached.bone, bones);
            let fix = format!(
                "{advice}{}`describe {}` lists them",
                if advice.is_empty() { "" } else { "; " },
                animator.model
            );
            warnings
                .push(Fault::new(format!("`{name}`: `{}` has no bone `{}`", animator.model, attached.bone)).fix(fix));
        }
    }
}

fn has<T: Component>(world: &World) -> bool {
    world.first::<T>().is_some()
}

fn missing(world: &World, ran: Ran) -> Vec<(bool, &'static str, &'static str)> {
    #[cfg(feature = "physics")]
    use agentengine_physics::{Body, Character};
    #[cfg(feature = "physics-flat")]
    use agentengine_physics::{Body2, Character2};
    vec![
        #[cfg(feature = "physics")]
        (
            !ran.physics && (has::<Body>(world) || has::<Character>(world)),
            "the scene has a `body` or a `character`, and nothing moves it",
            "keep `physics: Physics` in the state, and call `step.physics(&mut self.world, &mut self.physics)` in `step`",
        ),
        #[cfg(feature = "physics")]
        (
            !ran.navigate && walker::<agentengine_world::Transform>(world),
            "the scene has a `walker`, and nothing moves it",
            "keep `navigation: Navigation` in the state, and call `step.navigate(&mut self.world, &mut self.navigation, \
             &mut self.physics)` in `step`, before `step.physics`",
        ),
        #[cfg(feature = "physics-flat")]
        (
            !ran.physics2 && (has::<Body2>(world) || has::<Character2>(world)),
            "the scene has a `body2` or a `character2`, and nothing moves it",
            "keep `physics: Physics2` in the state, and call `step.physics2(&mut self.world, &mut self.physics)` in `step`",
        ),
        (
            !ran.navigate2 && walker::<Transform2>(world),
            "the scene has a `walker`, and nothing moves it",
            "keep `navigation: Navigation2` in the state, and call `step.navigate2(&mut self.world, \
             &mut self.navigation)` in `step`",
        ),
    ]
}

/// Whether somebody walks in this kind of world.
fn walker<T: Component>(world: &World) -> bool {
    world.all::<Walker>().any(|(entity, _)| world.has::<T>(entity))
}
