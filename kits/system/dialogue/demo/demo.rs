//! A fire in the evening, and two people who talk to whoever comes near.
use crate::kit::dialogue::{self, Dialogue, Wish};
use crate::kit::third_person;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub dialogue: Dialogue,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(third_person::Wish),
    Look(Gaze),
    Talk(Wish),
}

impl Game for Demo {
    const NAME: &str = "dialogue";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "One map less".into();
        third_person::keys(&mut settings.bindings);
        dialogue::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("system/dialogue")?, physics: Physics::default(), dialogue: Dialogue::new(start) })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        send.extend(self.dialogue.read(&self.world, input).into_iter().map(Command::Talk));
        if self.dialogue.holds() {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(third_person::Wish::read(&self.world, input).map(Command::Move));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Talk(wish) => self.dialogue.wish(wish),
            }
        }
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        self.dialogue.step(&mut self.world, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        send.extend(self.dialogue.ui(&self.world, ui).into_iter().map(Command::Talk));
    }
    fn draw(&self, frame: &mut Frame) {
        self.dialogue.draw(&self.world, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::dialogue::{Doing, Habits, Show, Speaker};

    fn begun() -> Play<Demo> {
        let mut play = Play::new(1).unwrap();
        play.step(30).press("talk").step(2);
        play
    }
    /// Read on until there is something to choose or the talk is over. What was said comes back.
    fn read(play: &mut Play<Demo>) -> Vec<String> {
        let before = play.game().dialogue.said.len();
        for _ in 0..60 {
            let Some(now) = &play.game().dialogue.now else { break };
            if now.doing == Doing::Asks {
                break;
            }
            play.press("talk_next").step(2);
        }
        play.game().dialogue.said[before..].iter().map(|one| format!("{}: {}", one.name, one.text)).collect()
    }
    fn front(play: &Play<Demo>) -> &str {
        let world = &play.game().world;
        let best = world.all::<Camera>().max_by_key(|(_, camera)| camera.priority);
        best.and_then(|(entity, _)| world.name(entity)).unwrap()
    }

    #[test]
    fn letters_come_one_after_the_other_with_a_voice_and_wait_after_a_sentence() {
        let mut play = begun();
        let letters = |play: &Play<Demo>| play.game().dialogue.now.as_ref().unwrap().letters;
        assert!(letters(&play) < 3.);
        let mut last = 0.;
        let mut waits = 0;
        play.until(400, |game| game.dialogue.now.as_ref().unwrap().letters >= 14.).unwrap();
        // "There you are!" has 14 letters.
        for _ in 0..30 {
            waits += i32::from(last == letters(&play));
            last = letters(&play);
            play.step(1);
        }
        assert!((14..24).contains(&waits), "{waits} ticks of silence");
        assert!(play.log().is_empty(), "{:?}", play.log());
        let voice = play.sounds().iter().filter(|name| **name == "ui/letter").count();
        assert!((2..9).contains(&voice), "{voice} sounds for three words");
        play.press("talk_next").step(2);
        assert_eq!(play.game().dialogue.now.as_ref().unwrap().doing, Doing::Rests, "all of it at once");
        play.step(300);
        assert_eq!(play.game().dialogue.now.as_ref().unwrap().doing, Doing::Rests, "it waits for the reader");
        play.check().unwrap();
    }

    #[test]
    fn both_turn_to_each_other_the_camera_comes_and_all_is_as_before_at_the_end() {
        let mut play = begun();
        play.step(80);
        let world = &play.game().world;
        let [you, fenn] = ["player", "fenn"].map(|name| world.global(world.find(name).unwrap()));
        let way = (fenn.origin - you.origin).normalized();
        assert!((you.basis * Vec3::FORWARD).dot(way) > 0.96 && (fenn.basis * Vec3::FORWARD).dot(way) < -0.96);
        assert_eq!(front(&play), "dialogue-camera");
        assert!(play.shows("There you are!").unwrap());
        let before = you.origin;
        play.axis("ahead", 1.).step(30).axis("ahead", 0.);
        let world = &play.game().world;
        assert!(
            (world.global(world.find("player").unwrap()).origin - before).length() < 0.01,
            "the keys mean the talk"
        );
        read(&mut play);
        play.send(Command::Talk(Wish::Leave)).step(1);
        read(&mut play);
        play.step(60);
        assert!(play.game().dialogue.now.is_none());
        assert_eq!(front(&play), "camera");
        let world = &play.game().world;
        let turns = world.component(world.find("player").unwrap(), "turns").unwrap().to_value();
        assert!(turns.get("at").is_none_or(|at| *at == json!("walk")), "{turns}");
        play.axis("ahead", 1.).step(40).axis("ahead", 0.);
        let world = &play.game().world;
        assert!(
            (world.global(world.find("player").unwrap()).origin - before).length() > 0.5,
            "and now they walk again"
        );
    }

    #[test]
    fn the_key_that_talks_takes_the_choice_with_the_focus() {
        let mut play = begun();
        read(&mut play);
        let asks = |play: &Play<Demo>| play.game().dialogue.now.as_ref().is_some_and(|now| now.doing == Doing::Asks);
        // Once too often.
        play.step(2).press("e").step(4);
        assert!(asks(&play));
        play.step(30).press("down").step(2).press("e").step(4);
        assert!(!asks(&play), "{}", play.ui().unwrap());
        assert_eq!(play.game().dialogue.now.as_ref().map(|now| now.line.who.as_str()), Some("fenn"));
    }

    #[test]
    fn choices_by_number_by_click_and_locked_ones() {
        let mut play = begun();
        let said = read(&mut play);
        assert_eq!(said, ["Gus: I heard that.", "Fenn: You were ~meant~ to."]);
        let choices = |play: &Play<Demo>| play.game().dialogue.now.as_ref().unwrap().choices.len();
        assert_eq!(choices(&play), 5);
        play.send(Command::Talk(Wish::Choose(3))).step(5);
        assert_eq!(choices(&play), 5, "nobody has asked for the way yet");
        play.press("2").step(5);
        let said = read(&mut play);
        assert!(said.is_empty(), "the line was there after the choice: {said:?}");
        assert_eq!(choices(&play), 4, "a question for once is gone");
        play.click("talk/choice-0").unwrap().step(3);
        let said = read(&mut play).join("\n");
        assert!(said.contains("Gus: There was a cheese on it. Drawn. *Very* well drawn."), "{said}");
        play.send(Command::Talk(Wish::Choose(1))).step(2);
        read(&mut play);
        // Now it is open, and it ends the talk.
        play.press("3").step(3);
        read(&mut play);
        play.step(5);
        assert!(play.game().dialogue.now.is_none());
        play.check().unwrap();
    }

    #[test]
    fn what_was_said_can_be_read_again() {
        let mut play = begun();
        read(&mut play);
        play.press("talk_history").step(3);
        assert!(play.game().dialogue.reads && play.shows("There you are!").unwrap());
        play.check().unwrap();
        play.click("said/back").unwrap().step(3);
        assert!(!play.game().dialogue.reads && play.game().dialogue.now.is_some());
    }

    #[test]
    fn they_say_something_by_themselves_and_not_while_somebody_talks() {
        let mut play = Play::<Demo>::new(3).unwrap();
        play.until(600, |game| !game.dialogue.shouts.is_empty()).unwrap();
        play.until(600, |game| game.dialogue.shouts.is_empty()).unwrap();
        play.press("talk").step(1200);
        assert!(play.game().dialogue.shouts.is_empty());
        // Far away nobody is heard.
        let mut play = Play::<Demo>::new(3).unwrap();
        play.set("world/player/transform/position/z", 30.).unwrap();
        play.step(1200);
        assert!(play.game().dialogue.shouts.is_empty());
    }

    #[test]
    fn a_reader_who_is_fast_a_talk_that_goes_on_alone_and_bubbles() {
        let mut play = begun();
        play.hold("talk_fast");
        let fast = play.until(3000, |game| game.dialogue.now.as_ref().unwrap().doing == Doing::Asks).unwrap();
        play.release("talk_fast");
        let mut play = begun();
        play.send(Command::Talk(Wish::Habits(Habits { auto: true, size: 1.3, ..Habits::default() })));
        play.game_mut().dialogue.show = Show::Bubble;
        play.step(40);
        assert!(!play.shows("There you are!").unwrap(), "it stands over the head and is no widget");
        let alone = play.until(3000, |game| game.dialogue.now.as_ref().unwrap().doing == Doing::Asks).unwrap();
        assert!(fast * 3 < alone, "{fast} and {alone} ticks");
        assert_eq!(play.kept::<Habits>("dialogue").unwrap().unwrap().size, 1.3);
        play.check().unwrap();
    }

    #[test]
    fn a_wrong_talk_is_a_fault_and_ends_nothing() {
        let mut play = Play::<Demo>::new(1).unwrap();
        play.send(Command::Talk(Wish::Begin("camp/fen".into()))).step(2);
        assert!(play.log().iter().any(|line| line.contains("fenn")), "{:?}", play.log());
        assert!(play.game().dialogue.now.is_none());
        // Nobody in particular tells a story, and a name without an entity is only a name.
        let gus = play.game().world.find("gus").unwrap();
        play.game_mut().world.get_mut::<Speaker>(gus).unwrap().talk = String::new();
        play.send(Command::Talk(Wish::Talk(gus))).step(2);
        assert!(play.game().dialogue.now.is_none(), "he has nothing to say");
    }
}
