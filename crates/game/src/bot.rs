//! What a game tells the bots of `agentengine playtest`: what counts in it, and what a player would do.
use crate::game::Spot;
use agentengine_core::{Vec2, Vec3};
use agentengine_world::{Component, Entity, Random, Transform, Transform2, World};
use std::collections::BTreeMap;

/// Somebody who plays the game without eyes, see [`Game::playtest`](crate::Game::playtest).
///
/// The first half is what counts: a few of these lines are enough for a report that tells how often the game is won.
/// The second half is what to do. Without it the bots find out by themselves what the keys do and where they lead.
/// With it a bot follows the plan of the game, as well as its skill lets it: it answers late, makes mistakes and does
/// not aim well.
pub struct Bot {
    pub(crate) said: Said,
    pub(crate) plan: Plan,
    /// Where the player is, as far as the bots have found out.
    pub(crate) at: Option<Vec3>,
    pub(crate) random: Random,
    /// Whether somebody wants to act now, and not only to know how it stands.
    pub(crate) acts: bool,
}

/// What counts, at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub won: Option<bool>,
    pub lost: Option<bool>,
    pub deaths: Option<u32>,
    pub score: Option<f64>,
    pub progress: Option<f64>,
    pub player: Option<Entity>,
    pub values: BTreeMap<String, f64>,
    /// What the game tells of itself, for as long as it is so.
    pub tells: Vec<String>,
}

/// What a player would do now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    pub go: Option<Vec3>,
    pub aim: Option<Vec3>,
    pub press: Vec<String>,
    pub push: Vec<(String, f64)>,
    pub click: Option<String>,
    pub wait: bool,
}
impl Plan {
    /// Whether the game has said how, and not only where to.
    pub fn is_exact(&self) -> bool {
        !self.push.is_empty() || self.click.is_some() || self.wait
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    /// Whether it has what the hands do, and no thinking is left. A click is not among it: that has no way to go.
    pub fn says_how(&self) -> bool {
        self.click.is_none() && !self.is_empty() && (self.is_exact() || self.go.is_none())
    }
}

/// In a flat world Z is 0.
pub(crate) fn place(spot: Spot) -> Vec3 {
    match spot {
        Spot::Space(at) => at,
        Spot::Flat(at) => Vec3::new(at.x, at.y, 0.),
    }
}

impl Bot {
    pub(crate) fn new(at: Option<Vec3>, random: Random) -> Self {
        Self { said: Said::default(), plan: Plan::default(), at, random, acts: true }
    }

    /// The game, or what is tested of it, is won. A run ends here.
    pub fn won(&mut self, is: bool) {
        self.said.won = Some(is);
    }
    /// It is lost, and only a new game goes on. A run ends here.
    pub fn lost(&mut self, is: bool) {
        self.said.lost = Some(is);
    }
    /// How often the player has died so far, if the game goes on after that.
    pub fn deaths(&mut self, count: u32) {
        self.said.deaths = Some(count);
    }
    /// More is better.
    pub fn score(&mut self, score: impl Into<f64>) {
        self.said.score = Some(score.into());
    }
    /// How far the game has come, in any unit: a level, a wave, the way to the exit. Bots prefer what brings this up.
    pub fn progress(&mut self, progress: impl Into<f64>) {
        self.said.progress = Some(progress.into());
    }
    /// Another number for the report, such as the health that is left.
    pub fn value(&mut self, name: &str, value: impl Into<f64>) {
        self.said.values.insert(name.into(), value.into());
    }
    /// Something that is so now, in a few words: `bot.tell("the boss is awake")`. `agentengine watch` writes a line when
    /// it begins, with the tick and the place, and takes a picture of it. Without this it tells what the numbers here,
    /// `step.log` and the state say by themselves.
    pub fn tell(&mut self, what: impl Into<String>) {
        self.said.tells.push(what.into());
    }
    /// Whom the player moves. The bots find that out by themselves in most games.
    pub fn player(&mut self, entity: Entity, world: &World) {
        self.said.player = Some(entity);
        self.at = position(world, entity);
    }

