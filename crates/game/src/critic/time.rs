//! How long pictures and ticks take, and what takes the time. Real times differ from run to run, and other programs use
//! the computer too, so everything is done several times and the shortest time counts.
use super::tape::{Moment, Tape};
use super::{Flaw, Flaws, Topic};
use crate::game::Game;
use crate::host::Host;
use crate::look::Light;
use crate::picture::Shot;
use agentengine_core::Result;
use agentengine_particles::Emitter;
use std::collections::BTreeMap;
use std::time::Instant;

/// Milliseconds of a picture at 60 a second, and the part of them that one of the two sides may take: other computers
/// are slower than one for developing.
const PICTURE: f64 = 1000. / 60.;
const MUCH: f64 = 0.75;
/// Of one tick. Two of them have to fit into a slow picture.
const TICK: f64 = 6.;
const MOMENTS: usize = 8;
const AGAIN: usize = 3;
/// A program that was built for developing describes its pictures several times slower than the one that players get.
const DEBUG: bool = cfg!(debug_assertions);

/// One moment that was drawn several times.
struct Drawn {
    tick: u64,
    /// The processor, and the graphics card.
    compose: f64,
    card: f64,
    /// The slowest of the same time, to notice another program.
    worst: f64,
    passes: Vec<(String, f64)>,
    draws: u64,
    triangles: u64,
    lamps: usize,
    shadows: usize,
    emitters: usize,
}

fn ms(began: Instant) -> f64 {
    began.elapsed().as_secs_f64() * 1e3
}

impl<G: Game> Host<G> {
    pub(super) fn judge_times(&mut self, tape: &Tape<G>, flaws: &mut Flaws) -> Result<()> {
        let count = tape.len();
        let every = (count / MOMENTS).max(1);
        let mut ticks: BTreeMap<u64, f64> = BTreeMap::new();
        let mut all: Vec<Drawn> = Vec::new();
        for _ in 0..2 {
            self.replay(tape, &mut |host: &mut Self, moment: Moment| {
                let took = host.session.last_time().as_secs_f64() * 1e3;
                // In the first one everything is made and loaded, and no picture was shown before it.
                if !moment.first {
                    ticks.entry(moment.tick).and_modify(|old| *old = old.min(took)).or_insert(took);
                }
                if moment.left % every == every / 2 {
                    let one = host.draw_often(moment.tick)?;
                    // The second time another program may be quiet.
                    match all.iter_mut().find(|old| old.tick == one.tick) {
                        Some(old) => old.better(one),
                        None => all.push(one),
                    }
                }
                Ok(true)
            })?;
        }
        // Only what is far too slow says something about the processor then.
        all.iter_mut().filter(|_| DEBUG).for_each(|one| one.compose *= 0.4);
        let slower = all.iter().max_by(|a, b| a.card.max(a.compose).total_cmp(&b.card.max(b.compose)));
        if let Some(one) = slower.filter(|one| one.card.max(one.compose) > PICTURE * MUCH) {
            let busy = one.worst > one.card.max(one.compose) * 2.;
            let by_card = one.card >= one.compose;
            let (took, side) = if by_card { (one.card, "graphics card") } else { (one.compose, "processor") };
            let (cause, fix) = one.cause(by_card);
            let part = took / PICTURE;
            let guess = DEBUG && !by_card;
            let sure: f64 = if busy || guess { 0.5 } else { 0.85 };
            let guess = if guess { " (guessed from a build for developing: measure it with `--release`)" } else { "" };
            flaws.add(
                Flaw::new(Topic::Speed, "slow pictures", (0.35 + 0.25 * part).min(0.9), sure)
                    .at(one.tick, None)
                    .what(format!(
                        "a picture of {}x{} takes the {side} {took:.0} ms of the {PICTURE:.0} that it has{guess}: {cause}",
                        self.size[0], self.size[1]
                    ))
                    .fix(fix),
            );
        }
        let mut times: Vec<(f64, u64)> = ticks.into_iter().map(|(tick, ms)| (ms, tick)).collect();
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let usual = times.get(times.len() * 95 / 100).copied().unwrap_or_default();
        let worst = times.last().copied().unwrap_or_default();
        if usual.0 > TICK || worst.0 > PICTURE * 1.5 {
            let often = usual.0 > TICK;
            let what = if often {
                format!("5 % of all ticks take longer than {:.1} ms", usual.0)
            } else {
                format!("one tick takes {:.0} ms, and the picture halts there", worst.0)
            };
            let mut fix =
                "`agentengine stats` tells the times of the last ticks; look for loops over all pairs, searches \
                           for a way in every tick, and large meshes that are made anew"
                    .to_owned();
            if DEBUG {
                fix += ". This is a build for developing: try `--release` first";
            }
            flaws.add(
                Flaw::new(Topic::Speed, "slow ticks", if often { 0.6 } else { 0.42 }, if DEBUG { 0.55 } else { 0.8 })
                    .at(if often { usual.1 } else { worst.1 }, None)
                    .what(what)
                    .fix(fix),
            );
        }
        Ok(())
    }

