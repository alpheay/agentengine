//! Opponents. They see and hear, patrol, hunt, take turns in attacking, keep the distance that suits their weapon,
//! search, flee and give up. All that they do is wish: a [`Fighter`], a [`Gun`] and a [`Walker`] obey them as they obey
//! a player.
use super::fight::{self, Deed, Fighter};
use super::health::{self, Blow, Health, Hit};
use super::moves;
use super::shoot::{Gun, Mode};
use agentengine_game::canvas::Align;
use agentengine_game::nav::WalkerState;
use agentengine_game::physics::{Character, Collider, Filter, Physics, Shape};
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns, fonts};

/// How somebody fights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Style {
    /// What suits it: `fly` for who has no weight, `shoot` for a gun or a bow, `cast` for a staff, else `duel`.
    #[default]
    Auto,
    /// Circles, waits for its turn, steps in, strikes, steps out.
    Duel,
    /// Prowls further away and faster, then rushes in and runs on, as a wolf does. Without `fighter.dodge` it steps back.
    Rush,
    /// Keeps its distance and a free line, and goes aside after a shot.
    Shoot,
    /// The same, behind its friends.
    Cast,
    /// Hovers above the ground, and shoots from there.
    Fly,
    /// Runs in, lights its fuse and bursts.
    Burst,
}

/// Three ready mixtures. Each part can be changed for one enemy: `enemy = { level = "hard", windup = 0.6 }`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Level {
    Easy,
    #[default]
    Normal,
    Hard,
}

/// What a [`Level`] stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traits {
    pub reaction: f32,
    pub skill: f32,
    pub courage: f32,
    pub mistakes: f32,
    pub windup: f32,
}

impl Level {
    pub fn traits(self) -> Traits {
        let [reaction, skill, courage, mistakes, windup] = match self {
            Self::Easy => [0.65, 0.15, 0.3, 0.35, 0.75],
            Self::Normal => [0.4, 0.45, 0.55, 0.15, 0.55],
            Self::Hard => [0.22, 0.85, 0.85, 0.04, 0.42],
        };
        Traits { reaction, skill, courage, mistakes, windup }
    }
}

/// What goes on in the head of an [`Enemy`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mind {
    /// Stands at its post and looks around, or walks along its `patrol`.
    #[default]
    Calm,
    /// Has seen or heard something, and looks there.
    Wonders,
    /// "!" For a moment it does nothing else, so that a player can get ready.
    Notices,
    /// Runs to its foe, or to where it saw it last.
    Hunts,
    /// Near its foe, and sees it.
    Fights,
    /// Looks around where it lost its foe.
    Searches,
    /// Nearly dead, it runs away.
    Flees,
    /// Back to its post.
    Returns,
    Down,
}

/// Makes somebody an opponent: `enemy = {}` beside a `character`, a `health` with a team, and a `fighter` or a `gun` in the
/// hand. It fights whoever walks and is no friend.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Enemy {
    pub style: Style,
    /// `easy`, `normal` or `hard`. `null` is that of the [`Battle`].
    pub level: Option<Level>,
    /// Seconds until it does something about what it sees. This and the next four are `null` for what the level says.
    #[reflect(min = 0)]
    pub reaction: Option<f32>,
    /// From 0 to 1: how often it blocks and dodges, how many strikes follow each other, how well it aims at who runs.
    #[reflect(min = 0, max = 1)]
    pub skill: Option<f32>,
    /// From 0 to 1: how soon it attacks again, how near it waits. With 1 it never flees.
    #[reflect(min = 0, max = 1)]
    pub courage: Option<f32>,
    /// From 0 to 1: how often it strikes too early, and how far its shots go wide.
    #[reflect(min = 0, max = 1)]
    pub mistakes: Option<f32>,
    /// Seconds from the first movement to the blow, so that one can get out of the way. A clip that takes longer is not
    /// made faster.
    #[reflect(min = 0)]
    pub windup: Option<f32>,

    /// How far it sees, in metres. Half as far if somebody crouches. Walls hide.
    #[reflect(min = 0)]
    pub sight: f32,
    /// Between its left and its right border of sight, in degrees.
    #[reflect(min = 0, max = 360)]
    pub angle: f32,
    /// Whoever is so near is felt from behind too, in metres.
    #[reflect(min = 0)]
    pub near: f32,
    /// How well it hears. With 1: steps of who runs from 6 metres, blows from 9 and shots from 24, half as far through
    /// a wall, and nothing of who crouches. 0 is deaf.
    #[reflect(min = 0)]
    pub hears: f32,

    /// The name of somebody whom it is after from the beginning, wherever they are: `hunts = "hero"`, for waves and
    /// arenas. It never gives up then.
    pub hunts: String,
    /// With `hunts`: it cares for nobody else, whoever stands in its way or strikes it.
    #[reflect(added)]
    pub only: bool,

    /// It walks from one of these places of the world to the next, and begins again with the first.
    pub patrol: Vec<Vec3>,
    /// The same with the names of places in the level: with `round = "stop"` it goes to `stop-1`, `stop-2` and so on.
    pub round: String,
    /// Seconds at each of them.
    #[reflect(min = 0)]
    pub pause: f32,
    /// Without a `patrol`: how far it strolls around its post, in metres. 0 stands there.
    #[reflect(min = 0)]
    pub roams: f32,
    /// Further from its post it does not follow, in metres. 0 follows to the end of the world.
    #[reflect(min = 0)]
    pub leash: f32,
    /// Seconds for which it searches before it gives up.
    #[reflect(min = 0)]
    pub forget: f32,
    /// Friends so near learn whom it has noticed, in metres. Half as far through a wall.
    #[reflect(min = 0)]
    pub calls: f32,
    /// With so much of its health left it may run away, from 0 to 1. The less courage, the more often.
    #[reflect(min = 0, max = 1)]
    pub flees: f32,

    /// Metres per second while it is calm or waits for its turn, and while it hunts.
    #[reflect(min = 0)]
    pub walk: f32,
    #[reflect(min = 0)]
    pub run: f32,
    /// The distance at which it waits or shoots, from and to, in metres. `null` is what suits its style.
    pub keep: Option<[f32; 2]>,
    /// How many strikes follow each other at most.
    #[reflect(min = 1)]
    pub chain: u32,
    /// How often it raises its shield against a strike that it sees coming, from 0 to 1. Skill counts too.
    #[reflect(min = 0, max = 1)]
    pub blocks: f32,
    /// How often it jumps back instead.
    #[reflect(min = 0, max = 1)]
    pub dodges: f32,
    /// How often its attack is a heavy one.
    #[reflect(min = 0, max = 1)]
    pub heavy: f32,
    /// After so many blows in a row it can take more without being stopped, and answers.
    #[reflect(min = 1)]
    pub patience: u32,
    /// How high it hovers above its foe, in metres. Only for the style `fly`.
    pub hovers: f32,
    /// What it does when it bursts. Only for the style `burst`.
    pub bomb: Bomb,

    #[reflect(live)]
    pub mind: Mind,
    #[reflect(live)]
    pub now: Now,
}

impl Default for Enemy {
    fn default() -> Self {
        Self {
            style: Style::Auto,
            level: None,
            reaction: None,
            skill: None,
            courage: None,
            mistakes: None,
            windup: None,
            sight: 14.,
            angle: 150.,
            near: 1.8,
            hears: 1.,
            hunts: String::new(),
            only: false,
            patrol: Vec::new(),
            round: String::new(),
            pause: 2.5,
            roams: 0.,
            leash: 30.,
            forget: 9.,
            calls: 9.,
            flees: 0.,
            walk: 1.6,
            run: 4.2,
            keep: None,
            chain: 3,
            blocks: 0.6,
            dodges: 0.35,
            heavy: 0.2,
            patience: 2,
            hovers: 1.3,
            bomb: Bomb::default(),
            mind: Mind::Calm,
            now: Now::default(),
        }
    }
}

impl Enemy {
    /// It knows of its foe and is after it.
    pub fn is_after(&self) -> bool {
        matches!(self.mind, Mind::Notices | Mind::Hunts | Mind::Fights)
    }
    fn traits(&self, battle: &Battle) -> Traits {
        let own = self.level.unwrap_or(battle.level).traits();
        Traits {
            reaction: self.reaction.unwrap_or(own.reaction),
            skill: self.skill.unwrap_or(own.skill),
            courage: self.courage.unwrap_or(own.courage),
            mistakes: self.mistakes.unwrap_or(own.mistakes),
            windup: self.windup.unwrap_or(own.windup),
        }
    }
    fn is_calm(&self) -> bool {
        matches!(self.mind, Mind::Calm | Mind::Wonders | Mind::Returns)
    }
    /// Another thought, from its beginning.
    fn think(&mut self, mind: Mind) {
        if self.mind != mind {
            (self.mind, self.now.ticks, self.now.goes) = (mind, 0, 0);
        }
    }
}

/// What somebody with the style `burst` carries.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Bomb {
    #[reflect(min = 0)]
    pub harm: f32,
    pub kind: String,
    /// How far it reaches, in metres.
    #[reflect(min = 0.1)]
    pub blast: f32,
    /// Seconds from the hiss to the bang.
    #[reflect(min = 0)]
    pub fuse: f32,
    pub push: f32,
}

impl Default for Bomb {
    fn default() -> Self {
        Self { harm: 38., kind: "fire".into(), blast: 2.8, fuse: 0.85, push: 7. }
    }
}

