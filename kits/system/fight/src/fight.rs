//! Strikes, chains, blocks, parries and dodges. Whoever has a figure hurts others where the blade in its hand really
//! passes, and whoever has none hurts what stands before it.
use super::health::{self, Ailment, Blow, Guard, Health, Hit, Outcome};
use super::moves;
use agentengine_game::animation::Attached;
use agentengine_game::math::real;
use agentengine_game::particles::Emitter;
use agentengine_game::physics::{Character, Filter, Physics, Shape};
use agentengine_game::prelude::*;
use agentengine_game::{Rig, RigHold, RigKind, Toward, Turns};

/// What somebody wants to do in this tick. The game, a player, an AI or a test writes it to [`Fighter::wish`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Wish {
    #[default]
    Nothing,
    /// Once for each strike. Again while one goes on, and the next of the chain follows.
    Strike,
    /// Slower and harder.
    Heavy,
    /// For as long as it is wanted. A blow right after it went up is parried.
    Block,
    /// Out of the way, in this direction of the world. Zero is where it walks, or backwards if it stands.
    Dodge(Vec3),
}

impl Wish {
    /// Adds the keys, except for those that the game has already.
    pub fn keys(bindings: &mut Bindings) {
        let all = [
            ("strike", "Strike", ["mouse left", "pad right shoulder"]),
            ("heavy", "Strike hard", ["q", "pad right trigger"]),
            ("block", "Block, and parry", ["mouse right", "pad left shoulder"]),
            ("dodge", "Dodge", ["alt", "pad east"]),
        ];
        for (name, label, keys) in all {
            if !bindings.actions().contains_key(name) {
                bindings.action(name, keys).label(name, label);
            }
        }
    }
    /// What the keys say, or `None` if they say nothing or no fighter is the `player`. With a `gun` of `system/shoot` in
    /// the hands the same keys shoot, reload and aim, and only the dodge is left.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        let (player, _) = world.all::<Fighter>().find(|(_, own)| own.player)?;
        if has_gun(world, player) {
            return input.pressed("dodge").then_some(Self::Dodge(Vec3::ZERO));
        }
        let pressed = [("dodge", Self::Dodge(Vec3::ZERO)), ("heavy", Self::Heavy), ("strike", Self::Strike)];
        let pressed = pressed.into_iter().find(|(name, _)| input.pressed(name)).map(|(_, wish)| wish);
        pressed.or_else(|| input.held("block").then_some(Self::Block))
    }
    /// To the fighter that is the `player`.
    pub fn give(self, world: &mut World) {
        let player = world.all::<Fighter>().find(|(_, own)| own.player).map(|(player, _)| player);
        if let Some(own) = player.and_then(|player| world.get_mut::<Fighter>(player)) {
            own.wish = self;
        }
    }
}

/// Somebody who can fight: `fighter = {}` beside a `character` and a figure with a graph such as `fighter`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Fighter {
    /// For this tick. It is `nothing` again afterwards.
    #[reflect(live)]
    pub wish: Wish,
    /// The keys move this one.
    pub player: bool,
    /// Points of one strike. A `blade` in the hand has its own.
    #[reflect(min = 0)]
    pub harm: f32,
    /// Such as `fire`, for `takes` of whoever is hit. Empty is a plain blow.
    pub kind: String,
    /// How many times as much a heavy strike takes.
    #[reflect(min = 0)]
    pub heavy: f32,
    /// The same for the last strike of a chain.
    #[reflect(min = 0)]
    pub last: f32,
    /// The same for a strike at somebody who was parried or whose guard broke.
    #[reflect(min = 0)]
    pub answer: f32,
    /// How fast whoever is hit flies back, in metres per second.
    #[reflect(min = 0)]
    pub push: f32,
    /// The movements that follow each other. A graph without one of them begins again with the first.
    pub chain: Vec<String>,
    /// Metres from the hand to the end of the blade. With nothing in the hand: how far fist, paw or jaws get, from the
    /// middle of the body.
    #[reflect(min = 0)]
    pub reach: f32,
    /// Half the width of what hurts, in metres. More is easier.
    #[reflect(min = 0.01)]
    pub thick: f32,
    /// So much more, in metres, for the one that a strike is meant for. A blow from above comes down beside the middle.
    #[reflect(min = 0)]
    pub grace: f32,
    /// What hangs on this bone is the weapon, unless it is `hidden`.
    pub bone: String,
    /// A strike turns towards the nearest enemy within so many degrees of where it goes. 0 leaves that to the player.
    #[reflect(min = 0, max = 180)]
    pub help: f32,
    /// How fast it steps up to that enemy while it raises the weapon, in metres per second.
    #[reflect(min = 0)]
    pub lunge: f32,
    /// How high it leaps meanwhile, in metres, as an animal that pounces. With 0 its feet stay on the ground.
    #[reflect(added, min = 0)]
    pub leap: f32,
    /// How fast it walks behind the shield, in metres per second.
    #[reflect(min = 0)]
    pub guarded: f32,
    /// How fast it dodges, in metres per second. With 0 something else moves it, and it is only safe meanwhile.
    #[reflect(min = 0)]
    pub dodge: f32,
    /// For how many ticks it stands open after it was parried or its guard broke.
    pub dazed: u32,
    /// For how many ticks a wish is remembered that comes too early.
    pub patience: u32,
    /// Of the `player`: while it fights somebody, a camera `behind` it looks from higher up and a little from the side, so
    /// that he is not hidden by its back. When `third_person.foe` is locked on somebody, it turns to him.
    #[reflect(added)]
    pub shows: bool,
    /// The sound of a strike through the air, at the event `swing` of the clip, and of a heavy one. Empty is silent.
    pub swing: String,
    pub swing_heavy: String,
    /// What the blade leaves in the air. Without alpha it leaves nothing.
    pub trail: Color,
    /// What it does at the moment.
    #[reflect(live)]
    pub act: Act,
    /// The wish that waits, and for how many ticks still.
    #[reflect(live)]
    pub next: Wish,
    #[reflect(live)]
    pub waits: u32,
    /// Whom the camera shows, and for how many ticks since the last strike of the two.
    #[reflect(live, added)]
    pub shown: Option<Entity>,
    #[reflect(live, added)]
    pub calm: u32,
}

