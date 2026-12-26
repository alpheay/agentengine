//! The camera: whether it is inside of something, and whether it shows whom the player moves.
use super::solid::Solids;
use super::text::whole;
use super::{Flaw, Flaws, Topic};
use crate::inspect::Seen;
use crate::rig::{self, Rig};
use crate::stage::Stage;
use crate::view::Eye;
use agentengine_core::Vec3;
use agentengine_sprite::{Blend, Camera2, Shape2, Sight, Sprite};
use agentengine_world::{Entity, World};
use std::collections::BTreeMap;

/// So many ticks are too long to lose somebody out of sight.
const LONG: u64 = 60;
/// Of whom less can be seen than this is hidden.
const LEAST: f64 = 0.15;
/// Whoever sinks this far below all there is has left the world, in metres.
const BELOW: f32 = 3.;
/// Nobody stops such a fall any more after so many ticks. A game that begins again below some height does it sooner.
const FOREVER: u64 = 180;

/// Whether an entity is another one or a part of it.
pub fn belongs(world: &World, entity: Entity, whole: Entity) -> bool {
    let mut next = Some(entity);
    while let Some(one) = next {
        if one == whole {
            return true;
        }
        next = world.parent(one);
    }
    false
}

/// Plants that were strewn over the ground. Their trunks are solid by themselves, and to walk or to look through leaves
/// is what everybody expects.
pub fn is_strewn(world: &World, entity: Entity) -> bool {
    world.component_names(entity).contains(&"scatter")
}

/// Whom the player moves, as far as somebody can tell who does not know the game: whom the camera follows, or else what
/// is called like that.
pub fn player(world: &World) -> Option<Entity> {
    let rig = rig::front(world).and_then(|(camera, _)| world.get::<Rig>(camera)).and_then(|rig| rig.target);
    let flat = || world.all::<Camera2>().find(|(_, camera)| camera.active).and_then(|(_, camera)| camera.follow);
    let named = || ["player", "hero"].iter().find_map(|name| world.find(name));
    let marked = || {
        let mut all = world.entities().filter(|one| {
            ["player", "hero"].iter().any(|name| world.types().contains(name) && world.component(*one, name).is_some())
        });
        all.next()
    };
    let followed = rig.or_else(flat).filter(|one| world.contains(*one));
    // It can follow a mark in front of the figure.
    let followed = followed.map(|one| world.parent(one).filter(|_| !is_figure(world, one)).unwrap_or(one));
    followed.or_else(named).or_else(marked).or_else(|| {
        let figures = crate::motion::record::figures(world);
        let mut walks = figures.iter().filter(|(_, own)| crate::motion::record::walk(world, *own).is_some());
        match (walks.next(), walks.next()) {
            (Some((_, only)), None) => Some(*only),
            _ => None,
        }
    })
}
fn is_figure(world: &World, entity: Entity) -> bool {
    crate::motion::record::walk(world, entity).is_some() || world.has::<agentengine_animation::Animator>(entity)
}

/// Somebody could not be seen from a tick on.
struct Lost {
    since: u64,
    from: Vec3,
    by: BTreeMap<String, u64>,
    rect: Option<[i32; 4]>,
}

#[derive(Default)]
pub struct Eyes {
    lost: Option<Lost>,
    /// The last place where the player stood on something.
    stood: Option<(u64, Vec3)>,
    /// Since when they are below everything.
    below: Option<u64>,
    /// Since when it is in what.
    inside: Option<(u64, u64, String)>,
}

/// What a picture says about the player.
pub struct Sees {
    /// How much of them is visible, from 0 to 1. `None` if they are outside of the picture.
    pub part: Option<f64>,
    pub by: Option<String>,
    pub at: Vec3,
    pub rect: Option<[i32; 4]>,
    /// The camera is made to follow them.
    pub followed: bool,
}

/// How much of the player can be seen, from what is known of all items.
pub fn sees(world: &World, stage: &Stage, seen: &[Seen], player: Entity) -> Option<Sees> {
    let (mut covered, mut visible, mut rect) = (0, 0, None::<[f32; 4]>);
    let mut before: BTreeMap<u32, u32> = BTreeMap::new();
    let mut any = false;
    for (_, seen) in stage.items.iter().zip(seen).filter(|(item, _)| belongs(world, item.entity, player)) {
        any = true;
        covered += seen.covered;
        visible += seen.visible;
        for (who, cells) in &seen.before {
            if stage.items.get(*who as usize).is_some_and(|other| !belongs(world, other.entity, player)) {
                *before.entry(*who).or_default() += cells;
            }
        }
        if seen.covered > 0 {
            let r = seen.rect;
            rect = Some(rect.map_or(r, |a| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]));
        }
    }
    // Whose eyes the camera is cannot be seen, and nobody expects it.
    if !any || stage.unseen.is_some() {
        return None;
    }
    let hides = before.into_iter().max_by_key(|(_, cells)| *cells).map(|(who, _)| who);
    let followed = rig::front(world)
        .and_then(|(camera, _)| world.get::<Rig>(camera))
        .and_then(|rig| rig.target)
        .is_some_and(|target| belongs(world, target, player));
    Some(Sees {
        part: (covered > 0).then(|| f64::from(visible) / f64::from(covered)),
        by: hides.map(|who| world.label(stage.items[who as usize].entity)),
        at: world.global(player).origin,
        rect: rect.map(whole),
        followed,
    })
}

