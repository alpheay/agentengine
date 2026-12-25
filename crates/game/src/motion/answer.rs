//! How long the game takes to show that the player has done something: the same game goes on once with the key and
//! once without it, until the two pictures differ.
use super::path::distance;
use super::record::View;
use crate::controls::Controls;
use crate::figures;
use crate::game::Game;
use crate::look::{Light, Material};
use crate::menu::Menu;
use crate::picture::{Composer, Shot};
use crate::session::Session;
use agentengine_animation::{Animator, Shown};
use agentengine_canvas::{Canvas, Draw};
use agentengine_core::{Result, Transform3D, Vec2, Vec3};
use agentengine_sprite::{self as sprite, Seen};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};

/// After so many ticks nobody thinks any more that it was the key.
const MOST: u64 = 40;
/// So many keys of one script are looked at, and so many times the same one. Each needs a copy of the game.
const KEYS: usize = 16;
const AGAIN: usize = 3;
/// In pixels. Less than that is no answer that a player sees.
const LEAST: f64 = 0.5;
/// So many ticks after `set` everything has come to rest.
const RESTS: u64 = 30;

/// How the picture has answered to a key. Ticks count from the one before the key, so 1 is as soon as possible.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The key, action or axis, or `a command`.
    pub input: String,
    /// The last tick before it.
    pub tick: u64,
    /// So many ticks later the first thing in the picture was another one than without the key, and which.
    pub first: Option<(u64, String)>,
    /// The same for the first thing of the world or the camera, not the interface.
    pub figure: Option<(u64, String)>,
    /// So long it was looked for.
    pub waited: u64,
    /// Somebody had changed the state with `set` shortly before, and what is in it can still fall or come to rest.
    pub edited: bool,
    /// Whoever the player moves was struck, strikes, lies, was in the air or could not move just then, so that a key may
    /// have to wait.
    pub busy: bool,
}

/// What somebody sees at the end of a tick.
struct Look {
    view: View,
    bodies: BTreeMap<Entity, Transform3D>,
    figures: Vec<(Entity, Shown)>,
    skins: Vec<(Entity, Option<Material>, Option<Light>)>,
    sprites: Vec<Seen>,
    own: (Vec<Draw>, Vec<Vec2>, String),
    menu: (Vec<Draw>, Vec<Vec2>, String),
}

/// Somebody to look, who does not disturb those who draw.
struct Looker {
    composer: Composer,
    menu: Menu,
}

/// What can differ. Of several the first is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Pose(Entity),
    Body(Entity),
    Camera,
    Skin(Entity),
    Sprite(Entity),
    Own,
    Menu,
}

struct Twin<G: Game> {
    answer: Answer,
    without: Session<G>,
    /// What was different before the key: the game keeps something outside of its state.
    known: BTreeSet<Part>,
}

pub struct Answers<G: Game> {
    done: Vec<Answer>,
    /// Every key with the last tick before it, also those that are not looked at.
    pressed: Vec<(String, u64)>,
    open: Option<Twin<G>>,
    /// With the key and without it.
    lookers: Option<[Looker; 2]>,
    /// The hands of the player after the last tick.
    controls: Controls,
    fingers: BTreeMap<String, f64>,
    /// The command that came before the last tick.
    command: Option<String>,
    edits: u32,
    size: [u32; 2],
}

fn parts(canvas: &Canvas) -> (Vec<Draw>, Vec<Vec2>, String) {
    (canvas.commands.clone(), canvas.points.clone(), canvas.strings.clone())
}

impl Looker {
    fn look<G: Game>(&mut self, session: &mut Session<G>, size: [u32; 2]) -> Result<Look> {
        let picture = self.composer.compose(session, &Shot { exact: true, ..Shot::new(size) }, &[])?;
        self.menu.frame(session, self.composer.fonts()?, size, true, false)?;
        let mut look = Look {
            view: super::record::view(&picture),
            bodies: BTreeMap::new(),
            figures: Vec::new(),
            skins: Vec::new(),
            sprites: Vec::new(),
            own: parts(&picture.canvas),
            menu: parts(&self.menu.canvas),
        };
        let Some(world) = session.world() else { return Ok(look) };
        if picture.eye.is_some() {
            look.bodies = self.composer.stage.items.iter().map(|item| (item.entity, item.place)).collect();
            look.figures = figures::shown(world, &self.composer.library, &session.poses, 1.);
            let skin = |entity: Entity| (entity, world.get(entity).cloned(), world.get(entity).copied());
            look.skins = look.bodies.keys().copied().chain(world.all::<Light>().map(|(e, _)| e)).map(skin).collect();
        }
        let art = self.composer.library.art();
        look.sprites = picture.plane(session.live(), &art).map(|shot| sprite::inspect(&shot)).unwrap_or_default();
        Ok(look)
    }
}

