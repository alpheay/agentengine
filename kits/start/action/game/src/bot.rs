//! How somebody would play it, for `agentengine playtest` and for the tests: fight who is near, take what lies around,
//! open what can be opened, and then go down.
use super::hero;
use super::state::State;
use super::things::{Exit, Fire, Holds};
use crate::kit::boss::{self, Boss};
use crate::kit::doors::{By, Opens};
use crate::kit::enemy::Enemy;
use crate::kit::fight::{Deed, Fighter};
use crate::kit::health::{self, Guard, Health};
use crate::kit::menus::{End, Page};
use crate::kit::pickup::{self, Pickup};
use crate::kit::third_person::ThirdPerson;
use agentengine_game::physics::{Collider, Filter};
use agentengine_game::prelude::*;

/// What a good player would do now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thought {
    /// Walk along these places.
    pub way: Vec<Vec3>,
    pub look: Option<Vec3>,
    /// The actions that he presses or holds.
    pub press: Vec<&'static str>,
}

impl Thought {
    fn press(press: &'static str) -> Self {
        Self { press: vec![press], ..Self::default() }
    }
}

impl State {
    pub fn play(&self, bot: &mut Bot) {
        let end = self.menus.outcome.as_ref().map(|outcome| outcome.end);
        bot.won(end == Some(End::Won));
        bot.lost(end == Some(End::Lost));
        bot.progress(self.found[0] * 3 + self.beaten + self.run.keys.len() as u32 * 3);
        bot.score(self.run.gold);
        let Some(hero) = self.world.find("hero") else { return };
        bot.player(hero, &self.world);
        bot.value("health", self.world.get::<Health>(hero).map_or(0., Health::share) * 100.);
        bot.value("flasks", self.run.flasks);
        if self.rests {
            return bot.click(&format!("fire/{}", self.run.affords().unwrap_or("rise")));
        }
        if self.menus.page != Page::Game {
            return;
        }
        bot.plan(|bot| {
            let Thought { way, look, press } = self.think(hero);
            if let Some(look) = look {
                bot.aim(look);
            }
            // A key that he goes on to say stays down, and for the next blow he has to press it again.
            let act = self.world.get::<Fighter>(hero).map(|own| &own.act);
            let lets_go = act.is_some_and(|act| act.deed != Deed::Rest && act.ticks < 12) && !hero::shoots(&self.world);
            press.into_iter().filter(|name| *name == "block" || !lets_go).for_each(|name| bot.press(name));
            if !way.is_empty() {
                bot.follow(way);
            }
        });
    }

    /// Looking for a way costs time, so nobody asks this in each tick.
    pub fn think(&self, hero: Entity) -> Thought {
        let world = &self.world;
        let Some(at) = self.here() else { return Thought::default() };
        let share = world.get::<Health>(hero).map_or(0., Health::share);
        let mut thought = if let Some(way) = self.out_of_marks(at) {
            Thought { way: vec![at + way * 4.], press: vec!["dodge"], look: None }
        } else if let Some((foe, there)) = self.foe(at) {
            self.fights(hero, foe, at, there)
        } else if let Some(it) = pickup::nearest(world, hero).filter(|it| self.wants(*it, at, share)) {
            Thought { look: Some(pickup::middle(world, it)), ..Thought::press("use") }
        } else {
            let way = self.way(at).unwrap_or_default();
            Thought { look: way.get(1).map(|next| *next + Vec3::UP), way, press: Vec::new() }
        };
        if share < 0.5 && self.run.flasks > 0 {
            thought.press.push("drink");
        }
        thought
    }

    /// Rest when it helps, take what lies there, and leave when nothing else is left.
    fn wants(&self, it: Entity, at: Vec3, share: f32) -> bool {
        let world = &self.world;
        world.has::<Exit>(it) && self.goals().into_iter().all(|goal| self.path(at, goal).is_none())
            || world.has::<Fire>(it) && (share < 0.9 || self.run.affords().is_some())
            || world.has::<Pickup>(it)
            || self.is_worth(it)
    }
    /// A chest, a lever or a locked door that he can open.
    fn is_worth(&self, it: Entity) -> bool {
        let Some(own) = self.world.get::<Opens>(it) else { return false };
        own.by == By::Hand && !own.wish && self.has_key(own)
    }