impl Default for Fighter {
    fn default() -> Self {
        Self {
            wish: Wish::Nothing,
            player: false,
            harm: 10.,
            kind: String::new(),
            heavy: 2.2,
            last: 1.5,
            answer: 1.5,
            push: 3.,
            chain: ["strike", "strike_2", "strike_3"].map(str::to_owned).into(),
            reach: 1.1,
            thick: 0.12,
            grace: 0.3,
            bone: "handslot.r".into(),
            help: 70.,
            lunge: 3.5,
            leap: 0.,
            guarded: 1.6,
            dodge: 7.,
            dazed: 60,
            patience: 18,
            shows: true,
            swing: "swing".into(),
            swing_heavy: "swing-heavy".into(),
            trail: Color::hex(0xffffffb0),
            act: Act::default(),
            next: Wish::Nothing,
            waits: 0,
            shown: None,
            calm: CALM,
        }
    }
}

impl Fighter {
    /// Strikes at the moment, from the first movement of the arm to the end.
    pub fn is_striking(&self) -> bool {
        matches!(self.act.deed, Deed::Strike | Deed::Heavy)
    }
    /// Can neither strike nor block, because it was parried or its guard broke.
    pub fn is_open(&self) -> bool {
        self.act.deed == Deed::Dazed
    }
}

/// This piece does not need `system/shoot`, so it knows the component only by its name.
fn has_gun(world: &World, entity: Entity) -> bool {
    let held = moves::figure(world, entity).into_iter().flat_map(|figure| world.children(figure));
    held.copied().any(|one| world.component(one, "gun").is_some() && !world.has::<Hidden>(one))
}

/// What a [`Fighter`] does.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Act {
    pub deed: Deed,
    /// The movement, or empty if there is no figure or its graph has none for it.
    pub name: String,
    /// Ticks since it began, without those in which the figure stood frozen.
    pub ticks: u32,
    /// Which strike of the chain is on, or was the last.
    pub link: u32,
    /// Ticks in which a strike after the end of the last one still goes on with the chain.
    pub after: u32,
    /// Whom the strike goes for.
    pub foe: Option<Entity>,
    /// Where it goes without somebody, and where a dodge goes.
    pub way: Vec3,
    /// The blade has begun to hurt.
    pub open: bool,
    /// Those that the strike has hit already.
    pub struck: Vec<Entity>,
    /// The hand and the end of the blade in the last tick.
    pub blade: Option<[Vec3; 2]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Deed {
    #[default]
    Rest,
    Strike,
    Heavy,
    Dodge,
    Dazed,
}

/// On a weapon in a hand: `blade = { harm = 18 }`. Without it the numbers of the [`Fighter`] count.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Blade {
    /// Where it begins and ends, seen from the weapon itself.
    pub from: Vec3,
    pub to: Vec3,
    /// Half the width of what hurts, in metres.
    #[reflect(min = 0.01)]
    pub thick: f32,
    #[reflect(min = 0)]
    pub harm: f32,
    pub kind: String,
    #[reflect(min = 0)]
    pub push: f32,
    /// What goes on hurting: `ailment = { kind = "fire", harm = 6, seconds = 3 }`.
    pub ailment: Option<Ailment>,
}

impl Default for Blade {
    fn default() -> Self {
        Self {
            from: Vec3::ZERO,
            to: Vec3::new(0., 1.1, 0.),
            thick: 0.12,
            harm: 10.,
            kind: String::new(),
            push: 3.,
            ailment: None,
        }
    }
}

/// An opponent to try things with: walks up to the nearest enemy, waits, strikes, and blocks now and then. `rival = {}`
/// beside a `fighter`. For real enemies with patrols and groups there is `system/enemy`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Rival {
    /// Whom it is after. It looks for somebody itself.
    pub foe: Option<Entity>,
    /// How far it sees, in metres.
    #[reflect(min = 0)]
    pub sight: f32,
    /// Metres per second.
    #[reflect(min = 0)]
    pub walk: f32,
    /// How far away it stands while it waits.
    #[reflect(min = 0)]
    pub near: f32,
    /// Ticks from one attack to the next, at least and at most.
    pub waits: [u32; 2],
    /// How many strikes follow each other at most.
    #[reflect(min = 1)]
    pub strikes: u32,
    /// How often it blocks a strike that it sees coming, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub guards: f32,
    /// Ticks until it does something again.
    #[reflect(live)]
    pub rest: u32,
    /// Strikes that still follow.
    #[reflect(live)]
    pub more: u32,
    /// Ticks for which it still holds up the shield.
    #[reflect(live)]
    pub cover: u32,
    /// It has thought about the strike of its foe that is on.
    #[reflect(live)]
    pub seen: bool,
    /// To which side it circles.
    #[reflect(live)]
    pub side: f32,
    #[reflect(live)]
    pub random: Option<Random>,
}

impl Default for Rival {
    fn default() -> Self {
        Self {
            foe: None,
            sight: 12.,
            walk: 1.5,
            near: 2.1,
            waits: [40, 100],
            strikes: 2,
            guards: 0.4,
            rest: 30,
            more: 0,
            cover: 0,
            seen: false,
            side: 1.,
            random: None,
        }
    }
}

