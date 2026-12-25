//! Guns, bows and spells: shots that hit at once, and things that fly, stick, bounce, seek and explode.
use super::health::{self, Ailment, Blow, Health, Hit};
use super::moves;
use agentengine_game::animation::Attached;
use agentengine_game::particles::Emitter;
use agentengine_game::physics::{Body, BodyKind, Character, Collider, Filter, Physics, Shape};
use agentengine_game::prelude::*;
use agentengine_game::{Eye, Hidden, Light, Material, Mesh, Surface, Toward};

/// What the player wants in this tick, as a command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// The trigger is held.
    pub shoot: bool,
    pub reload: bool,
}

impl Wish {
    /// Adds the keys, except for those that the game has already.
    pub fn keys(bindings: &mut Bindings) {
        let all = [("shoot", "Shoot", ["mouse left", "pad right trigger"]), ("reload", "Reload", ["r", "pad west"])];
        for (name, label, keys) in all {
            if !bindings.actions().contains_key(name) {
                bindings.action(name, keys).label(name, label);
            }
        }
    }
    /// What the keys say, or `None` if they say nothing or nobody has a gun that is the `player`'s.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<Gun>().find(|(_, own)| own.player)?;
        let wish = Self { shoot: input.held("shoot"), reload: input.pressed("reload") };
        (wish != Self::default()).then_some(wish)
    }
    /// To every gun of the player.
    pub fn give(self, world: &mut World) {
        world.each::<&mut Gun>(|_, own| {
            if own.player {
                (own.wish, own.reload) = (self.shoot, self.reload);
            }
        });
    }
}

/// How the trigger works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mode {
    /// One shot each time.
    #[default]
    Single,
    /// For as long as it is held.
    Automatic,
    /// So many shots each time.
    Burst(u32),
    /// A bow: it is drawn while the trigger is held, in so many ticks, and shoots when that is let go. Before the end it
    /// shoots less far and hurts less, and in the first third not at all.
    Drawn(u32),
}

/// Something that shoots: `gun = {}` on a gun in a hand, on a person who throws or casts, or on a tower. What it shoots at
/// is where `at` says.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Gun {
    /// The trigger is held in this tick. It is `false` again afterwards.
    #[reflect(live)]
    pub wish: bool,
    /// Wants to reload.
    #[reflect(live)]
    pub reload: bool,
    /// The keys move this one.
    pub player: bool,
    pub mode: Mode,
    /// Where it shoots: `walk` is the way that its holder looks, `camera` the middle of the picture, and
    /// `{ entity = "hero" }` and `{ point = [..] }` say it exactly.
    pub at: Toward,
    /// The end of the barrel, seen from this entity.
    pub muzzle: Vec3,
    /// Ticks from one shot to the next.
    #[reflect(min = 1)]
    pub every: u32,

    /// Points of one shot, or of each piece of shot.
    #[reflect(min = 0)]
    pub harm: f32,
    /// Such as `fire`, for `takes` of whoever is hit. Empty is a plain shot.
    pub kind: String,
    /// How many times as much a hit in the head takes.
    #[reflect(min = 0)]
    pub head: f32,
    /// How fast whoever is hit is pushed, in metres per second.
    #[reflect(min = 0)]
    pub push: f32,
    /// What goes on hurting: `ailment = { kind = "poison", harm = 4, seconds = 3 }`.
    pub ailment: Option<Ailment>,
    /// How far it shoots, in metres.
    #[reflect(min = 0)]
    pub range: f32,
    /// Up to so many metres it hurts in full. From there on less and less.
    #[reflect(min = 0)]
    pub full: f32,
    /// The part of the harm that is left at the end of `range`.
    #[reflect(min = 0, max = 1)]
    pub least: f32,
    /// How many leave the barrel at once, as from a shotgun.
    #[reflect(min = 1, max = 64)]
    pub pellets: u32,
    /// A prefab that flies, such as `shots/arrow`, `shots/grenade`, `shots/magic`. Without one the shot hits at once.
    pub flies: Option<String>,

    /// How far shots leave the aim at rest, in degrees to each side.
    #[reflect(min = 0, max = 90)]
    pub spread: f32,
    /// So many degrees more with each shot.
    #[reflect(min = 0)]
    pub recoil: f32,
    /// So many degrees less in a second.
    #[reflect(min = 0)]
    pub calm: f32,
    /// It never gets worse than this, in degrees.
    #[reflect(min = 0, max = 90)]
    pub worst: f32,
    /// How far the camera of the player jumps with a shot, in degrees up and to the sides.
    pub kick: [f32; 2],

    /// Shots that are in it now.
    pub shots: u32,
    /// How many fit in. 0 never needs to be loaded.
    pub magazine: u32,
    /// Shots besides those, or `null` for as many as one wants.
    pub spare: Option<u32>,
    /// How many ticks it takes to reload.
    pub loads: u32,
    /// As soon as it is empty it loads by itself, as a crossbow with its one bolt should. Without it the next pull of the
    /// trigger loads it.
    pub alone: bool,

    /// The movement of the holder with a shot, and those before, to reload and to draw a bow. What its graph lacks is left
    /// out. If the clip has a window `release`, the shot waits for it, as a spell does.
    pub shows: String,
    pub aims: String,
    pub reloads: String,
    pub draws: String,
    /// The graph with the movements for this weapon, such as `gunner` or `archer`. Whoever takes it in the hand gets it.
    /// Empty leaves them their own.
    pub graph: String,
    /// A prefab in the hand or in the tube for as long as the next shot is ready, such as `bows/arrow`.
    pub nocked: String,
    /// The effect at the muzzle. Empty is none.
    pub flash: String,
    /// The color of the light at the muzzle and of the streak of a shot that hits at once.
    pub glow: Color,
    /// The sound of a shot, of reloading, of an empty gun, and of drawing a bow.
    pub sound: String,
    pub sound_reload: String,
    pub sound_empty: String,
    pub sound_draw: String,
    /// The decal that a shot leaves on a wall. Empty is none.
    pub mark: String,

    /// What it does at the moment.
    #[reflect(live)]
    pub now: Now,
}

impl Default for Gun {
    fn default() -> Self {
        Self {
            wish: false,
            reload: false,
            player: false,
            mode: Mode::Single,
            at: Toward::Walk,
            muzzle: Vec3::new(0., 0.06, -0.5),
            every: 9,
            harm: 12.,
            kind: String::new(),
            head: 2.,
            push: 0.8,
            ailment: None,
            range: 60.,
            full: 18.,
            least: 0.4,
            pellets: 1,
            flies: None,
            spread: 0.6,
            recoil: 1.1,
            calm: 9.,
            worst: 7.,
            kick: [0.7, 0.25],
            shots: 12,
            magazine: 12,
            spare: None,
            loads: 75,
            alone: false,
            shows: "shoot".into(),
            aims: "aim".into(),
            reloads: "reload".into(),
            draws: "draw".into(),
            graph: String::new(),
            nocked: String::new(),
            flash: "muzzle_flash".into(),
            glow: Color::hex(0xffc877ff),
            sound: "shoot".into(),
            sound_reload: "reload".into(),
            sound_empty: "gun-empty".into(),
            sound_draw: "bow-draw".into(),
            mark: "hole".into(),
            now: Now::default(),
        }
    }
}