/// How all enemies share a fight: `battle = { attackers = 2 }` on any entity, such as the sky. Without one these numbers
/// count.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Battle {
    pub level: Level,
    /// So many strike at the same foe at the same time, the others wait around it. `null` is 1, 2 or 3 by the level.
    pub attackers: Option<u32>,
    /// The same for those who shoot.
    pub shooters: Option<u32>,
    /// Seconds from the beginning of one attack to that of the next one at the same foe. `null` is 1.2, 0.7 or 0.35.
    #[reflect(min = 0)]
    pub gap: Option<f32>,
    /// Shows "?" and "!" above their heads.
    pub marks: bool,
    /// The sound of "!", of "?" and of a weapon that goes up. Empty is silent.
    pub notice: String,
    pub wonder: String,
    pub warn: String,
    /// With another number everybody decides differently: `battle.seed = start.random.bits()`.
    pub seed: u64,
}

impl Default for Battle {
    fn default() -> Self {
        Self {
            level: Level::Normal,
            attackers: None,
            shooters: None,
            gap: None,
            marks: true,
            notice: "notice".into(),
            wonder: String::new(),
            warn: String::new(),
            seed: 0,
        }
    }
}

/// What an [`Enemy`] keeps in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// Ticks since it began to think what it thinks.
    pub ticks: u32,
    /// How sure it is that somebody is there, from 0 to 1.
    pub alert: f32,
    pub foe: Option<Entity>,
    /// It sees its foe, or has not seen it for so many ticks.
    pub sees: bool,
    pub unseen: u32,
    /// Where it saw or heard somebody last.
    pub spot: Option<Vec3>,
    /// Its post, and where it looks there.
    pub home: Option<Vec3>,
    pub front: Vec3,
    /// The next place of its patrol.
    pub leg: u32,
    /// Ticks until it goes on, or thinks again about where to.
    pub goes: u32,
    /// Ticks until a friend that called it is understood.
    pub called: u32,

    /// Ticks for which it is its turn to attack, since the last turn began, and until it wants one.
    pub turn: u32,
    pub since: u32,
    pub rest: u32,
    /// Strikes that still follow.
    pub more: u32,
    /// Ticks for which it steps out of the fight.
    pub out: u32,
    /// Its blade hurt in the last tick.
    pub open: bool,
    /// Strikes or shoots too early this time.
    pub slips: bool,
    /// Its next attack is a heavy strike.
    pub hard: bool,
    /// Ticks since its weapon began to go up.
    pub wound: u32,
    /// Where it struck or shot from there on: it does not turn any more.
    pub locked: bool,

    /// It has thought about the strike of its foe, and in how many ticks it does something about it.
    pub thought: bool,
    pub reacts: u32,
    /// Ticks for which it holds up its shield.
    pub guard: u32,
    /// `health.lost` in the last tick, and blows in a row.
    pub lost: f32,
    pub blows: f32,
    /// Ticks for which nothing stops it, and what its `poise` was before.
    pub tough: u32,
    pub poise: Option<f32>,
    /// It has made up its mind about running away.
    pub dared: bool,

    /// Ticks for which something else moves it. See [`hold`].
    pub held: u32,

    /// Which way around its foe it goes: 1 or -1.
    pub side: f32,
    /// Where it aims, and how far beside. Shortly before it shoots its aim is `fixed`.
    pub aim: Vec3,
    pub fixed: bool,
    pub wide: Vec3,
    /// Where somebody goes who flies.
    pub goal: Option<Vec3>,
    pub pace: f32,
    /// A place to which it could not get any nearer. It counts as reached until it goes on.
    #[reflect(added)]
    pub ends: Option<Vec3>,
    /// Ticks since the fuse was lit.
    pub fuse: u32,
    /// Ticks for which "!" or "?" is seen, and which.
    pub mark: u32,
    pub sure: bool,
    /// Where it was a second ago, and for how many seconds it has not come from there although it wanted to.
    pub was: Vec3,
    pub stuck: u32,
    /// Shots in a row that did not hurt its foe, and what that one had lost before.
    #[reflect(added)]
    pub vain: u32,
    #[reflect(added)]
    pub cost: f32,
    pub random: Option<Random>,
}

/// Something that enemies hear and that no `character`, `fighter` or `gun` makes: a stone that was thrown, a door. It is
/// gone after a tick. [`noise`] makes one.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Noise {
    pub at: Vec3,
    pub radius: f32,
}

/// What an enemy has just done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum What {
    /// "?"
    Wonders,
    /// "!"
    Notices,
    /// It has told its friends.
    Calls,
    /// Its weapon goes up, or it begins to aim.
    Winds,
    /// It aims at a place now and not at its foe any more, and shoots in a moment.
    Aims,
    /// It has lost its foe, and searches.
    Loses,
    GivesUp,
    Flees,
    /// Its fuse burns.
    Hisses,
    Bursts,
}

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Event {
    pub who: Entity,
    pub what: What,
    pub at: Vec3,
}

/// What came of one [`step`].
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Told {
    pub events: Vec<Event>,
    /// Of those who burst. Give them to `hit::show` with those of `fight` and `shoot`.
    pub hits: Vec<Hit>,
}

impl Told {
    /// Whether this has happened to anybody.
    pub fn has(&self, what: What) -> bool {
        self.events.iter().any(|event| event.what == what)
    }
}

/// Let everybody within so many metres hear something: a stone that was thrown, a vase that broke.
pub fn noise(world: &mut World, at: Vec3, radius: f32) {
    let entity = world.spawn_unnamed();
    world.insert(entity, Noise { at, radius });
}

/// Let it know at once who its foe is and where, as at the beginning of a wave.
pub fn hunt(world: &mut World, who: Entity, foe: Entity) {
    let at = feet(world, foe);
    if let Some(own) = world.get_mut::<Enemy>(who) {
        (own.now.foe, own.now.spot, own.now.alert, own.now.unseen) = (Some(foe), Some(at), 1., 0);
        own.think(Mind::Hunts);
    }
}

/// For so many ticks it does nothing by itself, while your game or a `boss` moves it. It goes on seeing and hearing.
pub fn hold(world: &mut World, who: Entity, ticks: u32) {
    if let Some(own) = world.get_mut::<Enemy>(who) {
        own.now.held = own.now.held.max(ticks);
    }
}

/// How much of a fight goes on, from 0 for nobody to 1, for the music: `step.heat(enemy::heat(&self.world))`.
pub fn heat(world: &World) -> f32 {
    let heat = |own: &Enemy| match own.mind {
        Mind::Fights => 0.4,
        Mind::Notices | Mind::Hunts => 0.3,
        Mind::Searches => 0.15,
        _ => 0.,
    };
    world.all::<Enemy>().map(|(_, own)| heat(own)).sum::<f32>().min(1.)
}

/// Somebody whom an enemy can be after or a friend of, as it is in this tick.
struct One {
    who: Entity,
    team: String,
    feet: Vec3,
    chest: Vec3,
    front: Vec3,
    velocity: Vec3,
    crouches: bool,
    /// Raises its weapon against this one or somebody before it.
    strikes: Option<Option<Entity>>,
    reach: f64,
    /// Whom it fights, if it is an enemy.
    fights: Option<Entity>,
}

struct Heard {
    at: Vec3,
    radius: f64,
    by: Option<usize>,
    /// Only in this tick.
    sudden: bool,
}

/// Once in each `step`, before `step.navigate`. It writes what they want: `fighter.wish`, `gun.wish`, and the goals of
/// their walkers.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Told {
    let mut told = Told::default();
    if step.is_frozen(world) || world.first::<Enemy>().is_none() {
        return told;
    }
    let battle = world.first::<Battle>().map(|(_, own)| own.clone()).unwrap_or_default();
    let folk = folk(world);
    let heard = listen(world, &folk);
    give_turns(world, &battle, &folk);
    for entity in world.having::<&Enemy>() {
        let Some(mut own) = world.remove::<Enemy>(entity) else { continue };
        let traits = own.traits(&battle);
        let mut head = Head {
            world,
            step,
            physics,
            entity,
            traits,
            seed: battle.seed,
            folk: &folk,
            heard: &heard,
            told: &mut told,
        };
        head.live(&mut own);
        world.insert(entity, own);
    }
    pass_on(world, physics, &told);
    told
}

fn folk(world: &World) -> Vec<One> {
    let mut all = Vec::new();
    for (who, health) in world.all::<Health>() {
        let Some(character) = world.get::<Character>(who).filter(|_| !health.is_down()) else { continue };
        let fighter = world.get::<Fighter>(who);
        let raises = fighter.filter(|own| own.is_striking() && !own.act.open);
        let fights = world.get::<Enemy>(who).filter(|own| own.mind == Mind::Fights);
        all.push(One {
            who,
            team: health.team.clone(),
            feet: feet(world, who),
            chest: health::middle(world, who),
            front: fight::front(world, who),
            velocity: character.velocity,
            crouches: character.crouch.is_some(),
            strikes: raises.map(|own| own.act.foe),
            reach: fighter.map_or(0., |own| f64::from(own.reach)),
            fights: fights.and_then(|own| own.now.foe),
        });
    }
    all
}

/// The noises of this tick.
fn listen(world: &mut World, folk: &[One]) -> Vec<Heard> {
    let mut all = Vec::new();
    for entity in world.having::<&Noise>() {
        if let Some(noise) = world.get::<Noise>(entity) {
            all.push(Heard { at: noise.at, radius: noise.radius.into(), by: None, sudden: true });
        }
        world.despawn(entity);
    }
    for (by, one) in folk.iter().enumerate() {
        let speed = level(one.velocity).length();
        let steps = match () {
            () if one.crouches || speed < 2.2 => 0.,
            () if speed > 5. => 9.,
            () => 6.,
        };
        if steps > 0. {
            all.push(Heard { at: one.feet, radius: steps, by: Some(by), sudden: false });
        }
        if world
            .get::<Fighter>(one.who)
            .is_some_and(|own| own.is_striking() && own.act.open && own.act.struck.is_empty())
        {
            all.push(Heard { at: one.feet, radius: 9., by: Some(by), sudden: true });
        }
    }
    for (gun, own) in world.all::<Gun>() {
        if own.now.calm == 0 && own.now.ready && !own.sound.is_empty() {
            let by = health::owner(world, gun).and_then(|by| folk.iter().position(|one| one.who == by));
            let quiet = matches!(own.mode, Mode::Drawn(_));
            let radius = if quiet { 8. } else { 24. };
            all.push(Heard { at: world.global(gun).origin, radius, by, sudden: true });
        }
    }
    all
}

