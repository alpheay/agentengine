//! Plays the tape once more and looks at it: at the state after each tick, and now and then at a picture.
use super::art::Art;
use super::events::Events;
use super::eye::{self, Eyes, player};
use super::ground::Grounds;
use super::hands::Page;
use super::solid::Solids;
use super::sources::Sources;
use super::tape::{Moment, Tape};
use super::text::Texts;
use super::{Facts, Flaw, Flaws, Topic};
use crate::game::Game;
use crate::host::Host;
use crate::picture::{BLIND, Pixels, Shot};
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::Reflect;
use agentengine_world::Entity;
use std::collections::{BTreeMap, BTreeSet};

/// So many pictures of a run are looked at, if it is long.
const PICTURES: usize = 56;
/// Seconds without any change are long.
const STILL: f64 = 3.;

/// How bright pictures are, and whether anything changes between them.
#[derive(Default)]
struct Light {
    /// Since which tick it is so, and how many pictures have said it.
    dark: Option<(u64, u32)>,
    burnt: Option<(u64, u32)>,
    still: Option<u64>,
    before: Vec<[u8; 3]>,
}

/// Rows of cells in which the light is measured.
const ROWS: usize = 90;

/// The mean colors of the cells of a picture.
fn cells(pixels: &Pixels) -> Vec<[u8; 3]> {
    let (w, h) = (pixels.width as usize, pixels.height as usize);
    let side = (h / ROWS).max(1);
    let (columns, rows) = (w / side, h / side);
    let mut all = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let mut sum = [0_u32; 3];
            for y in row * side..(row + 1) * side {
                let from = (y * w + column * side) * 4;
                for pixel in pixels.rgba[from..from + side * 4].as_chunks::<4>().0 {
                    (0..3).for_each(|i| sum[i] += u32::from(pixel[i]));
                }
            }
            all.push(sum.map(|v| (v / (side * side) as u32) as u8));
        }
    }
    all
}

impl Light {
    fn look(&mut self, pixels: &Pixels, tick: u64, scene: bool, menu: bool, flaws: &mut Flaws) {
        let now = cells(pixels);
        let mut luma: Vec<u32> = now
            .iter()
            .map(|c| (u32::from(c[0]) * 299 + u32::from(c[1]) * 587 + u32::from(c[2]) * 114) / 1000)
            .collect();
        luma.sort_unstable();
        let at = |part: f64| luma.get((luma.len() as f64 * part) as usize).copied().unwrap_or(255);
        let white = now.iter().filter(|c| c.iter().all(|v| *v >= 246)).count() as f64 / now.len().max(1) as f64;
        let count = |slot: &mut Option<(u64, u32)>, is_so: bool| -> Option<(u64, u32)> {
            *slot = is_so.then(|| slot.map_or((tick, 1), |(since, count)| (since, count + 1)));
            slot.filter(|(since, count)| *count >= 3 && tick - since >= 90)
        };
        if let Some((since, _)) = count(&mut self.dark, at(0.95) < 38) {
            let flaw = Flaw::new(Topic::Picture, "too dark", 0.55, if at(0.99) < 38 { 0.9 } else { 0.7 })
                .at(since, None)
                .what(format!(
                    "the picture is nearly black: 95 % of it has less than {} % of the brightness",
                    at(0.95) * 100 / 255 + 1
                ))
                .fix("raise `sky.ambient`, add lamps near what matters, or choose a brighter `sky.mood`")
                .seek("light");
            flaws.add(flaw);
        }
        if let Some((since, _)) = count(&mut self.burnt, scene && white > 0.25) {
            let flaw = Flaw::new(Topic::Picture, "burnt out", 0.5, 0.85)
                .at(since, None)
                .what(format!("{:.0} % of the picture are plain white, without any drawing in it", white * 100.))
                .fix("lower the energy of the sun and the lamps, or the colors of what is lit by them")
                .seek("light");
            flaws.add(flaw);
        }
        let changes = self.before.len() != now.len()
            || self.before.iter().zip(&now).any(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 2));
        self.before = now;
        if changes {
            self.still = None;
        } else {
            let since = *self.still.get_or_insert(tick);
            let seconds = (tick - since) as f64 * Tick::DT;
            if seconds >= STILL {
                flaws.0.retain(|one| !(one.fault == "still" && one.tick == since));
                let weight = if menu { 0.25 } else { 0.45 };
                let flaw = Flaw::new(Topic::Picture, "still", weight, 0.85)
                    .at(since, None)
                    .what(format!("nothing on the screen moves for {seconds:.0} s"))
                    .fix("let something live: a figure that breathes, leaves or water that move, dust in the light");
                flaws.add(flaw);
            }
        }
    }
}