    /// The nearest foe that is after him.
    fn foe(&self, at: Vec3) -> Option<(Entity, Vec3)> {
        let is_after = |(who, own): &(Entity, &Enemy)| {
            let far = (self.world.global(*who).origin - at).length();
            (own.is_after() || self.world.has::<Boss>(*who) || far < 3.5) && hero::is_up(&self.world, *who)
        };
        let all = self.world.all::<Enemy>().filter(is_after).map(|(who, _)| (who, self.world.global(who).origin));
        let all = all.filter(|(_, there)| (*there - at).length() < 13. && (there.y - at.y).abs() < 1.6);
        let all = all.filter(|(_, there)| self.sees(at, *there) || self.path(at, *there).is_some());
        all.min_by(|a, b| (a.1 - at).length().total_cmp(&(b.1 - at).length()))
    }

    fn fights(&self, hero: Entity, foe: Entity, at: Vec3, there: Vec3) -> Thought {
        let world = &self.world;
        let far = (there - at).length();
        let mut thought = Thought { look: Some(there + Vec3::UP * 1.2), ..Thought::default() };
        // The same key looks at somebody and lets go of who is not the nearest any more.
        let looks = world.get::<ThirdPerson>(hero).and_then(|own| own.foe);
        if looks.map_or(self.sees(at, there), |other| other != foe && far < 3.) {
            thought.press.push("lock");
        }
        let shoots = hero::shoots(world);
        let blow = |who: Entity| world.get::<Fighter>(who).is_some_and(|own| own.is_striking() && !own.act.open);
        let near = |who: Entity| (world.global(who).origin - at).length() < 3.6;
        let comes = world.all::<Enemy>().any(|(who, _)| hero::is_up(world, who) && near(who) && blow(who));
        if world.get::<Enemy>(foe).is_some_and(|own| own.now.fuse > 0) {
            thought.way = self.flee(at, there, 5.);
        } else if comes && !shoots {
            thought.press.push("block");
        } else if comes {
            thought.press.push("dodge");
            thought.way = self.flee(at, there, 4.);
        } else if shoots && !self.sees(at, there) {
            thought.way = self.path(at, there).unwrap_or_default();
        } else if shoots {
            let ready = world.get::<hero::Player>(hero).is_some_and(|own| own.waits == 0);
            thought.press.push(if far < 3.4 && ready { "heavy" } else { "strike" });
            if far < 5. {
                thought.way = self.flee(at, there, 3.);
            }
        } else if far < 2.3 {
            let hides = world.get::<Guard>(foe).is_some_and(|own| own.up);
            thought.press.push(if hides { "heavy" } else { "strike" });
        } else {
            thought.way = self.path(at, there).unwrap_or_else(|| vec![there]);
        }
        thought
    }

    fn sees(&self, at: Vec3, there: Vec3) -> bool {
        let way = there - at;
        self.physics.ray(at + Vec3::UP * 1.2, way, way.length() as f32, &Filter::all().still()).is_none()
    }
    /// Away from there, to a side where no wall is.
    fn flee(&self, at: Vec3, from: Vec3, far: f64) -> Vec<Vec3> {
        let way = Vec3::new(at.x - from.x, 0., at.z - from.z).normalized() * far;
        let turned =
            [0_f64, 50., -50., 100., -100.].map(|turn| Quat::from_axis_angle(Vec3::UP, turn.to_radians()) * way);
        turned.into_iter().map(|way| at + way).find(|to| self.sees(at, *to)).into_iter().collect()
    }

