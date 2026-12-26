//! From an effect as somebody wrote it to the numbers that the shaders read.
use crate::layout::{Kind, RIBBON, flag};
use crate::meshes::{Model, Models};
use crate::timing::Timing;
use crate::{Amount, Blend, Draw, Effect, Event, Form, Play, Sheet, Source, Start};
use agentengine_core::{Fault, Vec3, real};
use agentengine_reflect::closest;
use bytemuck::Zeroable;
use std::collections::BTreeMap;

/// As many rows as the shader reads, and as many as one table takes.
const SAMPLES: usize = 128;
const PALETTE: usize = 8;
pub(crate) const TABLE_ROWS: usize = 272;
/// The most particles of one emitter.
pub(crate) const MOST: u32 = 1 << 20;

/// An effect that is ready to run.
pub(crate) struct Baked {
    pub effect: Effect,
    /// Parents come before those that come after them.
    pub sources: Vec<BakedSource>,
    /// The longest time in seconds from a birth until all that follows from it is gone.
    pub memory: f64,
    /// What is wrong with it without being a mistake in the file, such as an unknown texture.
    pub faults: Vec<Fault>,
}
pub(crate) struct BakedSource {
    pub name: String,
    pub source: Source,
    pub timing: Timing,
    pub generation: usize,
    /// Index of the emitter that it comes after.
    pub parent: Option<usize>,
    pub laps: u32,
    pub seed: u32,
    /// First row of its table.
    pub table: u32,
    pub colors: u32,
    pub texture: String,
    pub sheet: Option<Sheet>,
    /// What is drawn as a mesh, and where particles appear on one.
    pub model: Option<Model>,
    pub surface: Option<Model>,
    /// Seconds that a tail stays after the death of its particle.
    pub linger: f64,
}

fn name_seed(name: &str) -> u32 {
    // FNV-1a. Another emitter in the file does not change the particles of this one.
    name.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}
fn known<'a, T>(
    map: &'a BTreeMap<String, T>,
    name: &str,
    what: &str,
    at: &str,
    faults: &mut Vec<Fault>,
) -> Option<&'a T> {
    let found = map.get(name);
    if found.is_none() {
        let fix = closest(name, map.keys().map(String::as_str));
        faults.push(Fault::new(format!("{at}: there is no {what} `{name}`")).fix(fix));
    }
    found
}

impl Baked {
    pub fn new(name: &str, effect: Effect, models: &Models, sheets: &BTreeMap<String, Option<Sheet>>) -> Self {
        let mut faults = Vec::new();
        let mut order: Vec<_> =
            effect.emitters.iter().map(|(n, s)| (effect.generation(n).unwrap_or(0), n, s)).collect();
        order.sort_by_key(|(generation, name, _)| (*generation, name.as_str()));
        let mut sources: Vec<BakedSource> = Vec::with_capacity(order.len());
        for (generation, key, source) in order {
            let at = format!("effect `{name}`, emitters.{key}");
            let parent = source.after.as_ref().and_then(|a| sources.iter().position(|s| s.name == a.emitter));
            let longest = |s: &BakedSource| f64::from(s.source.lifetime.high) + s.linger;
            let linger = source.trail.as_ref().map_or(0., |t| f64::from(t.seconds));
            // How often a parent can begin again while the children of its first life are still there.
            let laps = parent.map_or(0, |p| {
                let own = f64::from(source.lifetime.high) + linger;
                (own / longest(&sources[p])).ceil().clamp(1., 64.) as u32 + 1
            });
            let mut texture = source.texture.clone();
            let own_sheet = known(sheets, &texture, "texture", &format!("{at}.texture"), &mut faults).copied();
            if own_sheet.is_none() {
                texture = "soft".into();
            }
            let mut model = |name: &str, key: &str| {
                known(&models.names, name, "mesh", &format!("{at}.{key}"), &mut faults)
                    .or(models.names.get("cube"))
                    .cloned()
            };
            let drawn = if let Draw::Mesh { name } = &source.draw { model(name, "draw") } else { None };
            let surface = if let Form::Mesh { name } = &source.shape { model(name, "shape") } else { None };
            sources.push(BakedSource {
                name: key.clone(),
                timing: if parent.is_some() { Timing::default() } else { Timing::new(&effect, source) },
                generation,
                parent,
                laps,
                seed: name_seed(key),
                table: 0,
                colors: source.color.starts().len().clamp(1, PALETTE) as u32,
                texture,
                sheet: source.sheet.or(own_sheet.flatten()),
                model: drawn,
                surface,
                linger,
                source: source.clone(),
            });
        }
        let mut memory: Vec<f64> = Vec::new();
        for s in &sources {
            let before = s.parent.map_or(0., |p: usize| memory[p]);
            memory.push(before + f64::from(s.source.lifetime.high) + s.linger);
        }
        let memory = memory.into_iter().fold(0., f64::max);
        Self { effect, sources, memory, faults }
    }
}

