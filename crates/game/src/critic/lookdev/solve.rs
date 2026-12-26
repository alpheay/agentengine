//! Which light would do. Nothing is computed with a formula: a copy of the game gets another `sky`, its picture is
//! measured, and only what was seen to work is told.
use super::measure::{self, Tones};
use super::{Change, Check, Limits, Lookdev, short};
use crate::game::Game;
use crate::host::Host;
use crate::look::{Light as Lamp, Sky};
use crate::picture::Shot;
use agentengine_core::Result;
use std::collections::BTreeMap;

/// `sky.ambient` and `sky.exposure`, in hundredths as they are written into a file.
type Light = [i32; 2];
const FIELDS: [&str; 2] = ["ambient", "exposure"];
/// More than this is another scene and not another light, unless the game has so much already.
const AMBIENT: [i32; 2] = [0, 1000];
const EXPOSURE: [i32; 2] = [-800, 800];

/// The first number from which on it `holds`. It holds for the last ones, or for none.
fn first([mut low, high]: [i32; 2], mut holds: impl FnMut(i32) -> Result<bool>) -> Result<Option<i32>> {
    if !holds(high)? {
        return Ok(None);
    }
    let mut known = high;
    while low < known {
        // Towards the lower one, also below zero.
        let middle = low + (known - low) / 2;
        if holds(middle)? { known = middle } else { low = middle + 1 }
    }
    Ok(Some(known))
}

/// A round number well inside of what is allowed, on the side of what it is now. `enough` is how far it goes at most,
/// where nothing ends it.
fn round([low, high]: [i32; 2], now: i32, enough: i32) -> i32 {
    let wide = (high - low).min(enough);
    let (from, to) =
        if now < low { (low + wide / 5, low + wide * 3 / 5) } else { (high - wide * 3 / 5, high - wide / 5) };
    let near = if now < low { from } else { to };
    let nice = |step: i32| {
        let all = [near.div_euclid(step) * step, (near.div_euclid(step) + 1) * step];
        all.into_iter().filter(|one| (from..=to).contains(one)).min_by_key(|one| one.abs_diff(near))
    };
    [100, 50, 10, 5].into_iter().find_map(nice).unwrap_or(near)
}

/// Pictures of the game in another light, each taken once.
struct Trials<'a, G: Game> {
    host: &'a mut Host<G>,
    shot: Shot,
    limits: &'a Limits,
    tones: BTreeMap<Light, Tones>,
    ratios: BTreeMap<i32, Option<f64>>,
    /// What the game has, as it is, for a value that has more than two digits.
    now: [f32; 2],
    start: Light,
}