fn named(text: &str) -> String {
    text.split('`').nth(1).unwrap_or_default().to_owned()
}
/// Whether two sentences are about one thing: `figure x: no clip` and `the animator of x: no clip` are.
fn is_told(cause: &str, text: &str) -> bool {
    let tail = cause.split_once(": ").map_or(cause, |(_, tail)| tail);
    text.contains(cause) || tail.len() > 12 && text.contains(tail)
}
/// Whether something is only missing because the file that has it could not be read.
fn follows(place: &str, cause: &str) -> bool {
    let file = place.rsplit('/').next().unwrap_or_default();
    let name = file.split('.').next().unwrap_or_default();
    !name.is_empty() && cause.contains("has no") && cause.contains(&format!("`{name}`"))
}

/// The input of a tape, each once: actions, axes and commands.
fn inputs<G: Game>(tape: &Tape<G>) -> Vec<String> {
    let mut all = BTreeSet::new();
    for (controls, commands) in tape.hands() {
        all.extend(controls.fingers().into_iter().filter(|(_, value)| value.abs() > 0.05).map(|(name, _)| name));
        for command in commands {
            let value = command.to_value();
            let name = value.as_object().and_then(|all| all.keys().next().cloned());
            all.extend(name.or_else(|| value.as_str().map(str::to_owned)));
        }
    }
    all.into_iter().collect()
}