/// Who may attack now. Not more than a few at the same foe, and not all in the same moment: those who wait longest, are
/// near, and are seen by it.
fn give_turns(world: &mut World, battle: &Battle, folk: &[One]) {
    struct Claim {
        foe: Entity,
        who: Entity,
        shoots: bool,
        has: bool,
        since: u32,
        value: f64,
    }
    let mut claims: Vec<Claim> = Vec::new();
    for (who, own) in world.all::<Enemy>() {
        let (Some(foe), Mind::Fights) = (own.now.foe, own.mind) else { continue };
        let Some(one) = folk.iter().find(|one| one.who == foe) else { continue };
        let Some(me) = folk.iter().find(|one| one.who == who) else { continue };
        let style = style(world, who, own);
        let shoots = matches!(style, Style::Shoot | Style::Cast | Style::Fly);
        let has = own.now.turn > 0;
        let far = level(me.feet - one.feet).length();
        let wants = own.now.rest == 0 && own.now.guard == 0 && own.now.out == 0 && own.now.sees;
        if style == Style::Burst || !has && !(wants && (shoots || far < 8.)) {
            continue;
        }
        let seen = one.front.dot(level(me.feet - one.feet).normalized());
        // Nobody only stands there while a foe is right before it.
        let pressed = if !shoots && far < 1.7 { 4. } else { 0. };
        let value = f64::from(own.now.since.min(900)) / 150. - far * 0.4 + seen + pressed;
        claims.push(Claim { foe, who, shoots, has, since: own.now.since, value });
    }
    let level = battle.level as usize;
    let gap = battle.gap.unwrap_or([1.2, 0.7, 0.35][level]);
    let most = [battle.attackers.unwrap_or([1, 2, 3][level]), battle.shooters.unwrap_or([1, 2, 3][level])];
    let mut given: Vec<(Entity, bool)> = Vec::new();
    for claim in &claims {
        let key = (claim.foe, claim.shoots);
        if claim.has || given.contains(&key) {
            continue;
        }
        let same = || claims.iter().filter(|other| (other.foe, other.shoots) == key);
        let busy = same().filter(|other| other.has).count() as u32;
        let early = same().any(|other| other.has && (other.since as f32) < gap * 60.);
        if busy >= most[usize::from(claim.shoots)] || early {
            continue;
        }
        given.push(key);
        let best = same().filter(|other| !other.has).max_by(|one, other| one.value.total_cmp(&other.value));
        let Some(own) = best.and_then(|best| world.get_mut::<Enemy>(best.who)) else { continue };
        (own.now.turn, own.now.since, own.now.goes) = (240, 0, 0);
    }
}

/// Friends who are calm hear a call. They need a moment to understand it.
fn pass_on(world: &mut World, physics: &Physics, told: &Told) {
    for call in told.events.iter().filter(|event| event.what == What::Calls) {
        let Some(own) = world.get::<Enemy>(call.who) else { continue };
        let (foe, spot, far) = (own.now.foe, own.now.spot, f64::from(own.calls));
        let friends: Vec<(Entity, u32)> = world
            .all::<Enemy>()
            .filter(|(who, own)| {
                *who != call.who && own.is_calm() && own.now.called == 0 && are_friends(world, *who, call.who)
            })
            .filter_map(|(who, _)| {
                let to = health::middle(world, who);
                let is_far = to.distance_to(call.at);
                let heard = is_far < far * 0.5 || is_far < far && is_clear(physics, call.at, to, &[]);
                heard.then_some((who, 14 + (is_far * 5.) as u32))
            })
            .collect();
        for (who, ticks) in friends {
            if let Some(own) = world.get_mut::<Enemy>(who) {
                (own.now.called, own.now.foe, own.now.spot) = (ticks, foe, spot);
            }
        }
    }
}

/// Enemies without a team belong together too.
fn are_friends(world: &World, one: Entity, other: Entity) -> bool {
    let team = |entity| world.get::<Health>(entity).map_or("", |own| &own.team);
    team(one) == team(other)
}

fn level(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0., way.z)
}

fn turned(way: Vec3, degrees: f64) -> Vec3 {
    Quat::from_axis_angle(Vec3::UP, degrees.to_radians()) * way
}

/// The place on the ground below somebody.
fn feet(world: &World, who: Entity) -> Vec3 {
    let at = world.global(who).origin;
    let Some(collider) = world.get::<Collider>(who) else { return at };
    let half = match &collider.shape {
        Shape::Box { size } => size.y / 2.,
        Shape::Ball { radius } => *radius,
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } => height / 2.,
        _ => return at,
    };
    at + Vec3::UP * f64::from(collider.offset.y - half)
}

/// Whether nothing that stands still is between two places, except for these.
fn is_clear(physics: &Physics, from: Vec3, to: Vec3, except: &[Entity]) -> bool {
    let way = to - from;
    let filter = except.iter().fold(Filter::all().still(), |filter, one| filter.without(*one));
    physics.ray(from, way, way.length() as f32, &filter).is_none()
}

/// The gun that somebody holds or is.
fn gun(world: &World, who: Entity) -> Option<Entity> {
    if world.has::<Gun>(who) {
        return Some(who);
    }
    world.children(who).iter().find_map(|part| gun(world, *part))
}

/// What `auto` means for this one.
fn style(world: &World, who: Entity, own: &Enemy) -> Style {
    if own.style != Style::Auto {
        return own.style;
    }
    let gun = gun(world, who).and_then(|gun| world.get::<Gun>(gun));
    match gun {
        _ if world.get::<Character>(who).is_some_and(|own| own.gravity_scale == 0.) => Style::Fly,
        Some(gun) if gun.graph == "caster" => Style::Cast,
        Some(_) => Style::Shoot,
        None => Style::Duel,
    }
}

/// Let it look somewhere: where it walks, at somebody or at a place.
fn look(world: &mut World, who: Entity, at: Toward) {
    let part = std::iter::once(who).chain(world.children(who).iter().copied()).find(|part| world.has::<Turns>(*part));
    if let Some(turns) = part.and_then(|part| world.get_mut::<Turns>(part)).filter(|turns| turns.at != at) {
        turns.at = at;
    }
}

/// One enemy, for one tick.
struct Head<'a, 'b, C> {
    world: &'a mut World,
    step: &'a mut Step<'b, C>,
    physics: &'a Physics,
    entity: Entity,
    traits: Traits,
    seed: u64,
    folk: &'a [One],
    heard: &'a [Heard],
    told: &'a mut Told,
}

impl<C> Head<'_, '_, C> {
    fn live(&mut self, own: &mut Enemy) {
        let Some(health) = self.world.get::<Health>(self.entity) else { return };
        let (down, lost, share) = (health.is_down(), health.lost, health.share());
        if down {
            return self.fall(own);
        }
        if own.now.random.is_none() || own.mind == Mind::Down {
            self.wake(own);
        }
        let now = &mut own.now;
        now.ticks += 1;
        now.since = now.since.saturating_add(1);
        for ticks in [&mut now.goes, &mut now.turn, &mut now.rest, &mut now.out, &mut now.mark] {
            *ticks = ticks.saturating_sub(1);
        }
        let hurt = lost > now.lost + 0.01;
        now.lost = lost;
        if hurt && own.mind == Mind::Fights && own.now.tough == 0 && own.now.wound == 0 {
            // Away before the next one comes, if it is quick enough for that.
            let quick = own.dodges.max(own.blocks) * self.traits.skill;
            if let (Some(foe), true) = (self.foe(own), Self::dice(own, 0., 1.) < quick) {
                self.save(own, foe);
            }
        }
        if hurt {
            self.take_note(own, share);
        }
        self.sense(own);
        self.stay_tough(own);
        if own.now.held > 0 {
            own.now.held -= 1;
            (own.now.turn, own.now.out, own.now.guard, own.now.more) = (0, 0, 0, 0);
            own.now.rest = own.now.rest.max(20);
            return self.stand(own);
        }
        match own.mind {
            Mind::Calm => self.be_calm(own),
            Mind::Wonders => self.wonder(own),
            Mind::Notices => self.notice(own),
            Mind::Hunts => self.hunt(own),
            Mind::Fights => self.fight(own),
            Mind::Searches => self.search(own),
            Mind::Flees => self.flee(own),
            Mind::Returns => self.go_home(own),
            Mind::Down => {}
        }
        self.wind(own);
        self.move_on(own);
    }

    fn tell(&mut self, what: What) {
        self.told.events.push(Event { who: self.entity, what, at: health::middle(self.world, self.entity) });
    }

    /// From `low` to `high`.
    fn dice(own: &mut Enemy, low: f32, high: f32) -> f32 {
        let random = own.now.random.get_or_insert_with(|| Random::new(1));
        random.range(low.into(), high.into()) as f32
    }

    fn me(&self) -> Vec3 {
        feet(self.world, self.entity)
    }
    /// Whether it is so near to a place, or as near as it gets: one in a wall or behind a fence has no way to it.
    fn is_there(&self, own: &mut Enemy, goal: Vec3, near: f64) -> bool {
        let ends = |own: &Walker| own.has_arrived() && own.goal == Some(goal.into());
        if self.world.get::<Walker>(self.entity).is_some_and(ends) {
            own.now.ends = Some(goal);
        }
        own.now.ends == Some(goal) || level(goal - self.me()).length() < near
    }
    fn foe(&self, own: &Enemy) -> Option<usize> {
        self.folk.iter().position(|one| Some(one.who) == own.now.foe)
    }