fn pair(amount: &Amount, scale: f32) -> [f32; 2] {
    [amount.low * scale, amount.high * scale]
}

impl BakedSource {
    /// Places for all of its particles. `speed` is that of the entity, `extra` counts the particles of bursts that were
    /// asked for, and `parent` is what the parent has.
    pub fn capacity(&self, tick: f64, speed: f64, extra: u64, parent: Option<u32>) -> (u32, u32) {
        if let Some(parent) = parent {
            let each = self.source.after.as_ref().map_or(1, |a| a.count.max(1));
            let most = if self.source.limit > 0 { self.source.limit.min(MOST) } else { MOST };
            // Without enough room keep fewer laps. The oldest go early then.
            let fits = |laps: u32| u64::from(parent) * u64::from(each) * u64::from(laps) <= u64::from(most);
            let laps = (1..=self.laps).rev().find(|laps| fits(*laps)).unwrap_or(1);
            let all = u64::from(parent) * u64::from(each) * u64::from(laps);
            return (all.min(u64::from(MOST)) as u32, laps);
        }
        let window = f64::from(self.source.lifetime.high) + self.linger + 2. * tick;
        let need = self.timing.most(window, speed) + extra;
        let limit = if self.source.limit > 0 { self.source.limit.min(MOST) } else { MOST };
        ((need.max(1)).min(u64::from(limit)) as u32, 0)
    }
    /// What it would need without its limit.
    pub fn wanted(&self, tick: f64, speed: f64, extra: u64) -> u64 {
        self.timing.most(f64::from(self.source.lifetime.high) + self.linger + 2. * tick, speed) + extra
    }
    /// Particles that every event gives, and the places in a tail with the time between them.
    pub fn each(&self) -> u32 {
        self.source.after.as_ref().map_or(0, |a| a.count.max(1))
    }
    pub fn tail(&self, tick: f64) -> (u32, f32) {
        let Some(trail) = &self.source.trail else { return (0, 1.) };
        // Not finer than the steps, or some places would stay empty.
        let interval = (f64::from(trail.seconds) / f64::from(trail.points.max(2) - 1)).max(tick * 1.001);
        ((f64::from(trail.seconds) / interval).ceil() as u32 + 2, interval as f32)
    }
    /// Whether there is anything that casts a shadow.
    pub fn casts(&self) -> bool {
        self.source.shadow > 0. && (self.source.draw != Draw::Nothing || self.source.trail.is_some())
    }
    pub fn half_diagonal(&self) -> f32 {
        let aspect = self.source.aspect;
        match &self.model {
            Some(model) => model.radius * aspect.max(1.),
            None => 0.5 * (1. + aspect * aspect).sqrt(),
        }
    }

