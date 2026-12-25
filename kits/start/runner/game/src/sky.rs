//! The day that passes: the colours of the sky, the light, the sun and the moon, and when the lamps are lit.
//! All of it is in `assets/day.toml`.
use super::things::Foe;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{Ambient2, Light2};

/// `assets/day.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Day {
    /// From morning to evening. Between two of them it goes over slowly, also from the last to the first.
    pub hours: Vec<Hour>,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Hour {
    #[reflect(min = 0, max = 24)]
    pub hour: f32,
    /// What the pictures of the day are dyed with.
    pub sky: Color,
    /// How much of the pictures of the night is over them.
    #[reflect(min = 0, max = 1)]
    pub night: f32,
    /// The light on the ground and on all that stands there.
    pub light: Color,
    pub energy: f32,
    /// How bright the lamps are.
    pub lamps: f32,
}
pub static DAY: Tuning<Day> = Tuning::new("assets/day.toml", include_str!("../assets/day.toml"));
/// The colour of the air above the pictures, by day and by night.
const AIR: [u32; 2] = [0x47f3ffff, 0x10183cff];

/// A picture far behind that belongs to the day or to the night.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub enum Hue {
    Day,
    Night,
}
/// The sun or the moon: over the picture from one hour to another.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Orb {
    pub rises: f32,
    pub sets: f32,
}
/// A lamp that is lit when it gets dark, and how bright it is then.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Glows {
    pub energy: f32,
}

/// Its picture is another one when it is out.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Lamp {}

pub fn types(types: &mut Types) {
    types.add::<Lamp>().add::<Hue>().add::<Orb>().add::<Glows>();
}

impl Day {
    pub fn at(&self, hour: f32) -> Hour {
        let hour = hour.rem_euclid(24.);
        let next = self.hours.iter().position(|one| one.hour > hour).unwrap_or(0);
        let (to, from) = (&self.hours[next], &self.hours[(next + self.hours.len() - 1) % self.hours.len()]);
        let long = (to.hour - from.hour).rem_euclid(24.);
        let part = if long > 0. { (hour - from.hour).rem_euclid(24.) / long } else { 0. };
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Hour {
            hour,
            sky: from.sky.lerp(to.sky, part.into()),
            night: mix(from.night, to.night),
            light: from.light.lerp(to.light, part.into()),
            energy: mix(from.energy, to.energy),
            lamps: mix(from.lamps, to.lamps),
        }
    }
}

/// Show this hour. `inside` is how much of the light of the day reaches the runner, and `lamps` how bright the lamps
/// are there by day.
pub fn show(world: &mut World, hour: f32, inside: f32, lamps: f32) {
    let now = DAY.at(hour);
    let mul = |a: Color, b: Color| Color { r: a.r * b.r, g: a.g * b.g, b: a.b * b.b, a: a.a * b.a };
    let air = mul(Color::hex(AIR[0]), now.sky).lerp(Color::hex(AIR[1]), now.night.into());
    world.each::<&mut Camera2>(|_, camera| camera.background = air);
    world.each::<&mut Ambient2>(|_, light| (light.color, light.energy) = (now.light, now.energy * inside));
    world.each::<(&Hue, &mut Sprite)>(|_, (hue, sprite)| {
        sprite.tint = match hue {
            Hue::Day => now.sky,
            Hue::Night => Color::WHITE.with_alpha(f64::from(now.night)),
        };
    });
    // Whoever can hurt is always seen, also in the night.
    let seen = mul(now.light, Color::WHITE).lerp(Color::WHITE, 0.55);
    world.each::<(&Foe, &mut Sprite)>(|_, (_, sprite)| sprite.tint = seen);
    world.each::<(&Orb, &mut Transform2, &mut Sprite)>(|_, (orb, place, sprite)| {
        let part = (now.hour - orb.rises).rem_euclid(24.) / (orb.sets - orb.rises).rem_euclid(24.);
        let up = real::sin(f64::from(part) * std::f64::consts::PI) as f32;
        place.position = Vec2::new(part * 21. - 10.5, up * 6.2 - 2.2);
        // It is redder the lower it stands.
        let low = (1. - up * 2.2).clamp(0., 1.);
        sprite.tint = Color::WHITE.lerp(Color::hex(0xff8a5cff), low.into());
        sprite.visible = part < 1.;
    });
    let lit = now.lamps.max(lamps);
    world.each::<(&Glows, &mut Light2)>(|_, (glows, light)| light.energy = glows.energy * lit);
    let picture = if lit > 0.2 { "lamp" } else { "lamp-out" };
    world.each::<(&Lamp, &mut Sprite)>(|_, (_, sprite)| sprite.frame = picture.into());
}
