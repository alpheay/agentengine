//! From what was seen to what somebody would notice, whose fault it is, and what to do about it.
use super::path::{Path, Tremble, distance, middle};
use super::record::{Id, Log, Place, Track, View};
use super::{About, CameraWay, Figure, Finding};
use agentengine_core::{Vec2, Vec3};
use agentengine_world::Entity;
use std::collections::{BTreeMap, BTreeSet};

/// In pixels of a picture with 1080 lines. Less trembling than that is hard to see.
pub const TREMBLE: f64 = 1.5;
/// The same for one leap of the camera, or of a figure in the picture.
const LEAP: f64 = 14.;
/// Who shakes something on purpose lets a swing take longer, in ticks, or nobody would see it. What two rules do to
/// each other goes back and forth with the ticks.
const SHAKE: f64 = 1.8;
/// Seconds. Nobody bears a shaking for longer.
const BEARS: f64 = 1.;
/// The way in one swing for which a trembling is this part of it hides that.
const HIDES: f64 = 0.1;
/// A leap over this part of the height is a cut to another place.
const CUT: f64 = 0.25;
/// Degrees in one tick. Half a turn in four ticks still looks like turning.
const SNAP: f64 = 50.;
/// Degrees between the ends of a swing.
const QUIVER: f64 = 4.;
/// A leap of this part of its height, for a figure.
const STRIDE: f64 = 0.25;

/// Everything that the judges need, in one place.
pub struct Scene<'a> {
    pub log: &'a Log,
    pub size: Vec2,
    /// Pixels of this picture for one of a picture with 1080 lines.
    pub unit: f64,
    /// The pictures of the fast screen, and those at the ends of the ticks.
    fast: Vec<usize>,
    ends: Vec<usize>,
    /// The tick, counted from the first one that was seen, of each picture.
    beats: Vec<usize>,
    /// They are cut in almost every tick, so that means nothing.
    pub always: BTreeSet<Entity>,
}

/// The way of a thing in the picture, its part of that, and its way in the world.
pub struct Ways {
    pub screen: Path<2>,
    pub own: Path<2>,
    pub world: Path<3>,
    /// Where it looks, in degrees around the vertical.
    pub turn: Path<1>,
    pub pictures: Vec<usize>,
}

impl<'a> Scene<'a> {
    pub fn new(log: &'a Log) -> Self {
        let ends: Vec<usize> = log.beats.iter().map(|beat| beat.picture).collect();
        let is_end: BTreeSet<usize> = ends.iter().copied().collect();
        let fast = (0..log.views.len()).filter(|i| !is_end.contains(i)).collect();
        let beats = (0..log.views.len()).map(|i| ends.partition_point(|end| *end < i)).collect();
        let mut counts = BTreeMap::<Entity, usize>::new();
        log.beats.iter().flat_map(|beat| &beat.cuts).for_each(|entity| *counts.entry(*entity).or_default() += 1);
        let often = |count: usize| count >= 10 && count * 2 > log.beats.len();
        Self {
            log,
            size: Vec2::new(log.size[0] as f32, log.size[1] as f32),
            unit: f64::from(log.size[1]) / 1080.,
            fast,
            ends,
            beats,
            always: counts.into_iter().filter(|(_, count)| often(*count)).map(|(entity, _)| entity).collect(),
        }
    }
    pub fn tick(&self, picture: usize) -> u64 {
        self.log.ticks[picture]
    }