/// The same in a flat world.
pub fn sees_flat(world: &World, seen: &[agentengine_sprite::Seen], player: Entity) -> Option<Sees> {
    let glows = |entity| {
        world.get::<Sprite>(entity).is_some_and(|sprite| sprite.blend != Blend::Normal)
            || world.get::<Shape2>(entity).is_some_and(|shape| shape.blend != Blend::Normal)
    };
    // A halo around them, which may lie behind other things, is not them.
    let own: Vec<_> = seen.iter().filter(|one| belongs(world, one.entity, player) && !glows(one.entity)).collect();
    let main = own.iter().max_by(|a, b| a.rect.get_area().total_cmp(&b.rect.get_area()))?;
    if main.sight == Sight::Invisible {
        return None;
    }
    let (at, end) = (main.rect.position, main.rect.end());
    let place = agentengine_sprite::global2(world, player).origin;
    Some(Sees {
        part: (main.sight != Sight::Outside).then(|| if main.behind.is_empty() { 1. } else { f64::from(main.free) }),
        by: main.behind.first().cloned(),
        at: Vec3::new(place.x, place.y, 0.),
        rect: Some(whole([at.x, at.y, end.x, end.y])),
        followed: world.all::<Camera2>().any(|(_, one)| one.active && one.follow == Some(player)),
    })
}

impl Eyes {
    /// In every tick, so that the place where a fall begins is known.
    pub fn treads(&mut self, world: &World, player: Entity, tick: u64) {
        if crate::motion::record::walk(world, player).is_some_and(|walk| walk.on_ground) {
            self.stood = Some((tick, world.global(player).origin));
        }
    }

    /// Whether the player falls below everything there is. No camera is to blame for what it shows then. It comes before
    /// [`Self::look`].
    pub fn falls(
        &mut self,
        world: &World,
        stage: &Stage,
        player: Entity,
        tick: u64,
        every: u64,
        flaws: &mut Flaws,
    ) -> bool {
        let sinks = crate::motion::record::walk(world, player)
            .is_some_and(|walk| !walk.on_ground && !walk.flies && walk.up.y > 0.9 && walk.velocity.y < 0.);
        let at = world.global(player).origin;
        // Others may fall as well, and a crate that rolls off is no floor. A platform that moves is one.
        let stays = |entity: Entity| {
            let mut next = Some(entity);
            while let Some(one) = next {
                let walks = crate::motion::record::walk(world, one).is_some();
                if one == player || walks || crate::ground::falls(world, one) {
                    return false;
                }
                next = world.parent(one);
            }
            true
        };
        let mut floors = stage.items.iter().filter(|item| stays(item.entity)).map(|item| item.around().position.y);
        let is_below = sinks && floors.next().is_some_and(|first| at.y < floors.fold(first, f32::min) - BELOW);
        if !is_below {
            self.below = None;
            return false;
        }
        let since = *self.below.get_or_insert(tick);
        if tick - since + every >= FOREVER {
            let name = world.label(player);
            let (tick, from) = self.stood.map_or((since, String::new()), |(tick, Vec3 { x, y, z })| {
                (tick, format!(" from {x:.1}, {y:.1}, {z:.1}, where nothing holds them back"))
            });
            let flaw = Flaw::new(Topic::World, "fell out", 0.85, 0.95)
                .of(name.clone())
                .at(tick, None)
                .what(format!("`{name}`, whom the player moves, falls out of the world{from}"))
                .fix("close the edge there with something `solid`, or begin again in `Game::step` below some height");
            flaws.add(flaw);
        }
        true
    }

