//! What the ranger can do: bow, embers and the storm, and the gifts that make him stronger.
use super::camp::TUNE;
use super::state::{Command, State};
use crate::kit::health::{self, Ailment, Blow, Health, Hit};
use crate::kit::shoot::{Gun, Mode, Shot};
use crate::kit::top_down::TopDown;
use crate::kit::{enemy::Enemy, numbers};
use agentengine_game::Toward;
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;

pub static GIFTS: Tuning<Gifts> = Tuning::new("assets/gifts.toml", include_str!("../assets/gifts.toml"));

#[derive(Clone, Debug, Default, Reflect)]
pub struct Gifts {
    pub gifts: Vec<Gift>,
}
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Gift {
    pub name: String,
    pub text: String,
    pub icon: String,
    #[reflect(min = 1)]
    pub most: u32,
    /// The component that somebody in the world must have.
    pub needs: String,
    pub adds: Power,
}

/// Ticks until the axe is down.
const CHOPS: u32 = 21;

macro_rules! power {
    ($($name:ident)+) => {
        /// What gifts add. `assets/gifts.toml` tells what each number means.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
        #[reflect(default)]
        pub struct Power {
            $(pub $name: f32,)+
        }
        impl Power {
            fn add(&mut self, more: &Self) {
                $(self.$name += more.$name;)+
            }
        }
    };
}
power! {
    harm haste arrows through burns chills kills run health herbs embers blast storm loads logs light fence dog
}

/// Slowed down by the cold, for so many ticks.
#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Chilled {
    pub ticks: u32,
    pub run: f32,
}

impl State {
    /// Three cards that the ranger can still use.
    pub fn deal(&mut self) {
        let has_dog = self.world.first::<super::wild::Dog>().is_some_and(|(_, dog)| dog.free);
        let count = |gift: &Gift| self.run.gifts.iter().filter(|name| **name == gift.name).count() as u32;
        let free = |gift: &&Gift| count(gift) < gift.most && (gift.needs.is_empty() || has_dog);
        let mut names: Vec<String> = GIFTS.get().gifts.iter().filter(free).map(|gift| gift.name.clone()).collect();
        self.run.random.shuffle(&mut names);
        names.truncate(3);
        (self.run.cards, self.run.lie) = (names, 0);
    }

    pub fn pick(&mut self, step: &mut Step<Command>, card: usize) {
        // Whoever still holds the bow has not chosen yet.
        let Some(name) = self.run.cards.get(card).filter(|_| self.run.lie > 15).cloned() else { return };
        self.run.cards.clear();
        step.sound("level-up", ());
        if self.run.level.is_empty() {
            self.run.level = name;
            return self.start_level(step);
        }
        let Some(gift) = GIFTS.get().gifts.iter().find(|gift| gift.name == name) else { return };
        self.run.power.add(&gift.adds);
        self.run.gifts.push(name);
        if gift.adds.health > 0. {
            self.heal(step, gift.adds.health);
        }
        if gift.adds.fence > 0. {
            self.mend_all();
        }
        step.log(json!({"gift": gift.name}));
    }

    pub fn heal(&mut self, step: &mut Step<Command>, points: f32) {
        let Some(who) = self.player() else { return };
        let most = TUNE.get().ranger.health + self.run.power.health;
        if let Some(health) = self.world.get_mut::<Health>(who) {
            health.most = most;
            let given = health.heal(points);
            if given >= 1. {
                numbers::heal(&mut self.world, step.tick, who, given);
            }
        }
    }

    pub fn eat_herb(&mut self, step: &mut Step<Command>) {
        let who = self.player();
        let is_whole = who.and_then(|who| self.world.get::<Health>(who)).is_none_or(|own| own.lost < 1.);
        if self.run.herbs == 0 || is_whole {
            step.sound("refuse", ());
            return;
        }
        self.run.herbs -= 1;
        self.heal(step, TUNE.get().ranger.herb);
        self.plays(step, "drink");
        let at = self.at(who);
        step.sound("heal", at);
        step.effect(&mut self.world, "pickup-taken", at + Vec3::UP);
    }