/// What a blade leaves in the air while it swings.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Cut {
    /// Ticks since it swung.
    pub age: u32,
}

/// Ticks without a strike after which a fight is over for the camera, and from how far it shows somebody.
const CALM: u32 = 240;
const SHOWS: f64 = 6.5;
/// From here on it shows somebody who looks at the player, before one of the two has struck.
const COMES: f64 = 4.5;
/// Ticks after a swing until the last of a [`Cut`] has faded.
const CUT: u32 = 12;
/// Strikes, blows and dodges without a movement: when they hurt or are safe, when they may be cut short, and the end.
const PLAIN_STRIKE: [u32; 4] = [12, 18, 26, 34];
const PLAIN_HEAVY: [u32; 4] = [24, 32, 44, 54];
const PLAIN_DODGE: [u32; 4] = [0, 18, 20, 26];

/// Once in each `step`, after `step.physics`: then the hands are where they are drawn. It returns every blow that
/// something came of. Give them to `hit::show` and `numbers::show`.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Vec<Hit> {
    let mut hits = Vec::new();
    if step.is_frozen(world) || world.first::<Fighter>().is_none() {
        return hits;
    }
    step.animate(world);
    fade_cuts(world);
    for entity in world.having::<&Rival>() {
        think(world, step.tick, entity);
    }
    for entity in world.having::<&Fighter>() {
        let Some(mut own) = world.remove::<Fighter>(entity) else { continue };
        let mut one = One { world, step, physics, entity, hits: &mut hits };
        one.live(&mut own);
        world.insert(entity, own);
    }
    let player = world.all::<Fighter>().find(|(_, own)| own.player && own.shows).map(|(player, _)| player);
    if let Some(player) = player {
        show_foe(world, player);
    }
    hits
}

/// Whom `move/third-person` is locked on. This piece does not need that one, so it knows it only by its name.
fn locked(world: &World, player: Entity) -> Option<Entity> {
    let mut foe = None;
    world.component(player, "third_person")?.with_part("foe", &mut |part| {
        foe = agentengine_game::reflect::parse::<Option<Entity>>(&part.to_value()).ok().flatten();
    });
    foe.filter(|foe| world.contains(*foe))
}

/// Tell the camera behind the player with whom he fights: the one he is locked on, or else the nearest one, as soon as
/// one of the two strikes or the other comes at him.
fn show_foe(world: &mut World, player: Entity) {
    let Some(own) = world.get::<Fighter>(player) else { return };
    let (shown, mut calm) = (own.shown, own.calm.saturating_add(1).min(CALM));
    let strikes = own.is_striking();
    let here = world.global(player).origin;
    let is_down = world.get::<Health>(player).is_some_and(Health::is_down);
    let mut best: Option<(f64, Entity)> = None;
    for (other, health) in world.all::<Health>() {
        // Barrels and gates have health too, but do not walk.
        if health.is_down() || !world.has::<Character>(other) || health::are_friends(world, player, other) {
            continue;
        }
        let way = world.global(other).origin - here;
        let far = level(way).length();
        if other == player || far > SHOWS || way.y.abs() > 2.5 {
            continue;
        }
        let is_striking = far < SHOWS * 0.7 && world.get::<Fighter>(other).is_some_and(Fighter::is_striking);
        // Who comes at him counts before the first strike: that one has to be seen most of all.
        let comes = || way.dot(front(world, other)) < -0.8 * way.length() && world.has::<Fighter>(other);
        if strikes || is_striking || far < COMES && comes() {
            calm = 0;
        }
        // It stays with the same one until another is clearly nearer. One who raises his weapon has to be seen first.
        let far = far - if shown == Some(other) { 0.4 } else { 0. } - if is_striking { 0.6 } else { 0. };
        if best.is_none_or(|(least, _)| far < least) {
            best = Some((far, other));
        }
    }
    let shoots = has_gun(world, player);
    let near = best.map(|(_, foe)| foe).filter(|_| calm < CALM && !is_down && !shoots);
    let locked = locked(world, player).filter(|_| !is_down);
    let (foe, hold) = match locked {
        Some(foe) => (Some(foe), if shoots { RigHold::Middle } else { RigHold::Beside }),
        None => (near, RigHold::Near),
    };
    if let Some(own) = world.get_mut::<Fighter>(player).filter(|own| (own.shown, own.calm) != (foe, calm)) {
        (own.shown, own.calm) = (foe, calm);
    }
    world.each::<&mut Rig>(|_, rig| {
        if rig.kind == RigKind::Behind && rig.target == Some(player) && (rig.foe, rig.hold) != (foe, hold) {
            (rig.foe, rig.hold) = (foe, hold);
        }
    });
}

/// Whoever fights, for one tick.
struct One<'a, 'b, C> {
    world: &'a mut World,
    step: &'a mut Step<'b, C>,
    physics: &'a Physics,
    entity: Entity,
    hits: &'a mut Vec<Hit>,
}

/// What hurts: from where to where, how thick, and how much.
struct Edge {
    line: [Vec3; 2],
    thick: f32,
    harm: f32,
    kind: String,
    push: f32,
    ailment: Option<Ailment>,
    /// Something in the hand. Without it the arm is not looked at.
    held: Option<Entity>,
}