    /// Its post is where it was put, and it needs somebody to lead it around walls.
    fn wake(&mut self, own: &mut Enemy) {
        let front = fight::front(self.world, self.entity);
        let mut random = Random::new(self.seed ^ (self.entity.index() as u64) << 32 ^ self.step.tick.0);
        let side = if random.chance(0.5) { 1. } else { -1. };
        let rest = random.whole(10, 60) as u32;
        let old = std::mem::take(&mut own.now);
        own.now = Now { home: Some(self.me()), front, side, rest, random: Some(random), since: 600, ..Now::default() };
        // Whoever was told of a foe before the first tick still knows.
        if own.mind == Mind::Down {
            own.mind = Mind::Calm;
        } else {
            (own.now.foe, own.now.spot, own.now.alert) = (old.foe, old.spot, old.alert);
        }
        own.now.lost = self.world.get::<Health>(self.entity).map_or(0., |own| own.lost);
        if !own.round.is_empty() {
            let place = |at: u32| self.world.find(&format!("{}-{at}", own.round));
            let places: Vec<Vec3> = (1..).map_while(place).map(|place| self.world.global(place).origin).collect();
            if places.is_empty() {
                let who = self.world.name(self.entity).unwrap_or("an enemy");
                self.step.log(format!("{who}: `enemy.round` is \"{0}\", but nothing is called `{0}-1`", own.round));
            } else {
                own.patrol = places;
            }
        }
        if style(self.world, self.entity, own) == Style::Fly {
            self.world.remove::<Walker>(self.entity);
        } else if !self.world.has::<Walker>(self.entity) {
            let radius = match self.world.get::<Collider>(self.entity).map(|own| &own.shape) {
                Some(Shape::Capsule { radius, .. } | Shape::Cylinder { radius, .. } | Shape::Ball { radius }) => {
                    *radius
                }
                _ => 0.35,
            };
            let walker = Walker {
                moves: false,
                approach: true,
                radius: (radius + 0.05).min(0.4),
                reach: 0.25,
                ..Walker::default()
            };
            self.world.insert(self.entity, walker);
        }
    }

    /// It is down, and wants nothing any more.
    fn fall(&mut self, own: &mut Enemy) {
        if own.mind == Mind::Down {
            return;
        }
        own.think(Mind::Down);
        (own.now.turn, own.now.mark, own.now.fuse) = (0, 0, 0);
        self.world.remove::<Walker>(self.entity);
        self.soften(own);
        self.set_speed(1.);
        if let Some(character) = self.world.get_mut::<Character>(self.entity) {
            character.walk = Vec3::ZERO;
            // What flew comes down.
            if character.gravity_scale == 0. {
                character.gravity_scale = 1.;
            }
        }
        look(self.world, self.entity, Toward::Walk);
    }

    // --- What it notices

    /// It was hurt: by whom, and does it run away?
    fn take_note(&mut self, own: &mut Enemy, share: f32) {
        own.now.blows += 1.;
        if own.is_calm() || own.mind == Mind::Searches || self.foe(own).is_none() {
            let here = self.me();
            let who = |one: &&One| self.wants(own, one);
            let did = |one: &&One| {
                let gun = gun(self.world, one.who).and_then(|gun| self.world.get::<Gun>(gun));
                let blade = self.world.get::<Fighter>(one.who);
                gun.is_some_and(|gun| gun.now.struck <= 1)
                    || blade.is_some_and(|own| own.act.struck.contains(&self.entity))
            };
            let near = |one: &&One, other: &&One| one.feet.distance_to(here).total_cmp(&other.feet.distance_to(here));
            let by = self.folk.iter().filter(who).filter(did).min_by(near);
            let by =
                by.or_else(|| self.folk.iter().filter(who).filter(|one| one.feet.distance_to(here) < 30.).min_by(near));
            if let Some(by) = by {
                (own.now.foe, own.now.spot, own.now.alert, own.now.unseen) = (Some(by.who), Some(by.feet), 1., 0);
                if own.is_calm() || own.mind == Mind::Searches {
                    self.become_aware(own);
                }
            }
        }
        if share < own.flees && !own.now.dared && !matches!(own.mind, Mind::Flees) {
            own.now.dared = true;
            if Self::dice(own, 0., 1.) > self.traits.courage {
                own.think(Mind::Flees);
                own.now.turn = 0;
                self.tell(What::Flees);
            }
        }
    }

    fn is_foe(&self, one: &One) -> bool {
        let team = self.world.get::<Health>(self.entity).map_or("", |own| &own.team);
        one.who != self.entity && one.team != team
    }

    /// Whether it does something about this one.
    fn wants(&self, own: &Enemy, one: &One) -> bool {
        self.is_foe(one) && (!own.only || own.hunts.is_empty() || self.world.find(&own.hunts) == Some(one.who))
    }

    fn become_aware(&mut self, own: &mut Enemy) {
        own.think(Mind::Notices);
        (own.now.mark, own.now.sure, own.now.called) = (55, true, 0);
        self.tell(What::Notices);
    }

    /// Eyes and ears, a few times in a second.
    fn sense(&mut self, own: &mut Enemy) {
        const EVERY: u32 = 4;
        let turn = (self.step.tick.0 as u32).wrapping_add(self.entity.index() as u32).is_multiple_of(EVERY);
        if own.now.called > 0 {
            own.now.called -= 1;
            if own.now.called == 0 && own.is_calm() {
                own.now.alert = 1.;
                self.become_aware(own);
            }
        }
        self.hear(own, turn);
        if !turn {
            return;
        }
        if !own.hunts.is_empty()
            && let Some(one) = self.world.find(&own.hunts).and_then(|who| self.folk.iter().find(|one| one.who == who))
        {
            // It knows, and needs no surprise.
            (own.now.spot, own.now.alert) = (Some(one.feet), 1.);
            if own.now.foe.is_none() || own.is_calm() || own.mind == Mind::Searches {
                own.now.foe = Some(one.who);
                own.think(Mind::Hunts);
            }
        }
        let alarmed = !own.is_calm();
        let eye = health::middle(self.world, self.entity) + Vec3::UP * 0.45;
        let front = fight::front(self.world, self.entity);
        let mut all: Vec<(f64, bool, &One)> = Vec::new();
        for one in self.folk.iter().filter(|one| self.wants(own, one)) {
            let to = one.chest - eye;
            let far = to.length();
            let is_its = own.now.foe == Some(one.who);
            let hidden = if one.crouches && !alarmed { 0.5 } else { 1. };
            let feels = far < f64::from(own.near) * hidden + 0.3;
            let sight = f64::from(own.sight) * hidden * if alarmed { 1.5 } else { 1. };
            let angle = front.angle_to(level(to)).to_degrees();
            if feels || far < sight && (angle < f64::from(own.angle) * 0.5 || alarmed && is_its) {
                // Whom it has it keeps, unless somebody else is much nearer.
                all.push((far * if is_its { 0.6 } else { 1. }, feels, one));
            }
        }
        all.sort_by(|one, other| one.0.total_cmp(&other.0));
        let seen =
            all.into_iter().take(3).find(|(_, _, one)| is_clear(self.physics, eye, one.chest, &[one.who, self.entity]));
        let seconds = EVERY as f32 / 60.;
        let Some((far, feels, one)) = seen else {
            own.now.sees = false;
            own.now.unseen = own.now.unseen.saturating_add(EVERY);
            if own.is_calm() {
                own.now.alert = (own.now.alert - seconds / 3.).max(0.);
            } else if own.now.unseen < 40
                && let Some(foe) = self.foe(own)
            {
                // For a moment it knows where somebody went who ran behind a corner.
                own.now.spot = Some(self.folk[foe].feet);
            }
            return;
        };
        (own.now.sees, own.now.unseen) = (true, 0);
        (own.now.foe, own.now.spot) = (Some(one.who), Some(one.feet));
        let share = (far as f32 / own.sight.max(0.1)).min(1.);
        let needs = self.traits.reaction * if feels { 0.3 } else { 0.5 + 2. * share };
        own.now.alert = (own.now.alert + seconds / needs.max(0.02)).min(1.);
        if own.now.alert >= 1. && (own.is_calm() || own.mind == Mind::Searches) && own.now.called == 0 {
            self.become_aware(own);
        }
    }

    fn hear(&mut self, own: &mut Enemy, turn: bool) {
        if own.hears <= 0.
            || own.now.sees
            || !matches!(own.mind, Mind::Calm | Mind::Wonders | Mind::Searches | Mind::Hunts)
        {
            return;
        }
        let ear = health::middle(self.world, self.entity);
        for noise in self.heard.iter().filter(|noise| noise.sudden || turn) {
            if noise.by.is_some_and(|by| !self.wants(own, &self.folk[by])) {
                continue;
            }
            let (far, radius) = (noise.at.distance_to(ear), noise.radius * f64::from(own.hears));
            if far > radius
                || far > radius * 0.5 && !is_clear(self.physics, ear, noise.at + Vec3::UP * 0.5, &[self.entity])
            {
                continue;
            }
            own.now.spot = Some(noise.at);
            if own.mind == Mind::Hunts {
                continue;
            }
            // A noise alone makes nobody sure.
            own.now.alert = own.now.alert.max(0.45 + 0.35 * (1. - (far / radius) as f32));
            if own.mind == Mind::Searches {
                own.now.goes = 0;
            }
        }
    }

    // --- When nobody is there