/// What a [`Gun`] keeps in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// Ticks until the next shot can leave.
    pub waits: u32,
    /// Ticks until it is loaded, or 0.
    pub loading: u32,
    /// Shots of a burst that still follow.
    pub more: u32,
    /// Ticks for which the bow has been drawn.
    pub drawn: u32,
    /// The trigger was held in the last tick.
    pub held: bool,
    /// Ticks for which a pull of the trigger is remembered that came too early.
    pub wants: u32,
    /// The movement has begun, and the shot leaves at its `release`. So many ticks ago.
    pub begun: Option<u32>,
    /// Degrees that recoil has added.
    pub heat: f32,
    /// Ticks since the last shot, and since one has hurt somebody.
    pub calm: u32,
    pub struck: u32,
    /// The last that was hurt died of it.
    pub killed: bool,
    /// It is in the hand, and its holder has its graph.
    pub ready: bool,
    /// What [`Gun::nocked`] has made.
    pub nocked: Option<Entity>,
}

/// Something in the air. It belongs to the prefab that a [`Gun`] throws, and flies without a `body`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Shot {
    /// How fast it begins, in metres per second.
    #[reflect(min = 0)]
    pub speed: f32,
    /// How fast it falls, in metres per second squared. 0 flies straight on, and 9.8 is a stone. The gun aims higher for it.
    pub falls: f32,
    /// Half its width, in metres.
    #[reflect(min = 0.01)]
    pub thick: f32,
    /// How long it flies at most, in seconds. Then it is gone, or explodes if it can.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// Stays in whatever it has hit, for so many seconds.
    #[reflect(min = 0)]
    pub sticks: f32,
    /// Jumps off again with this part of its speed, until its time is over. 0 ends with the first hit.
    #[reflect(min = 0, max = 1)]
    pub bounces: f32,
    /// How far an explosion reaches, in metres. 0 hurts only whom it hits.
    #[reflect(min = 0)]
    pub blast: f32,
    /// Turns towards the nearest enemy before it whom no wall hides, by so many degrees in a second.
    #[reflect(min = 0)]
    pub seeks: f32,
    /// Seeks only who is less than so many degrees beside the way in which it was shot, or 0 for whoever is before it.
    /// Whoever shoots at the middle of the picture has aimed himself, so for him it is 8 at most.
    #[reflect(min = 0, max = 180, added)]
    pub within: f32,
    /// Rolls while it flies, in degrees per second. 0 looks where it flies.
    pub rolls: f32,
    /// The effect, the sound and the decal at its end. Empty is none.
    pub effect: String,
    pub sound: String,
    pub mark: String,
    /// How much its end shakes the camera.
    #[reflect(min = 0, max = 1)]
    pub shake: f32,

    /// What it does to whom it hits. The gun fills it in.
    #[reflect(live)]
    pub blow: Blow,
    /// How many times as much a hit in the head takes.
    #[reflect(live)]
    pub head: f32,
    #[reflect(live)]
    pub ailment: Option<Ailment>,
    #[reflect(live)]
    pub velocity: Vec3,
    /// From where it was shot.
    #[reflect(live, added)]
    pub from: Vec3,
    /// Which way it was shot, if it seeks only there.
    #[reflect(live, added)]
    pub line: Vec3,
    /// Ticks since it began, or since it has stuck.
    #[reflect(live)]
    pub age: u32,
    #[reflect(live)]
    pub stuck: bool,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            speed: 30.,
            falls: 0.,
            thick: 0.06,
            seconds: 5.,
            sticks: 0.,
            bounces: 0.,
            blast: 0.,
            seeks: 0.,
            within: 0.,
            rolls: 0.,
            effect: String::new(),
            sound: String::new(),
            mark: String::new(),
            shake: 0.,
            blow: Blow::default(),
            head: 1.,
            ailment: None,
            velocity: Vec3::ZERO,
            from: Vec3::ZERO,
            line: Vec3::ZERO,
            age: 0,
            stuck: false,
        }
    }
}

/// Seen for a moment: the light of a muzzle, or the streak of a shot on its way.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Streak {
    /// Metres per tick.
    pub way: Vec3,
    /// Metres that are left.
    pub left: f32,
    pub ticks: u32,
}

/// The arrow in the hand, which goes when its bow does.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Nocked {
    pub gun: Option<Entity>,
}

/// An arrow in a body follows the bone nearest to it. It takes a tick until that bone has a place.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Pinned {
    pub arrow: Option<Entity>,
}

/// So many arrows stay in walls and bodies at once. Then the oldest goes.
const ARROWS: usize = 24;
/// An explosion without a shot. Beside a [`Health`] it goes off when that is down, as a barrel does: [`step`] looks after
/// that, and the barrel is gone. [`explode`] makes one at any place.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Blast {
    /// How far it reaches, in metres. Whom a wall hides is safe.
    #[reflect(min = 0)]
    pub radius: f32,
    /// Points in its middle. Less and less from there on, and at its edge three tenths of it.
    #[reflect(min = 0)]
    pub harm: f32,
    /// How fast whoever is near is pushed, in metres per second, and loose things fly.
    #[reflect(min = 0)]
    pub push: f32,
    /// Such as `fire`, for `takes` of whoever is hurt.
    pub kind: String,
    /// Whose doing it is. Its team is not hurt then. Without one it hurts everybody.
    pub by: Option<Entity>,
    /// Ticks after the last blow until it goes off, so that a row of barrels does it one after the other.
    pub fuse: u32,
    /// The effect, the sound and the decal on the ground. Empty is none.
    pub effect: String,
    pub sound: String,
    pub mark: String,
    /// How much it shakes the camera.
    #[reflect(min = 0, max = 1)]
    pub shake: f32,
}

impl Default for Blast {
    fn default() -> Self {
        Self {
            radius: 4.,
            harm: 60.,
            push: 8.,
            kind: String::new(),
            by: None,
            fuse: 6,
            effect: "explosion".into(),
            sound: "explosion".into(),
            mark: "scorch".into(),
            shake: 0.6,
        }
    }
}

/// Metres that a streak flies in a tick, and how long it is.
const FAST: f64 = 6.;
const LONG: f64 = 3.2;