impl<C> One<'_, '_, C> {
    fn live(&mut self, own: &mut Fighter) {
        let wish = std::mem::take(&mut own.wish);
        let animator = || moves::figure(self.world, self.entity).and_then(|figure| self.world.get::<Animator>(figure));
        let frozen = animator().is_some_and(|animator| animator.paused > 0);
        // What is wanted while the blade is on its way waits for the end of that.
        if !frozen && !(own.is_striking() && own.act.open) {
            own.waits = own.waits.saturating_sub(1);
        }
        if matches!(wish, Wish::Strike | Wish::Heavy | Wish::Dodge(_)) {
            (own.next, own.waits) = (wish, own.patience);
        } else if own.waits == 0 {
            own.next = Wish::Nothing;
        }
        if self.world.get::<Health>(self.entity).is_some_and(Health::is_down) {
            (own.act, own.next) = (Act::default(), Wish::Nothing);
            return self.lower();
        }
        let guard = self.world.get::<Guard>(self.entity);
        if guard.is_some_and(|guard| guard.broken && guard.calm <= 1) && own.act.deed != Deed::Dazed {
            self.daze(own, &["block_broken", "hurt_hard", "hurt"]);
        }
        if frozen {
            return;
        }
        let animator = || moves::figure(self.world, self.entity).and_then(|figure| self.world.get::<Animator>(figure));
        // Whoever moves out of the way in a clip with this window is safe, also if something else began it.
        if animator().is_some_and(|animator| animator.is_in("safe")) {
            self.be_safe();
        }
        own.act.ticks += 1;
        own.act.after = own.act.after.saturating_sub(1);
        self.end(own);
        self.begin(own);
        self.block(own, wish == Wish::Block);
        match own.act.deed {
            Deed::Strike | Deed::Heavy => self.strike(own),
            Deed::Dodge => self.dodge(own),
            Deed::Dazed | Deed::Rest => own.act.blade = None,
        }
    }

    /// Whether it is over, by itself or because something else has taken its place.
    fn end(&mut self, own: &mut Fighter) {
        let act = &own.act;
        let over = match act.deed {
            Deed::Rest => false,
            Deed::Dazed => act.ticks >= own.dazed,
            deed if act.name.is_empty() => act.ticks >= plain(deed)[3],
            _ => !moves::shows(self.world, self.entity, &act.name),
        };
        if over {
            let cut_short = !act.name.is_empty() && moves::is_busy(self.world, self.entity);
            let after = if own.is_striking() && !cut_short { 20 } else { 0 };
            own.act = Act { link: act.link, after, ..Act::default() };
        }
    }

    /// Whether the graph, or without a movement the time, says that this is open.
    fn is_in(&self, act: &Act, window: &str) -> bool {
        let figure = moves::figure(self.world, self.entity);
        if let Some(animator) = figure.and_then(|figure| self.world.get::<Animator>(figure))
            && !act.name.is_empty()
        {
            return animator.is_in(window);
        }
        let [from, to, cancel, _] = plain(act.deed);
        match window {
            "cancel" => act.ticks >= cancel,
            _ => (from..to).contains(&act.ticks),
        }
    }

    /// Whether something new can begin now.
    fn is_free(&self, act: &Act) -> bool {
        let stands = |own: &Character| own.on_ground || own.gravity_scale == 0.;
        match act.deed {
            Deed::Dazed => false,
            _ if self.world.get::<Character>(self.entity).is_some_and(|own| !stands(own)) => false,
            Deed::Rest => !moves::is_busy(self.world, self.entity),
            _ => self.is_in(act, "cancel"),
        }
    }

    fn begin(&mut self, own: &mut Fighter) {
        if own.next == Wish::Nothing || !self.is_free(&own.act) {
            return;
        }
        let wish = std::mem::take(&mut own.next);
        own.waits = 0;
        let walks = self.world.get::<Character>(self.entity).map_or(Vec3::ZERO, |own| level(own.walk));
        let act = Act { way: walks.normalized(), ..Act::default() };
        match wish {
            Wish::Dodge(way) if own.dodge > 0. => {
                let way = if level(way) == Vec3::ZERO { walks } else { level(way) };
                let (way, names) = self.dodge_with(way);
                let name = self.play(&names, 0.06);
                own.act = Act { deed: Deed::Dodge, name, way, ..act };
            }
            Wish::Strike | Wish::Heavy => {
                let goes_on = own.act.deed == Deed::Strike || own.act.after > 0;
                let count = own.chain.len().max(1) as u32;
                let link = if wish == Wish::Strike && goes_on { (own.act.link + 1) % count } else { 0 };
                let first = own.chain.first().map_or("strike", String::as_str);
                let link_name = own.chain.get(link as usize).map_or(first, String::as_str);
                let (deed, names) = match wish {
                    Wish::Heavy => (Deed::Heavy, ["heavy", first]),
                    _ => (Deed::Strike, [link_name, first]),
                };
                let name = self.play(&names, 0.08);
                let foe = self.aim(own, act.way);
                own.act = Act { deed, name, link, foe, ..act };
            }
            _ => {}
        }
    }

    fn play(&mut self, names: &[&str], fade: f64) -> String {
        self.free_arms(&["block", "blocked", "parry"], fade);
        moves::play(self.world, self.step, self.entity, names, fade).unwrap_or_default().to_owned()
    }

    fn daze(&mut self, own: &mut Fighter, names: &[&str]) {
        let name = self.play(names, 0.08);
        own.act = Act { deed: Deed::Dazed, name, ..Act::default() };
        own.next = Wish::Nothing;
    }

    fn be_safe(&mut self) {
        if let Some(health) = self.world.get_mut::<Health>(self.entity) {
            health.safe = health.safe.max(2);
        }
    }

    // --- The shield