    /// The shortest way out of what a boss has painted on the ground.
    fn out_of_marks(&self, at: Vec3) -> Option<Vec3> {
        let plans = self.world.files::<boss::Plan>();
        let mut marks = Vec::new();
        for (_, own) in self.world.all::<Boss>() {
            let Some(attack) = plans.get(&own.file).and_then(|plan| plan.attacks.get(&own.now.attack)) else {
                continue;
            };
            let seen = own.now.blows.iter().filter(|blow| blow.waits == 0);
            marks.extend(seen.map(|blow| (attack.areas[blow.area as usize].shape, blow.at, blow.front)));
        }
        let level = |way: Vec3| Vec3::new(way.x, 0., way.z);
        let hurts = |at: Vec3| marks.iter().any(|(shape, from, front)| shape.holds(level(at - *from), *front, 0.4));
        if !hurts(at) {
            return None;
        }
        let ways = (0..12).map(|i| Quat::from_axis_angle(Vec3::UP, f64::from(i) * 30_f64.to_radians()) * Vec3::FORWARD);
        ways.min_by_key(|way| (1..14).find(|i| !hurts(at + *way * (f64::from(*i) * 0.5))).unwrap_or(99))
    }

    /// What is still worth a way: things that lie around, chests, levers and locks.
    fn goals(&self) -> Vec<Vec3> {
        let world = &self.world;
        let lies = world.all::<Pickup>().filter(|(_, own)| own.state == pickup::State::Lies).map(|(it, _)| it);
        let opens = world.all::<Opens>().map(|(it, _)| it).filter(|it| self.is_worth(*it));
        lies.chain(opens).map(|it| world.global(it).origin).collect()
    }

    /// To the nearest of them that he can get to, and to the exit after that.
    fn way(&self, at: Vec3) -> Option<Vec<Vec3>> {
        let mut goals = self.goals();
        goals.sort_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length()));
        let foes = self.world.all::<Enemy>().map(|(who, _)| who).filter(|who| hero::is_up(&self.world, *who));
        let foes = foes.filter(|who| self.world.has::<Boss>(*who) || self.world.has::<Holds>(*who));
        goals.extend(foes.map(|who| self.world.global(who).origin));
        goals.extend(self.world.all::<Exit>().map(|(it, _)| self.world.global(it).origin));
        goals.into_iter().find_map(|goal| self.path(at, goal))
    }

    /// The mesh knows nothing of bars and locks, because they come and go.
    fn is_shut(&self, way: &[Vec3]) -> bool {
        let shut = |own: &Opens| own.open < 0.5 && own.by != By::Near && !(own.by == By::Hand && self.has_key(own));
        let all = self.world.all::<Opens>().filter(|(it, own)| self.world.has::<Collider>(*it) && shut(own));
        all.map(|(it, _)| health::middle(&self.world, it)).any(|at| {
            way.windows(2).any(|leg| {
                let (way, to) = (leg[1] - leg[0], at - leg[0]);
                let part = (to.dot(way) / way.length_squared().max(1e-6)).clamp(0., 1.);
                let near = leg[0] + way * part - at;
                near.y.abs() < 2. && Vec3::new(near.x, 0., near.z).length() < 1.
            })
        })
    }
    fn has_key(&self, own: &Opens) -> bool {
        own.key.is_empty() || self.run.keys.contains(&own.key)
    }

    /// A door stands between two pieces of ground, so the one on this side of it counts.
    fn path(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let near = to + Vec3::new(from.x - to.x, 0., from.z - to.z).normalized() * 1.3;
        [to, near, to + Vec3::BACK * 1.3, to + Vec3::RIGHT * 1.3, to + Vec3::FORWARD * 1.3, to + Vec3::LEFT * 1.3]
            .into_iter()
            .find_map(|to| self.path_to(from, to))
    }
    fn path_to(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let points: Vec<Vec3> = self.navigation.mesh.path(from, to).ok()?.points().collect();
        // It ends as near as it gets, which can be behind a wall.
        let end = *points.last()?;
        ((end - to).length() < 1.45 && !self.is_shut(&points)).then_some(points)
    }
}
