//! A film of a game that takes none itself, because it has a frame of its own around the engine. This program stops it on
//! the way and asks for one picture after the other, all of the same view and at even distances.
use crate::pictures::{self, Picture};
use crate::problem::{Problem, Result};
use agentengine_video::{Failure, Writer};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// So many pictures are on a strip when nobody says it.
const FRAMES: usize = 12;
/// The most of a strip. In more nobody sees anything.
const MOST: usize = 48;
/// While nobody knows how long it will be, one each so many ticks. When there are too many, every second one goes.
const FIRST: u64 = 4;
/// For a video every second tick is drawn, because each picture is asked for by itself.
const STRIDE: u64 = 2;
const RATE: u32 = 30;

pub struct Reel {
    /// What each `shot` is asked, but for its file.
    ask: Value,
    /// Only for this film. It goes with it.
    folder: PathBuf,
    start: u64,
    now: u64,
    pick: Pick,
    /// Where the next picture of the strip is due.
    next: u64,
    count: usize,
    taken: Vec<(u64, PathBuf)>,
    video: Option<Video>,
}

#[derive(Debug, PartialEq)]
enum Pick {
    /// At most so many in the end, and until then one each so many ticks.
    Most(usize, u64),
    Every(u64),
    /// These ticks, in their order.
    At(Vec<u64>),
}

struct Video {
    file: PathBuf,
    writer: Option<Writer>,
    size: [u32; 2],
    frames: u64,
    next: u64,
    failed: Option<Problem>,
}

impl Reel {
    /// `wish` is that of [`film`](crate::film::film), and `folder` a new one for the pictures.
    pub fn new(wish: &Value, start: u64, folder: PathBuf, clip: Option<&Path>) -> Self {
        let mut ask = json!({"size": null, "view": wish["view"]});
        for key in ["overlays", "around"] {
            if !wish[key].is_null() {
                ask[key] = wish[key].clone();
            }
        }
        let number = |key: &str| wish[key].as_u64().filter(|number| *number > 0);
        let pick = if let Some(every) = number("every") {
            Pick::Every(every)
        } else if let Some(at) = wish["at"].as_array() {
            let tick = |at: &Value| match at.as_str() {
                Some(after) => after.trim_start_matches('+').parse().ok().map(|after: u64| start + after),
                None => at.as_u64(),
            };
            let mut at: Vec<u64> = at.iter().filter_map(tick).collect();
            at.sort_unstable();
            Pick::At(at)
        } else {
            let most = number("frames").map_or(FRAMES, |frames| (frames as usize).clamp(2, MOST));
            Pick::Most(most, number("ticks").map_or(FIRST, |all| all.div_ceil(most as u64 - 1)))
        };
        let video = clip.map(|file| Video {
            file: file.to_owned(),
            writer: None,
            size: [0, 0],
            frames: 0,
            next: start,
            failed: None,
        });
        Self { ask, folder, start, now: start, pick, next: start, count: 0, taken: Vec::new(), video }
    }

    /// Where the game stands.
    pub fn tick(&self) -> u64 {
        self.now
    }
    /// How many ticks have passed.
    pub fn ticks(&self) -> u64 {
        self.now.saturating_sub(self.start)
    }

    /// Where the strip needs its next picture.
    fn due(&self) -> Option<u64> {
        match &self.pick {
            _ if self.taken.len() >= MOST => None,
            Pick::At(all) => all.iter().copied().find(|tick| *tick >= self.next),
            _ => Some(self.next),
        }
    }

    /// So many ticks can pass before the game has to stand still for a picture.
    pub fn room(&self) -> u64 {
        let video = self.video.as_ref().filter(|video| video.failed.is_none()).map(|video| video.next);
        let next = self.due().into_iter().chain(video).min();
        next.map_or(u64::MAX, |next| next.saturating_sub(self.now).max(1))
    }

    /// The game stands at this tick. `shot` draws what is seen there, if it is time for a picture.
    pub fn pass(&mut self, tick: u64, shot: impl FnOnce(Value) -> Result<()>) -> Result<()> {
        if tick < self.now {
            // It has begun anew, or somebody has loaded an older state.
            self.next = tick;
            self.video.iter_mut().for_each(|video| video.next = tick);
        }
        self.now = tick;
        let strip = self.due().is_some_and(|due| due <= tick) && self.taken.last().is_none_or(|last| last.0 != tick);
        let video = self.video.as_ref().is_some_and(|video| video.failed.is_none() && video.next <= tick);
        if strip || video { self.draw(strip, video, shot) } else { Ok(()) }
    }

    fn draw(&mut self, strip: bool, video: bool, shot: impl FnOnce(Value) -> Result<()>) -> Result<()> {
        let file = self.folder.join(format!("{}.png", self.count));
        self.count += 1;
        self.ask["file"] = json!(file);
        shot(self.ask.clone())?;
        if let Some(own) = self.video.as_mut().filter(|_| video) {
            own.next = self.now + STRIDE;
            // The strip is worth something without it.
            own.failed = Picture::read(&file).and_then(|picture| own.push(&picture)).err();
        }
        if !strip {
            let _ = fs::remove_file(file);
            return Ok(());
        }
        self.taken.push((self.now, file));
        if let Pick::Most(most, every) = &mut self.pick
            && self.taken.len() > *most * 2
        {
            *every *= 2;
            let mut count = 0;
            self.taken.retain(|(_, file)| {
                count += 1;
                let stays = count % 2 == 1;
                if !stays {
                    let _ = fs::remove_file(file);
                }
                stays
            });
        }
        self.next = self.now
            + match self.pick {
                Pick::Most(_, every) | Pick::Every(every) => every,
                Pick::At(_) => 1,
            };
        Ok(())
    }

