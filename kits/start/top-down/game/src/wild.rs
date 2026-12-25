//! What lives and lies in the valley: animals, wood, herbs, chests and the lost dog.
use super::camp::TUNE;
use super::nights::{Night, Phase};
use super::state::{Command, State};
use crate::kit::enemy::Enemy;
use crate::kit::fight::Fighter;
use crate::kit::health::Health;
use crate::kit::pickup::{self, Usable};
use crate::kit::{moves, numbers, waves::Waves};
use agentengine_game::nav::Goal;
use agentengine_game::physics::{Character, Collider};
use agentengine_game::prelude::*;

/// An animal that grazes around its place and runs from the ranger.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Wild {
    /// It runs from whoever comes nearer than so many metres. 0 is for a tame one, which runs only from foes and stays at
    /// night.
    pub shy: f32,
    /// So far from its place it grazes.
    pub roams: f32,
    /// Metres in a second when it grazes, and when it flees.
    pub walks: f32,
    pub runs: f32,
    /// What it leaves behind: `venison` or `herb`.
    pub gives: String,
    /// Where it grazes.
    pub home: Option<Vec3>,
    /// Ticks until it does something else, and for how many it still flees.
    pub rest: u32,
    pub flees: u32,
    /// How much it had lost in the last tick.
    pub lost: f32,
    /// Ticks since it fell.
    pub down: u32,
}
impl Default for Wild {
    fn default() -> Self {
        let gives = String::new();
        Self { shy: 7.5, roams: 6., walks: 1., runs: 5., gives, home: None, rest: 0, flees: 0, lost: 0., down: 0 }
    }
}
/// Wood that can be chopped.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Deadwood {
    pub logs: u32,
    /// It falls over when the last log is off, instead of being gone at once.
    pub tall: bool,
    /// Ticks since then.
    pub falls: u32,
}
/// Ticks until a tree lies.
const FALLS: u32 = 44;
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Chest {
    /// Ticks since it was opened. After a moment the cards come.
    pub open: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Dog {
    /// It follows the ranger.
    pub free: bool,
}

pub fn types(types: &mut Types) {
    types.add::<Wild>();
    types.add::<Deadwood>();
    types.add::<Chest>();
    types.add::<Dog>();
    types.add::<super::ranger::Chilled>();
}

impl State {
    /// Every morning: new wood, herbs, animals, and the find of the day.
    pub fn set_out(&mut self, step: &mut Step<Command>, night: &Night) {
        let wild = self.world.all::<Wild>().filter(|(_, own)| own.shy > 0.).map(|(who, _)| who);
        let gone: Vec<Entity> = wild.chain(self.world.all::<Chest>().map(|(chest, _)| chest)).collect();
        gone.into_iter().for_each(|old| {
            self.world.despawn(old);
        });
        for (name, prefab) in [("wood", "valley/deadwood"), ("trunk", "valley/trunk")] {
            for (index, place) in self.places(name).into_iter().enumerate() {
                let name = format!("log-{name}-{index}");
                if self.world.find(&name).is_none() {
                    let turn = self.run.random.range(0., 360.);
                    self.put(step, prefab, &name, place, json!({"transform": {"rotation": [0, turn, 0]}}));
                }
            }
        }
        for (index, place) in self.places("herb").into_iter().enumerate() {
            let name = format!("leaf-{index}");
            if self.world.find(&name).is_none() {
                let look = json!({"what": "herb", "look": "valley/herb", "bob": 0, "spin": 0, "height": 0.1});
                self.put(step, "pickup", &name, place, json!({"pickup": look}));
            }
        }
        for (prefab, place, count) in &night.herds {
            let place = self.at(self.world.find(place));
            for _ in 0..*count {
                let at = self.beside(step, place, 1.5, 5.).unwrap_or(place);
                self.put(step, prefab, "", at, json!({}));
            }
        }
        if let Some(find) = &night.find {
            let name = format!("find-{}", self.run.night);
            self.put(step, &find.what, &name, self.at(self.world.find(&find.at)), json!({}));
        }
    }

    /// The chest or the dog of this day, until the ranger was there.
    pub fn find(&self) -> Option<Entity> {
        self.world.find(&format!("find-{}", self.run.night)).filter(|find| self.world.has::<Usable>(*find))
    }

    /// Some place around another one, but not in the water. `None` if there was none in a few tries.
    fn beside(&mut self, step: &Step<Command>, place: Vec3, from: f64, to: f64) -> Option<Vec3> {
        let tries = (0..6).map(|_| self.run.random.direction2() * self.run.random.range(from, to));
        let tries: Vec<Vec3> = tries.map(|off| place + Vec3::new(off.x, 0., off.y)).collect();
        tries.into_iter().find(|at| {
            let ground = step.ground(&self.world, *at).map_or(at.y(), |ground| ground.at.y());
            step.water(&self.world, *at).is_none_or(|water| water.height < ground - 0.05)
        })
    }

    /// The places of a name in the scene: `wood-1`, `wood-2` and so on.
    pub fn places(&self, name: &str) -> Vec<Vec3> {
        let all = (1..99).map_while(|index| self.world.find(&format!("{name}-{index}")));
        all.map(|place| self.at(Some(place))).collect()
    }

    /// The axe goes up. `ranger` counts until it is down, and then calls `split`.
    pub fn chop(&mut self, step: &mut Step<Command>, tree: Entity) {
        if let Some(who) = self.player() {
            moves::play(&mut self.world, step, who, &["chop"], 0.1);
            self.run.chops = Some((tree, 0));
        }
    }

    pub fn split(&mut self, step: &mut Step<Command>, tree: Entity) {
        let at = self.at(Some(tree));
        let Some(own) = self.world.get_mut::<Deadwood>(tree).filter(|own| own.logs > 0) else { return };
        own.logs -= 1;
        let is_last = own.logs == 0;
        self.run.wood += 1;
        numbers::heal(&mut self.world, step.tick, tree, 1.);
        step.sound("chop", at);
        step.effect(&mut self.world, "chips", at + Vec3::UP * 0.7);
        step.shake(&mut self.world, 0.16, at);
        if is_last {
            self.world.remove::<Usable>(tree);
            self.world.remove::<Collider>(tree);
            step.sound("crate-break", at);
        }
    }

    /// A tree without logs goes over, away from the ranger, and lies there for a moment.
    fn topple(&mut self, step: &mut Step<Command>) {
        for tree in self.world.having::<&Deadwood>() {
            let at = self.at(Some(tree));
            let Some(own) = self.world.get_mut::<Deadwood>(tree).filter(|own| own.logs == 0) else { continue };
            own.falls += 1;
            let (ticks, tall) = (own.falls, own.tall);
            let out = at - self.at(self.player());
            let axis = Vec3::new(out.z, 0., -out.x).normalized();
            if let Some(place) = self.world.get_mut::<Transform>(tree).filter(|_| tall && ticks <= FALLS) {
                let part = |ticks: u32| (f64::from(ticks) / f64::from(FALLS)).powi(3) * 1.5;
                place.rotation = Quat::from_axis_angle(axis, part(ticks) - part(ticks - 1)) * place.rotation;
            }
            if ticks == if tall { FALLS } else { 1 } {
                let lies = at + out.normalized() * if tall { 1.2 } else { 0. };
                step.sound("thud-wood", lies);
                step.effect(&mut self.world, "dust", lies + Vec3::UP * 0.3);
                step.shake(&mut self.world, 0.25, lies);
            }
            if ticks > if tall { FALLS + 40 } else { 2 } {
                self.world.despawn(tree);
            }
        }
    }

    pub fn open_chest(&mut self, step: &mut Step<Command>, chest: Entity) {
        moves::play(&mut self.world, step, chest, &["open"], 0.);
        self.plays(step, "open");
        step.sound("chest-open", self.at(Some(chest)));
        self.world.remove::<Usable>(chest);
        self.world.insert(chest, Chest { open: 1 });
    }

    pub fn free_dog(&mut self, step: &mut Step<Command>, dog: Entity) {
        self.world.insert(dog, Dog { free: true });
        self.world.remove::<Usable>(dog);
        moves::play(&mut self.world, step, dog, &["call", "look"], 0.1);
        step.stinger("found");
        self.hud.say("heart", "He comes with you.");
    }

    /// Somebody of the night has fallen, and may have carried something.
    pub fn drop_something(&mut self, step: &mut Step<Command>, who: Entity) {
        let is_generous = if self.run.endless { 0.3 } else { 0.12 };
        let what = match self.run.random.unit() {
            chance if chance < is_generous => "wood",
            chance if chance > 0.92 => "herb",
            _ => return,
        };
        let at = self.at(Some(who).filter(|who| self.world.contains(*who)));
        let look = if what == "wood" { "valley/bundle" } else { "valley/herb" };
        self.put(step, "pickup", "", at, json!({"pickup": {"what": what, "look": look, "height": 0.15}}));
    }

    /// Once in each tick.
    pub fn wild(&mut self, step: &mut Step<Command>) {
        if step.is_frozen(&self.world) {
            return;
        }
        for taken in pickup::step(&mut self.world, step) {
            match taken.what.as_str() {
                "wood" => self.run.wood += 2,
                "venison" => {
                    self.run.power.health += TUNE.get().ranger.venison;
                    self.heal(step, 25.);
                    self.hud.say("heart", "Venison. You are stronger for good.");
                }
                _ => self.run.herbs = (self.run.herbs + 1).min(TUNE.get().ranger.most_herbs),
            }
        }
        for chest in self.world.having::<&Chest>() {
            let Some(own) = self.world.get_mut::<Chest>(chest).filter(|own| own.open > 0) else { continue };
            own.open += 1;
            if own.open == 50 {
                self.deal();
            }
        }
        self.topple(step);
        self.lead_dog(step);
        for who in self.world.having::<&Wild>() {
            self.graze(step, who);
        }
    }

    /// The home of the dog is wherever the ranger is. He runs after him, and does not stay behind at a wall.
    fn lead_dog(&mut self, step: &mut Step<Command>) {
        let (at, teeth) = (self.at(self.player()), 1. + self.run.power.dog);
        let is_day = self.run.phase == Phase::Day;
        for who in self.world.having::<&Dog>() {
            let is_free = self.world.get::<Dog>(who).is_some_and(|own| own.free);
            let to = self.at(Some(who)) - at;
            if let Some(own) = self.world.get_mut::<Enemy>(who) {
                own.sight = if is_free { 11. } else { 0. };
                own.walk = if to.length() > 6. { own.run } else { 2.4 };
                if is_free {
                    own.now.home = Some(at);
                    own.now.goal = if to.length() > 5. { Some(at + to.normalized() * 2.) } else { own.now.goal };
                }
            }
            if let Some(fighter) = self.world.get_mut::<Fighter>(who) {
                fighter.harm = 9. * teeth;
            }
            let is_down = self.world.get::<Health>(who).is_some_and(Health::is_down);
            if is_down && is_day && moves::rise(&mut self.world, step, who, 0.3) {
                let health = self.world.get_mut::<Health>(who);
                health.into_iter().for_each(|health| health.revive(1.));
            }
        }
    }

    /// One animal: it walks a little, eats, and flees from the ranger, from blows and from the evening.
    fn graze(&mut self, step: &mut Step<Command>, who: Entity) {
        let Some(mut own) = self.world.get::<Wild>(who).cloned() else { return };
        let (lost, down) = self.world.get::<Health>(who).map_or((0., false), |own| (own.lost, own.is_down()));
        let at = self.at(Some(who));
        if down {
            own.down += 1;
            if own.down == 50 && !own.gives.is_empty() {
                let look = if own.gives == "venison" { "valley/venison" } else { "valley/herb" };
                self.put(step, "pickup", "", at, json!({"pickup": {"what": own.gives, "look": look, "height": 0.4}}));
            }
            let is_over = own.down > 240;
            self.world.insert(who, own);
            if is_over {
                self.world.despawn(who);
            }
            return;
        }
        let home = *own.home.get_or_insert(at);
        // A tame one does not mind the ranger, but whoever comes at night.
        let is_tame = own.shy == 0.;
        let foes = || self.world.all::<Enemy>().map(|(foe, _)| at - self.at(Some(foe)));
        let nearest = || foes().min_by(|one, other| one.length().total_cmp(&other.length()));
        let from = if is_tame { nearest().unwrap_or(Vec3::ONE * 99.) } else { at - self.at(self.player()) };
        let is_day = self.run.phase == Phase::Day || is_tame;
        if from.length() < f64::from(if is_tame { 5. } else { own.shy }) || lost > own.lost || !is_day {
            own.flees = own.flees.max(90);
        }
        own.lost = lost;
        own.flees = own.flees.saturating_sub(1);
        own.rest = own.rest.saturating_sub(1);
        // At dusk they are gone as soon as nobody sees them.
        if !is_day && from.length() > 32. {
            self.world.despawn(who);
            return;
        }
        let mut goal = None;
        if own.flees > 0 {
            let away = Vec3::new(from.x, 0., from.z).normalized();
            goal = Some(at + away * 7.);
            own.rest = 30;
        } else if own.rest == 0 {
            own.rest = self.run.random.whole(200, 520) as u32;
            goal = self.beside(step, home, 1., own.roams.into());
        }
        let speed = if own.flees > 0 { own.runs } else { own.walks };
        let mut way = Vec3::ZERO;
        if let Some(walker) = self.world.get_mut::<Walker>(who) {
            walker.speed = speed;
            walker.goal = goal.map(Goal::Point).or(walker.goal);
            way = walker.wanted;
        }
        if let Some(character) = self.world.get_mut::<Character>(who) {
            character.walk = way;
        }
        if own.rest == 120 && way.length() < 0.1 {
            moves::play(&mut self.world, step, who, &["eat", "look"], 0.3);
        }
        self.world.insert(who, own);
    }

    /// Foes that still come or live.
    pub fn foes_left(&self) -> usize {
        self.world.first::<Waves>().map_or(0, |(_, own)| own.left())
    }
}
