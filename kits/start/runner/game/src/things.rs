//! What the runner meets: gems and cherries to take, and animals to jump over or on.
use crate::kit::platformer;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::sprite::SpriteAnimation;

/// Something to take. It is taken when the runner is near.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub enum Treat {
    Gem,
    /// It saves the runner once.
    Cherry,
}

/// An animal. Where it is depends only on the time since it has seen the runner, so nothing about it is by chance.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Foe {
    pub does: Does,
    /// Towards the runner, in units per second.
    pub speed: f32,
    /// How high it hops, or how far up and down it flies.
    pub height: f32,
    /// How long that takes.
    #[reflect(min = 0.1)]
    pub seconds: f32,
    /// It begins when the runner is so near.
    pub wakes: f32,
    /// How large it is: half of its width, and its height.
    pub size: Vec2,
    #[reflect(memory)]
    pub from: Option<Vec2>,
    #[reflect(memory)]
    pub since: f32,
}
impl Default for Foe {
    fn default() -> Self {
        let size = Vec2::new(0.45, 0.8);
        Self { does: Does::Walks, speed: 0., height: 0., seconds: 1., wakes: 17., size, from: None, since: 0. }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Does {
    #[default]
    Walks,
    Hops,
    Flies,
}

/// Something that is over: it goes away after so many ticks, and falls if it has a speed.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Gone {
    pub ticks: u32,
    pub speed: Vec2,
}

/// The mushroom throws the runner up so high.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Throws {
    pub height: f32,
    /// How flat it is, from 0 to 1.
    #[reflect(memory)]
    pub flat: f32,
}

pub fn types(types: &mut Types) {
    types.add::<Treat>().add::<Foe>().add::<Gone>().add::<Throws>();
}

impl Foe {
    /// Where its feet are after so many seconds.
    pub fn at(&self, from: Vec2, seconds: f32) -> Vec2 {
        let along = from - Vec2::new(self.speed * seconds, 0.);
        match self.does {
            Does::Walks => along,
            // It sits for a third of the time.
            Does::Hops => {
                let part = ((seconds / self.seconds).fract() * 1.5 - 0.5).max(0.);
                along + Vec2::new(0., self.height * 4. * part * (1. - part))
            }
            Does::Flies => {
                let turn = f64::from(seconds / self.seconds) * std::f64::consts::TAU;
                along + Vec2::new(0., self.height * real::sin(turn) as f32)
            }
        }
    }
    /// Whether somebody whose feet are there touches it.
    pub fn touches(&self, own: Vec2, feet: Vec2) -> bool {
        (feet.x - own.x).abs() < self.size.x + 0.2 && feet.y < own.y + self.size.y && feet.y + 1.1 > own.y
    }
}

/// All that have one of these, with their places.
pub fn placed<T: Component>(world: &World) -> impl Iterator<Item = (Entity, &T, Vec2)> {
    world.all::<T>().filter_map(|(one, own)| Some((one, own, world.get::<Transform2>(one)?.position)))
}

/// What has happened to the runner in this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Met {
    /// Whether it is a cherry, and where it was.
    Took(bool, Vec2),
    Stomped(Vec2),
    Bitten(Vec2),
    Thrown(Vec2),
}

/// Animals go their way, and what is over goes away. `x` is where the runner is.
pub fn move_on(world: &mut World, x: f32) {
    world.each::<(&mut Foe, &mut Transform2, &mut SpriteAnimation, &mut Sprite)>(|_, (foe, place, clip, sprite)| {
        let from = *foe.from.get_or_insert(place.position);
        if from.x - x > foe.wakes || place.position.x < x - 24. {
            return;
        }
        foe.since += Tick::DT as f32;
        let before = place.position.y;
        place.position = foe.at(from, foe.since);
        sprite.flip_x = true;
        let up = place.position.y - before;
        clip.play(match foe.does {
            Does::Hops if up > 0.001 => "jump",
            Does::Hops if up < -0.001 => "fall",
            Does::Hops => "idle",
            _ => "walk",
        });
    });
    world.each::<(&mut Throws, &mut Transform2)>(|_, (own, place)| {
        own.flat *= 0.86;
        place.scale = Vec2::new(1. + own.flat * 0.3, 1. - own.flat * 0.5);
    });
    let mut gone = Vec::new();
    world.each::<(&mut Gone, &mut Transform2)>(|one, (over, place)| {
        over.ticks = over.ticks.saturating_sub(1);
        if over.speed != Vec2::ZERO {
            over.speed.y -= 0.6;
            place.position += over.speed * Tick::DT;
        }
        if over.ticks == 0 {
            gone.push(one);
        }
    });
    for one in gone {
        world.despawn(one);
    }
}

/// What the runner touches. Nobody bites who is `safe`.
pub fn meet(world: &mut World, runner: Entity, safe: bool) -> Vec<Met> {
    let mut met = Vec::new();
    let Some(feet) = world.get::<Transform2>(runner).map(|place| place.position) else { return met };
    let fall = world.get::<Character2>(runner).map_or(0., |body| body.velocity.y);
    let foes = placed::<Foe>(world).filter(|(_, foe, at)| foe.touches(*at, feet));
    let foes: Vec<_> = foes.map(|(one, foe, at)| (one, fall < 0. && feet.y > at.y + foe.size.y * 0.3, at)).collect();
    for (foe, lands, at) in foes {
        if !lands {
            met.extend((!safe).then_some(Met::Bitten(at)));
            continue;
        }
        met.push(Met::Stomped(at));
        world.remove::<Foe>(foe);
        world.insert(foe, Gone { ticks: 34, speed: Vec2::new(3., 5.) });
        if let Some(clip) = world.get_mut::<SpriteAnimation>(foe) {
            clip.restart("die");
        }
        platformer::bounce(world, runner, 2.8);
    }

    let middle = feet + Vec2::new(0., 0.7);
    let is_near = |at: Vec2, far: Vec2| (at - middle).abs().x < far.x && (at - middle).abs().y < far.y;
    let treats = placed::<Treat>(world).filter(|(_, _, at)| is_near(*at, Vec2::new(0.8, 1.05)));
    let treats: Vec<_> = treats.map(|(one, treat, at)| (one, *treat == Treat::Cherry, at)).collect();
    for (treat, is_cherry, at) in treats {
        met.push(Met::Took(is_cherry, at));
        world.remove::<Treat>(treat);
        world.insert(treat, Gone { ticks: 26, ..Gone::default() });
        if let Some(clip) = world.get_mut::<SpriteAnimation>(treat) {
            clip.restart("spark");
        }
    }
    let throws = placed::<Throws>(world)
        .find(|(_, _, at)| fall < 0.5 && (at.x - feet.x).abs() < 0.75 && (-0.2..0.75).contains(&(feet.y - at.y)));
    if let Some((mushroom, height, at)) = throws.map(|(one, throws, at)| (one, throws.height, at)) {
        met.push(Met::Thrown(at));
        platformer::bounce(world, runner, height);
        if let Some(own) = world.get_mut::<Throws>(mushroom) {
            own.flat = 1.;
        }
    }
    met
}