    /// Everything about it that does not depend on where the entity is. `scale` is the size of the entity.
    pub fn kind(&self, scale: f32, tint: [f32; 4], seed: u32, flat: bool) -> Kind {
        let s = &self.source;
        let radians = f32::to_radians;
        let mut k = Kind::zeroed();
        let mut flags = 0;
        let mut set = |on: bool, flag: u32| flags |= if on { flag } else { 0 };
        set(s.local, flag::LOCAL);
        set(flat, flag::FLAT);
        set(s.lit, flag::LIT);
        set(s.blend == Blend::Add, flag::ADD);
        set(s.blend == Blend::Premultiplied, flag::PREMULTIPLIED);
        set(s.blend == Blend::Solid, flag::SOLID);
        set(s.collide.is_some(), flag::COLLIDES);
        set(s.collide.as_ref().is_some_and(|c| c.depth), flag::DEPTH);
        set(s.collide.as_ref().is_some_and(|c| c.die), flag::DIES);
        set(s.trail.as_ref().is_some_and(|t| t.taper), flag::TAPER);
        set(matches!(s.color.start, Start::Between(..)), flag::BETWEEN);
        k.shape = match &s.shape {
            Form::Point => [0.; 4],
            Form::Sphere { radius, shell } => {
                set(*shell, flag::SHELL);
                [*radius, 0., 0., 0.]
            }
            Form::Box { size, shell } => {
                set(*shell, flag::SHELL);
                [size.x, size.y, size.z, 0.]
            }
            Form::Cone { angle, radius, length } => [radians(*angle), *radius, *length, 0.],
            Form::Disc { radius, hole, outwards } => {
                set(*outwards, flag::OUTWARDS);
                [*radius, *hole, 0., 0.]
            }
            Form::Line { length } => [*length, 0., 0., 0.],
            Form::Mesh { .. } => [1., 0., 0., 0.],
        };
        k.form = match s.shape {
            Form::Point => 0,
            Form::Sphere { .. } => 1,
            Form::Box { .. } => 2,
            Form::Cone { .. } => 3,
            Form::Disc { .. } => 4,
            Form::Line { .. } => 5,
            Form::Mesh { .. } => 6,
        };
        k.draw = match s.draw {
            Draw::Billboard => 0,
            Draw::Stretched { .. } => 1,
            Draw::Horizontal => 2,
            Draw::Vertical => 3,
            Draw::Mesh { .. } => 4,
            Draw::Ribbon { .. } => RIBBON,
            Draw::Nothing => 6,
        };
        if let Some(after) = &s.after {
            k.event = match after.on {
                Event::Birth => 1,
                Event::Death => 2,
                Event::Hit => 4,
            };
            (k.chance, k.pass_on) = (after.chance, after.inherit);
        }
        k.seed = seed ^ self.seed;
        k.table = self.table;
        k.colors = self.colors;
        k.scale = scale;
        k.linger = self.linger as f32;
        if let Some(surface) = &self.surface {
            (k.surface, k.surface_count) = (surface.surface, Models::PICKS);
        }
        k.offset = s.offset.to_array();
        k.direction = s.way().normalized().to_array();
        k.spread = radians(s.spreads());
        // Ages are rounded when they add up. A little less makes a life of 60 ticks end after 60 and not 61.
        k.life = pair(&s.lifetime, 0.99999);
        k.speed = pair(&s.speed, scale);
        k.size = pair(&s.size, scale);
        k.angle = pair(&s.angle, radians(1.));
        k.spin = pair(&s.spin, radians(1.));
        k.gravity = s.gravity * scale;
        k.drag = s.drag;
        k.velocity = s.velocity.to_array();
        k.inherit = s.inherit;
        if let Some(t) = &s.turbulence {
            (k.swirl, k.swirl_scale) = (t.strength * scale, 1. / (t.size * scale).max(1e-4));
        }
        if let Some(orbit) = &s.orbit {
            (k.turn, k.outwards) = (radians(orbit.turn), orbit.outwards * scale);
        }
        if let Some(c) = &s.collide {
            (k.bounce, k.friction) = (c.bounce, c.friction);
        }
        k.radius = if self.model.is_some() { 0.4 } else { 0.1 };
        for (i, pull) in s.attractors.iter().take(4).enumerate() {
            k.pulls[i] = [pull.position.x, pull.position.y, pull.position.z, pull.reach * scale];
            (k.pull_strength[i], k.swallow[i]) = (pull.strength * scale, pull.swallow * scale);
            k.pull_count += 1;
        }
        let bright = s.brightness;
        k.tint = [tint[0] * bright, tint[1] * bright, tint[2] * bright, tint[3]];
        k.alpha = pair(&s.alpha, 1.);
        k.shadow = s.shadow;
        if let Some(trail) = &s.trail {
            k.trail_end = trail.end.to_array();
            k.trail_width = trail.width;
        }
        k.aspect = s.aspect;
        k.soft = s.soft;
        match s.draw {
            Draw::Ribbon { tile } => k.tile = tile,
            Draw::Stretched { by_speed } => k.by_speed = by_speed,
            _ => {}
        }
        let sheet = self.sheet.unwrap_or(Sheet { columns: 1, rows: 1, frames: 1, play: Play::Random, smooth: false });
        let frames = if sheet.frames == 0 { sheet.columns * sheet.rows } else { sheet.frames };
        let (play, rate) = match sheet.play {
            Play::OverLife => (0, 0.),
            Play::Loop { per_second } => (1, per_second),
            Play::Random => (2, 0.),
        };
        k.play = play;
        k.sheet = [sheet.columns as f32, sheet.rows as f32, frames as f32, rate];
        set(sheet.smooth, flag::SMOOTH);
        k.fade = [s.fade.near.x, s.fade.near.y, s.fade.far.x, s.fade.far.y];
        k.largest = s.size.limits().1 * scale * self.half_diagonal();
        k.flags = flags;
        k
    }

