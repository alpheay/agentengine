use crate::art::Recent;
use crate::{Art, Frame, Mode, Sprite};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, World};

/// Plays the clips of the image that the `sprite` of the same entity has. The clips are in the sheet
/// beside the image. [`animate`] moves it on.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_world::*;
/// # let mut world = World::new(); let hero = world.spawn("hero");
/// world.with(hero, Sprite::new("hero.png")).with(hero, SpriteAnimation::new("idle"));
/// let animation = world.get_mut::<SpriteAnimation>(hero).unwrap();
/// animation.play("run");                 // Goes on, if it runs already.
/// animation.play_once("hit", "run");     // From the start, and then runs again.
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct SpriteAnimation {
    /// The name of the clip.
    pub clip: String,
    /// 2 is twice as fast, and 0 stands still.
    #[reflect(min = 0)]
    pub speed: f32,
    /// Seconds since the start of the clip.
    #[reflect(memory)]
    pub time: f64,
    /// Play the clip once and then this one, whatever the sheet says.
    pub then: Option<String>,
    /// Whether the clip was played to its end and stays at its last frame.
    #[reflect(live)]
    pub finished: bool,
    /// Whether the first frame has been shown, and so its events have happened.
    #[reflect(memory)]
    pub started: bool,
}

impl Default for SpriteAnimation {
    fn default() -> Self {
        Self { clip: String::new(), speed: 1., time: 0., then: None, finished: false, started: false }
    }
}

impl SpriteAnimation {
    pub fn new(clip: impl Into<String>) -> Self {
        Self { clip: clip.into(), ..Self::default() }
    }
    /// Change to a clip. Nothing happens if it plays already.
    pub fn play(&mut self, clip: &str) {
        if self.clip != clip || self.then.is_some() {
            self.restart(clip);
        }
    }
    /// Play a clip from its start, also when it is the same.
    pub fn restart(&mut self, clip: &str) {
        *self = Self { clip: clip.to_owned(), speed: self.speed, ..Self::default() };
    }
    /// Play a clip from its start, once, and then another one.
    pub fn play_once(&mut self, clip: &str, then: &str) {
        self.restart(clip);
        self.then = Some(then.to_owned());
    }
}

/// What happened while a clip played.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationEvent {
    pub entity: Entity,
    pub clip: String,
    /// The name from the sheet, or `finished` at the end of a clip that is played once.
    pub name: String,
}

/// Move all sprite animations on and set the frames of their sprites. Returns what happened, in the
/// order of the entities. Call it in the step.
///
/// The result does not depend on the frame rate or on what was loaded before. A clip that does not exist
/// leaves the sprite as it is; [`problems`](crate::problems) tells of it.
pub fn animate(world: &mut World, art: &Art, seconds: f64) -> Vec<AnimationEvent> {
    let mut events = Vec::new();
    let mut recent = Recent::default();
    world.each::<(&mut SpriteAnimation, &mut Sprite)>(|entity, (animation, sprite)| {
        let picture = recent.get(art, &sprite.image);
        let mut left = seconds * f64::from(animation.speed.max(0.));
        // A clip can lead to another one within a step. More than some would be a circle without time.
        for _ in 0..16 {
            let Some(clip) = picture.clip(&animation.clip) else { return };
            let length = clip.seconds();
            let count = clip.frames.len();
            let once = clip.mode == Mode::Once || animation.then.is_some();
            // Back and forth, the frames at both ends are shown once.
            let back = if clip.mode == Mode::PingPong && !once { length_back(&clip.ends) } else { 0. };
            let round = length + back;
            let mut tell = |place: usize| {
                if let Some(name) = clip.events.get(&(place as u32)) {
                    let (clip, name) = (animation.clip.clone(), name.clone());
                    events.push(AnimationEvent { entity, clip, name });
                }
            };
            let frame_at = |time: f64| {
                let time = if once { time + CLOSE } else { (time + CLOSE).rem_euclid(round) };
                if time < length || back == 0. { clip.place(time) } else { place_back(&clip.ends, time - length) }
            };
            if !animation.started {
                animation.started = true;
                tell(0);
            }
            let from = animation.time;
            let mut to = from + left;
            let stop = once && to >= length;
            if stop {
                to = length;
            }
            // Every frame that begins on the way, also more than one in a long step.
            if left > 0. && !animation.finished {
                let mut time = from;
                // Only so many rounds as someone could notice.
                for _ in 0..count * 2 * 8 {
                    let next = next_start(&clip.ends, time, back);
                    if next > to + CLOSE || (stop && next >= length - CLOSE) {
                        break;
                    }
                    time = next;
                    tell(frame_at(next));
                }
            }
            animation.time = if once { to } else { to.rem_euclid(round) };
            sprite.frame = Frame::Number(clip.frames[frame_at(animation.time)]);
            if !stop || animation.finished {
                return;
            }
            events.push(AnimationEvent { entity, clip: animation.clip.clone(), name: "finished".into() });
            left -= length - from;
            let then = animation.then.take().unwrap_or_else(|| clip.then.clone());
            if then.is_empty() {
                animation.finished = true;
                return;
            }
            let speed = animation.speed;
            *animation = SpriteAnimation { speed, ..SpriteAnimation::new(then) };
        }
    });
    events
}