    /// Where the player is. In a flat world Z is 0. `None` while nobody knows.
    pub fn at(&self) -> Option<Vec3> {
        self.at
    }
    /// How far it is from the player. Very far while nobody knows where that is.
    pub fn distance(&self, to: impl Into<Spot>) -> f64 {
        self.at.map_or(f64::MAX, |at| at.distance_to(place(to.into())))
    }
    /// The nearest entity with this component, and its place.
    pub fn nearest<T: Component>(&self, world: &World) -> Option<(Entity, Vec3)> {
        let all = world.all::<T>().filter_map(|(entity, _)| Some((entity, position(world, entity)?)));
        all.min_by(|a, b| self.distance(a.1).total_cmp(&self.distance(b.1)))
    }
    /// For a plan that is not the same each time.
    pub fn random(&mut self) -> &mut Random {
        &mut self.random
    }

    /// A plan that costs time, such as one that looks for a way or thinks about several turns. Bots ask how a game stands
    /// much more often than they act, and this is only called when they act.
    ///
    /// ```
    /// # use agentengine_game::prelude::*;
    /// # fn playtest(bot: &mut Bot, door: Vec3) {
    /// bot.plan(|bot| bot.go(door));
    /// # }
    /// ```
    pub fn plan(&mut self, plan: impl FnOnce(&mut Self)) {
        if self.acts {
            plan(self);
        }
    }
    /// Do nothing for now, for example until the others have had their turn. Without this line, and without another one,
    /// a bot tries for itself what helps.
    pub fn wait(&mut self) {
        self.plan.wait = true;
    }
    /// Go there. How that is done the bot finds out: it tries the keys on copies of the game and takes what brings it
    /// nearest. Around walls it needs [`follow`](Self::follow).
    pub fn go(&mut self, to: impl Into<Spot>) {
        self.plan.go = Some(place(to.into()));
    }
    /// Go along a way that the navigation has found. In a game `mesh` is `self.navigation.mesh`:
    ///
    /// ```
    /// # use agentengine_game::{Bot, nav::NavMesh, prelude::*};
    /// # fn plan(bot: &mut Bot, mesh: &NavMesh, exit: Vec3) {
    /// if let Some(at) = bot.at()
    ///     && let Ok(path) = mesh.path(at, exit)
    /// {
    ///     bot.follow(path.points());
    /// }
    /// # }
    /// ```
    pub fn follow<S: Into<Spot>>(&mut self, path: impl IntoIterator<Item = S>) {
        let mut last = None;
        for point in path {
            let point = place(point.into());
            last = Some(point);
            // Where it stands is no goal.
            if self.at.is_none_or(|at| {
                let way = point - at;
                Vec2::new(way.x, way.z).length().max(f64::from(way.y.abs()) * 0.5) > 0.6
            }) {
                break;
            }
        }
        self.plan.go = last.or(self.plan.go);
    }
    /// Press an action or a key, for as long as this is said.
    pub fn press(&mut self, name: &str) {
        self.plan.press.push(name.into());
    }
    /// Move an axis, from -1 to 1.
    pub fn push(&mut self, axis: &str, value: impl Into<f64>) {
        self.plan.push.push((axis.into(), value.into()));
    }
    /// Point there, or turn the view there when the mouse does that.
    pub fn aim(&mut self, at: impl Into<Spot>) {
        self.plan.aim = Some(place(at.into()));
    }
    /// Click a widget, by its path as `ui` tells it.
    pub fn click(&mut self, widget: &str) {
        self.plan.click = Some(widget.into());
    }
}

/// Where an entity is. In a flat world Z is 0.
pub(crate) fn position(world: &World, entity: Entity) -> Option<Vec3> {
    if world.has::<Transform>(entity) {
        return Some(world.global(entity).origin);
    }
    world.has::<Transform2>(entity).then(|| {
        let at = agentengine_sprite::global2(world, entity).origin;
        Vec3::new(at.x, at.y, 0.)
    })
}