/// Once in each `step`, after `step.physics`: then the hands are where they are drawn. It returns every shot that something
/// came of. Give them to `hit::show` and `numbers::show`.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Vec<Hit> {
    let mut hits = Vec::new();
    if step.is_frozen(world) {
        return hits;
    }
    let guns = world.having::<&Gun>();
    if !guns.is_empty() || world.first::<Pinned>().is_some() {
        step.animate(world);
    }
    pin(world);
    fly_streaks(world);
    for arrow in world.having::<&Nocked>() {
        let gun = world.get::<Nocked>(arrow).and_then(|own| own.gun).filter(|gun| world.contains(*gun));
        match gun {
            None => drop(world.despawn(arrow)),
            Some(gun) if world.has::<Hidden>(gun) => show(world, arrow, false),
            Some(_) => {}
        }
    }
    for entity in world.having::<&Shot>() {
        let Some(shot) = world.remove::<Shot>(entity) else { continue };
        fly(world, step, physics, entity, shot, &mut hits);
    }
    for entity in guns.into_iter().filter(|gun| !world.has::<Hidden>(*gun)).collect::<Vec<_>>() {
        let Some(mut gun) = world.remove::<Gun>(entity) else { continue };
        let mut one = Holder { by: holder(world, entity), world, step, physics, entity, hits: &mut hits };
        one.live(&mut gun);
        world.insert(entity, gun);
    }
    for entity in world.having::<(&Blast, &Health)>() {
        let is_due = |own: &Blast| world.get::<Health>(entity).is_some_and(|it| it.is_down() && it.calm >= own.fuse);
        let Some(own) = world.get::<Blast>(entity).filter(|own| is_due(own)).cloned() else { continue };
        let at = health::middle(world, entity);
        world.despawn(entity);
        hits.extend(explode(world, step, physics, at, &own));
    }
    // A shot that hits at once tells the gun of the player, and one that flew does it here.
    for hit in hits.iter().filter(|hit| hit.is_hurt() && !hit.slow) {
        let killed = hit.is_death();
        for gun in world.having::<&Gun>() {
            if Some(holder(world, gun)) == hit.blow.by
                && let Some(gun) = world.get_mut::<Gun>(gun)
            {
                (gun.now.struck, gun.now.killed) = (0, killed);
            }
        }
    }
    hits
}

/// Puts a weapon into the hands of `by`: a prefab with a `gun`, such as `arms/rifle` of the piece `weapon/arsenal`. What
/// they held is put away and keeps its shots, so its name brings it back. If that was the `player`'s, this one is too.
pub fn take<C>(world: &mut World, step: &mut Step<C>, by: Entity, prefab: &str) -> Option<Entity> {
    let figure = moves::figure(world, by).unwrap_or(by);
    let name = prefab.rsplit('/').next().unwrap_or(prefab);
    let held: Vec<Entity> = world.children(figure).to_vec();
    // A part of a prefab is called `hero.rifle`, and so is one that comes later.
    let called = |one: Entity| world.name(one).is_some_and(|own| own.rsplit('.').next() == Some(name));
    let own = held.iter().copied().find(|one| world.has::<Gun>(*one) && called(*one));
    let new = match own {
        Some(own) => own,
        None => {
            let name = world.name(figure).map_or(String::new(), |figure| format!("{figure}.{name}"));
            let new = step.spawn(world, prefab, &name, Transform::default())?;
            let _ = world.attach(new, Some(figure));
            new
        }
    };
    let mut mine = None;
    for one in held.into_iter().filter(|one| *one != new) {
        let in_hand = world.get::<Attached>(one).is_some_and(|on| on.bone.starts_with("handslot"));
        if let Some(gun) = world.get_mut::<Gun>(one) {
            mine = mine.or(gun.player.then_some(gun.at));
            (gun.now.loading, gun.now.more, gun.now.begun, gun.now.drawn) = (0, 0, None, 0);
        } else if !in_hand || world.has::<Nocked>(one) {
            continue;
        }
        show(world, one, false);
    }
    show(world, new, true);
    let gun = world.get_mut::<Gun>(new)?;
    if let Some(at) = mine {
        (gun.player, gun.at) = (true, at);
    }
    // It is up at once, and not only after the first shot.
    (gun.now.calm, gun.now.ready) = (0, false);
    // A trigger that was held for the old one has to be pulled again.
    (gun.wish, gun.reload, gun.now.held, gun.now.wants) = (false, false, true, 0);
    Some(new)
}

fn show(world: &mut World, thing: Entity, seen: bool) {
    if seen {
        world.remove::<Hidden>(thing);
    } else if !world.has::<Hidden>(thing) {
        world.insert(thing, Hidden);
    }
}

/// Who has the gun: whoever has `health` or a `character` above it, or the target of the camera on which it hangs, or
/// itself.
fn holder(world: &World, gun: Entity) -> Entity {
    let mut next = Some(gun);
    while let Some(entity) = next {
        if world.has::<Health>(entity) || world.has::<Character>(entity) {
            return entity;
        }
        if let Some(target) = world.get::<Rig>(entity).and_then(|rig| rig.target) {
            return target;
        }
        next = world.parent(entity);
    }
    gun
}

struct Holder<'a, 'b, C> {
    by: Entity,
    world: &'a mut World,
    step: &'a mut Step<'b, C>,
    physics: &'a Physics,
    entity: Entity,
    hits: &'a mut Vec<Hit>,
}

impl<C> Holder<'_, '_, C> {
    fn live(&mut self, gun: &mut Gun) {
        if !std::mem::replace(&mut gun.now.ready, true) {
            let figure = moves::figure(self.world, self.by).filter(|_| !gun.graph.is_empty());
            let animator = figure.and_then(|figure| self.world.get_mut::<Animator>(figure));
            if let Some(animator) = animator.filter(|own| own.graph != gun.graph) {
                animator.graph.clone_from(&gun.graph);
                animator.layers.clear();
            }
        }
        let (wish, reload) = (std::mem::take(&mut gun.wish), std::mem::take(&mut gun.reload));
        let pulled = !std::mem::replace(&mut gun.now.held, wish) && wish;
        let animator = moves::figure(self.world, self.by).and_then(|figure| self.world.get::<Animator>(figure));
        if animator.is_some_and(|animator| animator.paused > 0) {
            return;
        }
        let now = &mut gun.now;
        now.waits = now.waits.saturating_sub(1);
        now.calm = now.calm.saturating_add(1);
        now.struck = now.struck.saturating_add(1);
        now.wants = if pulled { 10 } else { now.wants.saturating_sub(1) };
        now.heat = (now.heat - gun.calm * Tick::DT as f32).max(0.);
        if self.world.get::<Health>(self.by).is_some_and(Health::is_down) {
            (now.more, now.begun, now.loading, now.drawn) = (0, None, 0, 0);
            return;
        }
        if now.loading > 0 {
            now.loading -= 1;
            if now.loading == 0 {
                fill(gun);
            }
        } else if (reload || gun.alone && gun.shots == 0 && gun.now.waits == 0) && self.can_load(gun) {
            self.load(gun);
        }
        self.trigger(gun, wish);
        self.hold(gun, wish);
        self.nock(gun);
    }