    pub fn ways(&self, id: Id, track: &Track, ends: bool) -> Ways {
        let (pictures, log) = (if ends { &self.ends } else { &self.fast }, self.log);
        let mut ways = Ways {
            screen: Path::default(),
            own: Path::default(),
            world: Path::default(),
            turn: Path::default(),
            pictures: Vec::new(),
        };
        let mut before: Option<(usize, Place, [f64; 2])> = None;
        let (mut sum, mut angle) = ([0.; 2], 0.);
        for (picture, place) in track.at(pictures.iter().copied()) {
            let beat = self.beats[picture];
            let seen = place.and_then(|place| {
                let at = log.views[picture].on(place.at, self.size)?;
                let edge = 0.1 * self.size.y();
                let inside =
                    at[0] > -edge && at[1] > -edge && at[0] < self.size.x() + edge && at[1] < self.size.y() + edge;
                inside.then_some((place, at))
            });
            let Some((place, at)) = seen else {
                before = None;
                continue;
            };
            let cut = matches!(id, Id::Entity(entity) if !self.always.contains(&entity)
                && self.since(before.map_or(picture, |old| old.0), picture).any(|beat| log.beats[beat].cuts.contains(&entity)));
            let broken = self.since(before.map_or(picture, |old| old.0), picture).any(|beat| log.beats[beat].broken);
            let mut new = true;
            if let Some((_, old, _)) = before.filter(|_| !cut && !broken) {
                if let Some(there) = log.views[picture].on(old.at, self.size) {
                    sum = [sum[0] + at[0] - there[0], sum[1] + at[1] - there[1]];
                    new = false;
                }
                let flat = |v: Vec3| Vec2::new(v.x, v.z);
                angle += flat(old.way).angle_to(flat(place.way)).to_degrees();
            }
            // A way that stops and goes on for a blow is two ways, and no trembling.
            new |= before.is_some_and(|old| self.halts(old.0, picture));
            let (seconds, tick) = (log.seconds[picture], beat as u64);
            ways.screen.push(seconds, tick, at, new);
            ways.own.push(seconds, tick, sum, new);
            ways.world.push(seconds, tick, [place.at.x(), place.at.y(), place.at.z()], new);
            ways.turn.push(seconds, tick, [angle], new);
            ways.pictures.push(picture);
            before = Some((picture, place, at));
        }
        ways
    }
    /// Between these pictures the whole world has stopped for a blow, or gone on after it.
    fn halts(&self, old: usize, new: usize) -> bool {
        let beats = &self.log.beats;
        self.since(old, new).any(|beat| beat > 0 && beats[beat].halts != beats[beat - 1].halts)
    }
    /// The ticks after one picture and up to another.
    fn since(&self, old: usize, new: usize) -> std::ops::RangeInclusive<usize> {
        let (old, new) = (self.beats[old], self.beats[new].min(self.log.beats.len().saturating_sub(1)));
        old + 1..=new
    }
}

/// How far a picture shifts when only the camera moves: to the side, up, nearer and turned, all in pixels.
fn shift(old: &View, new: &View, at: Vec3, size: Vec2) -> [f64; 4] {
    let (Some(a), Some(b)) = (old.on(at, size), new.on(at, size)) else { return [0.; 4] };
    // What a turn and a zoom do to a point half way to the edge.
    let edge = size.y() * 0.25;
    let (before, now) = (old.scale(at, size), new.scale(at, size));
    let nearer = if before > 1e-9 { (now / before - 1.) * edge } else { 0. };
    let turned = match (old, new) {
        (View::Space(old), View::Space(new)) => {
            let (right, up) = (new.place.basis.column(0), new.place.basis.column(1));
            let before = old.place.basis.column(0);
            before.dot(up).atan2(before.dot(right))
        }
        (View::Flat(.., old), View::Flat(.., new)) => (new - old).to_radians(),
        _ => 0.,
    };
    [b[0] - a[0], b[1] - a[1], nearer, turned * edge]
}

/// Whom the camera follows: it moves in the world and hardly in the picture.
pub fn followed(scene: &Scene) -> Option<Id> {
    if let Some(id) = scene.log.follows.map(Id::Entity).filter(|id| scene.log.tracks.contains_key(id)) {
        return Some(id);
    }
    let mut best: Option<(f64, Id)> = None;
    for (id, track) in scene.log.tracks.iter().filter(|(_, track)| track.moves()) {
        let ways = scene.ways(*id, track, true);
        if ways.screen.len() * 10 < scene.ends.len() * 6 {
            continue;
        }
        let spread = |path: &Path<2>| {
            let of = |axis: usize| {
                let all = path.at.iter().map(|at| at[axis]);
                all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
            };
            of(0).hypot(of(1))
        };
        let (own, screen) = (spread(&ways.own), spread(&ways.screen));
        if own < 40. * scene.unit || screen > own * 0.5 {
            continue;
        }
        let half = scene.size * 0.5;
        let away = middle(ways.screen.at.iter().map(|at| distance(at, &[half.x(), half.y()])).collect());
        // A figure before the hat that it wears.
        let score = away + screen + if track.figure { 0. } else { scene.size.y() };
        if best.is_none_or(|(other, _)| score < other) {
            best = Some((score, *id));
        }
    }
    best.map(|(_, id)| id)
}

