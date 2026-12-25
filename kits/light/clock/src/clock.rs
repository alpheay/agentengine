//! The time of day: which light of `light/..` there is at which hour, how one becomes the next, and lamps for the night.
use agentengine_game::prelude::*;

/// Beside the `sky` of a scene. The sky, the sun and the colours follow it.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Clock {
    /// From 0 to 24. 12.5 is half past twelve.
    #[reflect(min = 0, max = 24)]
    pub hour: f64,
    /// Real minutes that a day takes. With 0 the time stands still until the game changes `hour`.
    #[reflect(min = 0)]
    pub minutes: f64,
    /// Over how many hours before the next light the change to it takes.
    #[reflect(min = 0)]
    pub fade: f64,
    /// The lights of a day, in any order. After the last comes the first of the next day.
    pub lights: Vec<Hour>,
    /// How dark it is now, from 0 to 1. [`AtNight`] follows it, and enemies of the night can.
    pub dark: f32,
}

/// One light of a day.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hour {
    /// From this hour on all is as the light says.
    #[reflect(min = 0, max = 24)]
    pub at: f64,
    /// A prefab with a `sky` that has a `picture`.
    pub light: String,
    /// How much lamps shine in it, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub dark: f32,
}

impl Default for Clock {
    fn default() -> Self {
        let hour = |at, light: &str, dark| Hour { at, light: light.into(), dark };
        Self {
            hour: 9.,
            minutes: 12.,
            fade: 1.5,
            lights: vec![
                hour(6.5, "light-golden", 0.),
                hour(8.5, "light-day", 0.),
                hour(18., "light-golden", 0.),
                hour(19.75, "light-sunset", 0.7),
                hour(21.5, "light-night", 1.),
            ],
            dark: 0.,
        }
    }
}

impl Clock {
    /// Such as `09:30`.
    pub fn text(&self) -> String {
        let minutes = (self.hour * 60.) as u32 % (24 * 60);
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    /// The light that there is, the next one, and how far the change between them is, from 0 to 1.
    pub fn now(&self) -> Option<(&Hour, &Hour, f32)> {
        // A day has 24 hours, also around midnight. With one light it is always that one.
        let since = |light: &&Hour| (self.hour - light.at).rem_euclid(24.);
        let from = self.lights.iter().min_by(|a, b| since(a).total_cmp(&since(b)))?;
        let to = self.lights.iter().max_by(|a, b| since(a).total_cmp(&since(b)))?;
        let left = (to.at - self.hour).rem_euclid(24.);
        let long = (to.at - from.at).rem_euclid(24.);
        let fade = self.fade.min(if long > 0. { long } else { 24. });
        let by = if left < fade { (1. - left / fade) as f32 } else { 0. };
        // It begins and ends softly.
        Some((from, to, by * by * (3. - 2. * by)))
    }
}

/// A lamp or a window that shines when it is dark, as far as [`Clock::dark`] says.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct AtNight {
    /// The `energy` of its `light`.
    #[reflect(min = 0)]
    pub light: f32,
    /// The `energy` of its `material`, for one with an `emission`.
    #[reflect(min = 0)]
    pub glow: f32,
}

impl Default for AtNight {
    fn default() -> Self {
        Self { light: 3., glow: 2. }
    }
}

pub fn types(types: &mut Types) {
    types.add::<Clock>().add::<AtNight>();
}

/// Once in each step. Returns the name of a light when half of the change to it is done, for example for other music.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Option<String> {
    let (entity, mut clock) = world.first::<Clock>().map(|(entity, clock)| (entity, clock.clone()))?;
    let half = |clock: &Clock| Some(clock.now()?.2 >= 0.5);
    let before = half(&clock);
    if clock.minutes > 0. {
        clock.hour = (clock.hour + step.seconds * 24. / (clock.minutes * 60.)).rem_euclid(24.);
    }
    let (from, to, by) = clock.now()?;
    let dark = from.dark + (to.dark - from.dark) * by;
    let begins = (before == Some(false) && by >= 0.5).then(|| to.light.clone());

    // The prefabs are read anew each time, which costs little, so that a change of their files is seen at once.
    let mut own = step.start(0, None).world();
    let mut read = |name: &str| {
        let sky = step.spawn(&mut own, name, "", ())?;
        own.get::<Sky>(sky).cloned()
    };
    let sky = if by == 0. {
        read(&from.light)
    } else {
        read(&from.light).zip(read(&to.light)).map(|(a, b)| Sky::between(&a, &b, by))
    };
    if let Some(sky) = sky {
        world.insert(entity, sky);
    }
    clock.dark = dark;
    world.insert(entity, clock);

    world.each::<(&AtNight, &mut Light)>(|_, (lamp, light)| light.energy = lamp.light * dark);
    world.each::<(&AtNight, &mut Material)>(|_, (lamp, material)| material.energy = lamp.glow * dark);
    begins
}
