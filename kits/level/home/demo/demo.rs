//! Somebody walks through a house, sits down, opens the fridge and turns lamps off.
use crate::kit::top_down::{self, Wish};
use crate::kit::{doors, home, pickup};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Use,
}

impl Game for Demo {
    const NAME: &str = "home";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        pickup::keys(&mut settings.bindings);
        top_down::keys(&mut settings.bindings);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("level/home")?, physics: Physics::default() })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => {
                    // Whoever sits stands up when he wants to walk.
                    if wish.way.length() > 0.5
                        && let Some(player) = self.world.find("player")
                    {
                        home::rise(&mut self.world, player);
                    }
                    wish.give(&mut self.world);
                }
                Command::Use => {
                    if let Some(player) = self.world.find("player") {
                        pickup::touch(&mut self.world, player);
                    }
                }
            }
        }
        // After a moment the friend sits down in the nearest chair.
        if step.tick.0 == 60
            && let Some(friend) = self.world.find("friend")
            && let Some(chair) = home::nearest(&self.world, friend)
        {
            home::touch(&mut self.world, step, friend, chair);
        }
        doors::step(&mut self.world, step, &self.physics);
        let told = top_down::step(&mut self.world, step);
        home::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        top_down::show(&mut self.world, step, &told);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.pressed("use") {
            send.push(Command::Use);
        }
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        let Some(player) = self.world.find("player") else { return };
        pickup::prompt(&self.world, player, ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::home::{Seat, Sitting};

    fn state(play: &Play<Demo>) -> String {
        let world = &play.game().world;
        let animator = world.get::<Animator>(world.find("player").unwrap()).unwrap();
        animator.current().map(|playing| playing.state.to_string()).unwrap_or_default()
    }

    fn names(play: &Play<Demo>, part: &str) -> Vec<String> {
        let world = &play.game().world;
        world.all::<Transform>().map(|(it, _)| world.label(it)).filter(|name| name.contains(part)).collect()
    }

    /// Boards cover only what one sees from the garden, and those of the floor go on from cell to cell.
    #[test]
    fn the_house_is_whole() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.check()?;
        let skins = names(&play, "-skin-");
        let is_outside = |name: &&String| ["-r1-", "-r7-", "-c1-", "-c9-"].iter().any(|edge| name.contains(edge));
        assert!(skins.len() > 20, "{}", skins.len());
        assert_eq!(skins.iter().filter(is_outside).count(), skins.len(), "{skins:?}");
        let world = &play.game().world;
        for name in names(&play, "house.floor-") {
            let front = world.global(world.find(&name).unwrap()).basis * Vec3::FORWARD;
            assert!((front - Vec3::FORWARD).length() < 1e-6, "{name}");
        }
        Ok(())
    }

    /// Out of the kitchen and through the door into the bedroom, on foot. The friend has a seat of his own.
    #[test]
    fn walks_through_the_house() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(300);
        let world = &play.game().world;
        let friend = world.find("friend").unwrap();
        let chair = world.get::<Sitting>(friend).and_then(|own| own.seat).unwrap();
        assert_eq!(world.label(chair), "house.sitting.chair");
        // Beside the friend another seat is the nearest one, or none.
        let player = world.find("player").unwrap();
        assert_ne!(home::nearest(world, player), Some(chair));
        play.axis("right", 1.).step(17).axis("right", 0.).axis("ahead", 1.);
        play.until(200, |game| game.world.global(player).origin.z < -3.)?;
        Ok(())
    }

    /// The lamp of the desk goes out, and shines again as before.
    #[test]
    fn a_lamp_goes_out() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(2);
        let world = &mut play.game_mut().world;
        let (player, light) = (world.find("player").unwrap(), world.find("house.desk.lamp.light").unwrap());
        let before = world.get::<Light>(light).unwrap().energy;
        let at = world.global(light).origin;
        world.get_mut::<Transform>(player).unwrap().position = Vec3::new(at.x + 1.1, 4.1, at.z + 0.3);
        let mut energies = Vec::new();
        for _ in 0..2 {
            play.step(4).press("use").step(4);
            energies.push(play.game().world.get::<Light>(light).unwrap().energy);
        }
        assert_eq!(energies, [0., before]);
        Ok(())
    }

    /// The player sits on every seat of the house, from beside it, and walks away again.
    #[test]
    fn sits_everywhere() {
        let mut play = Play::<Demo>::new(1).unwrap();
        let friend = play.game().world.find("friend").unwrap();
        play.game_mut().world.despawn(friend);
        play.step(2);
        let world = &play.game().world;
        let player = world.find("player").unwrap();
        let seats: Vec<(Entity, Seat)> = world.all::<Seat>().map(|(it, seat)| (it, seat.clone())).collect();
        assert!(seats.len() > 10, "{}", seats.len());
        for (it, seat) in seats {
            for place in &seat.places {
                let there = play.game().world.global(it);
                let name = play.game().world.label(it);
                let to = there.basis * *place + there.origin;
                let far = if seat.lies { 1.2 } else { 0.95 };
                let aside = there.basis * Vec3::new(if place.x < 0. { -far } else { far }, 0., 0.);
                let at = Vec3::new(to.x + aside.x, there.origin.y, to.z + aside.z);
                // Somebody who wants to sit looks at the seat, and not at the lamp beside it.
                let flat = Vec3::new(to.x, at.y, to.z);
                *play.game_mut().world.get_mut::<Transform>(player).unwrap() = Transform::at(at).look_at(flat);
                play.step(4);
                assert_eq!(home::nearest(&play.game().world, player), Some(it), "{name}");
                play.press("use").step(180);
                let world = &play.game().world;
                let (off, state) = ((world.global(player).origin - to).length(), state(&play));
                assert!(off < 0.03, "{name}: {off}");
                assert_eq!(state, if seat.lies { "sleeping" } else { "sitting" }, "{name}");
                play.axis("ahead", -1.).step(6).axis("ahead", 0.).step(150);
                let world = &play.game().world;
                assert!(!world.has::<Sitting>(player), "{name}");
                assert!(world.get::<Character>(player).unwrap().on_ground, "{name}");
                assert!((world.global(player).origin.y - there.origin.y).abs() < 0.1, "{name}");
            }
        }
    }
}