    /// Write the strip to `file`. Returns what a game would answer, and whether there is a video.
    pub fn finish(mut self, file: &Path, shot: impl FnOnce(Value) -> Result<()>) -> Result<(Value, Result<()>)> {
        if matches!(self.pick, Pick::Most(..)) && self.taken.last().is_none_or(|last| last.0 != self.now) {
            self.draw(true, false, shot)?;
        }
        if self.taken.is_empty() {
            let cause = format!("no picture was due from tick {} to {}", self.start, self.now);
            return Err(Problem::no(cause).fix("`--at +8` is 8 ticks after the start, and `--at 8` is tick 8"));
        }
        let most = if let Pick::Most(most, _) = self.pick { most } else { MOST };
        let named: Vec<(String, PathBuf)> = evenly(self.taken.len(), most)
            .into_iter()
            .map(|i| {
                let (tick, file) = &self.taken[i];
                let after = tick.checked_sub(self.start).map(|ticks| format!("  +{:.2} s", ticks as f64 / 60.));
                (format!("{tick}{}", after.unwrap_or_default()), file.clone())
            })
            .collect();
        let shown: Vec<(&str, PathBuf)> = named.iter().map(|(name, file)| (&**name, file.clone())).collect();
        pictures::sheet(&shown, true)?.write(file)?;
        let mut frames: Vec<u64> = evenly(self.taken.len(), most).into_iter().map(|i| self.taken[i].0).collect();
        let whole = if self.ask["around"].is_null() { "the whole picture" } else { "around what was asked for" };
        let (first, last) = (frames[0], frames[frames.len() - 1]);
        let mut text = format!("{} of {} ticks, {first} to {last}, {whole}", frames.len(), self.ticks() + 1);
        if self.taken.len() >= MOST {
            text += &format!("; no strip has more than {MOST} pictures");
        }
        frames.dedup();
        let mut value = json!({"text": text, "frames": frames, "ticks": self.ticks()});
        let video = self.video.take().map_or(Ok(()), |video| {
            value["clip"] = json!({"frames": video.frames, "rate": RATE, "size": video.size});
            video.finish()
        });
        Ok((value, video))
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Video {
    fn push(&mut self, picture: &Picture) -> Result<()> {
        // Both sides of a video are even.
        let [width, height] = [picture.width & !1, picture.height & !1];
        if self.writer.is_none() {
            self.size = [width as u32, height as u32];
            self.writer = Some(Writer::new(&self.file, self.size, RATE).map_err(failed)?);
        }
        let mut pixels = Vec::with_capacity(width * height * 4);
        for line in picture.pixels.chunks_exact(picture.width * 3).take(height) {
            line[..width * 3].chunks_exact(3).for_each(|rgb| pixels.extend([rgb[0], rgb[1], rgb[2], 255]));
        }
        if let Some(writer) = &mut self.writer {
            writer.push(&pixels).map_err(failed)?;
        }
        self.frames += 1;
        Ok(())
    }

    fn finish(self) -> Result<()> {
        match (self.failed, self.writer) {
            (Some(problem), _) => Err(problem),
            (None, Some(writer)) => writer.finish().map_err(failed),
            (None, None) => Err(Problem::no("there was no picture for it")),
        }
    }
}

fn failed(failure: Failure) -> Problem {
    Problem::no(failure.cause).fix(failure.fix)
}

/// At most so many of all, with the first and the last.
fn evenly(all: usize, most: usize) -> Vec<usize> {
    if all <= most {
        return (0..all).collect();
    }
    (0..most).map(|i| (i * (all - 1) + (most - 1) / 2) / (most - 1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Let so many ticks pass, and tell at which ones a picture was asked for.
    fn play(reel: &mut Reel, ticks: u64) -> Vec<u64> {
        let mut asked = Vec::new();
        let end = reel.now + ticks;
        loop {
            let now = reel.now;
            reel.pass(now, |_| {
                asked.push(now);
                Ok(())
            })
            .unwrap();
            if now >= end {
                return asked;
            }
            reel.now += reel.room().min(end - now);
        }
    }
    fn reel(wish: Value) -> Reel {
        Reel::new(&wish, 100, PathBuf::from("no folder of this name"), None)
    }

    #[test]
    fn the_pictures_of_a_strip_are_as_far_apart_as_somebody_wants() {
        let all = play(&mut reel(json!({"ticks": 110})), 110);
        assert_eq!((all.len(), all[1], all[11]), (12, 110, 210));
        assert_eq!(play(&mut reel(json!({"every": 30})), 70), [100, 130, 160]);
        assert_eq!(play(&mut reel(json!({"at": ["+8", 104, 3]})), 50), [104, 108]);
        // Nobody has said how long it is, and it is long.
        let mut long = reel(json!({"frames": 3}));
        play(&mut long, 1000);
        assert!((4..=6).contains(&long.taken.len()), "{:?}", long.taken);
        assert_eq!(long.pick, Pick::Most(3, 256));
        assert_eq!((evenly(5, 3), evenly(2, 3), evenly(24, 12).len()), (vec![0, 2, 4], vec![0, 1], 12));
    }

    #[test]
    fn a_game_that_begins_anew_is_still_filmed() {
        let mut one = reel(json!({"every": 10}));
        play(&mut one, 20);
        one.pass(0, |_| Ok(())).unwrap();
        assert_eq!(one.taken.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(), [100, 110, 120, 0]);
        assert_eq!(one.room(), 10);
    }
}
