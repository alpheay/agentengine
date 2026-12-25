//! What makes a place sound alive: single sounds that come now and then from somewhere, and loops that are heard where
//! one is.
use agentengine_game::Hearing;
use agentengine_game::math::{Transform3D, real, vec2, vec3};
use agentengine_game::prelude::*;

/// Single sounds by chance: `now_and_then = { sound = "bird", every = [3, 9] }`. Each comes from another place around the
/// entity.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct NowAndThen {
    /// Its takes take turns, as everywhere.
    pub sound: String,
    /// The shortest and the longest time between two of them, in seconds.
    pub every: Vec2,
    /// How far from the entity they are, from the first to the second, in metres. `[0, 0]` is where it is itself.
    pub away: Vec2,
    /// How much higher than the entity they are, from the first to the second.
    pub up: Vec2,
    /// Around whom. A scene that is larger than `away` wants them around whoever hears: `around = "player"`.
    pub around: Option<Entity>,
    #[reflect(min = 0, max = 8)]
    pub volume: f32,
    /// By how much the volume and the pitch differ from one to the next.
    #[reflect(min = 0, max = 0.9)]
    pub vary: f32,
    /// Farther away than this it is not heard.
    #[reflect(min = 0)]
    pub range: Option<f32>,
    pub on: bool,
    /// Seconds until the next one, and the chance that decides about it. [`step`] writes both.
    pub wait: Option<f32>,
    pub chance: Random,
}

impl Default for NowAndThen {
    fn default() -> Self {
        Self {
            sound: String::new(),
            every: vec2(4., 12.),
            away: vec2(6., 22.),
            up: vec2(0., 3.),
            around: None,
            volume: 1.,
            vary: 0.12,
            range: Some(60.),
            on: true,
            wait: None,
            chance: Random::new(0),
        }
    }
}

/// A loop that is heard inside a box, and comes and goes at its edge: `bed = { sound = "cave", size = [20, 8, 30] }`.
/// It needs no `sound` beside it, [`step`] writes that.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bed {
    pub sound: String,
    /// Width, height and depth of the box around the entity, which turns with it. Without it, everywhere.
    pub size: Option<Vec3>,
    /// How many metres outside of the box it takes to go.
    #[reflect(min = 0)]
    pub edge: f32,
    #[reflect(min = 0, max = 8)]
    pub volume: f32,
    /// Who hears. Without it the `ear` of `hearing`, or the camera.
    pub ear: Option<Entity>,
    /// Seconds in which it comes and goes when somebody is suddenly in another place.
    #[reflect(min = 0)]
    pub fade: f32,
    /// How much of it is heard now, from 0 to 1.
    pub heard: Option<f32>,
}

impl Default for Bed {
    fn default() -> Self {
        Self { sound: String::new(), size: None, edge: 4., volume: 1., ear: None, fade: 1.2, heard: None }
    }
}

impl Bed {
    /// How much of it is heard at a place, from 0 to 1. `own` is the place of the entity.
    pub fn at(&self, own: Transform3D, ear: Vec3) -> f32 {
        let Some(size) = self.size else { return 1. };
        let inside = own.affine_inverse() * ear;
        let over = (inside.abs() - size * 0.5).max(Vec3::ZERO).length() as f32;
        if over <= 0. { 1. } else { (1. - over / self.edge.max(1e-3)).max(0.) }
    }
}

/// Once in each `step`.
pub fn step<C>(world: &mut World, step: &mut Step<C>) {
    if step.is_frozen(world) {
        return;
    }
    singles(world, step);
    beds(world, step.seconds as f32);
}

fn place(world: &World, entity: Entity) -> Transform3D {
    match world.get::<Transform2>(entity) {
        Some(flat) => Transform3D { origin: vec3(flat.position.x(), flat.position.y(), 0.), ..Transform3D::IDENTITY },
        None => world.global(entity),
    }
}

fn singles<C>(world: &mut World, step: &mut Step<C>) {
    for entity in world.having::<&NowAndThen>() {
        let Some(own) = world.get::<NowAndThen>(entity) else { continue };
        if !own.on || own.sound.is_empty() {
            continue;
        }
        let center = place(world, own.around.filter(|&who| world.contains(who)).unwrap_or(entity)).origin;
        let flat = world.has::<Transform2>(entity);
        let Some(own) = world.get_mut::<NowAndThen>(entity) else { continue };
        let wait = match own.wait {
            Some(wait) => wait - step.seconds as f32,
            None => {
                own.chance = Random::new(entity.to_bits() ^ 0x5bd1_e995);
                // The first one does not make anybody wait as long as the others.
                own.chance.range(0.3, f64::from(own.every.y).max(0.4)) as f32
            }
        };
        if wait > 0. {
            own.wait = Some(wait);
            continue;
        }
        let between = |chance: &mut Random, pair: Vec2| {
            let (low, high) = (f64::from(pair.x), f64::from(pair.y));
            chance.range(low.min(high), low.max(high).max(low + 1e-6))
        };
        let far = between(&mut own.chance, own.away);
        let turn = own.chance.range(0., std::f64::consts::TAU);
        let up = between(&mut own.chance, own.up);
        let vary = f64::from(own.vary);
        let (loud, high) = (own.chance.range(1. - vary, 1. + vary), own.chance.range(1. - vary, 1. + vary));
        own.wait = Some(between(&mut own.chance, own.every) as f32);
        let (name, volume, range) = (own.sound.clone(), own.volume, own.range);
        let (side, ahead) = (real::cos(turn) * far, real::sin(turn) * far);
        let sound = if flat {
            step.sound(&name, vec2(center.x() + side, center.y() + up))
        } else {
            step.sound(&name, center + vec3(side, up, ahead))
        };
        (sound.volume, sound.pitch) = (volume * loud as f32, high as f32);
        (sound.range, sound.by) = (range, Some(entity));
    }
}

fn beds(world: &mut World, seconds: f32) {
    let usual = world.first::<Hearing>().and_then(|(_, hearing)| hearing.ear);
    let camera = world.first::<Camera>().map(|(camera, _)| camera);
    let camera = camera.or_else(|| world.first::<Camera2>().map(|(camera, _)| camera));
    for entity in world.having::<&Bed>() {
        let Some(bed) = world.get::<Bed>(entity) else { continue };
        let ear = [bed.ear, usual, camera].into_iter().flatten().find(|&ear| world.contains(ear));
        let wanted = ear.map_or(1., |ear| bed.at(place(world, entity), place(world, ear).origin));
        let Some(bed) = world.get_mut::<Bed>(entity) else { continue };
        let much = seconds / bed.fade.max(1e-3);
        let heard = bed.heard.map_or(wanted, |heard| heard + (wanted - heard).clamp(-much, much));
        bed.heard = Some(heard);
        let source = SoundSource {
            file: bed.sound.clone(),
            volume: bed.volume * heard,
            range: Some(0.),
            repeat: true,
            on: heard > 0.003 && !bed.sound.is_empty(),
            ..SoundSource::default()
        };
        if world.get::<SoundSource>(entity) != Some(&source) {
            world.insert(entity, source);
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<NowAndThen>().add::<Bed>();
}