    fn be_calm(&mut self, own: &mut Enemy) {
        if own.now.alert > 0.3 {
            own.think(Mind::Wonders);
            (own.now.mark, own.now.sure) = (70, false);
            self.tell(What::Wonders);
            return;
        }
        let here = self.me();
        let home = own.now.home.unwrap_or(here);
        let goal = match own.patrol.get(own.now.leg as usize % own.patrol.len().max(1)) {
            Some(point) => Some(*point),
            None if own.roams > 0. => own.now.goal,
            None => (level(here - home).length() > 0.7).then_some(home),
        };
        let Some(goal) = goal.filter(|goal| !self.is_there(own, *goal, 0.5) && own.now.stuck < 3) else {
            // It has come there, and stands for a while.
            self.stand(own);
            own.now.stuck = 0;
            if own.now.goes == 0 {
                self.look_around(own);
                if own.now.ticks > (own.pause * 60.) as u32 {
                    own.now.ticks = 0;
                    own.now.leg = (own.now.leg + 1) % own.patrol.len().max(1) as u32;
                    if own.roams > 0. {
                        let way = turned(Vec3::FORWARD, Self::dice(own, 0., 360.).into());
                        let far = Self::dice(own, 0.3, 1.) * own.roams;
                        own.now.goal = Some(home + way * f64::from(far));
                    }
                }
            }
            return;
        };
        own.now.ticks = 0;
        look(self.world, self.entity, Toward::Walk);
        self.go(own, goal, own.walk);
    }

    /// To one side and the other of where it looked first.
    fn look_around(&mut self, own: &mut Enemy) {
        own.now.goes = Self::dice(own, 60., 160.) as u32;
        let front = if own.patrol.is_empty() { own.now.front } else { fight::front(self.world, self.entity) };
        let way = turned(front, Self::dice(own, -55., 55.).into());
        let from = health::middle(self.world, self.entity);
        look(self.world, self.entity, Toward::Point(from + way * 6.));
        if own.now.goes > 130 && !moves::is_busy(self.world, self.entity) {
            moves::play(self.world, self.step, self.entity, &["look"], 0.2);
        }
    }

    /// It looks there for a moment, and then goes to see what it was.
    fn wonder(&mut self, own: &mut Enemy) {
        let Some(spot) = own.now.spot.filter(|_| own.now.alert > 0.02) else {
            own.think(Mind::Returns);
            return;
        };
        if own.now.ticks < 50 {
            self.stand(own);
            look(self.world, self.entity, Toward::Point(spot + Vec3::UP));
        } else {
            own.think(Mind::Searches);
        }
    }

    fn notice(&mut self, own: &mut Enemy) {
        self.stand(own);
        let Some(foe) = self.foe(own) else { return own.think(Mind::Searches) };
        look(self.world, self.entity, Toward::Entity(self.folk[foe].who));
        if own.now.ticks == 2 {
            let far = level(self.folk[foe].feet - self.me()).length();
            if far > 5. && Self::dice(own, 0., 1.) < 0.4 {
                moves::play(self.world, self.step, self.entity, &["howl", "taunt"], 0.12);
            }
        }
        if own.now.ticks == 18 && own.calls > 0. {
            self.tell(What::Calls);
        }
        if own.now.ticks <= 24 + (self.traits.reaction * 40.) as u32 {
            return;
        }
        // It howls to the end, unless its foe comes near.
        for name in ["howl", "taunt"] {
            if !moves::shows(self.world, self.entity, name) {
                continue;
            }
            if level(self.folk[foe].feet - self.me()).length() > 5. && own.now.ticks < 200 {
                return;
            }
            moves::stop(self.world, self.entity, name, 0.15);
        }
        own.think(Mind::Hunts);
    }

    // --- After somebody

    fn is_leashed(&self, own: &Enemy) -> bool {
        let home = own.now.home.unwrap_or_default();
        own.leash > 0. && own.hunts.is_empty() && level(self.me() - home).length() > f64::from(own.leash)
    }

    fn give_up(&mut self, own: &mut Enemy) {
        own.think(Mind::Returns);
        (own.now.foe, own.now.spot, own.now.alert, own.now.turn, own.now.dared) = (None, None, 0., 0, false);
        self.tell(What::GivesUp);
    }

    fn hunt(&mut self, own: &mut Enemy) {
        let Some(foe) = self.foe(own) else { return self.give_up(own) };
        if self.is_leashed(own) {
            return self.give_up(own);
        }
        let here = self.me();
        let one = &self.folk[foe];
        let far = level(one.feet - here).length();
        let kind = style(self.world, self.entity, own);
        if own.now.sees && far < f64::from(band(own, kind)[1]) + 1.5 {
            own.think(Mind::Fights);
            return self.fight(own);
        }
        let spot = if own.now.sees { one.feet } else { own.now.spot.unwrap_or(one.feet) };
        look(self.world, self.entity, if own.now.sees && far < 9. { Toward::Entity(one.who) } else { Toward::Walk });
        if own.now.goes == 0 {
            own.now.goes = 8;
            let run = own.run * if own.now.sees { 1. } else { 0.85 };
            self.go(own, spot, run);
        }
        let there = level(spot - here).length() < 1.2 && own.hunts.is_empty();
        if !own.now.sees && (there || own.now.stuck >= 2 && own.hunts.is_empty()) && own.now.unseen > 30 {
            own.think(Mind::Searches);
            (own.now.mark, own.now.sure) = (60, false);
            self.tell(What::Loses);
        }
    }

    /// From one corner near the last place to the next.
    fn search(&mut self, own: &mut Enemy) {
        if own.now.ticks > (own.forget * 60.) as u32 || self.is_leashed(own) {
            return self.give_up(own);
        }
        if own.now.goes > 0 {
            return;
        }
        let here = self.me();
        let spot = own.now.spot.unwrap_or(here);
        let first = own.now.ticks < 4 || own.now.goal.is_none();
        let goal = if first { spot } else { own.now.goal.unwrap_or(spot) };
        if self.is_there(own, goal, 0.9) || own.now.stuck > 0 {
            own.now.stuck = 0;
            let way = turned(fight::front(self.world, self.entity), Self::dice(own, -130., 130.).into());
            let far = f64::from(Self::dice(own, 2., 5.));
            let from = health::middle(self.world, self.entity);
            let wall = self.physics.ray(from, way, far as f32, &Filter::all().still().without(self.entity));
            let far = wall.map_or(far, |wall| f64::from(wall.distance) - 0.7).max(0.);
            own.now.goal = Some(here + way * far);
            own.now.goes = Self::dice(own, 25., 60.) as u32;
            self.stand(own);
            return look(self.world, self.entity, Toward::Point(from + way * 5.));
        }
        own.now.goal = Some(goal);
        own.now.goes = 12;
        look(self.world, self.entity, Toward::Walk);
        self.go(own, goal, own.walk * 1.4);
    }

    fn go_home(&mut self, own: &mut Enemy) {
        own.now.goal = None;
        let here = self.me();
        let home = own.now.home.unwrap_or(here);
        let goal = own.patrol.get(own.now.leg as usize % own.patrol.len().max(1)).copied().unwrap_or(home);
        if self.is_there(own, goal, 0.8) || own.now.stuck > 8 {
            if own.now.stuck > 8 {
                own.now.home = Some(here);
            }
            own.now.stuck = 0;
            return own.think(Mind::Calm);
        }
        if own.now.alert > 0.3 && own.now.ticks > 90 {
            return own.think(Mind::Wonders);
        }
        look(self.world, self.entity, Toward::Walk);
        self.go(own, goal, own.walk * 1.2);
    }

    /// Away from its foe, to where there is most room.
    fn flee(&mut self, own: &mut Enemy) {
        let Some(foe) = self.foe(own) else { return own.think(Mind::Returns) };
        let (here, one) = (self.me(), &self.folk[foe]);
        let away = level(here - one.feet);
        let far = away.length();
        // Whoever cannot get away fights.
        if far < 2.2 && own.now.stuck > 0 && own.now.ticks > 60 {
            return own.think(Mind::Fights);
        }
        if own.now.ticks > 480 && !own.now.sees || own.now.ticks > 900 {
            return own.think(if own.now.sees { Mind::Hunts } else { Mind::Returns });
        }
        look(self.world, self.entity, Toward::Walk);
        if own.now.goes > 0 {
            return;
        }
        own.now.goes = 25;
        let from = health::middle(self.world, self.entity);
        let mut best = (f64::MIN, here);
        for angle in [0., 40., -40., 80., -80., 125., -125.] {
            let way = turned(away.normalized(), angle);
            let wall = self.physics.ray(from, way, 9., &Filter::all().still().without(self.entity));
            let free = wall.map_or(9., |wall| f64::from(wall.distance) - 0.6);
            let value = free - f64::abs(angle) / 30.;
            if value > best.0 {
                best = (value, here + way * free.max(0.));
            }
        }
        self.go(own, best.1, own.run * 1.05);
        own.now.goal = Some(best.1);
    }

    // --- The fight

    fn fight(&mut self, own: &mut Enemy) {
        let Some(foe) = self.foe(own) else {
            // It has won.
            own.now.turn = 0;
            if own.now.foe.take().is_some() {
                moves::play(self.world, self.step, self.entity, &["cheer", "taunt"], 0.2);
                self.stand(own);
                own.now.ticks = 0;
            }
            if own.now.ticks > 90 {
                self.give_up(own);
            }
            return;
        };
        let kind = style(self.world, self.entity, own);
        let far = level(self.folk[foe].feet - self.me()).length();
        let [_, most] = band(own, kind);
        let strikes = self.world.get::<Fighter>(self.entity).is_some_and(Fighter::is_striking);
        if !strikes && own.now.wound == 0 && own.now.fuse == 0 && (own.now.unseen > 40 || far > f64::from(most) + 4.) {
            own.now.turn = 0;
            return own.think(Mind::Hunts);
        }
        if !own.now.locked {
            let waits = matches!(kind, Style::Duel | Style::Rush) && own.now.turn + own.now.guard == 0 && !strikes;
            let aside = waits && self.goes_aside(level(self.folk[foe].feet - self.me()));
            look(self.world, self.entity, if aside { Toward::Walk } else { Toward::Entity(self.folk[foe].who) });
        }
        match kind {
            Style::Shoot | Style::Cast | Style::Fly => self.keep_away(own, foe, kind),
            Style::Burst => self.run_in(own, foe),
            _ => self.duel(own, foe, kind),
        }
    }