    /// Where the ranger points: before whom is near that line, or as far as the pointer is.
    fn aim(&self, who: Entity) -> Vec3 {
        let feet = self.at(Some(who));
        let hand = feet + Vec3::UP * 1.1;
        let ahead = self.world.global(who).basis * Vec3::FORWARD;
        let to = self.world.get::<TopDown>(who).and_then(|own| own.at).unwrap_or(hand + ahead * 9.);
        let level = |way: Vec3| Vec3::new(way.x, 0., way.z);
        let way = level(to - hand);
        let near = |foe: Entity, own: &Health| {
            let middle = health::middle(&self.world, foe);
            let (off, far) = (way.angle_to(level(middle - hand)), level(middle - hand).length());
            // A foe is a wide target when it is near.
            let is_meant = !own.is_down() && own.team != "us" && far < 22. && off < 0.1 + 0.6 / far.max(1.);
            // Where it will be when the arrow is there.
            let runs = self.world.get::<Character>(foe).map_or(Vec3::ZERO, |own| level(own.velocity));
            is_meant.then_some((off, middle + runs * (far / f64::from(TUNE.get().ranger.arrow))))
        };
        let foes = self.world.all::<Health>().filter(|(foe, _)| self.world.has::<Character>(*foe));
        let foes = foes.filter_map(|(foe, own)| near(foe, own));
        foes.min_by(|one, other| one.0.total_cmp(&other.0)).map_or(to, |(_, middle)| middle)
    }

    /// Once in each tick, before all others move.
    pub fn ranger(&mut self, step: &mut Step<Command>) {
        let tune = TUNE.get();
        let shoots = std::mem::take(&mut self.run.shoots);
        let Some(who) = self.player() else { return };
        let power = self.run.power;
        self.run.ember = self.run.ember.saturating_sub(1);
        let aim = self.aim(who);
        let feet = self.at(Some(who));
        let wades = step.water(&self.world, feet).is_some_and(|water| water.height > feet.y() + 0.2);
        if let Some(own) = self.world.get_mut::<TopDown>(who) {
            let slow = if shoots { tune.ranger.aims } else { 1. } * if wades { 0.7 } else { 1. };
            own.legs.run = tune.ranger.run * (1. + power.run) * slow;
            own.legs.dodge = tune.ranger.dodge * (1. + power.run);
            // Whoever goes too far comes back by himself.
            let at = self.world.global(who).origin;
            if at.length() > f64::from(tune.reach) {
                let own = self.world.get_mut::<TopDown>(who);
                let out = at.normalized();
                own.into_iter().for_each(|own| own.wish.way -= out * own.wish.way.dot(out).max(0.) + out * 0.2);
            }
        }
        for bow in self.world.children(who).to_vec() {
            let Some(gun) = self.world.get_mut::<Gun>(bow) else { continue };
            let ticks = (tune.ranger.draw / (1. + power.haste)).round() as u32;
            gun.harm = tune.ranger.harm * (1. + power.harm);
            gun.mode = Mode::Drawn(ticks);
            gun.at = Toward::Point(aim);
            gun.ailment = (power.burns > 0.).then(|| Ailment {
                kind: "fire".into(),
                harm: power.burns,
                seconds: 3.,
                by: Some(who),
            });
            // Drawn to the end it shoots by itself, so whoever holds the key shoots again and again.
            gun.wish = shoots && gun.now.drawn < ticks;
        }
        self.fall(step, who);
        self.swing_axe(step, who);
        let mut warm = Vec::new();
        self.world.each::<(&mut Chilled, &mut Enemy)>(|foe, (own, enemy)| {
            own.ticks = own.ticks.saturating_sub(1);
            enemy.run = own.run * if own.ticks > 0 { 0.5 } else { 1. };
            warm.extend((own.ticks == 0).then_some(foe));
        });
        for foe in warm {
            self.world.remove::<Chilled>(foe);
        }
    }

    /// While he chops he looks at the tree, and has the axe in his hand.
    fn swing_axe(&mut self, step: &mut Step<Command>, who: Entity) {
        let chops = self.run.chops.filter(|(tree, ticks)| *ticks < 50 && self.world.contains(*tree));
        self.run.chops = chops.map(|(tree, ticks)| (tree, ticks + 1));
        if let Some(axe) = self.world.find("player.axe") {
            if chops.is_some() {
                self.world.remove::<Hidden>(axe);
            } else {
                self.world.insert(axe, Hidden {});
            }
        }
        let Some((tree, ticks)) = chops else { return };
        let to = self.at(Some(tree));
        if let Some(own) = self.world.get_mut::<TopDown>(who) {
            own.wish.at = Some(to);
        }
        if ticks == CHOPS {
            self.split(step, tree);
        }
    }