/// The way of the camera, in the pixels by which it moves the picture.
pub fn camera_way(scene: &Scene, follows: Option<&Track>, ends: bool, cuts: &BTreeSet<usize>) -> (Path<4>, Vec<usize>) {
    let log = scene.log;
    let pictures = if ends { &scene.ends } else { &scene.fast };
    let mut path = Path::default();
    let (mut sum, mut before) = ([0.; 4], None::<(usize, Vec3)>);
    // Whom it follows, or what is some steps away when nobody is there or fills the picture.
    let near = follows.map_or(1., |track| track.half);
    let there = |view: &View, at: Vec3| {
        let [x, y] = view.on(at, scene.size)?;
        let inside = x >= 0. && y >= 0. && x <= scene.size.x() && y <= scene.size.y();
        let far = !matches!(view, View::Space(eye) if (at - eye.place.origin).length() < near * 2.);
        (inside && far).then_some(at)
    };
    let ahead = |view: &View| match view {
        View::Space(eye) => eye.place * (Vec3::FORWARD * 8.),
        View::Flat(center, ..) => Vec3::new(center.x, center.y, 0.),
        View::None => Vec3::ZERO,
    };
    let places: Vec<Option<Place>> = match follows {
        Some(track) => track.at(pictures.iter().copied()).map(|(_, place)| place).collect(),
        None => vec![None; pictures.len()],
    };
    for (&picture, place) in pictures.iter().zip(places) {
        let view = &log.views[picture];
        let mut new = true;
        if let Some((old, at)) = before {
            new = scene.since(old, picture).any(|beat| cuts.contains(&beat));
            let at = there(view, at).unwrap_or_else(|| ahead(&log.views[old]));
            let shifted = if new { [0.; 4] } else { shift(&log.views[old], view, at, scene.size) };
            sum = std::array::from_fn(|i| sum[i] + shifted[i]);
            new |= scene.halts(old, picture);
        }
        path.push(log.seconds[picture], scene.beats[picture] as u64, sum, new);
        let at = place.and_then(|place| there(view, place.at));
        before = Some((picture, at.unwrap_or_else(|| ahead(view))));
    }
    (path, pictures.clone())
}

pub fn judge(scene: &Scene, findings: &mut Vec<Finding>) -> (Option<CameraWay>, Vec<Figure>) {
    let log = scene.log;
    let follows = followed(scene);
    let has_view = log.views.iter().any(|view| *view != View::None);
    let camera = has_view.then(|| camera(scene, follows, findings));
    let mut figures = Vec::new();
    let mut others = Vec::new();
    // Of a game that draws itself, what goes furthest is what the player looks at.
    let far = |id: &Id| {
        let own = scene.ways(*id, &log.tracks[id], true).own;
        own.way(0..own.len()).0
    };
    let drawn = log.tracks.iter().filter(|(id, track)| matches!(id, Id::Drawn(..)) && track.moves()).map(|(id, _)| *id);
    let main = drawn.max_by(|a, b| far(a).total_cmp(&far(b)));
    for (id, track) in log.tracks.iter().filter(|(_, track)| track.figure || track.moves()) {
        let matters = track.figure || Some(*id) == follows || Some(*id) == main;
        let mut own = Vec::new();
        let figure = figure(scene, *id, track, &mut own);
        if matters {
            figures.extend(figure);
            findings.append(&mut own);
        } else {
            others.append(&mut own);
        }
    }
    // Of other things only the worst is worth a word, and it can be meant like that.
    others.sort_by(|a, b| b.size.total_cmp(&a.size));
    others.dedup_by(|a, b| whole(&a.entity) == whole(&b.entity) && a.fault == b.fault);
    findings.extend(others.into_iter().take(2).map(|finding| Finding { bad: false, ..finding }));
    if figures.is_empty() {
        // A game without anybody has other things that move.
        let mut ways = BTreeMap::<&str, Figure>::new();
        for (id, track) in log.tracks.iter().filter(|(_, track)| track.moves()) {
            let name = whole(&track.name);
            let Some(one) = figure(scene, *id, track, &mut Vec::new()) else { continue };
            if ways.get(name).is_none_or(|old| old.way < one.way) {
                ways.insert(name, Figure { name: name.to_owned(), ..one });
            }
        }
        figures = ways.into_values().collect();
        figures.sort_by(|a, b| b.way.total_cmp(&a.way));
        figures.truncate(20);
    }
    (camera, figures)
}