    /// Whoever has no clips for steps to the side, such as a wolf, looks where it goes while it circles.
    fn goes_aside(&self, to: Vec3) -> bool {
        let figure = moves::figure(self.world, self.entity).and_then(|figure| self.world.get::<Animator>(figure));
        if figure.is_none_or(|own| own.graph.is_empty() || own.parameters.contains_key("side")) {
            return false;
        }
        let walks = self.world.get::<Character>(self.entity).map_or(Vec3::ZERO, |own| level(own.velocity));
        walks.length() > 0.5 && to.length() > 0. && f64::abs(walks.normalized().dot(to.normalized())) < 0.8
    }

    fn duel(&mut self, own: &mut Enemy, foe: usize, kind: Style) {
        let one = &self.folk[foe];
        let here = self.me();
        let to = level(one.feet - here);
        let far = to.length();
        let Some(fighter) = self.world.get::<Fighter>(self.entity) else { return self.stand(own) };
        let (strikes, open, reach) = (fighter.is_striking(), fighter.act.open, f64::from(fighter.reach));
        let lunge = f64::from(fighter.lunge);
        if fighter.is_open() {
            (own.now.turn, own.now.guard, own.now.more) = (0, 0, 0);
            return self.stand(own);
        }
        let opened = open && !std::mem::replace(&mut own.now.open, open && strikes);
        if strikes {
            self.stand(own);
            if opened && own.now.more > 0 && far < reach + 1.6 {
                own.now.more -= 1;
                self.wish(fight::Wish::Strike);
            } else if opened {
                self.step_out(own, foe, kind);
            }
            return;
        }
        self.defend(own, foe, far);
        if own.now.guard > 0 {
            own.now.guard -= 1;
            self.stand(own);
            return self.wish(fight::Wish::Block);
        }
        let run = f64::from(own.run);
        if own.now.out > 0 {
            if own.now.goes == 0 {
                own.now.goes = 12;
                let goal = own.now.goal.unwrap_or(here);
                self.go(own, goal, if kind == Style::Rush { own.run } else { own.walk * 1.7 });
            }
            return;
        }
        if own.now.turn > 0 {
            // It winds up on the way, where nobody reaches it yet, and is there when the blow falls.
            let windup = f64::from(self.traits.windup) * if own.now.hard { 1.5 } else { 1. };
            // `fight` steps up to nobody who is farther away than this.
            let steps = (lunge * windup * 0.85).clamp(0.5, 2.1);
            let slip = if own.now.slips { 0.9 } else { 0. };
            if far < reach + steps + slip && (one.feet.y - here.y).abs() < 1.6 {
                let most = 1. + self.traits.skill * (own.chain.max(1) - 1) as f32;
                let count = Self::dice(own, 0.6, most.max(0.61) + 0.4) as u32;
                own.now.more = if own.now.hard { 0 } else { count.saturating_sub(1) };
                self.stand(own);
                self.wish(if own.now.hard { fight::Wish::Heavy } else { fight::Wish::Strike });
            } else if own.now.goes == 0 {
                own.now.goes = 6;
                let pace = if kind == Style::Rush { 1.25 } else { 0.85 };
                self.go(own, one.feet, (run * pace) as f32);
            }
            if own.now.turn == 1 {
                own.now.rest = 30;
            }
            return;
        }
        if own.now.goes == 0 {
            self.circle(own, foe, kind);
        }
    }

    /// After its strikes: back out, or on past its foe.
    fn step_out(&mut self, own: &mut Enemy, foe: usize, kind: Style) {
        let (here, one) = (self.me(), &self.folk[foe]);
        let to = level(one.feet - here).normalized();
        let calm = 1.35 - self.traits.courage;
        own.now.rest = (Self::dice(own, 50., 130.) * calm) as u32 + if own.now.slips { 40 } else { 0 };
        own.now.slips = Self::dice(own, 0., 1.) < self.traits.mistakes;
        own.now.hard = Self::dice(own, 0., 1.) < own.heavy;
        let through = kind == Style::Rush && Self::dice(own, 0., 1.) < 0.6;
        let way = if through {
            turned(to, f64::from(own.now.side) * 35.)
        } else {
            turned(-to, f64::from(own.now.side) * 30.)
        };
        let far = if kind == Style::Rush { 5. } else { 2. };
        let from = health::middle(self.world, self.entity);
        let wall = self.physics.ray(from, way, far, &Filter::all().still().without(self.entity));
        let free = wall.map_or(far, |wall| wall.distance - 0.6).max(0.);
        own.now.goal = Some(here + way * f64::from(free));
        (own.now.turn, own.now.out, own.now.goes) = (0, if kind == Style::Rush { 75 } else { 45 }, 0);
    }

    /// Around its foe, with room to the next one who waits too.
    fn circle(&mut self, own: &mut Enemy, foe: usize, kind: Style) {
        own.now.goes = 10 + (self.entity.index() % 5) as u32;
        let (here, one) = (self.me(), &self.folk[foe]);
        let away = level(here - one.feet);
        let away = if away.length() < 0.05 { one.front } else { away.normalized() };
        let mut angle = f64::from(own.now.side) * if kind == Style::Rush { 38. } else { 16. };
        let others = || self.folk.iter().filter(|other| other.fights == Some(one.who) && other.who != self.entity);
        // Three are on three sides of it, not in a heap before it.
        let room = (300. / (others().count() + 1) as f64).min(110.);
        for other in others() {
            let to = level(other.feet - one.feet);
            let off = away.signed_angle_to(to, Vec3::UP).to_degrees();
            if f64::abs(off) < room && to.length() < 6. {
                angle -= (room - f64::abs(off)) * 0.7 * if off == 0. { f64::from(own.now.side) } else { off.signum() };
            }
        }
        if Self::dice(own, 0., 1.) < 0.03 {
            own.now.side = -own.now.side;
        }
        let [least, most] = band(own, kind).map(f64::from);
        let radius = most + (least - most) * f64::from(self.traits.courage);
        let way = turned(away, angle.clamp(-70., 70.));
        let wall = self.physics.ray(one.chest, way, radius as f32 + 0.6, &Filter::all().still().without(one.who));
        let free = match wall {
            Some(wall) => {
                own.now.side = -own.now.side;
                (f64::from(wall.distance) - 0.7).max(1.)
            }
            None => radius,
        };
        let far = level(here - one.feet).length();
        let pace = match kind {
            Style::Rush => own.run * 0.62,
            _ if far > most + 1.5 => own.run * 0.8,
            _ if far < least - 0.6 => own.walk * 1.5,
            _ => own.walk,
        };
        self.go(own, one.feet + way * free, pace);
    }

    /// A strike comes: up with the shield, or back.
    fn defend(&mut self, own: &mut Enemy, foe: usize, far: f64) {
        let one = &self.folk[foe];
        let before = one.front.dot(level(self.me() - one.feet).normalized()) > 0.5;
        let meant =
            one.strikes.is_some_and(|at| at == Some(self.entity) || at.is_none() && before) && far < one.reach + 1.8;
        if !meant {
            own.now.thought &= one.strikes.is_some();
            own.now.reacts = 0;
            return;
        }
        if !own.now.thought {
            own.now.thought = true;
            let ready = 0.25 + 0.75 * self.traits.skill;
            if Self::dice(own, 0., 1.) < own.blocks.max(own.dodges) * ready {
                own.now.reacts = 1 + (self.traits.reaction * 22.) as u32;
            }
            return;
        }
        if own.now.reacts > 0 {
            own.now.reacts -= 1;
            if own.now.reacts == 0 {
                self.save(own, foe);
            }
        }
    }

    fn save(&mut self, own: &mut Enemy, foe: usize) {
        let all = own.blocks + own.dodges;
        let blocks = Self::dice(own, 0., all.max(0.01)) < own.blocks;
        if blocks && moves::find(self.world, self.step, self.entity, "block").is_some() {
            own.now.guard = Self::dice(own, 28., 55.) as u32;
            return;
        }
        if own.dodges > 0. && moves::find(self.world, self.step, self.entity, "dodge_back").is_some() {
            let away = level(self.me() - self.folk[foe].feet).normalized();
            let way = turned(away, f64::from(own.now.side) * 40.);
            self.wish(fight::Wish::Dodge(way));
            (own.now.out, own.now.goal) = (20, None);
        }
    }

    fn wish(&mut self, wish: fight::Wish) {
        if let Some(fighter) = self.world.get_mut::<Fighter>(self.entity) {
            fighter.wish = wish;
        }
    }

    /// Too many blows in a row: from now on it takes them without stopping, and answers. So nobody can strike it for ever.
    fn stay_tough(&mut self, own: &mut Enemy) {
        own.now.blows = (own.now.blows - 1. / 80.).max(0.);
        if own.now.tough > 0 {
            own.now.tough -= 1;
            if own.now.tough == 0 {
                self.soften(own);
            }
            return;
        }
        if own.now.blows < own.patience as f32 - 0.4 || !matches!(own.mind, Mind::Fights | Mind::Hunts) {
            return;
        }
        let Some(health) = self.world.get_mut::<Health>(self.entity) else { return };
        own.now.poise = Some(std::mem::replace(&mut health.poise, f32::MAX));
        (own.now.tough, own.now.blows) = (75, 0.);
        let (Some(foe), true) = (self.foe(own), own.mind == Mind::Fights) else { return };
        if Self::dice(own, 0., 1.) < 0.4 {
            self.save(own, foe);
        }
        if own.now.guard == 0 && own.now.out == 0 {
            (own.now.turn, own.now.since, own.now.rest) = (120, 0, 0);
        }
    }