    /// Colours at birth, then colour and motion over life in pairs.
    pub fn table(&self) -> Vec<[f32; 4]> {
        let s = &self.source;
        let mut rows = vec![[0.; 4]; TABLE_ROWS];
        for (row, color) in rows.iter_mut().zip(s.color.starts()) {
            *row = color.to_array();
        }
        for i in 0..SAMPLES {
            let t = i as f32 / (SAMPLES - 1) as f32;
            let mut color = s.color.at(t).to_array();
            color[3] *= s.alpha.over_life.at(t);
            rows[PALETTE + 2 * i] = color;
            let swirl = s.turbulence.as_ref().map_or(0., |t_| t_.over_life.at(t));
            rows[PALETTE + 2 * i + 1] =
                [s.size.over_life.at(t), s.speed.over_life.at(t), s.spin.over_life.at(t), swirl];
        }
        rows
    }
}

/// How far particles get from the place where the entity was when they were born. The walls hold for every particle,
/// because each part of the motion takes the largest value that it can have.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub low: [f64; 3],
    pub high: [f64; 3],
    /// The fastest that one can be.
    pub fastest: f64,
    /// Around the middle of a particle.
    pub around: f64,
}

/// What a [`Reach`] is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Walls {
    /// No particle can leave it.
    All,
    /// The same with a closer look. Pictures depend on the other one, because particles are sorted within it.
    Tight,
    /// Nearly all are inside, and that takes a lot less room.
    Most,
}
pub(crate) struct Surroundings {
    /// The axes of the entity, with its scale.
    pub axes: [[f64; 3]; 3],
    pub scale: f64,
    /// The fastest motion of the entity in metres per second.
    pub speed: f64,
    /// The axes were others not long ago, so nothing can be said about directions.
    pub turned: bool,
    pub tick: f64,
}