/// The name of the thing that a part belongs to, such as `chest` for `chest.lid`.
pub fn whole(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

/// The ticks in which the camera goes somewhere else, because the game says so or the state was changed.
pub fn cuts(scene: &Scene) -> BTreeSet<usize> {
    let log = scene.log;
    let mut cuts = BTreeSet::new();
    for (i, beat) in log.beats.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &log.beats[i]);
        // One that `draw` makes can stand where the one of the scene is, so nobody there says nothing.
        let other = before.is_some_and(|before| before.camera.zip(beat.camera).is_some_and(|(old, new)| old != new));
        let told = match beat.camera {
            Some(entity) => beat.cuts.contains(&entity) && !scene.always.contains(&entity),
            None => beat.cuts.iter().any(|entity| !scene.always.contains(entity)),
        };
        let told = told && before.is_some_and(|before| log.views[before.picture] != log.views[beat.picture]);
        if beat.broken || other || told {
            cuts.insert(i);
        }
    }
    cuts
}

fn camera(scene: &Scene, follows: Option<Id>, findings: &mut Vec<Finding>) -> CameraWay {
    let log = scene.log;
    let track = follows.and_then(|id| log.tracks.get(&id));
    let name = track.map(|track| track.name.clone());
    let by_hand = log.beats.iter().filter(|beat| beat.camera.is_none()).count() * 2 > log.beats.len();
    let mut cuts = cuts(scene);
    let told = cuts.iter().filter(|i| **i > 0 && !log.beats[**i].broken).count();
    let (ends, _) = camera_way(scene, track, true, &cuts);
    // A shaking that the game wants is over when its number is 0.
    let mut shaken: BTreeSet<usize> = (0..log.beats.len()).filter(|i| log.beats[*i].shakes).collect();
    let mut leaps = Vec::new();
    let mut clean = 0;
    for jump in ends.jumps(LEAP * scene.unit) {
        let beat = ends.ticks[jump.index] as usize;
        if log.beats[beat].turned || shaken.contains(&beat) {
            continue;
        }
        let from = log.beats[beat - 1].picture;
        let views = &log.views[from + 1..=log.beats[beat].picture];
        if jump.size > CUT * scene.size.y() && views.iter().all(|view| *view == views[0]) {
            clean += 1;
            cuts.insert(beat);
        } else {
            leaps.push((beat, jump.size));
        }
    }
    let least = TREMBLE * scene.unit;
    let is_wanted = |fast: &Path<4>, one: &Tremble| {
        let (all, ends) = fast.way(one.range.clone());
        let steps = fast.between_ticks(one.range.clone()).is_some_and(|share| share < 0.1);
        let lasts = fast.seconds[one.range.end - 1] - fast.seconds[one.range.start];
        let slow = one.swing * 60. > SHAKE && !steps && lasts < BEARS;
        (one.fades || slow) && !(steps && ends > 0.4 * all)
    };
    let (fast, pictures) = camera_way(scene, track, false, &cuts);
    for one in fast.trembles(least).iter().filter(|one| is_wanted(&fast, one)) {
        let beats = fast.ticks[one.range.start].saturating_sub(3)..=fast.ticks[one.range.end - 1] + 3;
        shaken.extend(beats.map(|beat| beat as usize));
    }
    let mut shivers = fast.trembles(least);
    let beats = |one: &Tremble| fast.ticks[one.range.start] as usize..=fast.ticks[one.range.end - 1] as usize;
    shivers.retain(|one| !beats(one).any(|beat| shaken.contains(&beat)));
    // Going back and forth by leaps is trembling.
    leaps.retain(|(beat, _)| !shaken.contains(beat) && !shivers.iter().any(|one| beats(one).contains(beat)));
    let worst = shivers.iter().reduce(|a, b| if b.size > a.size { b } else { a });
    // The way that is left when the smooth one is taken away, in the picture of the figure.
    let still = |path: &Path<2>| path.trembles(0.05 * scene.unit).iter().map(|one| one.size).fold(0., f64::max);
    let on_screen = follows.zip(track).map(|(id, track)| still(&scene.ways(id, track, false).screen));
    let again = log.beats.iter().filter_map(|beat| {
        let at = View::on(&log.views[beat.picture], Vec3::ZERO, scene.size).map(|_| Vec3::ZERO);
        let at = at.unwrap_or_else(|| match &log.views[beat.picture] {
            View::Space(eye) => eye.place * (Vec3::FORWARD * 8.),
            _ => Vec3::ZERO,
        });
        let shifted = shift(&log.views[beat.picture], beat.again.as_ref()?, at, scene.size);
        Some((beat.tick, distance(&shifted, &[0.; 4])))
    });
    let again: Vec<(u64, f64)> = again.filter(|(_, size)| *size > 0.3 * scene.unit).collect();
    let times = |count: usize| if count > 1 { format!(", {count} times in all") } else { String::new() };
    let while_follows = name.as_ref().map_or_else(String::new, |name| format!(" while it follows `{name}`"));
    let entity = if by_hand { "camera of draw".into() } else { "camera".to_owned() };
    let mut find = |what: String, fault: &'static str, ticks: [u64; 2], size: f64, cause: &str, fix: &str| {
        findings.push(Finding {
            about: About::Camera,
            // Going in at once is better than looking at a wall from behind.
            bad: fault != "springs",
            fault,
            entity: entity.clone(),
            ticks,
            size,
            unit: "px",
            what,
            cause: cause.into(),
            fix: fix.into(),
        });
    };
    if again.len() >= 3 {
        let size = middle(again.iter().map(|(_, size)| *size).collect());
        find(
            format!("it depends on how many pictures are drawn: the same moment drawn twice differs by {size:.1} px"),
            "depends on pictures",
            [again[0].0, again[again.len() - 1].0],
            size,
            "`draw` keeps something from picture to picture (a Cell, a static) and goes a part of the way in each, so \
             the camera is twice as fast on a screen of 120 as on one of 60",
            "move it in `step` with what is in the state, `goal_share = 1 - real::pow(0.5, step.seconds / half_time)`, \
             and draw it between the ticks; in a flat world `Camera2` with `smoothing` does that",
        );
    } else if let Some(one) = worst {
        let range = one.range.clone();
        let ticks = [scene.tick(pictures[range.start]), scene.tick(pictures[range.end - 1])];
        let steps = fast.between_ticks(range.clone()).is_some_and(|share| share < 0.2);
        let always = log.beats.iter().filter_map(|beat| beat.camera).any(|camera| scene.always.contains(&camera));
        let same = follows.zip(track).is_some_and(|(id, track)| {
            let own = scene.ways(id, track, false).own;
            own.trembles(least).iter().any(|own| own.size > one.size * 0.5)
        });
        let what = format!("it trembles by {:.1} px{while_follows}{}", one.size, times(shivers.len()));
        if same {
            // Said about the figure, whose fault it is.
        } else if steps && always {
            find(
                what,
                "trembles",
                ticks,
                one.size,
                "`step.cut` is called for it in every tick, so it is never drawn between two ticks",
                "call `step.cut` only in the tick in which it goes to another place",
            );
        } else if steps {
            let smooth = if name.is_some() { ", while the figure is drawn between two ticks" } else { "" };
            find(
                what,
                "trembles",
                ticks,
                one.size,
                &format!("it moves only with the ticks{smooth}"),
                "in `draw` build it from `frame.place(entity)`, not from a place in the state or `world.global`. \
                 A place of your own that `step` moves: keep the one before too and draw at \
                 `before.lerp(now, frame.weight)`, or give an entity a `Camera`, which is drawn between the ticks",
            );
        } else if one.axis == 2 {
            find(
                format!(
                    "it goes nearer and away again from tick to tick, by {:.1} px{while_follows}{}",
                    one.size,
                    times(shivers.len())
                ),
                "trembles",
                ticks,
                one.size,
                "what holds it off the walls finds one in this tick and none in the next. In at once and out slowly \
                 makes a trembling of that",
                "go out only when there was room for 10 ticks, and feel for the walls from a point that is free \
                 itself: a ball that touches something where it begins says something else in each tick",
            );
        } else {
            find(
                what,
                "trembles",
                ticks,
                one.size,
                "its place already goes back and forth from tick to tick in the state",
                "look at it with `step 20 --watch PATH --every 1`. Often it is moved before what it follows, goes more \
                 than the whole way in one tick, or two rules pull at it. A wanted shaking should fade within a second",
            );
        }
    }
    let at = |beat: usize| track.and_then(|track| track.at([log.beats[beat].picture].into_iter()).next()?.1);
    let gone = |beat: usize| at(beat).zip(at(beat.checked_sub(1)?)).map(|(now, old)| now.at.distance_to(old.at));
    let with = |beat: usize, size: f64| {
        // Whoever runs close to the camera is fast in the picture too, but not faster than a moment before.
        if gone(beat).zip(gone(beat - 1)).is_some_and(|(now, before)| now < before * 1.5) {
            return false;
        }
        let view = &log.views[log.beats[beat].picture];
        let moved = at(beat).zip(at(beat - 1)).and_then(|(now, old)| {
            view.on(now.at, scene.size).zip(view.on(old.at, scene.size)).map(|(now, old)| distance(&now, &old))
        });
        moved.is_some_and(|moved| moved > size * 0.6)
    };
    let who = name.as_deref().unwrap_or("what it follows");
    // When, how far it goes in the picture, and how many metres nearer.
    let mut springs = Vec::new();
    leaps.retain(|&(beat, size)| {
        let [old, new] = [beat - 1, beat].map(|i| &log.views[log.beats[i].picture]);
        let way = if with(beat, size) { None } else { nearer(old, new, at(beat).map(|now| now.at)) };
        springs.extend(way.map(|way| (beat, size, way)));
        way.is_none()
    });
    let tick = |beat: usize| log.beats[beat].tick;
    if let Some((beat, size)) = leaps.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }) {
        let with = with(beat, size);
        let (cause, fix) = if with && size < CUT * scene.size.y() {
            (
                format!("`{who}` goes up a step or is pushed there in one tick, and the camera goes along at once"),
                "let the camera follow with a delay, at least its height: in `step` go a part of the way in each tick, \
                 `height += (goal - height) * (1 - real::pow(0.5, step.seconds / 0.08))`",
            )
        } else if with {
            (
                format!("`{who}` was put somewhere else, and pictures between the two ticks show both on the way"),
                "call `step.cut(entity)` for it in the tick in which it goes there",
            )
        } else {
            (
                "it goes there in one tick, and nothing says that this is a cut".to_owned(),
                "if it is meant, call `step.cut(camera)` in that tick; if not, go there over some ticks",
            )
        };
        let ticks = [tick(leaps[0].0), tick(leaps[leaps.len() - 1].0)];
        let what = format!("it leaps by {size:.0} px in tick {}{}", tick(beat), times(leaps.len()));
        find(what, "leaps", ticks, size, &cause, fix);
    }
    if let Some(&(beat, size, way)) = springs.iter().max_by(|a, b| a.2.total_cmp(&b.2)) {
        find(
            format!("it springs {way:.1} m nearer to `{who}` in tick {}{}", tick(beat), times(springs.len())),
            "springs",
            [tick(springs[0].0), tick(springs[springs.len() - 1].0)],
            size,
            "something came between them, and it goes in front of that at once",
            "many games do that, but it looks like a cut: feel for walls with a larger ball, so that it begins sooner, \
             and go in over 3 to 5 ticks",
        );
    }
    CameraWay {
        made_by: if by_hand { "draw" } else { "entity" },
        follows: name,
        way: fast.way(0..fast.len()).0,
        trembles: worst.map_or(0., |one| one.size),
        figure_trembles: on_screen,
        cuts: told + clean,
        shaken: shaken.len() as u64,
    }
}