/// All that differs between two pictures so that somebody can see it.
fn differences(a: &Look, b: &Look, size: [u32; 2]) -> BTreeSet<Part> {
    let mut all = BTreeSet::new();
    let size = Vec2::new(size[0] as f32, size[1] as f32);
    let far = |a: Option<[f64; 2]>, b: Option<[f64; 2]>| match (a, b) {
        (Some(a), Some(b)) => distance(&a, &b) > LEAST,
        (a, b) => a.is_some() != b.is_some(),
    };
    for (entity, place) in &a.bodies {
        let moved = b.bodies.get(entity).is_none_or(|other| {
            // One end of it can move while its middle stays.
            let ends = [Vec3::ZERO, Vec3::splat(0.5)];
            ends.iter().any(|end| far(a.view.on(*place * *end, size), a.view.on(*other * *end, size)))
        });
        if moved {
            all.insert(Part::Body(*entity));
        }
    }
    all.extend(b.bodies.keys().filter(|entity| !a.bodies.contains_key(entity)).map(|entity| Part::Body(*entity)));
    for ((entity, pose), (other, before)) in a.figures.iter().zip(&b.figures) {
        let bends = pose.matrices.iter().zip(&before.matrices).any(|(a, b)| {
            let turned = a.basis.rows.iter().zip(&b.basis.rows).any(|(a, b)| (*a - *b).length() > 0.01);
            turned || (a.origin - b.origin).length() > 0.005
        });
        if entity == other && bends {
            all.insert(Part::Pose(*entity));
        }
    }
    let middle = match (&a.view, &b.view) {
        (View::Space(eye), View::Space(_)) => eye.place * (Vec3::FORWARD * 8.),
        (View::Flat(center, ..), _) => Vec3::new(center.x, center.y, 0.),
        _ => Vec3::ZERO,
    };
    // Something at the feet of whoever looks passes sooner than something far away.
    let near = match &a.view {
        View::Space(eye) => eye.place * Vec3::new(0.8, -1., -1.6),
        _ => middle,
    };
    if [middle, middle + Vec3::splat(1.), near].iter().any(|at| far(a.view.on(*at, size), b.view.on(*at, size))) {
        all.insert(Part::Camera);
    }
    for (skin, other) in a.skins.iter().zip(&b.skins).filter(|(a, b)| a.0 == b.0) {
        if skin != other {
            all.insert(Part::Skin(skin.0));
        }
    }
    let sprite = |look: &Look| -> BTreeMap<Entity, (String, [f32; 4])> {
        let rect = |seen: &Seen| [seen.rect.position.x, seen.rect.position.y, seen.rect.size.x, seen.rect.size.y];
        look.sprites.iter().map(|seen| (seen.entity, (seen.shows.clone(), rect(seen)))).collect()
    };
    let (now, before) = (sprite(a), sprite(b));
    // When the camera has moved, everything has.
    if !all.contains(&Part::Camera) {
        for entity in now.keys().chain(before.keys()) {
            let same = now.get(entity).zip(before.get(entity)).is_some_and(|((shows, rect), (other, old))| {
                shows == other && rect.iter().zip(old).all(|(a, b)| f64::from((a - b).abs()) <= LEAST)
            });
            if !same {
                all.insert(Part::Sprite(*entity));
            }
        }
        if a.own != b.own {
            all.insert(Part::Own);
        }
    }
    if a.menu != b.menu {
        all.insert(Part::Menu);
    }
    all
}

/// Whether whoever the player moves is in the middle of something: a blow, a jump, a fall, a moment that stands still.
fn is_busy(world: &World) -> bool {
    let Some(player) = crate::critic::eye::player(world) else { return false };
    let own = std::iter::once(player).chain(world.children(player).iter().copied());
    let acts = |own: &Animator| own.down || own.paused > 0 || own.playing.last().is_some_and(|one| one.once);
    // A jump that is pressed shortly before the ground is kept until there.
    let is_in_air =
        own.clone().filter_map(|one| super::record::walk(world, one)).any(|one| !one.on_ground && !one.flies);
    is_in_air || crate::freeze::left(world) > 0 || own.filter_map(|one| world.get::<Animator>(one)).any(acts)
}

impl<G: Game> Answers<G> {
    pub fn new(session: &Session<G>) -> Self {
        let controls = session.controls.clone();
        let fingers = controls.fingers();
        let size = session.settings.size;
        Self {
            done: Vec::new(),
            pressed: Vec::new(),
            open: None,
            lookers: None,
            controls,
            fingers,
            command: None,
            edits: session.edits,
            size,
        }
    }
    pub fn done(mut self) -> (Vec<Answer>, Vec<(String, u64)>) {
        self.close();
        (self.done, self.pressed)
    }
    fn close(&mut self) {
        if let Some(twin) = self.open.take() {
            self.done.push(twin.answer);
        }
    }