    fn nock(&mut self, gun: &mut Gun) {
        if gun.nocked.is_empty() {
            return;
        }
        let arrow = match gun.now.nocked.filter(|arrow| self.world.contains(*arrow)) {
            Some(arrow) => arrow,
            None => {
                let made = self.step.spawn(self.world, &gun.nocked, "", Transform::default());
                let Some(arrow) = made else { return };
                // What hangs on a bone belongs to the figure, and anything else to the weapon.
                let figure = moves::figure(self.world, self.by).filter(|_| self.world.has::<Attached>(arrow));
                let _ = self.world.attach(arrow, Some(figure.unwrap_or(self.entity)));
                self.world.insert(arrow, Nocked { gun: Some(self.entity) });
                gun.now.nocked = Some(arrow);
                arrow
            }
        };
        let is_empty = gun.magazine > 0 && gun.shots == 0;
        let is_ready = !is_empty && gun.now.waits == 0 && gun.now.loading == 0;
        show(self.world, arrow, is_ready);
    }

    fn can_load(&self, gun: &Gun) -> bool {
        gun.magazine > 0 && gun.shots < gun.magazine && gun.spare != Some(0) && gun.now.loading == 0
    }

    fn load(&mut self, gun: &mut Gun) {
        gun.now.loading = gun.loads.max(1);
        (gun.now.more, gun.now.begun) = (0, None);
        moves::play(self.world, self.step, self.by, &[&gun.reloads], 0.12);
        self.sound(&gun.sound_reload, 0.8);
    }

    fn sound(&mut self, name: &str, volume: f32) {
        if !name.is_empty() {
            let at = self.world.global(self.entity).origin;
            self.step.sound(name, at).volume = volume;
        }
    }

    fn trigger(&mut self, gun: &mut Gun, wish: bool) {
        if let Some(ticks) = gun.now.begun {
            // The clip says when it leaves the hand. Something else may have taken its place by then.
            if !moves::shows(self.world, self.by, &gun.shows) {
                gun.now.begun = None;
            } else if self.is_released() || ticks > 200 {
                gun.now.begun = None;
                self.shoot(gun);
            } else {
                gun.now.begun = Some(ticks + 1);
            }
            return;
        }
        let pulled = match gun.mode {
            Mode::Automatic => wish,
            Mode::Drawn(ticks) if gun.magazine == 0 || gun.shots > 0 => return self.draw(gun, wish, ticks.max(1)),
            _ => gun.now.wants > 0,
        };
        let goes = gun.now.more > 0 || pulled;
        if !goes || gun.now.waits > 0 || gun.now.loading > 0 || moves::is_busy(self.world, self.by) {
            return;
        }
        if gun.magazine > 0 && gun.shots == 0 {
            if gun.now.wants > 0 {
                self.sound(&gun.sound_empty, 0.7);
            }
            (gun.now.more, gun.now.wants) = (0, 0);
            if self.can_load(gun) {
                self.load(gun);
            }
            return;
        }
        gun.now.wants = 0;
        gun.now.more = match gun.mode {
            Mode::Burst(count) if gun.now.more == 0 => count.max(1) - 1,
            _ => gun.now.more.saturating_sub(1),
        };
        // After a burst it rests.
        let rests = matches!(gun.mode, Mode::Burst(_)) && gun.now.more == 0;
        gun.now.waits = gun.every.max(1) * if rests { 3 } else { 1 };
        let release = moves::find(self.world, self.step, self.by, &gun.shows)
            .and_then(|own| own.windows.get("release").copied())
            .filter(|[from, _]| *from > 0.02);
        moves::play(self.world, self.step, self.by, &[&gun.shows], 0.05);
        if release.is_some() {
            gun.now.begun = Some(0);
        } else {
            self.shoot(gun);
        }
    }

    fn draw(&mut self, gun: &mut Gun, wish: bool, ticks: u32) {
        let free = gun.now.waits == 0 && gun.now.loading == 0 && !moves::is_busy(self.world, self.by);
        if !wish || !free {
            let power = gun.now.drawn as f32 / ticks as f32;
            gun.now.drawn = 0;
            if free && power > 0.34 {
                moves::play(self.world, self.step, self.by, &[&gun.shows], 0.05);
                gun.now.waits = gun.every.max(1);
                self.shoot_with(gun, power.min(1.));
            } else if power > 0. {
                moves::stop(self.world, self.by, &gun.draws, 0.2);
            }
            return;
        }
        if gun.now.drawn == 0 {
            moves::play(self.world, self.step, self.by, &[&gun.draws, &gun.aims], 0.1);
            self.sound(&gun.sound_draw, 0.7);
        }
        gun.now.drawn = (gun.now.drawn + 1).min(ticks);
    }

    fn is_released(&self) -> bool {
        let figure = moves::figure(self.world, self.by);
        figure.and_then(|figure| self.world.get::<Animator>(figure)).is_some_and(|own| own.is_in("release"))
    }

    /// The weapon stays up while it is needed, and for a while afterwards.
    fn hold(&mut self, gun: &Gun, wish: bool) {
        if gun.aims.is_empty() {
            return;
        }
        let shows = [&gun.shows, &gun.reloads, &gun.draws].iter().any(|name| moves::shows(self.world, self.by, name));
        if shows || gun.now.loading > 0 {
            return;
        }
        if wish || gun.now.calm < 90 {
            moves::hold(self.world, self.step, self.by, &gun.aims, 0.12);
        } else if gun.now.calm == 90 {
            moves::stop(self.world, self.by, &gun.aims, 0.25);
        }
    }

    /// From where, and to where without any spread.
    fn aim(&self, gun: &Gun) -> (Vec3, Vec3) {
        let from = self.world.global(moves::seen(self.world, self.entity)) * gun.muzzle;
        let body = health::middle(self.world, self.by);
        // With the barrel in a wall, the shot begins before that wall.
        let out = from - body;
        let wall = self.physics.ray(body, out, out.length() as f32, &Filter::all().still().without(self.by));
        let from = wall.map_or(from, |wall| wall.point - out.normalized() * 0.05);
        let to = match gun.at {
            Toward::Walk => from + ahead(self.world, self.entity, self.by) * f64::from(gun.range),
            Toward::Point(point) => point,
            Toward::Entity(other) if self.world.contains(other) => chest(self.world, other),
            Toward::Entity(_) => from + ahead(self.world, self.entity, self.by) * f64::from(gun.range),
            Toward::Camera => self.seen(gun, from),
        };
        (from, to)
    }