    /// `every` is how many ticks lie between two looks.
    pub fn look(&mut self, tick: u64, every: u64, name: &str, sees: Option<Sees>, flaws: &mut Flaws) {
        // Whatever the camera is inside of hides everything, and that is told already.
        let bad = sees.filter(|sees| self.inside.is_none() && sees.part.is_none_or(|part| part < LEAST));
        let Some(sees) = bad else {
            self.lost = None;
            return;
        };
        let lost =
            self.lost.get_or_insert_with(|| Lost { since: tick, from: sees.at, by: BTreeMap::new(), rect: None });
        if let Some(by) = sees.by.filter(|_| sees.part.is_some()) {
            *lost.by.entry(by).or_default() += every;
        }
        lost.rect = sees.rect.or(lost.rect);
        let ticks = tick - lost.since + every;
        // While a title is shown nobody plays, and nobody has to be seen.
        let plays = sees.followed || (sees.at - lost.from).length() > 0.5;
        if ticks < LONG || !plays {
            return;
        }
        let who = lost.by.iter().max_by_key(|(_, ticks)| **ticks).map(|(name, _)| name.clone());
        let seconds = ticks as f64 / 60.;
        let flaw = match who {
            Some(by) => Flaw::new(Topic::Camera, "hidden player", 0.7, 0.85)
                .what(format!("`{name}`, whom the player moves, is hidden behind `{by}` for {seconds:.1} s or longer"))
                .fix("let the camera go around it, for example with a `rig`, or make it transparent while it is in the way"),
            None => Flaw::new(Topic::Camera, "lost player", 0.75, 0.8)
                .what(format!("`{name}`, whom the player moves, is outside of the picture for {seconds:.1} s or longer"))
                .fix(if sees.followed {
                    "the camera follows them and still loses them: look at that tick with `shot`, and at `distance`, \
                     `offset` and `damping` of its `rig`, or at the code that turns it"
                } else {
                    "let the camera follow: `rig.target` in space, `camera2.follow` in a flat world"
                }),
        };
        let flaw = flaw.of(name).at(lost.since, lost.rect);
        // The longest time counts.
        flaws.0.retain(|old| !(old.about == Topic::Camera && old.tick == lost.since && old.entity == name));
        flaws.add(flaw);
    }

    /// Whether the camera is inside of something. It comes before [`Self::look`].
    pub fn stands(
        &mut self,
        (stage, solids): (&Stage, &Solids),
        world: &World,
        eye: &Eye,
        tick: u64,
        every: u64,
        flaws: &mut Flaws,
    ) {
        let camera = rig::front(world).map(|(camera, _)| camera);
        let own = |entity: Entity| {
            let mut whole = camera;
            while let Some(one) = whole {
                if one == entity {
                    return true;
                }
                whole = world.parent(one);
            }
            stage.unseen.is_some_and(|[one, _]| belongs(world, entity, one)) || is_strewn(world, entity)
        };
        let Some(around) = solids.inside(eye.place.origin, 0.9, &own) else {
            self.inside = None;
            return;
        };
        let name = world.label(around);
        let (since, ticks) = match &self.inside {
            Some((since, ticks, old)) if *old == name => (*since, ticks + every),
            _ => (tick, every),
        };
        self.inside = Some((since, ticks, name.clone()));
        let what = if is_figure(world, around) { "figure" } else { "thing" };
        let flaw = Flaw::new(Topic::Camera, "camera inside", 0.8, if ticks > every { 0.95 } else { 0.8 })
            .of(name.clone())
            .at(since, None)
            .what(format!("the camera is inside of the {what} `{name}`"))
            .fix("a `rig` stays out of all that is `solid`; for a camera of your own ask `physics.cast` how far it can go");
        flaws.add(flaw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::{Rect2, Vec2};
    use agentengine_sprite::Seen;

    #[test]
    fn a_halo_behind_a_door_does_not_hide_the_hero() {
        let mut world = World::new();
        let (hero, halo) = (world.spawn("hero"), world.spawn("halo"));
        world.insert(hero, Shape2::default());
        world.insert(halo, Shape2 { blend: Blend::Add, ..Shape2::default() });
        world.attach(halo, Some(hero)).unwrap();
        let seen = |entity, size: f32, sight, free, behind: &[&str]| Seen {
            entity,
            name: String::new(),
            shows: String::new(),
            rect: Rect2::new(Vec2::ZERO, Vec2::new(size, size)),
            layer: 0,
            order: 0.,
            sight,
            free,
            behind: behind.iter().map(|name| (*name).to_owned()).collect(),
        };
        let all = [seen(hero, 40., Sight::Visible, 1., &[]), seen(halo, 300., Sight::Hidden, 0., &["door"])];
        let sees = sees_flat(&world, &all, hero).unwrap();
        assert_eq!((sees.part, sees.by), (Some(1.), None));
        let all = [seen(hero, 40., Sight::Hidden, 0., &["door"])];
        assert_eq!(sees_flat(&world, &all, hero).unwrap().by.as_deref(), Some("door"));
    }
}
