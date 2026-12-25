//! What a level says beside its islands: tips, and from where a stretch of it is seen.
use crate::kit::platforms::Island;
use crate::kit::third_person::ThirdPerson;
use agentengine_game::Camera;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

/// A box in which the hero goes along a line from left to right, and the camera with a rig of the kind `side` shows it.
/// Its entity is in the middle of the line.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Aside {
    /// In metres, along the axes of the world.
    pub size: Vec3,
}

/// On the camera: it goes up and looks down while the ground hides the hero, in a ditch, behind a wall, or on the way
/// down.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Above {
    /// How far down it looks then, in degrees below 0.
    pub pitch: f32,
    /// Ticks for which the hero was hidden, and down again.
    #[reflect(memory)]
    pub hidden: u32,
    /// Where the player has looked before.
    #[reflect(memory)]
    pub usual: Option<f32>,
}

/// A key and what it does, shown here when the hero is near and has it ahead.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Tip {
    /// The name of an action or an axis, or two as in `right+ahead`. Without it there is only the text.
    pub key: String,
    pub text: String,
    /// How near, in metres.
    #[reflect(min = 0)]
    pub reach: f32,
}

/// Keep the hero on the line of a stretch that is seen from the side, and show it from there.
pub fn lead(world: &mut World, hero: Entity) {
    let feet = world.global(hero).origin;
    let line = world.all::<Aside>().find_map(|(entity, own)| {
        let (middle, half) = (world.global(entity).origin, own.size / 2.);
        let away = feet - middle;
        let is_in = away.x.abs() < half.x && away.y.abs() < half.y && away.z.abs() < half.z;
        is_in.then_some(middle.z)
    });
    world.each::<(&mut Camera, &Rig)>(|_, (camera, rig)| {
        if rig.kind == RigKind::Side {
            camera.priority = if line.is_some() { 1 } else { -1 };
        }
    });
    let Some(line) = line else { return };
    if let Some(own) = world.get_mut::<ThirdPerson>(hero) {
        own.wish.way.z = 0.;
    }
    if let Some(body) = world.get_mut::<Character>(hero) {
        body.velocity.z = 0.;
    }
    if let Some(place) = world.get_mut::<Transform>(hero) {
        place.position.z += (line - place.position.z).clamp(-0.06, 0.06);
    }
}

/// Look from above as long as the ground is between the hero and where the camera usually is.
pub fn watch(world: &mut World, physics: &Physics, hero: Entity) {
    let Some((camera, own)) = world.first::<Above>().map(|(camera, own)| (camera, own.clone())) else { return };
    let Some(rig) = world.get::<Rig>(camera) else { return };
    let now = rig.pitch.unwrap_or(0.);
    let usual = own.usual.unwrap_or(now);
    let view = View { yaw: rig.yaw.unwrap_or(0.), pitch: usual, ..View::default() };
    let head = world.global(hero).origin + Vec3::UP * 1.3;
    let still = Filter { still: true, ..Filter::all() };
    let hit = physics.ray(head, -view.ahead(), rig.distance.unwrap_or(9.), &still);
    // The ground is the part `solid` of its island. Trees and lamps, which are others, fade.
    let is_ground = |what: Entity| {
        world.parent(what).is_some_and(|land| world.has::<Island>(land))
            && world.name(what).is_some_and(|name| name.ends_with("solid"))
    };
    let is_hidden = hit.is_some_and(|hit| is_ground(hit.entity));
    let hidden = if is_hidden { (own.hidden + 1).min(24) } else { own.hidden.saturating_sub(1) };
    let is_up = hidden > if own.usual.is_some() { 0 } else { 6 };
    let goal = if is_up { own.pitch } else { usual };
    let is_done = !is_up && (goal - now).abs() < 0.2;
    if let Some(rig) = world.get_mut::<Rig>(camera).filter(|_| !is_done) {
        rig.pitch = Some(now + (goal - now) * 0.09);
    }
    world.insert(camera, Above { hidden, usual: (!is_done).then_some(usual), ..own });
}

/// Back at a flag one looks along the level again, as in its scene.
pub fn look_ahead(world: &mut World) {
    world.each::<(&mut Rig, &Above)>(|_, (rig, _)| rig.yaw = Some(0.));
}