impl<G: Game> Host<G> {
    /// What the state and the pictures of the tape say.
    pub(super) fn judge_looks(
        &mut self,
        tape: &Tape<G>,
        sources: &Sources,
        flaws: &mut Flaws,
        facts: &mut Facts,
    ) -> Result<()> {
        self.judge_files(sources, flaws, facts);
        facts.inputs = inputs(tape);
        let every = ((tape.len() / PICTURES) as u64).clamp(10, 45);
        let length = tape.len();
        let (mut events, mut eyes) = (Events::default(), Eyes::default());
        let mut art = Art::new(self.size);
        let (mut grounds, mut texts, mut light) = (Grounds::default(), Texts::default(), Light::default());
        let mut who: Option<Entity> = None;
        let mut names: BTreeMap<String, u64> = BTreeMap::new();
        let mut looked = 0;
        // The page that lay over all pictures so far.
        let mut only: Option<String> = Some(String::new());
        self.replay(tape, &mut |host: &mut Self, moment: Moment| {
            let number = length - moment.left;
            let sample = number.is_multiple_of(every as usize) || moment.left == 0 || number == 1;
            if let Some(world) = host.session.world()
                && (sample || who.is_none_or(|one| !world.contains(one)))
            {
                who = player(world);
                if let Some(who) = who {
                    *names.entry(world.label(who)).or_default() += every;
                }
            }
            events.tick(host, moment, who);
            if let (Some(world), Some(who)) = (host.session.world(), who) {
                eyes.treads(world, who, moment.tick);
            }
            art.cut(&host.session.cuts);
            if !sample {
                return Ok(true);
            }
            looked += 1;
            if only.is_some() {
                only = Some(host.page()?).filter(Page::is_menu).map(|page| page.name());
            }
            events.stiff_ones(host, flaws);
            // Grain is new in each tick, and says nothing about whether something moves.
            let shot = Shot { grain: false, ..Shot::new(host.size) };
            let mut picture = host.compose(&shot)?;
            Self::tell_faults(std::mem::take(&mut picture.faults), moment.tick, flaws);
            let written = host.written(&picture)?;
            let menu = host.menu.canvas.commands.len();
            if let Some(world) = host.session.world() {
                if let Some(eye) = &picture.eye {
                    let stage = &host.composer.stage;
                    let (seen, _) = crate::inspect::look(stage, eye, shot.size);
                    art.look(world, &stage.items, &seen, who, moment.tick);
                    let solids = Solids::of(stage);
                    eyes.stands((stage, &solids), world, eye, moment.tick, every, flaws);
                    if let Some(who) = who {
                        let falls = eyes.falls(world, stage, who, moment.tick, every, flaws);
                        let sees = eye::sees(world, stage, &seen, who).filter(|_| !falls);
                        eyes.look(moment.tick, every, &world.label(who), sees, flaws);
                    }
                    grounds.look(host, &solids, eye, &seen, who, flaws);
                }
                let all = host.composer.library.art();
                if let Some(shot) = picture.plane(host.session.live(), &all).filter(|_| picture.eye.is_none()) {
                    facts.flat = true;
                    let seen = agentengine_sprite::inspect(&shot);
                    art.look_flat(world, &seen, who, moment.tick);
                    if let Some(who) = who {
                        let sees = eye::sees_flat(world, &seen, who);
                        eyes.look(moment.tick, every, &world.label(who), sees, flaws);
                    }
                }
            }
            if picture.eye.is_none() && picture.look.is_none() {
                facts.flat = true;
                art.look_at_canvas(&picture, picture.own.saturating_sub(if menu == 0 { 0 } else { menu + 4 }));
            }
            let has_scene = picture.eye.is_some();
            let pixels = host.develop(picture)?;
            light.look(&pixels, moment.tick, has_scene, menu > 0, flaws);
            host.judge_texts(&mut texts, &shot, &pixels, &written, sources, false, flaws)?;
            host.judge_page(&mut texts, &written, sources, false, flaws)?;
            // At the start, in the middle and near the end.
            if has_scene && [2, 4 + looked / 2].contains(&looked) || has_scene && moment.left < every as usize {
                grounds.flickers(host, &shot, flaws)?;
            }
            Ok(true)
        })?;
        art.end(flaws);
        texts.finish(flaws);
        facts.player = names.into_iter().max_by_key(|(_, ticks)| *ticks).map(|(name, _)| name).unwrap_or_default();
        facts.only = only.unwrap_or_default();
        // Nobody is known by name before the game has been played.
        if !facts.player.is_empty() {
            let icon = flaws.0.iter_mut().find(|one| one.about == Topic::Art && one.fault == "icon");
            icon.into_iter()
                .for_each(|one| one.fix = one.fix.replace("--view player", &format!("--view {}", facts.player)));
        }
        if events.somebody_goes() || !facts.only.is_empty() {
            // On the title page nothing has to move, and that is where the game has looked.
            flaws.0.retain(|one| !(one.about == Topic::Errors && one.what.contains("nothing moves it")));
        }
        events.end(self, &facts.player.clone(), sources, flaws, facts);
        facts.pages =
            texts.seen.into_iter().filter(|text| text.chars().filter(|c| c.is_alphabetic()).count() > 2).collect();
        Ok(())
    }