impl BakedSource {
    /// `circle` says that nothing is in the corners of its texture.
    pub fn reach(&self, at: &Surroundings, parent: Option<&Reach>, walls: Walls, circle: bool) -> Reach {
        let s = &self.source;
        let scale = at.scale;
        let axes = at.axes;
        let turn = |v: Vec3| -> [f64; 3] {
            let v = v.to_array().map(f64::from);
            std::array::from_fn(|r| (0..3).map(|c| axes[c][r] * v[c]).sum())
        };
        let mut low = [0.; 3];
        let mut high = [0.; 3];
        let mut stretch = |axis: usize, a: f64, b: f64| {
            low[axis] += a.min(b);
            high[axis] += a.max(b);
        };
        // Where they appear.
        let round = |r: f32| [f64::from(r); 3];
        let half = match &s.shape {
            Form::Point => [0.; 3],
            Form::Sphere { radius, .. } | Form::Disc { radius, .. } => round(*radius),
            Form::Box { size, .. } => size.to_array().map(|v| f64::from(v) * 0.5),
            Form::Cone { radius, length, .. } => round(radius + length),
            Form::Line { length } => [f64::from(*length) * 0.5, 0., 0.],
            Form::Mesh { .. } => round(self.surface.as_ref().map_or(1., |m| m.radius)),
        };
        let middle = turn(s.offset);
        for axis in 0..3 {
            let half: f64 = (0..3).map(|c| (axes[c][axis] * half[c]).abs()).sum();
            stretch(axis, middle[axis] - half, middle[axis] + half);
        }
        // How they move. `coast` is the way at speed 1 with drag, and `fall` that with acceleration 1.
        let life = f64::from(s.lifetime.high);
        let drag = f64::from(s.drag);
        let (coast, fall) = if drag > 1e-4 {
            let coast = (1. - real::exp(-drag * life)) / drag;
            (coast, (life - coast) / drag)
        } else {
            (life, 0.5 * life * life)
        };
        let factor = s.speed.over_life.limits();
        let factor = if walls == Walls::Most {
            s.speed.over_life.area(1.).abs()
        } else {
            f64::from(factor.0.abs().max(factor.1.abs()))
        };
        let speed = f64::from(s.speed.low.abs().max(s.speed.high.abs())) * scale;
        let spread = match s.shape {
            Form::Cone { angle, .. } => f64::from(angle),
            Form::Sphere { .. } | Form::Mesh { .. } => 180.,
            Form::Disc { outwards: true, .. } => 180.,
            _ => f64::from(s.spreads()),
        };
        let spread = if s.speed.low < 0. { 180. } else { spread }.to_radians();
        let way = turn(s.way());
        let length = way.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        let push = turn(s.velocity);
        let taken = f64::from(s.inherit.abs()) * at.speed
            + parent.map_or(0., |p| p.fastest * s.after.as_ref().map_or(0., |a| f64::from(a.inherit.abs())));
        let gravity = f64::from(s.gravity) * scale;
        let wind = if drag > 1e-4 { s.wind.to_array().map(f64::from) } else { [0.; 3] };
        for axis in 0..3 {
            let off = real::acos((way[axis] / length).clamp(-1., 1.));
            let most = real::cos((off - spread).max(0.)) * speed;
            let least = real::cos((off + spread).min(std::f64::consts::PI)) * speed;
            let drift = coast * factor;
            stretch(axis, 0., (most + push[axis].max(0.) + taken).max(0.) * drift);
            stretch(axis, 0., (least + push[axis].min(0.) - taken).min(0.) * drift);
            // Air carries them, up to its own speed.
            stretch(axis, 0., wind[axis] * (life - coast) * factor);
        }
        stretch(1, 0., -gravity * fall * factor);
        let pull: f64 = s.attractors.iter().map(|a| f64::from(a.strength.abs()) * scale).sum();
        let swirl = s.turbulence.as_ref().map_or(0., |t| {
            let most = t.over_life.limits();
            let own = f64::from(t.strength) * scale;
            match walls {
                Walls::All => 1.5 * f64::from(t.strength * most.0.abs().max(most.1.abs())) * scale,
                Walls::Tight if most.0 >= 0. => 1.5 * own * t.over_life.area(1.),
                Walls::Tight => 1.5 * own * f64::from(most.0.abs().max(most.1.abs())),
                // The air turns, and carries them back again.
                Walls::Most => 0.6 * own * t.over_life.area(1.).abs(),
            }
        });
        let any = pull * fall * factor + swirl * life;
        (0..3).for_each(|axis| stretch(axis, -any, any));
        let gain = if drag > 1e-4 { (1. - real::exp(-drag * life)) / drag } else { life };
        let blown = wind.iter().map(|v| v * v).sum::<f64>().sqrt();
        let push = push.iter().map(|v| v * v).sum::<f64>().sqrt();
        let fastest = speed + push + taken + (gravity.abs() + pull) * gain + blown;
        let fastest = fastest * factor + swirl;

        let farthest = |low: &[f64; 3], high: &[f64; 3]| {
            (0..3).map(|i| low[i].abs().max(high[i].abs()).powi(2)).sum::<f64>().sqrt()
        };
        let sphere = |r: f64| ([-r; 3], [r; 3]);
        if let Some(orbit) = &s.orbit {
            let r = farthest(&low, &high) + f64::from(orbit.outwards.abs()) * scale * life;
            (low, high) = sphere(r);
        }
        if at.turned {
            (low, high) = sphere(farthest(&low, &high));
        }
        if let Some(c) = &s.collide {
            // Off a level floor they get no higher than they fell. Off anything else they can go anywhere.
            if !c.depth && c.planes.iter().all(|p| p.normal.x == 0. && p.normal.z == 0.) {
                let r = low[1].abs().max(high[1].abs());
                (low[1], high[1]) = (-r, r);
            } else {
                (low, high) = sphere(farthest(&low, &high));
            }
        }
        if let Some(parent) = parent {
            for axis in 0..3 {
                low[axis] += parent.low[axis];
                high[axis] += parent.high[axis];
            }
        }
        let size = f64::from(s.size.limits().1) * scale;
        let mut around = size * f64::from(self.half_diagonal());
        if walls != Walls::All && self.model.is_none() && circle {
            // The small versions of the picture reach out of the circle a little.
            around = size * 0.5 * f64::from(s.aspect.max(1.)) * if walls == Walls::Tight { 1.15 } else { 1. };
        }
        if let Draw::Stretched { by_speed } = s.draw {
            around = around.max(0.5 * fastest * f64::from(by_speed) + 0.5 * size * f64::from(s.aspect));
        }
        if let Some(trail) = &s.trail {
            around = around.max(0.5 * size * f64::from(trail.width));
        }
        // Steps are not the exact curve.
        let rounding = 1e-3 * scale + 2. * fastest * at.tick * at.tick * drag.max(1.) + 0.01 * farthest(&low, &high);
        Reach { low: low.map(|v| v - rounding), high: high.map(|v| v + rounding), fastest, around }
    }
}