    fn block(&mut self, own: &mut Fighter, wanted: bool) {
        let may = match own.act.deed {
            Deed::Rest => true,
            Deed::Dazed => false,
            _ => self.is_in(&own.act, "cancel"),
        };
        if !wanted || !may || !self.has("block") {
            return self.lower();
        }
        if !self.world.has::<Guard>(self.entity) {
            self.world.insert(self.entity, Guard::default());
        }
        let Some(guard) = self.world.get_mut::<Guard>(self.entity) else { return };
        guard.raise(true);
        if !guard.up {
            return moves::stop(self.world, self.entity, "block", 0.2);
        }
        own.act = Act::default();
        if !moves::shows(self.world, self.entity, "blocked") {
            moves::hold(self.world, self.step, self.entity, "block", 0.1);
        }
        if let Some(character) = self.world.get_mut::<Character>(self.entity) {
            let slow = (own.guarded - character.acceleration * Tick::DT as f32).max(0.);
            let along = level(character.velocity);
            character.velocity += along.limit_length(slow.into()) - along;
        }
    }

    fn lower(&mut self) {
        let Some(guard) = self.world.get_mut::<Guard>(self.entity) else { return };
        if std::mem::replace(&mut guard.up, false) {
            guard.raise(false);
            self.free_arms(&["block", "blocked"], 0.15);
        }
    }

    /// What the arms alone do would hide what the whole body begins.
    fn free_arms(&mut self, names: &[&str], fade: f64) {
        for name in names {
            moves::stop(self.world, self.entity, name, fade);
        }
    }

    /// Without a figure one can do everything, and with one what its graph has.
    fn has(&mut self, name: &str) -> bool {
        moves::figure(self.world, self.entity).is_none()
            || moves::find(self.world, self.step, self.entity, name).is_some()
    }

    // --- Out of the way