impl<G: Game> Trials<'_, G> {
    /// Give the game another light.
    fn set(&mut self, light: Light) {
        let value = |i: usize| if light[i] == self.start[i] { self.now[i] } else { light[i] as f32 / 100. };
        let values = [value(0), value(1)];
        set(&mut self.host.session.state.game, values);
    }
    fn tones(&mut self, light: Light) -> Result<Tones> {
        if let Some(known) = self.tones.get(&light) {
            return Ok(*known);
        }
        self.set(light);
        let tones = measure::tones(&self.host.take(&self.shot)?);
        self.tones.insert(light, tones);
        Ok(tones)
    }
    fn ratio(&mut self, ambient: i32) -> Result<Option<f64>> {
        if let Some(known) = self.ratios.get(&ambient) {
            return Ok(*known);
        }
        self.set([ambient, self.start[1]]);
        let ratio = measure::key_to_fill(&self.host.lit(&self.shot)?.values);
        self.ratios.insert(ambient, ratio);
        Ok(ratio)
    }

    fn is_bright_enough(&self, tones: Tones) -> bool {
        self.limits.brightness.is_none_or(|[least, _]| tones.brightness >= least)
            && self.limits.clipped_dark.is_none_or(|most| tones.dark <= most)
    }
    fn is_too_bright(&self, tones: Tones) -> bool {
        self.limits.brightness.is_some_and(|[_, most]| tones.brightness > most)
            || self.limits.clipped_bright.is_some_and(|most| tones.bright > most)
    }

    /// The least and the most ambient light that is tried.
    fn reach(&self) -> [i32; 2] {
        [AMBIENT[0], AMBIENT[1].max(self.start[0] * 2)]
    }
    /// Why no ambient light brings the light and the shadow near enough to each other, or far enough apart. `None` where
    /// nothing takes light: there is nothing to say about it.
    fn no_ambient(&mut self) -> Result<Option<String>> {
        let [_, end] = self.reach();
        let most = self.limits.key_to_fill.map_or(f64::INFINITY, |[_, most]| most);
        if let Some(left) = self.ratio(end)?.filter(|ratio| *ratio > most) {
            let lamps = self.host.session.world().is_some_and(|world| world.first::<Lamp>().is_some());
            let fix = if lamps {
                "Make the lamp that is seen most weaker (`light.energy`), or add a soft one from the other side. Then \
                 look at the sun (`sky.sun_energy`)"
            } else {
                "Turn the sun (`sky.sun`) so that less shadow is seen, lower its `sky.sun_energy`, or add a soft lamp \
                 from the other side"
            };
            let (end, left) = (f64::from(end) / 100., short(left));
            return Ok(Some(format!(
                "no `sky.ambient` up to {end} does it: with that the light is still {left} times as strong as the \
                 shadow. {fix}"
            )));
        }
        Ok(self.ratio(0)?.map(|none| {
            format!(
                "no `sky.ambient` does it: with 0 the light is {} times as strong as the shadow. Turn the sun \
                 (`sky.sun`) so that more shadow is seen, or give it or the lamps more energy",
                short(none)
            )
        }))
    }

    /// From which ambient light on the shadows are bright enough, and up to which the light is not flat. What the game
    /// has is in it when nothing is wrong with that.
    fn ambients(&mut self) -> Result<Option<[i32; 2]>> {
        let all = self.reach();
        let Some([least, most]) = self.limits.key_to_fill else { return Ok(Some(all)) };
        let low = first(all, |light| Ok(self.ratio(light)?.is_some_and(|ratio| ratio <= most)))?;
        let over = first(all, |light| Ok(self.ratio(light)?.is_none_or(|ratio| ratio < least)))?;
        let high = over.map_or(all[1], |over| over - 1);
        Ok(low.filter(|low| *low <= high).map(|low| [low, high]))
    }
    /// An exposure with which brightness and black and white are right.
    fn exposure(&mut self, ambient: i32) -> Result<Option<i32>> {
        let now = self.tones([ambient, self.start[1]])?;
        if self.is_bright_enough(now) && !self.is_too_bright(now) {
            return Ok(Some(self.start[1]));
        }
        let low = first(EXPOSURE, |exposure| {
            let tones = self.tones([ambient, exposure])?;
            Ok(self.is_bright_enough(tones))
        })?;
        let Some(low) = low else { return Ok(None) };
        let over = first([low, EXPOSURE[1]], |exposure| {
            let tones = self.tones([ambient, exposure])?;
            Ok(self.is_too_bright(tones))
        })?;
        let high = over.map_or(EXPOSURE[1], |over| over - 1);
        Ok((low <= high).then(|| round([low, high], self.start[1], 50)))
    }

    /// A light with which as much as possible is right, and what stays wrong whatever the light is.
    fn find(&mut self) -> Result<(Light, String)> {
        let (mut light, mut why) = (self.start, String::new());
        let ambients = self.ambients()?;
        match ambients {
            Some(range) if !(range[0]..=range[1]).contains(&light[0]) => {
                // It multiplies, so a part of itself is what makes a difference.
                light[0] = round(range, light[0], (range[0] / 2).max(50));
            }
            Some(_) => {}
            None => why = self.no_ambient()?.unwrap_or_default(),
        }
        // Black stays black in every exposure, and only more light from everywhere helps.
        let near = light[0];
        let more = [150, 200, 300, 400, 600].map(|part| near.max(20) * part / 100);
        let range = ambients.unwrap_or([near, near]);
        for ambient in [near].into_iter().chain(more).filter(|one| (range[0]..=range[1]).contains(one)) {
            if let Some(exposure) = self.exposure(ambient)? {
                return Ok(([ambient, exposure], why));
            }
        }
        if why.is_empty() {
            why = self.told(near)?;
        }
        Ok((light, why))
    }

    /// Why no exposure does it.
    fn told(&mut self, ambient: i32) -> Result<String> {
        let Some([least, most]) = self.limits.brightness else {
            return Ok(
                "no `sky.exposure` and no `sky.ambient` does it: change the colors that are only black or white, \
                 and lamps that are too strong"
                    .into(),
            );
        };
        let wanted = f64::midpoint(least, most);
        let exposure = first(EXPOSURE, |exposure| Ok(self.tones([ambient, exposure])?.brightness >= wanted))?;
        let Some(exposure) = exposure else {
            return Ok("no `sky.exposure` makes it bright enough: the scene has too little light".into());
        };
        let Tones { dark, bright, .. } = self.tones([ambient, exposure])?;
        let (part, color, what) = if self.limits.clipped_bright.is_some_and(|most| bright > most) {
            (bright, "white", "Lower the sun, or the lamps that are too strong")
        } else {
            (dark, "black", "Brighten what is so dark")
        };
        Ok(format!(
            "no `sky.exposure` does it: with {} the brightness is right, and {} of the picture is only {color}. {what}, \
             or allow more of it",
            f64::from(exposure) / 100.,
            short(part)
        ))
    }
}