    /// What the middle of the picture shows. Nothing between the camera and the barrel counts.
    fn seen(&self, gun: &Gun, from: Vec3) -> Vec3 {
        let Some(eye) = Eye::of(self.world) else {
            return from + ahead(self.world, self.entity, self.by) * f64::from(gun.range);
        };
        let (at, way) = (eye.place.origin, eye.ahead());
        let skipped = (from - at).dot(way).max(0.);
        let begin = at + way * skipped;
        let hit = self.physics.ray(begin, way, gun.range, &Filter::all().without(self.by).without(self.entity));
        let seen = begin + way * f64::from(hit.map_or(gun.range, |hit| hit.distance));
        // So near that the barrel would point aside: then along the picture.
        if from.distance_to(seen) < 0.8 { from + way * f64::from(gun.range) } else { seen }
    }

    fn shoot(&mut self, gun: &mut Gun) {
        self.shoot_with(gun, 1.);
    }

    /// `power` is 1, or less for a bow that is not drawn to the end.
    fn shoot_with(&mut self, gun: &mut Gun, power: f32) {
        let (from, to) = self.aim(gun);
        let way = (to - from).normalized();
        if way == Vec3::ZERO {
            return;
        }
        let mut random = Random::new(self.entity.to_bits() ^ self.step.tick.0.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        for _ in 0..gun.pellets.max(1) {
            let off = f64::from(gun.spread + gun.now.heat).to_radians();
            let bent = scatter(way, off, &mut random);
            let blow = Blow {
                by: Some(self.by),
                harm: gun.harm * power,
                kind: gun.kind.clone(),
                push: bent * f64::from(gun.push),
                ..Blow::default()
            };
            match &gun.flies {
                Some(prefab) => self.throw(gun, (prefab, power), blow, from, (bent, from.distance_to(to))),
                None => self.strike(gun, blow, from, bent),
            }
        }
        if gun.magazine > 0 {
            gun.shots = gun.shots.saturating_sub(1);
        }
        gun.now.heat = (gun.now.heat + gun.recoil).min((gun.worst - gun.spread).max(0.));
        gun.now.calm = 0;
        self.sound(&gun.sound, 1.);
        self.flash(gun, from, way);
        if gun.player {
            let side = random.range(-1., 1.) as f32;
            self.step.kick(self.world, gun.kick[0], gun.kick[1] * side);
            self.step.rumble(0.3, 0.09);
            moves::jerk(self.world, self.entity, gun.kick[0].max(0.1));
        }
    }

    fn flash(&mut self, gun: &Gun, from: Vec3, way: Vec3) {
        if !gun.flash.is_empty() {
            let flash = self.step.effect(self.world, &gun.flash, from);
            if let Some(place) = self.world.get_mut::<Transform>(flash) {
                *place = place.look_at(from + way);
            }
            // In the hands before the eyes it stays at the muzzle, however fast somebody runs and turns.
            let copy = moves::seen(self.world, self.entity);
            if copy != self.entity && self.world.attach(flash, Some(copy)).is_ok() {
                let basis = self.world.global(copy).basis;
                if let Some(place) = self.world.get_mut::<Transform>(flash) {
                    place.position = gun.muzzle;
                    place.rotation = basis.get_rotation_quaternion().inverse() * place.rotation;
                    place.scale = Vec3::ONE / basis.get_scale();
                }
            }
        }
        if gun.glow.a > 0. {
            let light = self.world.spawn_unnamed();
            self.world
                .with(light, Transform::at(from + way * 0.1))
                .with(light, Light::lamp(gun.glow, 1.3, 4.))
                .with(light, Streak { ticks: 3, ..Streak::default() });
        }
    }

    /// At once, along a line.
    fn strike(&mut self, gun: &Gun, mut blow: Blow, from: Vec3, way: Vec3) {
        let filter = Filter::all().without(self.by).without(self.entity);
        let hit = self.physics.ray(from, way, gun.range, &filter);
        let far = hit.as_ref().map_or(gun.range, |hit| hit.distance);
        if gun.glow.a > 0. && far > 1.5 {
            let streak = self.world.spawn_unnamed();
            self.world
                .with(streak, Transform::at(from + way * (LONG * 0.5).min(far.into())).look_at(from + way * 100.))
                .with(streak, Mesh::Box { size: Vec3::new(0.014, 0.014, LONG.min(far.into()) as f32) })
                .with(streak, Material::glowing(gun.glow, 2.6))
                .with(streak, Streak { way: way * FAST, left: far, ticks: 60 });
        }
        let Some(hit) = hit else { return };
        blow.at = hit.point;
        let past = ((far - gun.full) / (gun.range - gun.full).max(0.01)).clamp(0., 1.);
        blow.harm *= 1. - past * (1. - gun.least);
        let Some(to) = health::owner(self.world, hit.entity) else {
            mark(self.world, self.step, hit.entity, (hit.point, hit.normal), &gun.mark);
            return;
        };
        let blow = Blow { to: Some(to), ..blow };
        land(self.world, blow, gun.head, gun.ailment.as_ref(), self.hits);
    }

    /// Through the air. It begins a little higher if it falls.
    fn throw(&mut self, gun: &Gun, (prefab, power): (&str, f32), mut blow: Blow, from: Vec3, (way, far): (Vec3, f64)) {
        let place = Transform::at(from).look_at(from + way);
        let Some(thing) = self.step.spawn(self.world, prefab, "", place) else { return };
        let Some(shot) = self.world.get_mut::<Shot>(thing) else {
            self.step.log(format!("the prefab `{prefab}` needs a `shot`, or it does not fly"));
            return;
        };
        shot.speed *= 0.4 + 0.6 * power;
        shot.velocity = loft(way, far, shot.speed.into(), shot.falls.into());
        if gun.at == Toward::Camera {
            shot.within = if shot.within > 0. { shot.within.min(AIMED) } else { AIMED };
        }
        (shot.from, shot.line) = (from, if shot.within > 0. { way } else { Vec3::ZERO });
        blow.at = from;
        (shot.blow, shot.head, shot.ailment) = (blow, gun.head, gun.ailment.clone());
        let front = from + shot.velocity;
        if let Some(place) = self.world.get_mut::<Transform>(thing) {
            *place = place.look_at(front);
        }
    }
}

fn fill(gun: &mut Gun) {
    let wanted = gun.magazine.saturating_sub(gun.shots);
    let given = gun.spare.map_or(wanted, |spare| spare.min(wanted));
    gun.shots += given;
    gun.spare = gun.spare.map(|spare| spare - given);
}

/// Where the holder looks, or the gun itself if nobody holds it.
fn ahead(world: &World, gun: Entity, by: Entity) -> Vec3 {
    let front = moves::figure(world, by).unwrap_or(if world.has::<Character>(by) { by } else { gun });
    (world.global(front).basis * Vec3::FORWARD).normalized()
}

/// Another direction, up to `most` radians away, evenly over that circle.
fn scatter(way: Vec3, most: f64, random: &mut Random) -> Vec3 {
    if most <= 0. {
        return way;
    }
    let side = way.cross(if way.y.abs() > 0.99 { Vec3::RIGHT } else { Vec3::UP }).normalized();
    let turned = Quat::from_axis_angle(way, random.range(0., std::f64::consts::TAU)) * side;
    let off = most * agentengine_game::math::real::sqrt(random.unit());
    (Quat::from_axis_angle(turned, off) * way).normalized()
}

/// The lower of the two curves that end so far away in this direction, or as far as it gets.
fn loft(way: Vec3, far: f64, speed: f64, falls: f64) -> Vec3 {
    let level = Vec3::new(way.x, 0., way.z);
    if falls <= 0. || level.length() < 1e-3 {
        return way * speed;
    }
    let (along, up) = (level.length() * far, way.y() * far);
    let square = speed * speed;
    let root = square * square - falls * (falls * along * along + 2. * up * square);
    // Too far: the most that it can do. But nobody aims at the sky to hit the sky.
    if root <= 0. {
        return (way + Vec3::UP * 0.35).normalized() * speed;
    }
    let rise = (square - agentengine_game::math::real::sqrt(root)) / (falls * along);
    (level.normalized() + Vec3::UP * rise).normalized() * speed
}

/// How high the feet of somebody are, and how tall it is.
fn tall(world: &World, one: Entity) -> (f64, f64) {
    let (height, middle) = match world.get::<Collider>(one).map(|own| (&own.shape, own.offset)) {
        Some((Shape::Capsule { height, .. } | Shape::Cylinder { height, .. }, offset)) => (*height, offset.y),
        Some((Shape::Box { size }, offset)) => (size.y, offset.y),
        _ => (1.8, 0.9),
    };
    (world.global(one).origin.y() + f64::from(middle - height * 0.5), f64::from(height))
}

/// The upper third of somebody who stands.
fn is_head(world: &World, to: Entity, at: Vec3) -> bool {
    let (foot, height) = tall(world, to);
    (world.has::<Character>(to) || world.has::<Animator>(to)) && at.y() > foot + height * 0.62
}

/// What to aim at: the chest, well below the head.
fn chest(world: &World, to: Entity) -> Vec3 {
    let middle = health::middle(world, to);
    if !world.has::<Character>(to) {
        return middle;
    }
    let (foot, height) = tall(world, to);
    middle + Vec3::UP * (foot + height * 0.48 - middle.y())
}

/// On a wall: splinters or sparks as it is made of, a hole, and a sound.
fn mark<C>(world: &mut World, step: &mut Step<C>, on: Entity, (at, normal): (Vec3, Vec3), decal: &str) {
    let surface = world.get::<Surface>(on).map(|own| own.0.clone()).unwrap_or_default();
    let (effect, sound) = match surface.as_str() {
        "wood" => ("shot-wood", "bullet-wood"),
        "metal" => ("shot-metal", "bullet-metal"),
        "grass" | "sand" | "dirt" | "gravel" | "snow" | "mud" | "leaves" => ("shot-dust", "bullet-dirt"),
        _ => ("shot-stone", "bullet-stone"),
    };
    let made = step.effect(world, effect, at + normal * 0.03);
    if let Some(place) = world.get_mut::<Transform>(made) {
        *place = place.look_at(at + normal);
    }
    if !decal.is_empty() && !world.has::<Body>(on) && !world.has::<Character>(on) {
        step.decal(world, decal, at, normal, 0.16);
    }
    step.sound(sound, at).volume = 0.6;
}

// --- In the air

fn fly<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    entity: Entity,
    mut shot: Shot,
    hits: &mut Vec<Hit>,
) {
    shot.age += 1;
    let seconds = f64::from(shot.age) * Tick::DT;
    if shot.stuck {
        if seconds > f64::from(shot.sticks) {
            world.despawn(entity);
        } else {
            world.insert(entity, shot);
        }
        return;
    }
    let at = world.global(entity).origin;
    if seconds > f64::from(shot.seconds) {
        return end(world, step, physics, (entity, &shot), (at, Vec3::UP), None, hits);
    }
    shot.velocity -= Vec3::UP * (f64::from(shot.falls) * Tick::DT);
    seek(world, physics, &mut shot, at);
    let mut motion = shot.velocity * Tick::DT;
    let ball = Shape::Ball { radius: shot.thick };
    let mut filter = Filter::all().without(entity);
    if let Some(by) = shot.blow.by.filter(|_| shot.bounces <= 0. || shot.age < 12) {
        filter = filter.without(by);
    }
    // The own side is not in the way.
    for (friend, _) in world.all::<Health>() {
        if shot.blow.by.is_some_and(|by| health::are_friends(world, by, friend)) {
            filter = filter.without(friend);
        }
    }
    let mut place = at;
    if let Some(hit) = physics.cast(&ball, &Transform::at(at), motion, &filter) {
        let to =
            health::owner(world, hit.entity).filter(|to| world.get::<Health>(*to).is_some_and(|own| !own.is_down()));
        let point = at + motion.normalized() * f64::from(hit.distance);
        if shot.bounces > 0. && to.is_none() {
            // Off the wall or the ground, which takes half of the speed along it too.
            let into = hit.normal * shot.velocity.dot(hit.normal);
            shot.velocity = (shot.velocity - into) * 0.55 - into * f64::from(shot.bounces);
            if shot.velocity.length() > 1.2 {
                step.sound("thud", point).volume = (shot.velocity.length() as f32 * 0.06).min(0.5);
            }
            motion = Vec3::ZERO;
            place = point + hit.normal * 0.005;
            if shot.velocity.length() < 0.6 && hit.normal.y > 0.6 {
                (shot.velocity, shot.falls, shot.rolls) = (Vec3::ZERO, 0., 0.);
            }
        } else {
            return end(world, step, physics, (entity, &shot), (point, hit.normal), Some(hit.entity), hits);
        }
    }
    let front = shot.velocity;
    if let Some(own) = world.get_mut::<Transform>(entity) {
        own.position = place + motion;
        if shot.rolls != 0. {
            let turn = f64::from(shot.rolls).to_radians() * Tick::DT;
            let axis = front.cross(Vec3::UP).normalized();
            if axis != Vec3::ZERO {
                own.rotation = (Quat::from_axis_angle(axis, -turn) * own.rotation).normalized();
            }
        } else if front.length() > 0.5 {
            *own = own.look_at(own.position + front);
        }
    }
    world.insert(entity, shot);
}