    /// Who looks where it walks turns there. Who looks at somebody goes sideways.
    fn dodge_with(&mut self, way: Vec3) -> (Vec3, [&'static str; 3]) {
        let front = front(self.world, self.entity);
        if way == Vec3::ZERO {
            return (-front, ["dodge_back", "dodge", "roll"]);
        }
        let way = way.normalized();
        if !looks_elsewhere(self.world, self.entity) {
            return (way, ["dodge", "roll", "dodge_back"]);
        }
        let (ahead, side) = (way.dot(front), way.dot(front.cross(Vec3::UP)));
        let name = match () {
            () if ahead.abs() >= side.abs() => {
                if ahead > 0. {
                    "dodge"
                } else {
                    "dodge_back"
                }
            }
            () => {
                if side > 0. {
                    "dodge_right"
                } else {
                    "dodge_left"
                }
            }
        };
        (way, [name, "dodge", "roll"])
    }

    fn dodge(&mut self, own: &mut Fighter) {
        // Round in a few ticks. In a single one the picture leaps.
        if own.act.name != "dodge_back" && !looks_elsewhere(self.world, self.entity) {
            turn(self.world, self.entity, own.act.way, 30.);
        }
        if self.is_in(&own.act, "safe") {
            self.be_safe();
            drive(self.world, self.entity, own.act.way * f64::from(own.dodge));
        }
    }

    // --- Strikes

    /// The nearest enemy that a strike can be meant for. Where it walks counts, or else where it looks.
    fn aim(&self, own: &Fighter, way: Vec3) -> Option<Entity> {
        let way = if way == Vec3::ZERO { front(self.world, self.entity) } else { way };
        let from = self.world.global(self.entity).origin;
        let most = f64::from(own.reach) + 2.2;
        let value = |(other, health): (Entity, &Health)| {
            let to = self.world.global(other).origin - from;
            let (far, off) = (level(to).length(), way.angle_to(level(to)).to_degrees());
            let near = far < most && to.y.abs() < 2. && off <= f64::from(own.help).max(0.);
            let foe = !health.is_down() && !health::are_friends(self.world, self.entity, other);
            (near && foe && far > 0.01).then_some((other, far * (1. + off / 90.)))
        };
        let all = self.world.all::<Health>().filter_map(value);
        all.min_by(|(_, one), (_, other)| one.total_cmp(other)).map(|(foe, _)| foe)
    }

    fn strike(&mut self, own: &mut Fighter) {
        let hurts = self.is_in(&own.act, "hit");
        if !hurts && !own.act.open {
            self.step_up(own);
        }
        let event = ["swing_heavy", "swing"].into_iter().find(|event| self.fires(event));
        if own.act.ticks == plain(own.act.deed)[0] && own.act.name.is_empty() || event.is_some() {
            let is_heavy = own.act.deed == Deed::Heavy;
            let from = health::middle(self.world, self.entity);
            if let Some(name) = self.swing(own, event) {
                self.step.sound(&name, from);
            }
            // The hard ones are heard before they hit.
            let is_last = own.chain.len() > 1 && own.act.link as usize + 1 == own.chain.len();
            if let Some(voice) = self.world.get::<health::Voice>(self.entity).filter(|_| is_heavy || is_last)
                && let Some(strike) = voice.of("strike")
            {
                self.step.sound(&strike, from).volume = 0.8;
            }
        }
        let edge = self.edge(own);
        let before = own.act.blade.replace(edge.line).filter(|_| edge.held.is_some()).unwrap_or(edge.line);
        if hurts || own.act.open && !self.is_in(&own.act, "cancel") {
            leave_cut(self.world, &edge, own.trail);
        }
        if !hurts {
            return;
        }
        own.act.open = true;
        for (to, at) in self.sweep(own, &edge, before) {
            if own.act.struck.contains(&to) {
                continue;
            }
            own.act.struck.push(to);
            let hit = self.hurt(own, &edge, before, to, at);
            let parried = hit.outcome == Outcome::Parried;
            if hit.outcome != Outcome::Nothing {
                self.hits.push(hit);
            }
            if parried {
                return self.daze(own, &["dazed", "hurt_hard", "hurt"]);
            }
        }
    }

    /// What the weapon sounds like in the air. An event of the clip that `sounds.events` knows is heard already, and
    /// without a clip nothing fires it.
    fn swing(&self, own: &Fighter, event: Option<&str>) -> Option<String> {
        let sounds = self.world.get::<agentengine_game::Sounds>(self.entity);
        let of = |event: &str| sounds.and_then(|own| own.events.get(event)).cloned();
        let is_heavy = own.act.deed == Deed::Heavy;
        let own = if is_heavy { &own.swing_heavy } else { &own.swing };
        let own = Some(own.clone()).filter(|name| !name.is_empty());
        match event {
            Some(event) => own.filter(|_| of(event).is_none()),
            None => of("swing_heavy").filter(|_| is_heavy).or_else(|| of("swing")).or(own),
        }
    }

    fn fires(&self, event: &str) -> bool {
        let figure = moves::figure(self.world, self.entity);
        figure.and_then(|figure| self.world.get::<Animator>(figure)).is_some_and(|own| own.has_fired(event))
    }

    /// Turn to the enemy, or to where it walked, and get close enough while the weapon goes up.
    fn step_up(&mut self, own: &Fighter) {
        let here = self.world.global(self.entity).origin;
        let foe = own.act.foe.filter(|foe| self.world.contains(*foe));
        let to = foe.map_or(own.act.way, |foe| level(self.world.global(foe).origin - here));
        // Whoever strikes with the whole body stands with it, and does not glide on from a run.
        let roots = moves::figure(self.world, self.entity)
            .and_then(|figure| self.world.get::<Animator>(figure))
            .is_some_and(|animator| !own.act.name.is_empty() && animator.state == own.act.name);
        if let Some(body) = self.world.get_mut::<Character>(self.entity).filter(|_| roots) {
            body.velocity = Vec3::new(body.velocity.x * 0.6, body.velocity.y, body.velocity.z * 0.6);
        }
        if to == Vec3::ZERO {
            return;
        }
        if own.help > 0. && !looks_elsewhere(self.world, self.entity) {
            turn(self.world, self.entity, to, 12.);
        }
        let far = to.length() - f64::from(own.reach) - 0.2;
        if foe.is_some() && far > 0. {
            if own.leap > 0. && own.act.ticks == 0 && far > 0.4 {
                let falls = self.physics.gravity.length();
                if let Some(body) = self.world.get_mut::<Character>(self.entity) {
                    let falls = body.gravity.map_or(falls, f64::from) * f64::from(body.gravity_scale);
                    // In a state in which it does not walk a character does not jump by itself either.
                    body.velocity.y = real::sqrt(2. * falls * f64::from(own.leap)) as f32;
                }
            }
            drive(self.world, self.entity, to.normalized() * f64::from(own.lunge).min(far * 30.));
        }
    }

    /// What hurts, where it is now.
    fn edge(&self, own: &Fighter) -> Edge {
        let figure = moves::figure(self.world, self.entity);
        let hangs = |thing: &Entity| {
            self.world.get::<Attached>(*thing).is_some_and(|on| on.bone == own.bone)
                && !self.world.has::<Hidden>(*thing)
        };
        let limb = matches!(own.act.name.as_str(), "" | "punch" | "kick" | "bite");
        let things = figure.map_or(&[][..], |figure| self.world.children(figure));
        let thing = things.iter().copied().find(hangs).filter(|_| !limb);
        let plain = |line, held: Option<Entity>| Edge {
            line,
            thick: if held.is_some() { own.thick } else { own.thick.max(0.25) },
            harm: own.harm,
            kind: own.kind.clone(),
            push: own.push,
            ailment: None,
            held,
        };
        let Some(thing) = thing else {
            let middle = health::middle(self.world, self.entity);
            let reach = if thing.is_none() && limb { own.reach.min(1.1) } else { own.reach };
            return plain([middle, middle + front(self.world, self.entity) * f64::from(reach)], None);
        };
        let place = self.world.global(thing);
        match self.world.get::<Blade>(thing) {
            Some(blade) => Edge {
                line: [place * blade.from, place * blade.to],
                thick: blade.thick,
                harm: blade.harm,
                kind: blade.kind.clone(),
                push: blade.push,
                ailment: blade.ailment.clone(),
                held: Some(thing),
            },
            None => {
                let end = place.origin + (place.basis * Vec3::UP).normalized() * f64::from(own.reach);
                plain([place.origin, end], Some(thing))
            }
        }
    }

    /// Everybody whom the blade passes on its way from the last tick to this one, in this order, and where.
    fn sweep(&self, own: &Fighter, edge: &Edge, before: [Vec3; 2]) -> Vec<(Entity, Vec3)> {
        let [hand, end] = edge.line;
        let far = before[0].distance_to(hand).max(before[1].distance_to(end));
        let parts = (far / f64::from(edge.thick * 1.6)).ceil().clamp(1., 32.) as u32;
        let filter = Filter::all().without(self.entity);
        let mut all: Vec<(Entity, Vec3)> = Vec::new();
        for part in 1..=parts {
            let [hand, end] = between(before, edge.line, f64::from(part) / f64::from(parts));
            let along = end - hand;
            let shape = |thick| Shape::Capsule { radius: thick, height: along.length() as f32 + thick * 2. };
            let turned = Quat::from_vectors(Vec3::UP, along.normalized());
            let place = Transform { position: (hand + end) * 0.5, rotation: turned, ..Transform::default() };
            let mut things = self.physics.overlap(&shape(edge.thick), &place, &filter);
            if let Some(foe) = own.act.foe.filter(|foe| own.grace > 0. && !own.act.struck.contains(foe)) {
                let more = self.physics.overlap(&shape(edge.thick + own.grace), &place, &filter);
                things.extend(more.into_iter().filter(|thing| health::owner(self.world, *thing) == Some(foe)));
            }
            for thing in things {
                let Some(to) = health::owner(self.world, thing) else { continue };
                if to == self.entity || all.iter().any(|(known, _)| *known == to) {
                    continue;
                }
                let at = touch(self.world, to, [hand, end]);
                if !self.is_walled(to, at) {
                    all.push((to, at));
                }
            }
        }
        all
    }

    /// Nobody strikes through a wall.
    fn is_walled(&self, to: Entity, at: Vec3) -> bool {
        let from = health::middle(self.world, self.entity);
        let hit = self.physics.ray(from, at - from, from.distance_to(at) as f32, &Filter::all().still());
        hit.is_some_and(|hit| health::owner(self.world, hit.entity) != Some(to))
    }

    fn hurt(&mut self, own: &Fighter, edge: &Edge, before: [Vec3; 2], to: Entity, at: Vec3) -> Hit {
        let is_last = own.chain.len() > 1 && own.act.link as usize + 1 == own.chain.len();
        let mut harder = match own.act.deed {
            Deed::Heavy => own.heavy,
            _ if is_last => own.last,
            _ => 1.,
        };
        let push = harder.clamp(1., 2.);
        if self.world.get::<Fighter>(to).is_some_and(Fighter::is_open) {
            harder *= own.answer;
        }
        let away = level(self.world.global(to).origin - self.world.global(self.entity).origin).normalized();
        let swept = level(edge.line[1] - before[1]).normalized();
        let blow = Blow {
            to: Some(to),
            by: Some(self.entity),
            harm: edge.harm * harder,
            kind: edge.kind.clone(),
            at,
            push: (away + swept * 0.35).normalized() * f64::from(edge.push * push),
        };
        let hit = health::hurt(self.world, blow);
        health::ail(self.world, &hit, edge.ailment.as_ref());
        hit
    }
}

fn plain(deed: Deed) -> [u32; 4] {
    match deed {
        Deed::Heavy => PLAIN_HEAVY,
        Deed::Dodge => PLAIN_DODGE,
        _ => PLAIN_STRIKE,
    }
}

fn level(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

/// A blade on its way: the hand goes straight, and the end around it.
fn between(from: [Vec3; 2], to: [Vec3; 2], weight: f64) -> [Vec3; 2] {
    let hand = from[0].lerp(to[0], weight);
    let (one, other) = (from[1] - from[0], to[1] - to[0]);
    let length = one.length() + (other.length() - one.length()) * weight;
    [hand, hand + one.lerp(other, weight).normalized() * length]
}

/// Where a blade meets a body: from the middle line of the body towards the blade.
fn touch(world: &World, to: Entity, [hand, end]: [Vec3; 2]) -> Vec3 {
    let place = world.global(to);
    let middle = health::middle(world, to);
    let along = end - hand;
    let nearest = |to: Vec3| hand + along * ((to - hand).dot(along) / along.length_squared().max(1e-6)).clamp(0., 1.);
    let mut on = nearest(middle);
    if !world.has::<Animator>(to) && !world.has::<Character>(to) {
        return on.lerp(middle, 0.4);
    }
    let up = |height: f64| place.origin + Vec3::UP * height.clamp(0.2, 1.6);
    for _ in 0..3 {
        on = nearest(up((on - place.origin).y()));
    }
    let core = up((on - place.origin).y());
    core + (on - core).limit_length(0.34)
}

/// The part that turns: with [`Turns`], the figure, or the entity itself.
fn turner(world: &World, entity: Entity) -> Entity {
    let all = || std::iter::once(entity).chain(world.children(entity).iter().copied());
    all().find(|part| world.has::<Turns>(*part)).or_else(|| moves::figure(world, entity)).unwrap_or(entity)
}

/// Where it looks, level.
pub fn front(world: &World, entity: Entity) -> Vec3 {
    level(world.global(turner(world, entity)).basis * Vec3::FORWARD).normalized()
}

/// It keeps its eyes on somebody or on the aim of the camera, whatever way it goes.
fn looks_elsewhere(world: &World, entity: Entity) -> bool {
    world.get::<Turns>(turner(world, entity)).is_some_and(|turns| turns.at != Toward::Walk)
}

/// Turn towards `way`, by so many degrees at most.
fn turn(world: &mut World, entity: Entity, way: Vec3, most: f64) {
    let off = front(world, entity).signed_angle_to(level(way), Vec3::UP);
    let part = turner(world, entity);
    if let Some(place) = world.get_mut::<Transform>(part) {
        let angle = off.clamp(-most.to_radians(), most.to_radians());
        place.rotation = (Quat::from_axis_angle(Vec3::UP, angle) * place.rotation).normalized();
    }
}

/// Go this fast in the next tick, although it does not want to walk.
fn drive(world: &mut World, entity: Entity, velocity: Vec3) {
    let Some(own) = world.get_mut::<Character>(entity) else { return };
    let lost = f64::from(own.acceleration) * Tick::DT;
    let way = velocity + velocity.normalized() * lost;
    own.velocity = Vec3::new(way.x, own.velocity.y, way.z);
}

// --- What the blade leaves in the air

/// A band in the air behind the outer half of the blade, for as long as this is called in each tick.
fn leave_cut(world: &mut World, edge: &Edge, color: Color) {
    let Some(thing) = edge.held.filter(|_| color.a > 0.) else { return };
    let known = world.children(thing).iter().copied().find(|part| world.has::<Cut>(*part));
    let cut = known.unwrap_or_else(|| world.spawn_unnamed());
    if known.is_none() {
        let [hand, end] = edge.line;
        let long = hand.distance_to(end) as f32;
        let back = world.global(thing).affine_inverse();
        let (hand, end) = (back * hand, back * end);
        let rotation = Quat::from_vectors(Vec3::UP, (end - hand).normalized());
        let emitter = Emitter { effect: "cut".into(), scale: long, tint: color, ..Emitter::default() };
        world
            .with(cut, Transform { position: hand.lerp(end, 0.5), rotation, ..Transform::default() })
            .with(cut, emitter);
        // Both are there, and nothing is above itself.
        let _ = world.attach(cut, Some(thing));
    }
    if let Some(emitter) = world.get_mut::<Emitter>(cut) {
        emitter.on = true;
    }
    world.insert(cut, Cut { age: 0 });
}

/// The band ends with the swing. It is gone when nobody sees it any more.
fn fade_cuts(world: &mut World) {
    let mut gone = Vec::new();
    world.each::<(&mut Cut, &mut Emitter)>(|entity, (cut, emitter)| {
        cut.age += 1;
        emitter.on &= cut.age < 2;
        if cut.age > CUT {
            gone.push(entity);
        }
    });
    for cut in gone {
        world.despawn(cut);
    }
}

// --- The opponent

fn think(world: &mut World, tick: Tick, entity: Entity) {
    let Some(mut own) = world.remove::<Rival>(entity) else { return };
    let mut random = own.random.take().unwrap_or_else(|| Random::new(entity.to_bits() ^ tick.0));
    own.decide(world, entity, &mut random);
    own.random = Some(random);
    world.insert(entity, own);
}

impl Rival {
    fn decide(&mut self, world: &mut World, entity: Entity, random: &mut Random) {
        let is_down = |world: &World, who| world.get::<Health>(who).is_none_or(Health::is_down);
        if is_down(world, entity) {
            return stand(world, entity);
        }
        let here = world.global(entity).origin;
        if self.foe.is_none_or(|foe| !world.contains(foe) || is_down(world, foe)) {
            let far = |other: &Entity| world.global(*other).origin.distance_to(here);
            let all = world.all::<Health>().map(|(other, _)| other);
            let foes = all.filter(|other| !is_down(world, *other) && !health::are_friends(world, entity, *other));
            let near = foes.filter(|other| far(other) < f64::from(self.sight));
            self.foe = near.min_by(|one, other| far(one).total_cmp(&far(other)));
            self.rest = self.rest.max(random.whole(20, 50) as u32);
            let part = turner(world, entity);
            if let Some(turns) = world.get_mut::<Turns>(part) {
                turns.at = self.foe.map_or(Toward::Walk, Toward::Entity);
                turns.speed = turns.speed.min(300.);
            }
        }
        let Some(foe) = self.foe else { return stand(world, entity) };
        let to = level(world.global(foe).origin - here);
        let far = to.length();
        let threat = world.get::<Fighter>(foe).is_some_and(|foe| foe.is_striking() && foe.act.foe == Some(entity));
        let others = || world.all::<Rival>().filter(|(_, other)| other.foe == Some(foe)).map(|(other, _)| other);
        let taken = others().any(|other| world.get::<Fighter>(other).is_some_and(Fighter::is_striking));
        let Some(fighter) = world.get::<Fighter>(entity) else { return };
        let (deed, reach) = (fighter.act.deed, f64::from(fighter.reach) + 0.75);
        self.rest = self.rest.saturating_sub(1);
        self.cover = self.cover.saturating_sub(1);
        if threat && !self.seen && random.chance(self.guards.into()) {
            self.cover = random.whole(35, 60) as u32;
        }
        self.seen = threat;

        let mut wish = Wish::Nothing;
        let mut pace = 0.;
        if deed != Deed::Rest {
            // The next of the chain is wanted in time.
            if self.more > 0 && matches!(deed, Deed::Strike) && fighter.act.open && fighter.next == Wish::Nothing {
                self.more -= 1;
                wish = Wish::Strike;
            }
        } else if self.cover > 0 {
            wish = Wish::Block;
        } else if self.rest == 0 && !taken {
            if far > reach {
                pace = self.walk * 1.3;
            } else {
                self.more = random.whole(1, self.strikes.max(1).into()) as u32 - 1;
                wish = if random.chance(0.2) { Wish::Heavy } else { Wish::Strike };
                self.rest = random.whole(self.waits[0].into(), self.waits[1].max(self.waits[0]).into()) as u32;
                self.side = if random.chance(0.5) { 1. } else { -1. };
            }
        } else {
            let off = far - f64::from(self.near);
            pace = if off.abs() < 0.25 { 0. } else { (off as f32 * 1.5).clamp(-0.6, 1.) * self.walk };
        }
        let ahead = to.normalized();
        let around =
            if self.rest > 0 && deed == Deed::Rest && far < f64::from(self.near) * 2. { self.side } else { 0. };
        let walk = ahead * f64::from(pace) + ahead.cross(Vec3::UP) * f64::from(around * self.walk * 0.4);
        if let Some(fighter) = world.get_mut::<Fighter>(entity) {
            fighter.wish = wish;
        }
        if let Some(character) = world.get_mut::<Character>(entity) {
            character.walk = walk;
        }
    }
}

fn stand(world: &mut World, entity: Entity) {
    if let Some(character) = world.get_mut::<Character>(entity) {
        character.walk = Vec3::ZERO;
    }
}

pub fn types(types: &mut Types) {
    types.add::<Fighter>().add::<Blade>().add::<Rival>().add::<Cut>();
}