fn set<G: Game>(game: &mut G, [ambient, exposure]: [f32; 2]) -> Option<()> {
    let world = game.world_mut()?;
    // A scene without a sky has the light of a studio.
    let first = world.first::<Sky>().map(|(entity, _)| entity);
    let entity = first.unwrap_or_else(|| {
        let entity = world.spawn("sky");
        world.insert(entity, Sky::default());
        entity
    });
    let sky = world.get_mut::<Sky>(entity)?;
    (sky.ambient, sky.exposure) = (ambient, exposure);
    Some(())
}
fn light<G: Game>(host: &Host<G>) -> [f32; 2] {
    let sky = host.session.world().and_then(|world| world.first::<Sky>()).map(|(_, sky)| sky.clone());
    let sky = sky.unwrap_or_default();
    [sky.ambient, sky.exposure]
}

impl<G: Game> Host<G> {
    /// Look for a light with which more is right, and say what to write.
    pub(super) fn brighten(&mut self, limits: &Limits, all: &mut Lookdev) -> Result<()> {
        let is_flat = self.session.world().is_none_or(|world| !crate::stage::has_scene(world));
        let mut copy = self.session.copy()?;
        let why = if is_flat {
            "a flat game has no `sky`: change the colors, the pictures or `ambient2`".to_owned()
        } else if set(&mut copy.state.game, light(self)).is_none() {
            "the light was not tried out: this game has no `world_mut`. `sky.exposure` changes the brightness, \
             `sky.ambient` the shadows"
                .into()
        } else {
            std::mem::swap(&mut copy, &mut self.session);
            let found = self.look_only(|host| host.found(limits));
            std::mem::swap(&mut copy, &mut self.session);
            let (light, tried, why) = found?;
            self.write_down(light, tried, all)?;
            why
        };
        let lights = all.changes.iter().map(|one| {
            let now = trimmed(one.now);
            format!("{} = {} (now {now}) in {}", one.field, trimmed(one.value), one.place)
        });
        let changes = lights.collect::<Vec<_>>().join(", and ");
        let broken: Vec<&str> = {
            let was_good = |limit: &str| all.checks.iter().any(|check| check.limit == limit && check.good);
            all.tried.iter().filter(|one| !one.good && was_good(&one.limit)).map(|one| one.limit.as_str()).collect()
        };
        let has = all.tried.iter().filter(|check| check.is_light());
        let has = has.map(|check| format!("{} {}", check.limit, check.number())).collect::<Vec<_>>().join(", ");
        let but = if broken.is_empty() { String::new() } else { format!(". But {} breaks then", broken.join(", ")) };
        let fix = format!("{changes}. Tried: {has}{but}");
        let why = if why.is_empty() { "no light was found that does it".to_owned() } else { why };
        for check in all.checks.iter_mut().filter(|check| !check.good) {
            let then = all.tried.iter().find(|then| then.limit == check.limit);
            match then {
                Some(then) if check.is_light() && then.good => check.fix = fix.clone(),
                _ if check.is_light() => check.fix = why.clone(),
                // Nobody has to paint what only stands in a wrong light, nor to match colors that nobody sees.
                Some(then) if then.good => check.fix = "nothing more: the light above mends it too".into(),
                Some(then) if then.fix != check.fix => check.fix = format!("in the light above: {}", then.fix),
                _ => {}
            }
        }
        Ok(())
    }

