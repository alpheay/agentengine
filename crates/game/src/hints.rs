//! What a scene asks for and the code of the game does not do. Nothing breaks then, and nothing moves, which is hard to
//! find for somebody who does not know the one line that is missing.
use crate::game::{Game, Ran};
use agentengine_animation::Animator;
use agentengine_core::Fault;
use agentengine_nav::Walker;
use agentengine_sprite::{Camera2, SpriteAnimation};
use agentengine_world::{Component, Transform2, World};

/// How many ticks pass from one look to the next.
const OFTEN: u64 = 120;

/// Called after each tick.
pub fn look<G: Game>(game: &mut G, ran: Ran, tick: u64, warnings: &mut Vec<Fault>) {
    if cfg!(feature = "packaged") || tick % OFTEN != 1 {
        return;
    }
    let mut hint = |cause: &str, fix: &str| warnings.push(Fault::new(cause).fix(fix));
    let Some(world) = game.world() else {
        if tick == 1 && agentengine_reflect::find(game, "world").is_ok() {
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
    let moves = has::<Animator>(world) || has::<SpriteAnimation>(world) || has::<Camera2>(world);
    if moves && game.world_mut().is_none() {
        hint(
            "figures, sprites and cameras stand still, because nobody may change the world",
            "write `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` in `impl Game`",
        );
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