/// So many degrees beside the line of sight magic still finds somebody for a player who aims.
const AIMED: f32 = 8.;

fn seek(world: &World, physics: &Physics, shot: &mut Shot, at: Vec3) {
    if shot.seeks <= 0. {
        return;
    }
    let way = shot.velocity.normalized();
    let friend = |other| shot.blow.by.is_some_and(|by| health::are_friends(world, by, other));
    let foes = world.all::<Health>().filter(|(other, health)| !health.is_down() && !friend(*other));
    let beside = |to: Vec3| shot.line.angle_to(at + to - shot.from) > f64::from(shot.within).to_radians();
    let ways = foes.map(|(other, _)| chest(world, other) - at).filter(|to| shot.line == Vec3::ZERO || !beside(*to));
    let mut near: Vec<Vec3> = ways.filter(|to| to.length() < 25. && way.angle_to(*to) < 1.2).collect();
    near.sort_by(|one, other| one.length().total_cmp(&other.length()));
    let is_seen = |to: &Vec3| physics.ray(at, *to, to.length() as f32, &Filter::all().still()).is_none();
    let Some(to) = near.into_iter().find(is_seen) else { return };
    let (axis, off) = (way.cross(to).normalized(), way.angle_to(to));
    if axis != Vec3::ZERO {
        let most = f64::from(shot.seeks).to_radians() * Tick::DT;
        shot.velocity = Quat::from_axis_angle(axis, off.min(most)) * shot.velocity;
    }
}