    /// In a copy of the game that nobody plays.
    fn found(&mut self, limits: &Limits) -> Result<([Option<f32>; 2], Vec<Check>, String)> {
        let now = light(self);
        let start = now.map(|value| (value * 100.).round() as i32);
        let shot = self.look_shot();
        let (tones, ratios) = (BTreeMap::new(), BTreeMap::new());
        let mut trials = Trials { host: self, shot, limits, tones, ratios, now, start };
        let (light, why) = trials.find()?;
        if light == start {
            return Ok(([None; 2], Vec::new(), why));
        }
        trials.set(light);
        let tried = self.look_at()?.judge(limits);
        let other = |i: usize| (light[i] != start[i]).then(|| light[i] as f32 / 100.);
        Ok(([other(0), other(1)], tried, why))
    }

    /// Where the values belong. A game can set its light in each tick, and then the file does not count.
    fn write_down(&mut self, light: [Option<f32>; 2], tried: Vec<Check>, all: &mut Lookdev) -> Result<()> {
        if light == [None; 2] {
            return Ok(());
        }
        let now = self::light(self);
        let mut copy = self.session.copy()?;
        let other = now.map(|value| value + 0.25);
        set(&mut copy.state.game, other);
        std::mem::swap(&mut copy, &mut self.session);
        self.look_only(|host| host.session.step());
        let after = self::light(self);
        std::mem::swap(&mut copy, &mut self.session);
        for i in 0..2 {
            let Some(value) = light[i] else { continue };
            let place = if after[i] == other[i] {
                self.line_of(FIELDS[i])
            } else {
                "the code, which sets it while the game runs".into()
            };
            let [now, value] = [now[i], value].map(|v| crate::inspect::round(v.into(), 4));
            all.changes.push(Change { field: format!("sky.{}", FIELDS[i]), now, value, place });
        }
        all.tried = tried;
        Ok(())
    }

    /// The line that gives a field of the sky, or its entity.
    fn line_of(&self, field: &str) -> String {
        let base = self.session.base();
        let new = || match self.session.seen() {
            Some(scene) if base.scenes.scenes().any(|name| name == scene) => {
                format!("a new `[entities.sky]` of assets/scenes/{scene}.toml")
            }
            _ => "a new entity `sky`".into(),
        };
        let Some(world) = self.session.world() else { return new() };
        let Some((sky, _)) = world.first::<Sky>() else { return new() };
        let label = world.label(sky);
        let source = base.scenes.where_from(world, &format!("{label}/sky/{field}"));
        let Ok(source) = source else { return format!("the code, which makes `{label}`") };
        match source.lines.first() {
            Some((file, line, _)) if source.living.is_some() => {
                format!("the code, which has changed what assets/{file}:{line} says")
            }
            Some((file, line, _)) => format!("assets/{file}:{line}"),
            None => format!("the code, which makes `{label}`"),
        }
    }
}

fn trimmed(value: f64) -> String {
    super::trimmed(format!("{value:.3}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_holds_is_found_in_few_steps() {
        let mut asked = 0;
        for wanted in [-800, -799, -3, 0, 7, 800] {
            let found = first(EXPOSURE, |i| {
                asked += 1;
                Ok(i >= wanted)
            });
            assert_eq!(found.unwrap(), Some(wanted));
        }
        assert!(asked <= 6 * 12, "{asked}");
        assert_eq!(first(EXPOSURE, |_| Ok(false)).unwrap(), None);
    }

    #[test]
    fn a_value_is_round_and_not_at_the_edge() {
        assert_eq!(round([31, 87], 0, 50), 50);
        assert_eq!(round([31, 800], 0, 50), 50);
        assert_eq!(round([-120, -80], 0, 50), -100);
        assert_eq!(round([42, 45], 0, 50), 42);
        assert_eq!(round([660, 1000], 150, 330), 800);
        for (range, now) in [([3, 9], 0), ([-9, -3], 0), ([117, 121], 300)] {
            assert!((range[0]..=range[1]).contains(&round(range, now, 50)), "{range:?}");
        }
    }
}