    /// The pot flies in a curve to where the pointer is.
    pub fn throw_ember(&mut self, step: &mut Step<Command>) {
        let Some(who) = self.player().filter(|_| !self.menus.is_paused()) else { return };
        if self.run.ember > 0 {
            step.sound("refuse", ());
            return;
        }
        let (tune, power) = (&TUNE.get().ember, self.run.power);
        let hand = self.at(Some(who)) + Vec3::UP * 1.3;
        let aim = self.aim(who);
        let way = (aim - hand).limit_length(14.);
        let (falls, seconds) = (12., (way.length() / f64::from(tune.speed)).max(0.25));
        let place = Transform::at(hand + way.normalized() * 0.5);
        let Some(pot) = step.spawn(&mut self.world, "shots/fire", "", place) else { return };
        if let Some(shot) = self.world.get_mut::<Shot>(pot) {
            shot.falls = falls;
            shot.velocity = way / seconds + Vec3::UP * (f64::from(falls) * seconds * 0.5);
            shot.blast = tune.blast * (1. + power.blast);
            shot.ailment = Some(Ailment { kind: "fire".into(), harm: 5., seconds: 3., by: Some(who) });
            shot.blow = Blow {
                by: Some(who),
                harm: tune.harm * (1. + power.harm),
                kind: "fire".into(),
                push: way.normalized() * 5.,
                ..Blow::default()
            };
        }
        self.run.ember = (tune.rest * 60. / (1. + power.embers)) as u32;
        self.plays(step, "throw");
        step.sound("fireball", hand);
    }

    pub fn call_storm(&mut self, step: &mut Step<Command>) {
        let Some(who) = self.player().filter(|_| self.run.falls.is_none() && !self.menus.is_paused()) else { return };
        if self.run.storm < 1. {
            step.sound("refuse", ());
            return;
        }
        let feet = self.at(Some(who));
        let to = feet + (self.aim(who) - feet).limit_length(13.);
        let at = step.ground(&self.world, to).map_or(to, |ground| ground.at);
        self.run.storm = 0.;
        self.run.falls = Some((at, 0));
        self.plays(step, "cheer");
        step.sound("power", feet);
        step.decal(&mut self.world, "storm", at, Vec3::UP, TUNE.get().storm.radius * 2.);
    }

    /// One arrow of the storm after the other.
    fn fall(&mut self, step: &mut Step<Command>, who: Entity) {
        let Some((at, ticks)) = self.run.falls else { return };
        let tune = &TUNE.get().storm;
        self.run.falls = Some((at, ticks + 1));
        if ticks < 24 || ticks % 3 != 0 {
            return;
        }
        let random = &mut self.run.random;
        let off =
            Vec2::from_angle(random.range(0., std::f64::consts::TAU)) * f64::from(tune.radius) * random.unit().sqrt();
        let to = at + Vec3::new(off.x, 0., off.y);
        let from = to + Vec3::new(-2.5, 13., 1.5);
        let way = (to - from).normalized();
        let place = Transform::at(from).look_at(to);
        if let Some(arrow) = step.spawn(&mut self.world, "valley/arrow", "", place)
            && let Some(shot) = self.world.get_mut::<Shot>(arrow)
        {
            shot.velocity = way * 38.;
            shot.sticks = 1.6;
            let harm = tune.harm * (1. + self.run.power.harm);
            shot.blow = Blow { by: Some(who), harm, kind: "storm".into(), push: way * 2., ..Blow::default() };
        }
        if ticks % 9 == 0 {
            step.shake(&mut self.world, 0.18, to);
        }
        if (ticks - 24) / 3 + 1 >= tune.arrows + self.run.power.storm as u32 {
            self.run.falls = None;
        }
    }