    fn draw_often(&mut self, tick: u64) -> Result<Drawn> {
        let shot = Shot { exact: false, ..Shot::new(self.size) };
        let (mut compose, mut card, mut worst) = (f64::MAX, f64::MAX, 0_f64);
        let mut passes = Vec::new();
        for i in 0..AGAIN {
            let began = Instant::now();
            let picture = self.compose(&shot)?;
            let composed = ms(began) + self.paint(picture)?.as_secs_f64() * 1e3;
            let times = self.painter()?.times();
            let whole = times.iter().find(|(name, _)| name == "whole").map_or(0., |(_, time)| time.as_secs_f64() * 1e3);
            // The first one brings pictures and meshes to the card.
            if i > 0 {
                compose = compose.min(composed);
                worst = worst.max(composed.max(whole));
                if whole < card {
                    card = whole;
                    passes = times.into_iter().map(|(name, time)| (name, time.as_secs_f64() * 1e3)).collect();
                }
            }
        }
        let drawn = self.painter()?.drawn();
        let world = self.session.world();
        let lamps = || world.into_iter().flat_map(|world| world.all::<Light>());
        Ok(Drawn {
            tick,
            compose,
            card,
            worst,
            passes,
            draws: drawn["draws"].as_u64().unwrap_or(0),
            triangles: drawn["triangles"].as_u64().unwrap_or(0) + drawn["shadow_triangles"].as_u64().unwrap_or(0),
            lamps: lamps().count(),
            shadows: lamps().filter(|(_, lamp)| lamp.shadow).count(),
            emitters: world.map_or(0, |world| world.all::<Emitter>().count()),
        })
    }
}

impl Drawn {
    /// Keep the shorter times of the two.
    fn better(&mut self, other: Self) {
        self.compose = self.compose.min(other.compose);
        self.worst = self.worst.min(other.worst);
        if other.card < self.card {
            (self.card, self.passes) = (other.card, other.passes);
        }
    }

    /// What takes the time, and what to do about it.
    fn cause(&self, by_card: bool) -> (String, String) {
        if !by_card {
            let cause = format!("{} draw calls are described anew for each picture", self.draws);
            return (
                cause,
                "join things that never move into one model, and let equal ones share mesh and material".into(),
            );
        }
        let largest = self
            .passes
            .iter()
            .filter(|(name, _)| name != "whole")
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .cloned()
            .unwrap_or_default();
        let (name, took) = largest;
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        let (cause, fix) = if has(&["shadow"]) {
            (
                format!("{} lamps cast shadows, and {} triangles are drawn", self.shadows, self.triangles),
                "let only the one or two most important lamps have `shadow = true`",
            )
        } else if has(&["particle", "half layers", "transparent"]) {
            (
                format!("{} emitters and what else can be seen through", self.emitters),
                "use fewer and smaller particles; `agentengine call particles` tells which cover the picture often",
            )
        } else if has(&["lamp", "light"]) {
            (format!("{} lamps", self.lamps), "give lamps a smaller `range`, and take away those that light nothing")
        } else if name == "air" {
            ("the air that one can see".to_owned(), "give the `air` of the `sky` the `quality` `low`")
        } else if has(&["focus"]) {
            ("the lens of the camera".to_owned(), "leave out its `focus` in play, or offer it as a setting")
        } else if has(&["reflection", "occlusion", "lens", "blur", "half"]) {
            ("an effect over the whole picture".to_owned(), "turn it down in `sky`, or offer it as a setting")
        } else {
            (
                format!("{} triangles in {} draw calls", self.triangles, self.draws),
                "use models with fewer triangles, or let what is far away be left out",
            )
        };
        (format!("`{name}` alone takes {took:.1} ms ({cause})"), fix.to_owned())
    }
}
