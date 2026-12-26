//! What a scene asks for and the code of the game does not do. Nothing breaks then, and nothing moves, which is hard to
//! find for somebody who does not know the one line that is missing.
use crate::game::{Game, Ran};
use crate::library::Library;
use crate::{Camera, Rig, RigKind, Trail};
use agentengine_animation::{Animator, Attached, Spans};
use agentengine_core::Fault;
use agentengine_nav::Walker;
#[cfg(feature = "physics")]
use agentengine_physics::BodyKind;
use agentengine_reflect::closest;
use agentengine_scene::Origin;
use agentengine_sprite::{Camera2, SpriteAnimation};
use agentengine_world::{Component, Entity, Transform, Transform2, World};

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
        if missing && !ran.waits {
            hint(cause, fix);
        }
    }
    for (entity, animator) in world.all::<Animator>().filter(|(_, animator)| !animator.problem.is_empty()) {
        warnings.push(Fault::new(format!("figure `{}`: {}", world.label(entity), animator.problem)));
    }
    again(world, warnings);
    held(world, library, warnings);
    rigs(world, warnings);
    if tick == 2 {
        warnings.extend(crate::ground::inside(world, library));
        warnings.extend(lost_in_space(world));
        warnings.extend(flat_trail(world));
    }
    let moves = has::<Animator>(world) || has::<SpriteAnimation>(world) || has::<Camera2>(world) || has::<Rig>(world);
    if moves && game.world_mut().is_none() {
        let cause = "figures, sprites and cameras stand still, because nobody may change the world";
        let fix = "write `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` in `impl Game`";
        warnings.push(Fault::new(cause).fix(fix));
    }
}

/// Figures that begin the same state in every tick, because the graph leaves it at once.
fn again(world: &World, warnings: &mut Vec<Fault>) {
    for (entity, animator) in world.all::<Animator>() {
        let [.., before, last] = &animator.playing[..] else { continue };
        let times = |state: &str| animator.playing.iter().filter(|one| one.state == state).count();
        if times(&last.state) < 3 || times(&before.state) < 3 || last.state == before.state {
            continue;
        }
        let (name, a, b) = (world.label(entity), &before.state, &last.state);
        let cause = format!("figure `{name}` changes between `{a}` and `{b}` in every tick, so neither can be seen");
        let fix = "the graph leaves a state that the game plays in each step. Call `play` once, when it begins";
        warnings.push(Fault::new(cause).fix(fix));
    }
}

/// Something in space, in a scene that only a flat camera shows. `at = { letter = "^", .. }` cannot know what is meant
/// when the entity has nothing but a component of the game.
fn lost_in_space(world: &World) -> Option<Fault> {
    if !has::<Camera2>(world) || has::<Camera>(world) {
        return None;
    }
    // What the code has made there it has made on purpose.
    let is_lost = |entity: Entity| {
        world.has::<Origin>(entity) && !world.has::<Transform2>(entity) && world.parent(entity).is_none()
    };
    let (entity, _) = world.all::<Transform>().find(|(entity, _)| is_lost(*entity))?;
    let cause =
        format!("the scene is flat, and `{}` has its place in space, where nothing meets it", world.label(entity));
    Some(Fault::new(cause).fix("write `transform2 = {}` beside its `at`"))
}

/// A streak that nobody can see, because it is made in space.
fn flat_trail(world: &World) -> Option<Fault> {
    let (entity, _) = world.all::<Trail>().find(|(entity, _)| world.has::<Transform2>(*entity))?;
    let cause = format!("`{}` has a `trail` and a `transform2`, and a trail shows only in space", world.label(entity));
    Some(Fault::new(cause).fix("an effect shows there too: `emitter = { effect = \"NAME\" }`"))
}

/// Cameras that follow nobody, or do not show what they follow.
fn rigs(world: &World, warnings: &mut Vec<Fault>) {
    for (entity, rig) in world.all::<Rig>() {
        let name = world.label(entity);
        if !world.has::<Camera>(entity) {
            let fix = "write `camera = {}` beside it";
            warnings.push(Fault::new(format!("`{name}` has a `rig` and no `camera`, so nobody sees it")).fix(fix));
        }
        let alone = matches!(rig.kind, RigKind::Free | RigKind::Still);
        if !alone && rig.target.is_none() && world.parent(entity).is_none() {
            let fix = "name an entity: `rig.target = \"player\"`";
            warnings.push(Fault::new(format!("the `rig` of `{name}` has no `target` to follow")).fix(fix));
        }
        let ortho = world.get::<Camera>(entity).is_some_and(|camera| camera.ortho.is_some());
        if rig.frame.is_some() && (ortho || matches!(rig.kind, RigKind::Eyes | RigKind::Free | RigKind::Still)) {
            let what = if ortho { "with a camera that has `ortho`" } else { "in its kind" };
            let fix =
                "it finds the distance for `behind`, `top`, `side` and `orbit`, and a camera with `lens` or `fov`";
            warnings.push(Fault::new(format!("the `rig` of `{name}` has no use for `frame` {what}")).fix(fix));
        }
        if !rig.also.is_empty() && !matches!(rig.kind, RigKind::Top | RigKind::Side | RigKind::Orbit) {
            let fix = "use the kind `top`, `side` or `orbit`";
            warnings.push(Fault::new(format!("the `rig` of `{name}` does not frame `also` in its kind")).fix(fix));
        }
    }
}