    /// What follows from the blows of this tick: more arrows, frost, the storm, and the end.
    pub fn after_hits(&mut self, step: &mut Step<Command>, hits: &[Hit]) {
        let Some(who) = self.player() else { return };
        let power = self.run.power;
        self.light_arrows(who);
        // A new arrow has others beside it. While the world stands still it stays new.
        let stands = step.is_frozen(&self.world);
        let is_new = |shot: &Shot| shot.age == 0 && shot.blow.by == Some(who) && shot.blast == 0. && shot.falls < 11.;
        let new: Vec<(Entity, Shot)> = self
            .world
            .all::<Shot>()
            .filter(|(_, shot)| !stands && is_new(shot))
            .map(|(one, shot)| (one, shot.clone()))
            .collect();
        for (arrow, mut shot) in new {
            shot.blow.harm *= TUNE.get().ranger.second;
            for i in 1..=power.arrows as u32 {
                let side = if i % 2 == 0 { -1. } else { 1. } * f64::from(i.div_ceil(2)) * 0.11;
                let velocity = Quat::from_axis_angle(Vec3::UP, side) * shot.velocity;
                self.shoot_on(step, self.at(Some(arrow)), velocity, shot.clone());
            }
        }
        for hit in hits {
            if hit.is_death() && hit.blow.to == Some(who) {
                self.lose(step);
            }
            let Some(foe) = hit.blow.to.filter(|_| hit.blow.by == Some(who) && hit.is_hurt()) else { continue };
            self.run.storm = (self.run.storm + hit.taken * (1. + power.loads) / TUNE.get().storm.loads).min(1.);
            if hit.is_death() && self.world.has::<Enemy>(foe) {
                self.run.felled += 1;
                self.heal(step, power.kills);
            }
            if power.chills > 0. && !hit.slow {
                let run = self.world.get::<Chilled>(foe).map(|own| own.run);
                if let Some(run) = run.or_else(|| self.world.get::<Enemy>(foe).map(|own| own.run)) {
                    self.world.insert(foe, Chilled { ticks: (power.chills * 60.) as u32, run });
                    step.effect(&mut self.world, "hit-ice", hit.blow.at);
                }
            }
            if !hit.slow {
                self.go_through(step, hit, power.through as usize);
            }
        }
    }

    /// Arrows that fly through the fire burn.
    fn light_arrows(&mut self, who: Entity) {
        let Some(fire) = self.world.find("fire").filter(|_| self.fuel() > 0.) else { return };
        let to = self.at(Some(fire));
        let cold = |shot: &Shot| shot.ailment.is_none() && shot.blow.by == Some(who) && shot.velocity != Vec3::ZERO;
        let arrows: Vec<(Entity, f64)> = self
            .world
            .all::<Shot>()
            .filter(|(_, own)| cold(own))
            .map(|(one, own)| (one, own.velocity.length()))
            .collect();
        for (arrow, speed) in arrows {
            let way = self.at(Some(arrow)) - to;
            // It must not fly over the flames between two ticks.
            if Vec3::new(way.x, 0., way.z).length() > 0.6 + speed * Tick::DT * 0.5 || way.y > 2.2 {
                continue;
            }
            if let Some(shot) = self.world.get_mut::<Shot>(arrow) {
                let ailment = Ailment { kind: "fire".into(), harm: TUNE.get().fire.arrows, seconds: 3., by: Some(who) };
                shot.ailment = Some(ailment);
            }
            let burns = Emitter { effect: "arrow-fire".into(), ..Emitter::default() };
            self.world.insert(arrow, burns);
        }
    }

    /// Behind whom it has hit the arrow flies on, a little weaker. Its kind has a `-` for each whom it went through.
    fn go_through(&mut self, step: &mut Step<Command>, hit: &Hit, most: usize) {
        let way = Vec3::new(hit.blow.push.x, 0., hit.blow.push.z).normalized();
        let is_arrow = hit.blow.kind.chars().all(|sign| sign == '-');
        if way == Vec3::ZERO || !is_arrow || hit.blow.kind.len() >= most {
            return;
        }
        let kind = format!("{}-", hit.blow.kind);
        let shot =
            Shot { blow: Blow { to: None, kind, harm: hit.blow.harm * 0.75, ..hit.blow.clone() }, ..Shot::default() };
        self.shoot_on(step, hit.blow.at + way * 1.1, way * 30., shot);
    }

    fn shoot_on(&mut self, step: &mut Step<Command>, from: Vec3, velocity: Vec3, shot: Shot) -> Option<Entity> {
        let arrow = step.spawn(&mut self.world, "valley/arrow", "", Transform::at(from).look_at(from + velocity))?;
        let own = self.world.get_mut::<Shot>(arrow)?;
        (own.velocity, own.blow, own.ailment) = (velocity, shot.blow, shot.ailment);
        Some(arrow)
    }
}