    /// What is down now and was not before, or the new command.
    fn news(&mut self, session: &Session<G>) -> Vec<String> {
        let fingers = session.controls.fingers();
        let new = fingers.iter().filter(|(name, value)| {
            let before = self.fingers.get(*name).copied().unwrap_or(0.);
            value.abs() > before.abs() + 0.05 || **value * before < 0.
        });
        let new: Vec<String> = new.map(|(name, _)| name.clone()).collect();
        let command = session.waiting().first().and_then(|command| {
            let command = agentengine_reflect::Reflect::to_value(command);
            let name = command.as_object().and_then(|all| all.keys().next().cloned());
            Some(format!("send {}", name.or_else(|| command.as_str().map(str::to_owned))?))
        });
        // One that is sent in every tick is still the same.
        let goes_on = std::mem::replace(&mut self.command, command.clone()) == command;
        if new.is_empty() { command.filter(|_| !goes_on).into_iter().collect() } else { new }
    }

    pub fn before(&mut self, session: &mut Session<G>, size: [u32; 2]) {
        self.size = size;
        if std::mem::replace(&mut self.edits, session.edits) != session.edits {
            // The two would differ because of that.
            self.open = None;
        }
        let news = self.news(session);
        self.pressed.extend(news.iter().map(|input| (input.clone(), session.tick.0)));
        // Of several at once nobody can say which one it was.
        let Some(input) = news.into_iter().next() else { return };
        // From here on nobody can say which of the two it was.
        self.close();
        let same = self.done.iter().filter(|answer| answer.input == input).count();
        if self.done.len() >= KEYS || same >= AGAIN {
            return;
        }
        let Ok(mut without) = session.copy_with(self.controls.clone()) else { return };
        // So that both interfaces have the same clock.
        without.smooth = true;
        let lookers = self.lookers.get_or_insert_with(|| {
            let one = || Looker { composer: Composer::new(session.base().library.clone()), menu: Menu::default() };
            [one(), one()]
        });
        let since = session.edited_at.and_then(|at| session.tick.0.checked_sub(at.0));
        let edited = since.is_some_and(|ticks| ticks < RESTS);
        let busy = session.world().is_some_and(is_busy);
        let mut twin = Twin {
            answer: Answer { input, tick: session.tick.0, first: None, figure: None, waited: 0, edited, busy },
            without,
            known: BTreeSet::new(),
        };
        let known = lookers[0].look(session, size).and_then(|with| {
            let without = lookers[1].look(&mut twin.without, size)?;
            Ok(differences(&with, &without, size))
        });
        if let Ok(known) = known {
            twin.known = known;
            self.open = Some(twin);
        }
    }

    pub fn after(&mut self, session: &mut Session<G>) -> Result<()> {
        self.controls = session.controls.clone();
        self.fingers = self.controls.fingers();
        let (Some(twin), Some(lookers)) = (&mut self.open, &mut self.lookers) else { return Ok(()) };
        twin.without.step();
        twin.answer.waited += 1;
        let with = lookers[0].look(session, self.size)?;
        let without = lookers[1].look(&mut twin.without, self.size)?;
        let world = session.world();
        let name = |part: &Part| match part {
            Part::Camera => "the camera".into(),
            Part::Body(entity) | Part::Pose(entity) | Part::Skin(entity) | Part::Sprite(entity) => {
                world.map_or_else(String::new, |world| format!("`{}`", world.label(*entity)))
            }
            Part::Own => "what `draw` draws".into(),
            Part::Menu => "the interface".into(),
        };
        let news = differences(&with, &without, self.size);
        let ticks = twin.answer.waited;
        if let Some(part) = news.difference(&twin.known).next() {
            twin.answer.first.get_or_insert_with(|| (ticks, name(part)));
        }
        // A page that opens or closes is what the key was for. A number that changes is not.
        let pages = [&with, &without].map(|look| look.menu.0.len());
        let turns = pages[0].max(pages[1]) >= 8 && pages[0].min(pages[1]) * 2 <= pages[0].max(pages[1]);
        let by_hand = with.bodies.is_empty() && with.sprites.is_empty();
        let moves = |part: &&Part| match part {
            Part::Camera | Part::Pose(_) | Part::Body(_) | Part::Sprite(_) => true,
            Part::Own => by_hand,
            Part::Menu => turns,
            Part::Skin(_) => false,
        };
        if let Some(part) = news.difference(&twin.known).find(moves) {
            twin.answer.figure = Some((ticks, name(part)));
        }
        if twin.answer.figure.is_some() || ticks >= MOST || twin.without.broken.is_some() {
            self.close();
        }
        Ok(())
    }
}