/// Times that are only different because numbers have an end. A frame that begins at the very end of a step
/// is part of that step, and never of two.
const CLOSE: f64 = 1e-9;

/// How long the way back takes, without the first and the last frame.
fn length_back(ends: &[f64]) -> f64 {
    match ends.len() {
        0..=2 => 0.,
        count => ends[count - 2] - ends[0],
    }
}
/// The frame at a time of the way back.
fn place_back(ends: &[f64], time: f64) -> usize {
    let count = ends.len();
    let at = ends[count - 2] - time;
    // A frame owns its start, and backwards that is its later end.
    ends.partition_point(|end| *end < at).clamp(1, count - 2)
}
/// When the next frame begins after a time that can be in a later round.
fn next_start(ends: &[f64], time: f64, back: f64) -> f64 {
    let length = ends.last().copied().unwrap_or(1.);
    let round = length + back;
    let base = (time / round).floor() * round;
    let within = time - base;
    let forward = ends.iter().copied().find(|end| *end > within + CLOSE);
    if let Some(end) = forward {
        return base + end;
    }
    if back == 0. {
        return base + round;
    }
    let turns = (1..ends.len().saturating_sub(1)).rev().map(|i| length + ends[ends.len() - 2] - ends[i - 1]);
    base + turns.into_iter().find(|end| *end > within + CLOSE).unwrap_or(round)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Image, Sheet, problems};
    use std::collections::BTreeMap;

    fn stage(clip: Clip) -> (World, Entity, Art) {
        let art = Art::default();
        let idle = Clip { frames: [5].into(), fps: 10., ..Clip::default() };
        let sheet = Sheet::grid(8, 8).with_clip("run", clip).with_clip("idle", idle);
        art.insert("hero.png", Image::new(48, 8), sheet).unwrap();
        let mut world = World::new();
        let hero = world.spawn("hero");
        world.with(hero, Sprite::new("hero.png")).with(hero, SpriteAnimation::new("run"));
        (world, hero, art)
    }
    fn frame(world: &World, hero: Entity) -> u32 {
        match world.get::<Sprite>(hero).unwrap().frame {
            Frame::Number(n) => n,
            _ => panic!("a number"),
        }
    }
    fn names(events: Vec<AnimationEvent>) -> Vec<String> {
        events.into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn a_loop_tells_every_event_once() {
        let events = BTreeMap::from([(0, "start".to_owned()), (2, "step".to_owned())]);
        let (mut world, hero, art) = stage(Clip { frames: "0-3".into(), fps: 10., events, ..Clip::default() });
        let mut frames = Vec::new();
        let mut told = Vec::new();
        for _ in 0..79 {
            told.extend(names(animate(&mut world, &art, 0.0125)));
            frames.push(frame(&world, hero));
        }
        // Almost a second is two and a half rounds.
        assert_eq!(told, ["start", "step", "start", "step", "start"]);
        assert_eq!((frames[0], frames[8], frames[30], frames[40]), (0, 1, 3, 1));
        // The same in one long step, except for the frames between.
        let (mut world, _, art) = stage(Clip { frames: "0-3".into(), fps: 10., ..Clip::default() });
        animate(&mut world, &art, 1.05);
        assert_eq!(frame(&world, hero), 2);
    }

    #[test]
    fn back_and_forth() {
        let (mut world, hero, art) =
            stage(Clip { frames: "0-3".into(), fps: 10., mode: Mode::PingPong, ..Clip::default() });
        let mut frames = Vec::new();
        animate(&mut world, &art, 0.05);
        for _ in 0..13 {
            frames.push(frame(&world, hero));
            animate(&mut world, &art, 0.1);
        }
        assert_eq!(frames, [0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0]);
    }

    #[test]
    fn once_and_then() {
        let clip = Clip { frames: "0-1".into(), fps: 10., mode: Mode::Once, then: "idle".into(), ..Clip::default() };
        let (mut world, hero, art) = stage(clip.clone());
        assert!(animate(&mut world, &art, 0.15).is_empty());
        assert_eq!(names(animate(&mut world, &art, 0.1)), ["finished"]);
        assert_eq!((frame(&world, hero), world.get::<SpriteAnimation>(hero).unwrap().clip.as_str()), (5, "idle"));

        let (mut world, hero, art) = stage(Clip { then: String::new(), ..clip });
        assert_eq!(names(animate(&mut world, &art, 5.)), ["finished"]);
        assert!(animate(&mut world, &art, 5.).is_empty());
        assert_eq!(frame(&world, hero), 1);
        // From code, a clip that loops can be played once too.
        let animation = world.get_mut::<SpriteAnimation>(hero).unwrap();
        animation.play_once("idle", "run");
        assert_eq!(names(animate(&mut world, &art, 0.15)), ["finished"]);
        assert_eq!(frame(&world, hero), 0);
        assert!(problems(&world, &art).is_empty());
        world.get_mut::<SpriteAnimation>(hero).unwrap().play("ran");
        assert!(problems(&world, &art)[0].contains("did you mean `run`"));
    }
}