/// An explosion at this place, for a mine, a spell or a boss who bursts. Give what comes back to `hit::show` and
/// `numbers::show`, as the hits of [`step`].
pub fn explode<C>(world: &mut World, step: &mut Step<C>, physics: &Physics, at: Vec3, own: &Blast) -> Vec<Hit> {
    let mut hits = Vec::new();
    let blow = Blow {
        by: own.by.filter(|by| world.contains(*by)),
        harm: own.harm,
        kind: own.kind.clone(),
        push: Vec3::UP * f64::from(own.push),
        ..Blow::default()
    };
    let shot = Shot {
        blast: own.radius,
        effect: own.effect.clone(),
        sound: own.sound.clone(),
        mark: own.mark.clone(),
        shake: own.shake,
        blow,
        ..Shot::default()
    };
    // The barrel in which it happens is no wall, also if it has just gone.
    let inside = physics.overlap(&Shape::Ball { radius: 0.01 }, &Transform::at(at + Vec3::UP * 0.1), &Filter::all());
    let walls = inside.into_iter().fold(Filter::all().still(), Filter::without);
    burst(world, step, physics, &shot, (at, Vec3::UP, None), &walls, &mut hits);
    for thing in physics.overlap(&Shape::Ball { radius: own.radius }, &Transform::at(at), &Filter::all()) {
        let way = world.global(thing).origin - at;
        let part = 1. - (way.length() / f64::from(own.radius)).clamp(0., 1.) * 0.7;
        if physics.ray(at + Vec3::UP * 0.1, way, way.length() as f32, &walls).is_some() {
            continue;
        }
        if let Some(body) = world.get_mut::<Body>(thing).filter(|body| body.kind == BodyKind::Dynamic) {
            body.velocity += (way.normalized() + Vec3::UP * 0.5) * (f64::from(own.push) * part);
        }
    }
    hits
}

/// It has hit something, or its time is over.
fn end<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    (entity, shot): (Entity, &Shot),
    (at, normal): (Vec3, Vec3),
    on: Option<Entity>,
    hits: &mut Vec<Hit>,
) {
    let to = on.and_then(|on| health::owner(world, on));
    burst(world, step, physics, shot, (at, normal, to), &Filter::all().still(), hits);
    leave(world, entity);
    if let Some(on) = on.filter(|on| shot.sticks > 0. && world.contains(*on)) {
        stick(world, entity, shot, at, on);
    } else {
        world.despawn(entity);
    }
}

/// What it does there, to whom it has hit or to everybody near, and what one sees and hears of it.
fn burst<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    shot: &Shot,
    (at, normal, to): (Vec3, Vec3, Option<Entity>),
    walls: &Filter,
    hits: &mut Vec<Hit>,
) {
    if shot.blast > 0. {
        blast(world, physics, shot, at, walls, hits);
    } else if let Some(to) = to {
        let blow = Blow { to: Some(to), at, ..shot.blow.clone() };
        land(world, blow, shot.head, shot.ailment.as_ref(), hits);
    }
    if !shot.effect.is_empty() {
        let effect = step.effect(world, &shot.effect, at);
        if let Some(place) = world.get_mut::<Transform>(effect).filter(|_| shot.blast <= 0.) {
            *place = place.look_at(at + normal);
        }
    }
    if !shot.sound.is_empty() {
        step.sound(&shot.sound, at);
    }
    if shot.shake > 0. {
        step.shake(world, shot.shake, at);
    }
    if !shot.mark.is_empty() {
        // An explosion in the air blackens the ground below it.
        let down = physics.ray(at + Vec3::UP * 0.1, Vec3::DOWN, 1.2, walls);
        let place = if shot.blast > 0. { down.map(|down| (down.point, down.normal)) } else { Some((at, normal)) };
        if let Some((at, normal)) = place.filter(|_| to.is_none() || shot.blast > 0.) {
            step.decal(world, &shot.mark, at, normal, if shot.blast > 0. { shot.blast * 0.7 } else { 0.2 });
        }
    }
}

/// The smoke and glitter behind it stay in the air and fade.
fn leave(world: &mut World, shot: Entity) {
    let children: Vec<Entity> = world.children(shot).to_vec();
    for part in children {
        let place = world.global(part);
        if world.get_mut::<Emitter>(part).map(|emitter| emitter.on = false).is_some() {
            let _ = world.attach(part, None);
            world.insert(part, Transform::at(place.origin));
            world.insert(part, Streak { ticks: 150, ..Streak::default() });
        }
    }
}