/// Things that hang on a bone which their figure does not have.
pub fn held(world: &World, library: &Library, warnings: &mut Vec<Fault>) {
    for (entity, attached) in world.all::<Attached>() {
        // A sword that lies on the ground can say in which hand it will be, and one that turns above it as a part of
        // something else says that it hangs on no bone.
        let Some(parent) = world.parent(entity) else { continue };
        if attached.bone.is_empty() && !world.has::<Animator>(parent) {
            continue;
        }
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
        if !attached.hangs_on(&rig.skeleton) {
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
    for (entity, spans) in world.all::<Spans>() {
        let Some(animator) = Spans::figure(world, entity).and_then(|figure| world.get::<Animator>(figure)) else {
            continue;
        };
        if library.figures().rig(&animator.model).is_some_and(|rig| rig.skeleton.find(&spans.bone).is_none()) {
            let cause = format!(
                "`{}` spans to `{}`, and `{}` has no such bone",
                world.label(entity),
                spans.bone,
                animator.model
            );
            warnings.push(Fault::new(cause).fix(format!("`describe {}` lists them", animator.model)));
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
        (
            !ran.has_walls() && world.all::<crate::Hearing>().any(|(_, hearing)| hearing.walls),
            "the scene has `hearing`, and no walls that could be in between",
            "walls are the colliders of the physics: keep `physics: Physics` in the state, and call \
             `step.physics(&mut self.world, &mut self.physics)` in `step`, or say `hearing.walls = false`",
        ),
    ]
}

/// Whether somebody walks in this kind of world.
fn walker<T: Component>(world: &World) -> bool {
    world.all::<Walker>().any(|(entity, _)| world.has::<T>(entity))
}

#[test]
fn a_held_thing_needs_a_figure_and_one_on_the_ground_does_not() {
    let library = Library::new(std::env::temp_dir().join("no such folder"));
    let mut world = World::new();
    let (rack, sword) = (world.spawn("rack"), world.spawn("sword"));
    world.insert(sword, Attached { bone: "handslot.r".into(), ..Attached::default() });
    let told = |world: &World| {
        let mut warnings = Vec::new();
        held(world, &library, &mut warnings);
        warnings.iter().map(ToString::to_string).collect::<String>()
    };
    assert_eq!(told(&world), "");
    world.attach(sword, Some(rack)).unwrap();
    assert!(told(&world).contains("without a figure"), "{}", told(&world));
    world.get_mut::<Attached>(sword).unwrap().bone.clear();
    assert_eq!(told(&world), "");
}

#[test]
fn a_thing_in_space_is_lost_in_a_flat_scene() {
    let mut world = World::new();
    let (camera, spikes) = (world.spawn("camera"), world.spawn("spikes"));
    world.insert(spikes, Transform::default());
    let file = "scenes/main.toml".to_owned();
    world.insert(spikes, Origin { file, name: "spikes".into(), prefab: None, group: spikes });
    assert_eq!(lost_in_space(&world), None, "nobody sees anything yet");
    world.insert(camera, Camera2::default());
    assert!(lost_in_space(&world).unwrap().to_string().contains("`spikes` has its place in space"));
    world.insert(spikes, Transform2::default());
    assert_eq!(lost_in_space(&world), None);
    assert_eq!(flat_trail(&world), None);
    world.insert(spikes, Trail::default());
    assert!(flat_trail(&world).unwrap().to_string().contains("`spikes` has a `trail`"));
}

#[test]
fn a_state_that_is_played_in_each_step_and_left_at_once_is_told() {
    let mut figures = agentengine_animation::Library::with_mannequin();
    let graph = "start = 'idle'\n[parameters]\nspeed = 1.0\n[states.idle]\nclip = 'idle'\n[states.wave]\nclip = 'wave'\nonce = true\n\
                 [[transitions]]\nfrom = 'wave'\nto = 'idle'\nwhen = 'speed > 0'\n";
    figures.add_graph("own", "own.toml", graph).unwrap();
    let mut world = World::new();
    let hero = world.spawn("hero");
    world.insert(hero, Animator::with_graph("mannequin", "own"));
    let mut told = |ticks: u32, each: bool| {
        for i in 0..ticks {
            if each || i == 0 {
                world.get_mut::<Animator>(hero).unwrap().play("wave", 0.2);
            }
            agentengine_animation::animate(&mut world, &figures, 1. / 60.);
        }
        let mut warnings = Vec::new();
        again(&world, &mut warnings);
        warnings.iter().map(ToString::to_string).collect::<String>()
    };
    assert_eq!(told(30, false), "");
    let told = told(30, true);
    assert!(told.contains("figure `hero` changes between") && told.contains("Call `play` once"), "{told}");
}
