//! A glade with things that lie around, a chest and somebody to talk to.
use crate::kit::pickup::{self, Pickup, Usable};
use crate::kit::third_person::{self, Wish};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;
use agentengine_game::{Spot, animation::Animator};
use std::collections::BTreeMap;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What the hero has, by name.
    pub has: BTreeMap<String, u32>,
    /// What was used last, and when.
    pub used: Option<(Entity, u64)>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    /// Whatever is nearest: open, talk, take.
    Use,
}

impl Game for Demo {
    const NAME: &str = "pickup";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Lost and found".into();
        third_person::keys(&mut settings.bindings);
        pickup::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("system/pickup")?;
        Ok(Self { world, physics: Physics::default(), has: BTreeMap::new(), used: None })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.pressed("use") {
            send.push(Command::Use);
        }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Use => {
                    let hero = self.world.find("hero");
                    self.used = hero.and_then(|hero| pickup::touch(&mut self.world, hero)).map(|it| (it, step.tick.0));
                    self.answer(step);
                }
            }
        }
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        for taken in pickup::step(&mut self.world, step) {
            *self.has.entry(taken.what).or_default() += taken.count;
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn ui(&self, ui: &mut Ui, _send: &mut Vec<Command>) {
        if let Some(hero) = self.world.find("hero") {
            pickup::prompt(&self.world, hero, ui);
        }
        if self.has.is_empty() {
            return;
        }
        ui.anchor(Anchor::TopLeft).offset(18, 16).id("has").panel(|ui| {
            for (what, count) in &self.has {
                ui.strong().label(format!("{count}  {}", what.replace('-', " ")));
            }
        });
    }
}

impl Demo {
    /// The chest throws out what is in it, once.
    fn answer(&mut self, step: &mut Step<Command>) {
        let Some(chest) = self.world.find("chest") else { return };
        if pickup::answer(&mut self.world, chest).is_none() {
            return;
        }
        self.world.get_mut::<Animator>(chest).unwrap().play("open", 0.);
        self.world.get_mut::<Usable>(chest).unwrap().on = false;
        step.sound("chest-open", self.world.global(chest).origin);
        let all = [("coin", 10), ("crown", 1), ("coin", 5)].map(|(what, count)| (what.to_owned(), count));
        let place = self.world.global(chest);
        let before = place.origin - place.basis.z() * 0.9;
        for thing in pickup::scatter(&mut self.world, step, &all, Spot::Space(before), 3) {
            let own = self.world.get_mut::<Pickup>(thing).unwrap();
            own.look = format!("treasure/{}", own.what);
            own.lies.scale = Vec3::splat(1.3);
        }
    }
}

#[cfg(test)]
fn place(play: &mut Play<Demo>, x: f32, z: f32) -> Entity {
    let world = &mut play.game_mut().world;
    let hero = world.find("hero").unwrap();
    // He looks away from the camera, to -Z.
    *world.get_mut::<Transform>(hero).unwrap() = Transform::at(Vec3::new(x, 0.05, z));
    hero
}
#[cfg(test)]
fn thing<'a>(play: &'a Play<Demo>, name: &str) -> &'a Pickup {
    let world = &play.game().world;
    world.get(world.find(name).unwrap()).unwrap()
}

#[test]
fn walking_over_it_takes_it_and_it_comes_again() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.axis("ahead", 1.).until(200, |game| game.has.contains_key("coin"))?;
    play.axis("ahead", 0.).step(40);
    assert_eq!((play.game().has["coin"], thing(&play, "coin-4").state), (1, pickup::State::Gone));
    assert!(play.sounds().contains(&"coin"));
    place(&mut play, 0., 6.);
    play.step(20 * 60);
    assert_eq!(thing(&play, "coin-4").state, pickup::State::Lies);
    // What comes only once is no longer in the world.
    place(&mut play, 0., -3.2);
    play.step(40);
    assert!(play.game().has["gem"] == 1 && play.game().world.find("ruby").is_none());
    Ok(())
}

#[test]
fn the_nearest_is_what_one_looks_at_and_only_a_key_takes_what_is_for_the_hand() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let hero = place(&mut play, 1.5, -3.6);
    play.step(30);
    let near = |play: &Play<Demo>| {
        let world = &play.game().world;
        pickup::nearest(world, hero).and_then(|it| world.name(it).map(str::to_owned))
    };
    assert!(near(&play).as_deref() == Some("sword") && !play.game().has.contains_key("sword"));
    assert!(play.shows("Longsword")?);
    play.press("use").step(3);
    assert!(play.game().has["sword"] == 1 && near(&play).as_deref() != Some("sword"));
    // The mage counts from her middle, a chest only from its front, and nobody through a wall of distance.
    place(&mut play, 3.4, -1.4);
    play.step(2);
    assert_eq!(near(&play).as_deref(), Some("mage"));
    place(&mut play, -3.9, -3.7);
    play.step(2);
    assert_eq!(near(&play), None);
    Ok(())
}

#[test]
fn a_chest_throws_things_that_wait_until_they_lie() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    place(&mut play, -2.4, -1.4);
    play.step(10).press("use").step(5);
    assert_eq!(play.game().has.get("crown"), None);
    let world = &play.game().world;
    let crown = world.all::<Pickup>().find(|(_, own)| own.what == "crown").unwrap().0;
    assert_ne!(pickup::shown(world, crown), crown);
    play.step(80);
    assert!(play.game().has["coin"] >= 5, "{:?}", play.game().has);
    Ok(())
}

#[test]
fn what_there_is_no_room_for_lies_there_until_one_has_gone_away() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    let hero = place(&mut play, 0., -3.);
    let world = &mut play.game_mut().world;
    let ruby = world.find("ruby").unwrap();
    world.get_mut::<Pickup>(ruby).unwrap().count = 9;
    let taken = pickup::give(world, ruby, hero).unwrap();
    pickup::refuse(world, &taken, 4);
    play.step(60);
    assert_eq!((play.game().has.get("gem"), thing(&play, "ruby").count), (None, 4));
    place(&mut play, 0., 3.);
    play.step(5);
    place(&mut play, 0., -3.);
    play.step(5);
    assert_eq!(play.game().has["gem"], 4);
    Ok(())
}