/// Everybody near it whom no wall hides. The farther away, the less.
fn blast(world: &mut World, physics: &Physics, shot: &Shot, at: Vec3, walls: &Filter, hits: &mut Vec<Hit>) {
    let ball = Shape::Ball { radius: shot.blast };
    let mut all: Vec<Entity> = Vec::new();
    for thing in physics.overlap(&ball, &Transform::at(at), &Filter::all()) {
        if let Some(to) = health::owner(world, thing).filter(|to| !all.contains(to)) {
            all.push(to);
        }
    }
    for to in all {
        let middle = health::middle(world, to);
        let way = middle - at;
        let wall = physics.ray(at + Vec3::UP * 0.1, way, way.length() as f32, walls);
        if wall.is_some_and(|wall| health::owner(world, wall.entity) != Some(to)) {
            continue;
        }
        let part = 1. - (way.length() as f32 / shot.blast).clamp(0., 1.) * 0.7;
        let level = Vec3::new(way.x, 0., way.z).normalized();
        let blow = Blow {
            to: Some(to),
            harm: shot.blow.harm * part,
            at: middle - level * 0.3,
            push: level * (shot.blow.push.length() * f64::from(part)),
            ..shot.blow.clone()
        };
        // An explosion has no aim, so nobody's head counts.
        land(world, blow, 1., shot.ailment.as_ref(), hits);
    }
}

/// Hurts, more in the head, and tells about it if anything came of it.
fn land(world: &mut World, mut blow: Blow, head: f32, ailment: Option<&Ailment>, hits: &mut Vec<Hit>) {
    let is_head = head != 1. && blow.to.is_some_and(|to| is_head(world, to, blow.at));
    if is_head {
        blow.harm *= head;
    }
    let hit = Hit { head: is_head, ..health::hurt(world, blow) };
    if hit.outcome != health::Outcome::Nothing {
        health::ail(world, &hit, ailment);
        hits.push(hit);
    }
}

// --- Arrows that stay

fn stick(world: &mut World, entity: Entity, shot: &Shot, at: Vec3, on: Entity) {
    let mut old: Vec<(u32, Entity)> =
        world.all::<Shot>().filter(|(_, own)| own.stuck).map(|(one, own)| (own.age, one)).collect();
    old.sort_unstable();
    while old.len() >= ARROWS {
        if let Some((_, oldest)) = old.pop() {
            world.despawn(oldest);
        }
    }
    if let Some(place) = world.get_mut::<Transform>(entity) {
        place.position = at + shot.velocity.normalized() * 0.08;
    }
    world.insert(entity, Shot { stuck: true, age: 0, velocity: Vec3::ZERO, ..shot.clone() });
    let owner = health::owner(world, on).unwrap_or(on);
    if let Some(figure) = moves::figure(world, owner) {
        let high = at.y() - world.global(figure).origin.y();
        let bone = if high > 1.05 {
            "head"
        } else if high > 0.55 {
            "chest"
        } else {
            "hips"
        };
        let pin = world.spawn_unnamed();
        world
            .with(pin, Transform::default())
            .with(pin, Attached { bone: bone.into(), ..Attached::default() })
            .with(pin, Pinned { arrow: Some(entity) });
        // Two entities that were just made cannot be above each other.
        let _ = world.attach(pin, Some(figure));
    } else if world.has::<Body>(on) || world.has::<Character>(on) {
        fasten(world, entity, on);
    }
}

/// Below another entity, at the same place in the world.
fn fasten(world: &mut World, thing: Entity, to: Entity) {
    let place = world.global(to).affine_inverse() * world.global(thing);
    if world.attach(thing, Some(to)).is_ok()
        && let Some(own) = world.get_mut::<Transform>(thing)
    {
        let scale = place.basis.get_scale();
        *own = Transform {
            position: place.origin,
            rotation: place.basis.orthonormalized().get_rotation_quaternion(),
            scale,
        };
    }
}

/// The bones have been moved since the arrow came, so their places are known now.
fn pin(world: &mut World) {
    for pin in world.having::<&Pinned>() {
        let Some(arrow) = world.get_mut::<Pinned>(pin).and_then(|own| own.arrow.take()) else {
            // Its arrow has gone by now.
            if world.children(pin).is_empty() {
                world.despawn(pin);
            }
            continue;
        };
        if world.contains(arrow) {
            fasten(world, arrow, pin);
        }
    }
}

fn fly_streaks(world: &mut World) {
    let mut gone = Vec::new();
    world.each::<(&mut Streak, &mut Transform)>(|entity, (own, place)| {
        own.ticks = own.ticks.saturating_sub(1);
        own.left -= own.way.length() as f32;
        place.position += own.way;
        if own.ticks == 0 || own.way != Vec3::ZERO && own.left < 0. {
            gone.push(entity);
        }
    });
    for one in gone {
        world.despawn(one);
    }
}

/// In `draw` of the game: a crosshair for the gun of the player that opens with its spread, and a cross for a moment when
/// a shot hurts. Only for a gun that shoots `at` the camera.
pub fn draw(world: &World, frame: &mut Frame) {
    let mine = |(one, gun): &(Entity, &Gun)| gun.player && gun.at == Toward::Camera && !world.has::<Hidden>(*one);
    let Some((_, gun)) = world.all::<Gun>().find(mine) else { return };
    let middle = frame.size * 0.5;
    let fov = frame.eye.map_or(60., |eye| f64::from(eye.lens.fov));
    let degree = frame.size.y() / fov;
    let drawn = match gun.mode {
        // A bow that is not drawn yet opens the cross too.
        Mode::Drawn(ticks) => 14. * (1. - f64::from(gun.now.drawn) / f64::from(ticks.max(1))),
        _ => 0.,
    };
    let gap = 5. + drawn + f64::from(gun.spread + gun.now.heat) * degree;
    let long = 9.;
    let line = |frame: &mut Frame, way: Vec2, from: f64, to: f64, width: f32, color: Color| {
        frame.line(middle + way * (from - 1.), middle + way * (to + 1.), width + 2.5, Color::hex(0x10121680));
        frame.line(middle + way * from, middle + way * to, width, color);
    };
    let white = Color::hex(0xfffffff0);
    for way in [Vec2::new(1., 0.), Vec2::new(-1., 0.), Vec2::new(0., 1.), Vec2::new(0., -1.)] {
        line(frame, way, gap, gap + long, 2.5, white);
    }
    frame.circle(middle, 1.6, white);
    if gun.now.struck < 12 {
        let left = 1. - f64::from(gun.now.struck) / 12.;
        let color = Color::hex(if gun.now.killed { 0xff4a3aff } else { 0xffffffff }).with_alpha(left);
        let side = std::f32::consts::FRAC_1_SQRT_2;
        for way in [Vec2::new(side, side), Vec2::new(-side, side), Vec2::new(side, -side), Vec2::new(-side, -side)] {
            line(frame, way, 9. + (1. - left) * 4., 21. + (1. - left) * 6., 3., color);
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<Gun>().add::<Shot>().add::<Blast>().add::<Streak>().add::<Nocked>().add::<Pinned>();
}