    /// What cannot be read or found, each once.
    fn tell_faults(faults: Vec<Fault>, tick: u64, flaws: &mut Flaws) {
        for fault in faults {
            let cause = fault.cause.replace('\n', " ");
            if cause.ends_with(BLIND) {
                flaws.add(Flaw::new(Topic::Camera, "no camera", 0.8, 0.95).at(tick, None).what(BLIND).fix(fault.fix));
                continue;
            }
            // The game runs in spite of it, as with one of the log.
            let (cause, weight) =
                cause.strip_prefix("warning: ").map_or((cause.clone(), 0.7), |rest| (rest.into(), 0.41));
            let known =
                |old: &Flaw| old.about == Topic::Errors && (is_told(&old.what, &cause) || follows(&old.place, &cause));
            if flaws.0.iter().any(known) {
                continue;
            }
            let mut flaw = Flaw::new(Topic::Errors, "problem", weight, 0.95)
                .of(named(&cause))
                .at(tick, None)
                .what(cause)
                .fix(if fault.fix.is_empty() { "correct it".into() } else { fault.fix });
            if !fault.file.is_empty() {
                flaw.place = format!("{}:{}", fault.file, fault.line);
            }
            flaws.0.push(flaw);
        }
    }

    /// What the game tells by itself, and how it calls itself.
    fn judge_files(&mut self, sources: &Sources, flaws: &mut Flaws, facts: &mut Facts) {
        let library = &self.composer.library;
        if let Some(world) = self.session.world() {
            library.prepare(world);
        }
        // Files that cannot be read come first: whatever else is missing follows from them.
        let mut faults = library.take_faults();
        faults.extend(self.session.problems(true));
        faults.extend(crate::effects::mistakes(library));
        faults.extend(crate::sound::mistakes(library));
        faults.extend(crate::ground::mistakes(library));
        let mut told: BTreeSet<String> = faults.iter().map(|fault| fault.cause.clone()).collect();
        Self::tell_faults(faults, 0, flaws);
        for (tick, event) in self.session.log(Tick(0)) {
            let (Some(level @ ("error" | "warn")), Some(text)) = (event["level"].as_str(), event["text"].as_str())
            else {
                continue;
            };
            // The first picture says it.
            if text.contains(BLIND) {
                continue;
            }
            // `figure x: no clip` and `the animator of x: no clip` are one.
            if told.iter().any(|cause| is_told(cause, text)) || !told.insert(text.to_owned()) || told.len() > 12 {
                continue;
            }
            // As a fault prints itself.
            let (what, fix) =
                text.split_once(" (fix: ").map_or((text, ""), |(what, fix)| (what, fix.trim_end_matches(')')));
            let (what, fix) = (what.replace('\n', " "), fix.replace('\n', " "));
            // A file that nobody uses hurts no player.
            let weight = match level {
                "error" => 0.85,
                _ if what.contains("uses this one") => 0.2,
                _ => 0.41,
            };
            let flaw = Flaw::new(Topic::Errors, "problem", weight, 0.95)
                .of(named(&what))
                .at(tick.0, None)
                .what(format!("the game says: {what}"))
                .fix(if fix.is_empty() { "look at it with `agentengine log`".into() } else { fix });
            flaws.0.push(flaw);
        }
        let title = self.session.settings.title.clone();
        let words: Vec<String> = title.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect();
        let empty = [
            "",
            "test",
            "demo",
            "game",
            "my",
            "new",
            "untitled",
            "project",
            "sample",
            "template",
            "example",
            "prototype",
            "the",
            "a",
        ];
        if words.iter().all(|word| empty.contains(&word.as_str()) || word.chars().all(|c| c.is_ascii_digit())) {
            flaws.add(
                Flaw::new(Topic::Art, "title", 0.3, 0.8)
                    .what(format!("the game is called \"{title}\", which says nothing about it"))
                    .fix("give it a name with `settings.title`"),
            );
        }
        if !sources.icon && sources.has_code() {
            flaws.add(
                Flaw::new(Topic::Art, "icon", 0.15, 0.95)
                    .what("the game has no icon of its own, so players see a cube with its first letter")
                    .fix(
                        "put a square picture of at least 512 pixels at `assets/icon.png`. A first one: `agentengine \
                         shot assets/icon.png --view player --size 512x512`",
                    ),
            );
        }
        facts.title = title;
    }
}