/// How many metres nearer the eye is, if that is all that it did.
fn nearer(old: &View, new: &View, at: Option<Vec3>) -> Option<f64> {
    let (View::Space(old), View::Space(new)) = (old, new) else { return None };
    // Whom it follows is often hidden when it is that near.
    let at = at.unwrap_or_else(|| old.place * (Vec3::FORWARD * 8.));
    let turned = (0..3).map(|i| old.place.basis.column(i).angle_to(new.place.basis.column(i))).fold(0., f64::max);
    let far = |place: Vec3| (at - place).length();
    let way = far(old.place.origin) - far(new.place.origin);
    (turned.to_degrees() < 2. && way > 0.5 * (new.place.origin - old.place.origin).length()).then_some(way)
}

fn figure(scene: &Scene, id: Id, track: &Track, findings: &mut Vec<Finding>) -> Option<Figure> {
    let ends = scene.ways(id, track, true);
    if ends.screen.len() < 4 {
        return None;
    }
    let fast = scene.ways(id, track, false);
    let name = &track.name;
    let mut find = |what: String,
                    fault: &'static str,
                    ticks: [u64; 2],
                    (size, unit): (f64, &'static str),
                    cause: &str,
                    fix: &str| {
        findings.push(Finding {
            about: About::Figures,
            bad: true,
            fault,
            entity: name.clone(),
            ticks,
            size,
            unit,
            what,
            cause: cause.into(),
            fix: fix.into(),
        });
    };
    let from_to = |ways: &Ways, range: &std::ops::Range<usize>| {
        [scene.tick(ways.pictures[range.start]), scene.tick(ways.pictures[range.end - 1])]
    };
    let scale = |ways: &Ways, i: usize| {
        let [x, y, z] = ways.world.at[i].map(|x| x as f32);
        let at = Vec3::new(x, y, z);
        scene.log.views[ways.pictures[i]].scale(at, scene.size)
    };
    let mut shivers = fast.own.trembles(TREMBLE * scene.unit);
    shivers.retain(|one| {
        // Who starts and stops at high speed is not smooth either, but nobody sees that.
        let swings = (fast.own.seconds[one.range.end - 1] - fast.own.seconds[one.range.start]) / one.swing;
        let seen = one.size > HIDES * fast.own.way(one.range.clone()).0 / swings;
        // A camera that shakes makes a smooth way look like trembling.
        let size = 0.5 * one.size / scale(&fast, one.range.start).max(1e-9);
        let meets = |other: &Tremble| other.range.start < one.range.end && one.range.start < other.range.end;
        seen && fast.world.trembles(size).iter().any(meets)
    });
    let worst = shivers.into_iter().reduce(|a, b| if b.size > a.size { b } else { a });
    if let Some(one) = &worst {
        let steps = fast.own.between_ticks(one.range.clone()).is_some_and(|share| share < 0.2);
        let always = matches!(id, Id::Entity(entity) if scene.always.contains(&entity));
        let (cause, fix) = match id {
            _ if steps && always => (
                "`step.cut` is called for it in every tick, so it is never drawn between two ticks",
                "call `step.cut` only in the tick in which it goes to another place",
            ),
            Id::Drawn(..) if steps => (
                "`draw` takes its place from the state, which changes only with the ticks",
                "make it an entity and draw it at `frame.place2(entity)`, or keep the tick before with \
                 `Game::previous` and draw at `before.lerp(now, frame.weight)`",
            ),
            _ if steps => {
                ("it moves only with the ticks", "leave its place to its `Transform`, which is drawn between two ticks")
            }
            _ => (
                "its place goes back and forth from tick to tick in the state",
                "look at it with `step 20 --watch PATH --every 1`. Often two rules move it, or it is pushed into \
                 something and out again: let `Character` or a `Body` move it, and nothing else",
            ),
        };
        let what = format!("trembles by {:.1} px", one.size);
        find(what, "trembles", from_to(&fast, &one.range), (one.size, "px"), cause, fix);
    }
    let height = track.half * 2.;
    let trembles = worst.as_ref().map(|one| from_to(&fast, &one.range));
    let among = |tick: u64| trembles.is_some_and(|[from, to]| (from..=to).contains(&tick));
    let mut leaps = ends.world.jumps(height * STRIDE);
    leaps.retain(|one| {
        one.size * scale(&ends, one.index) > LEAP * scene.unit && !among(scene.tick(ends.pictures[one.index]))
    });
    if let Some(one) = leaps.iter().max_by(|a, b| a.size.total_cmp(&b.size)) {
        let tick = scene.tick(ends.pictures[one.index]);
        let times = if leaps.len() > 1 { format!(", {} times in all", leaps.len()) } else { String::new() };
        let unit = if matches!(id, Id::Drawn(..)) || scene.log.views.iter().any(|view| matches!(view, View::Flat(..))) {
            "units"
        } else {
            "m"
        };
        find(
            format!("leaps by {:.2} {unit} in tick {tick}{times}", one.size),
            "leaps",
            [tick, scene.tick(ends.pictures[leaps[leaps.len() - 1].index]).max(tick)],
            (one.size, unit),
            "it goes there in one tick, and pictures between the two ticks show it on the way",
            "if it is meant, call `step.cut(entity)` in that tick; if not, give it a speed",
        );
    }
    // In the plane a figure is mirrored and not turned.
    let turns = track.figure && matches!(scene.log.views[ends.pictures[0]], View::Space(_));
    let mut turned = 0.;
    if turns {
        let snaps = ends.turn.jumps(SNAP);
        turned = (1..ends.turn.len()).map(|i| (ends.turn.at[i][0] - ends.turn.at[i - 1][0]).abs()).fold(0., f64::max);
        if let Some(one) = snaps.iter().max_by(|a, b| a.size.total_cmp(&b.size)) {
            let tick = scene.tick(ends.pictures[one.index]);
            let times = if snaps.len() > 1 { format!(", {} times in all", snaps.len()) } else { String::new() };
            find(
                format!("turns by {:.0} degrees in the one tick {tick}{times}", one.size),
                "snaps",
                [scene.tick(ends.pictures[snaps[0].index]), scene.tick(ends.pictures[snaps[snaps.len() - 1].index])],
                (one.size, "degrees"),
                "its rotation is set to where it shall look at once",
                "turn it by at most 12 degrees in a tick: `turns = {}` on a figure with a `Character` does it, or \
                 `rotation.slerp(goal, 0.25)` in each step",
            );
        }
        let quivers = fast.turn.trembles(QUIVER).into_iter().filter(|one| !one.fades);
        if let Some(one) = quivers.reduce(|a, b| if b.size > a.size { b } else { a }) {
            // It can also turn the same way all the time, and rest between two steps.
            let steps = fast.turn.at[one.range.clone()].windows(2).map(|w| w[1][0] - w[0][0]);
            let (left, right) = steps.fold((0., 0.), |(l, r): (f64, f64), step| (l - step.min(0.), r + step.max(0.)));
            let (what, cause, fix) = if left.min(right) > left.max(right) * 0.1 {
                (
                    format!("turns back and forth by {:.0} degrees", one.size),
                    "where it shall look changes from tick to tick",
                    "do not turn it when it moves less than 0.1 m/s or stands at its goal, and turn it a little in each \
                     tick",
                )
            } else {
                (
                    format!("turns in jerks of {:.0} degrees and rests between them", one.size),
                    "it gets a new direction only every few ticks",
                    "turn it a little in each tick: `rotation.slerp(goal, 0.25)`, or a lower `turns` on its `Character`",
                )
            };
            find(what, "quivers", from_to(&fast, &one.range), (one.size, "degrees"), cause, fix);
        }
    }
    let all = ends.world.way(0..ends.world.len()).0;
    Some(Figure { name: name.clone(), way: all, trembles: worst.map_or(0., |one| one.size), fastest_turn: turned })
}