    fn soften(&mut self, own: &mut Enemy) {
        own.now.tough = 0;
        if let (Some(poise), Some(health)) = (own.now.poise.take(), self.world.get_mut::<Health>(self.entity)) {
            health.poise = poise;
        }
    }

    // --- From a distance

    fn keep_away(&mut self, own: &mut Enemy, foe: usize, kind: Style) {
        let one = &self.folk[foe];
        let (here, chest) = (self.me(), health::middle(self.world, self.entity));
        let far = level(one.feet - here).length();
        // After some shots in vain a fence below the line counts too, into which they may have gone.
        let vain = own.now.vain > 3;
        let line = own.now.sees && self.is_free(chest, one, 0.25) && (!vain || self.is_open(chest, one));
        let gun = gun(self.world, self.entity);
        if !own.now.fixed {
            self.aim(own, one, far);
        }
        let [mut least, mut most] = band(own, kind).map(f64::from);
        if vain && own.now.sees && !line {
            // Nearer with each of them. From above it gets over what is before its foe.
            let part = (1. - 0.12 * f64::from(own.now.vain - 3)).max(0.3);
            (least, most) = (least * part, most * part);
        }
        if own.now.turn > 0 && gun.is_some() && (own.now.wound > 0 || line && far < most + 2.) {
            // A shooter that somebody runs up to gets away first.
            if own.now.wound > 0 || far > least * 0.55 || own.now.stuck > 0 || kind == Style::Fly {
                if kind != Style::Fly {
                    self.stand(own);
                }
                return self.shoot(own, gun);
            }
        }
        if own.now.goes > 0 {
            return;
        }
        own.now.goes = 18 + (self.entity.index() % 7) as u32;
        let away = level(here - one.feet).normalized();
        let hides = kind == Style::Cast;
        let good = far > least && far < most && line && own.now.out == 0;
        if good && !hides {
            own.now.goes = 10;
            if kind != Style::Fly {
                return self.stand(own);
            }
        }
        // The best place around the foe: a free line, the right distance, not far from here.
        let middle = (least + most) * 0.5;
        let radius = if far < least { middle } else { far.clamp(least + 0.5, most - 1.) };
        let side = f64::from(own.now.side);
        let mut best = (f64::MIN, here);
        for angle in [0., 22., -22., 50., -50., 85., -85.] {
            let way = turned(away, angle);
            let wall = self.physics.ray(one.chest, way, radius as f32 + 0.5, &Filter::all().still().without(one.who));
            let free = wall.map_or(radius, |wall| f64::from(wall.distance) - 0.7);
            if free < 1. {
                continue;
            }
            let at = one.feet + way * free;
            let line = self.is_free(at + Vec3::UP * 1.1, one, 0.3) && (!vain || self.is_open(at + Vec3::UP * 1.1, one));
            // Friends between them and the foe are a wall for those who cast.
            let hidden =
                self.folk.iter().filter(|other| other.fights == Some(one.who) && !self.is_foe(other)).any(|other| {
                    let to = level(other.feet - one.feet);
                    to.length() < free && to.angle_to(way).to_degrees() < 30.
                });
            let value = free.min(middle) - at.distance_to(here) * 0.35
                + if line { 5. } else { 0. }
                + if hides && hidden { 1.5 } else { 0. }
                + if angle * side > 0. { 0.8 } else { 0. };
            if value > best.0 {
                best = (value, at);
            }
        }
        let pace = if far < least * 0.7 { own.run * 0.85 } else { own.walk * 1.5 };
        let mut goal = best.1;
        if kind == Style::Fly {
            let time = self.step.tick.0 as f64 / 60. + self.entity.index() as f64;
            goal.y = one.feet.y + own.hovers + 0.35 * agentengine_game::math::real::sin(time * 1.3) as f32;
        }
        if level(goal - here).length() < 0.5 && kind != Style::Fly {
            return self.stand(own);
        }
        self.go(own, goal, pace);
    }

    /// Whether a shot from there gets to somebody and hits no friend on its way.
    fn is_free(&self, from: Vec3, one: &One, thick: f64) -> bool {
        if !is_clear(self.physics, from, one.chest, &[self.entity, one.who]) {
            return false;
        }
        let way = one.chest - from;
        !self.folk.iter().any(|other| {
            if other.who == self.entity || other.who == one.who || self.is_foe(other) {
                return false;
            }
            let along = (other.chest - from).dot(way) / way.length_squared().max(1e-6);
            (0.03..1.).contains(&along) && other.chest.distance_to(from + way * along) < 0.45 + thick
        })
    }

    /// Whether there is nothing a little below the line either.
    fn is_open(&self, from: Vec3, one: &One) -> bool {
        let down = Vec3::UP * 0.45;
        is_clear(self.physics, from - down, one.chest - down, &[self.entity, one.who])
    }

    /// Where the shot goes: ahead of who runs, behind who turns suddenly, and a little beside.
    fn aim(&mut self, own: &mut Enemy, one: &One, far: f64) {
        if own.now.wide == Vec3::ZERO {
            let random = own.now.random.get_or_insert_with(|| Random::new(1));
            let wide = random.direction() * random.range(0.3, 1.);
            own.now.wide = Vec3::new(wide.x, wide.y * 0.4, wide.z);
        }
        let skill = f64::from(self.traits.skill);
        let lead = level(one.velocity) * (far / 26. * skill * 1.1);
        let wide = own.now.wide * (far * 0.12 * f64::from(self.traits.mistakes));
        let wanted = one.chest + lead + wide;
        let follows = 0.05 + 0.16 * skill;
        own.now.aim = if own.now.aim == Vec3::ZERO { wanted } else { own.now.aim.lerp(wanted, follows) };
    }

    fn shoot(&mut self, own: &mut Enemy, gun: Option<Entity>) {
        let Some(gun) = gun.and_then(|gun| self.world.get_mut::<Gun>(gun)) else { return };
        gun.at = Toward::Point(own.now.aim);
        if own.now.wound == 0 {
            if gun.now.waits > 0 || gun.now.loading > 0 {
                return;
            }
            if gun.magazine > 0 && gun.shots == 0 {
                gun.reload = true;
                own.now.turn = 0;
                return;
            }
        }
        own.now.wound += 1;
        let first = own.now.wound == 1;
        let ready = (self.traits.windup * 60.) as u32;
        let (needs, holds) = match gun.mode {
            Mode::Drawn(ticks) => (0, ticks.max(1) + ready / 2),
            Mode::Automatic => (ready, 22),
            Mode::Single | Mode::Burst(_) => (ready, 2),
        };
        let wound = own.now.wound;
        gun.wish = wound > needs && wound <= needs + holds;
        let looses = if matches!(gun.mode, Mode::Drawn(_)) { needs + holds } else { needs };
        let begun = gun.now.begun.is_some();
        // A shot that waits for its movement keeps the turn until then.
        let over = wound > needs + holds + 4 && !begun && gun.now.more == 0;
        // So long before the shot it follows nobody any more. Who sees the light on the weapon and moves is not hit.
        if wound + 13 > looses && !own.now.fixed {
            own.now.fixed = true;
            self.tell(What::Aims);
        }
        if first {
            let lost = own.now.foe.and_then(|foe| self.world.get::<Health>(foe)).map_or(0., |health| health.lost);
            own.now.vain = if lost > own.now.cost + 0.01 { 0 } else { own.now.vain.saturating_add(1) };
            own.now.cost = lost;
            self.tell(What::Winds);
            let shows = self.world.get::<Character>(self.entity).is_some_and(|own| own.gravity_scale == 0.);
            if shows {
                moves::play(self.world, self.step, self.entity, &["charge"], 0.1);
            }
        }
        if over || wound > 400 {
            (own.now.wound, own.now.turn, own.now.wide, own.now.fixed) = (0, 0, Vec3::ZERO, false);
            own.now.rest = (Self::dice(own, 120., 230.) * (1.35 - self.traits.courage)) as u32;
            own.now.side = if Self::dice(own, 0., 1.) < 0.5 { 1. } else { -1. };
            (own.now.out, own.now.goes) = (50, 0);
        }
    }

    // --- Bombs on legs

    fn run_in(&mut self, own: &mut Enemy, foe: usize) {
        let one = &self.folk[foe];
        let far = level(one.feet - self.me()).length();
        let fuse = (own.bomb.fuse * 60.) as u32;
        if own.now.fuse == 0 && far > f64::from(own.bomb.blast) * 0.6 {
            if own.now.goes == 0 {
                own.now.goes = 6;
                self.go(own, one.feet, own.run * 1.2);
            }
            return;
        }
        own.now.fuse += 1;
        if own.now.fuse == 1 {
            self.tell(What::Hisses);
            moves::play(self.world, self.step, self.entity, &["taunt", "cheer"], 0.1);
        }
        self.stand(own);
        // It flashes faster and faster.
        let left = fuse.saturating_sub(own.now.fuse);
        if own.now.fuse % (left / 6 + 4) == 1 {
            self.world.insert(self.entity, Flash::new(Color::hex(0xff5a2cff), 5));
        }
        if left == 0 {
            self.burst(own);
        }
    }

    fn burst(&mut self, own: &mut Enemy) {
        let at = health::middle(self.world, self.entity);
        self.tell(What::Bursts);
        for one in self.folk.iter().filter(|one| one.who != self.entity) {
            let way = one.chest - at;
            let far = way.length() as f32;
            if far > own.bomb.blast || !is_clear(self.physics, at, one.chest, &[self.entity, one.who]) {
                continue;
            }
            let blow = Blow {
                to: Some(one.who),
                // Its friends are not spared.
                by: self.is_foe(one).then_some(self.entity),
                harm: own.bomb.harm * (1. - 0.6 * far / own.bomb.blast),
                kind: own.bomb.kind.clone(),
                at: one.chest - way.normalized() * 0.3,
                push: level(way).normalized() * f64::from(own.bomb.push),
            };
            let hit = health::hurt(self.world, blow);
            if hit.outcome != health::Outcome::Nothing {
                self.told.hits.push(hit);
            }
        }
        if let Some(health) = self.world.get_mut::<Health>(self.entity) {
            let blow = Blow { to: Some(self.entity), harm: health.most * 10., at, ..Blow::default() };
            let taken = health.most - health.lost;
            health.lost = health.most;
            let hit = Hit { blow, outcome: health::Outcome::Died, taken, head: false, slow: false };
            self.told.hits.push(hit);
        }
    }

    // --- How it moves

    /// The weapon goes up slowly and comes down fast. So everybody can see it coming.
    fn wind(&mut self, own: &mut Enemy) {
        let Some(fighter) = self.world.get::<Fighter>(self.entity) else { return };
        let act = &fighter.act;
        if !fighter.is_striking() || act.open {
            if own.now.locked || gun(self.world, self.entity).is_none() && own.now.wound > 0 {
                (own.now.wound, own.now.locked) = (0, false);
                self.set_speed(1.);
            }
            return;
        }
        let name = act.name.clone();
        let part = match act.deed {
            Deed::Heavy => 1.5,
            // The next ones of a chain are expected.
            _ if act.link > 0 => 0.6,
            _ => 1.,
        };
        own.now.wound += 1;
        if own.now.wound == 1 {
            self.tell(What::Winds);
        }
        let hit =
            moves::find(self.world, self.step, self.entity, &name).and_then(|own| own.windows.get("hit").copied());
        let (Some([begins, _]), Some(time)) = (hit, moves::time(self.world, self.entity, &name)) else { return };
        let windup = f64::from(self.traits.windup * part);
        // Up in the first half of the time, and then it is held there.
        let raised = begins * 0.7;
        let speed = match () {
            () if windup <= begins || time >= begins - 0.03 => 1.,
            () if time < raised => raised / (windup * 0.5),
            () => (begins - 0.03 - raised) / (windup * 0.5),
        };
        self.set_speed(speed as f32);
        if time > raised && !own.now.locked {
            own.now.locked = true;
            let foe = self.foe(own).map(|foe| self.folk[foe].chest);
            let at = foe.unwrap_or_else(|| {
                health::middle(self.world, self.entity) + fight::front(self.world, self.entity) * 3.
            });
            look(self.world, self.entity, Toward::Point(at));
        }
    }

    fn set_speed(&mut self, speed: f32) {
        let figure = moves::figure(self.world, self.entity);
        if let Some(animator) = figure.and_then(|figure| self.world.get_mut::<Animator>(figure)) {
            animator.speed = speed.into();
        }
    }

    fn go(&mut self, own: &mut Enemy, goal: Vec3, speed: f32) {
        (own.now.pace, own.now.ends) = (speed, None);
        if let Some(walker) = self.world.get_mut::<Walker>(self.entity) {
            walker.speed = speed;
            walker.go(goal);
        } else {
            own.now.goal = Some(goal);
        }
    }

    fn stand(&mut self, own: &mut Enemy) {
        own.now.pace = 0.;
        if let Some(walker) = self.world.get_mut::<Walker>(self.entity) {
            walker.stop();
        }
    }

    /// What flies steers itself, and everybody finds out when it does not get on.
    fn move_on(&mut self, own: &mut Enemy) {
        let here = self.me();
        if own.now.pace <= 0. {
            (own.now.was, own.now.stuck) = (here, 0);
        } else if (self.step.tick.0 as usize + self.entity.index()).is_multiple_of(60) {
            let state = self.world.get::<Walker>(self.entity).map(|own| own.state.clone());
            let waits = matches!(state, Some(WalkerState::Arrived | WalkerState::Idle));
            let moved = here.distance_to(own.now.was) > f64::from(own.now.pace) * 0.15;
            // Whoever is dazed or strikes stands for another reason.
            let waits = waits || moves::is_busy(self.world, self.entity);
            own.now.stuck = if moved || waits { 0 } else { own.now.stuck + 1 };
            if own.now.stuck > 0 {
                own.now.side = -own.now.side;
            }
            own.now.was = here;
        }
        if style(self.world, self.entity, own) != Style::Fly {
            return;
        }
        let mut way = own.now.goal.filter(|_| own.now.pace > 0.).map_or(Vec3::ZERO, |goal| goal - here);
        if own.mind == Mind::Hunts {
            way.y += own.hovers;
        }
        let mut wanted = way.limit_length(1.) * f64::from(own.now.pace);
        // What holds it is mostly a rail or an edge: over it, and a little to one side.
        if own.now.stuck > 0 {
            let aside = level(wanted).normalized().cross(Vec3::UP) * f64::from(own.now.side) * 0.5;
            wanted += (Vec3::UP + aside) * f64::from(own.now.pace) * 0.6;
        }
        // Along a wall and not into it.
        let from = health::middle(self.world, self.entity);
        let ahead = level(wanted);
        let wall = self.physics.ray(from, ahead, 1.4, &Filter::all().still().without(self.entity));
        let wanted = match wall.filter(|_| ahead != Vec3::ZERO) {
            Some(wall) => {
                let out = level(wall.normal).normalized();
                wanted - out * wanted.dot(out).min(0.) + out * 0.6
            }
            None => wanted,
        };
        if let Some(character) = self.world.get_mut::<Character>(self.entity) {
            character.walk = wanted;
        }
    }
}

/// From how far to how far it waits or shoots.
fn band(own: &Enemy, kind: Style) -> [f32; 2] {
    own.keep.unwrap_or(match kind {
        Style::Rush => [4.2, 6.],
        Style::Shoot => [6., 13.],
        Style::Cast => [7., 13.],
        Style::Fly => [4.5, 9.],
        Style::Burst => [0., 12.],
        _ => [2.5, 3.7],
    })
}

// --- What a player sees and hears of it

/// The sounds of "!" and of weapons that go up, a glint on them, and the bang of who bursts. Leave it out for a game with
/// its own.
pub fn show<C>(world: &mut World, step: &mut Step<C>, told: &Told) {
    let battle = world.first::<Battle>().map(|(_, own)| own.clone()).unwrap_or_default();
    for event in &told.events {
        if !world.contains(event.who) {
            continue;
        }
        let mut sound = |name: &str, volume: f32| {
            if !name.is_empty() {
                step.sound(name, event.at).volume = volume;
            }
        };
        match event.what {
            What::Notices => sound(&battle.notice, 0.45),
            What::Wonders => sound(&battle.wonder, 0.4),
            What::Winds if gun(world, event.who).is_some() => sound(&battle.warn, 0.4),
            What::Winds | What::Aims => {
                sound(&battle.warn, 0.4);
                let at = tip(world, event.who).unwrap_or(event.at);
                step.effect(world, "enemy-glint", at);
            }
            What::Hisses => sound("fireball", 0.6),
            What::Bursts => {
                sound("explosion-small", 1.);
                let effect = step.effect(world, "explosion", event.at);
                if let Some(place) = world.get_mut::<Transform>(effect) {
                    place.scale = Vec3::splat(0.8);
                }
                step.shake(world, 0.5, event.at);
            }
            _ => {}
        }
    }
}

/// The end of its blade or gun.
fn tip(world: &World, who: Entity) -> Option<Vec3> {
    if let Some(gun) = gun(world, who) {
        return Some(world.global(gun) * world.get::<Gun>(gun)?.muzzle);
    }
    let fighter = world.get::<Fighter>(who)?;
    let figure = moves::figure(world, who)?;
    let hangs = |thing: &&Entity| {
        world.get::<agentengine_game::animation::Attached>(**thing).is_some_and(|on| on.bone == fighter.bone)
    };
    let thing = world.children(figure).iter().find(hangs)?;
    let place = world.global(*thing);
    Some(place.origin + (place.basis * Vec3::UP).normalized() * f64::from(fighter.reach * 0.8))
}

/// "?" and "!" above their heads. Call it in `draw`.
pub fn draw(world: &World, frame: &mut Frame) {
    if world.first::<Battle>().is_some_and(|(_, own)| !own.marks) {
        return;
    }
    let unit = frame.size.y * 0.05;
    for (who, own) in world.all::<Enemy>() {
        if own.now.mark == 0 || own.mind == Mind::Down {
            continue;
        }
        let place = frame.place(who).origin;
        let tall = match world.get::<Collider>(who).map(|own| (&own.shape, own.offset.y)) {
            Some((Shape::Capsule { height, .. } | Shape::Cylinder { height, .. }, up)) => height / 2. + up,
            _ => 1.7,
        };
        let Some(at) = frame.at(place + Vec3::UP * f64::from(tall + 0.55)) else { continue };
        let (whole, text, color) = if own.now.sure { (55, "!", 0xffc62eff) } else { (70, "?", 0xf4f0e4ff) };
        // It jumps up, and fades.
        let age = whole.max(own.now.mark) - own.now.mark;
        let grown = match age {
            0..8 => 0.4 + 0.12 * age as f32,
            8..14 => 1.36 - 0.06 * (age - 8) as f32,
            _ => 1.,
        };
        let soft = f64::from((own.now.mark as f32 / 12.).min(1.));
        let size = unit * grown;
        let from = at - Vec2::new(0., size * 0.72);
        let dark = Color::hex(0x1c120cff).with_alpha(soft * 0.85);
        let edge = (size * 0.07).max(1.);
        for (x, y) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
            frame.write(fonts::TITLE, text, from + Vec2::new(x * edge, y * edge), size, dark, Align::Center);
        }
        frame.write(fonts::TITLE, text, from, size, Color::hex(color).with_alpha(soft), Align::Center);
    }
}

pub fn types(types: &mut Types) {
    types.add::<Enemy>().add::<Battle>().add::<Noise>();
}
