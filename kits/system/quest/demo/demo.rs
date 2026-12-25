//! A village in which it has been five to seven since Tuesday. Everything that happens is in `dialogues/village.txt` and
//! in the two files of `quests`.
use crate::kit::clock::{self, Clock};
use crate::kit::dialogue::{self, Dialogue};
use crate::kit::pickup;
use crate::kit::quest::{self, News, Quests};
use crate::kit::story;
use crate::kit::third_person;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Length, Tone};

static THEME: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!("../../../ui/adventure/assets/ui/wood.toml"));

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub dialogue: Dialogue,
    pub quests: Quests,
    pub page: Page,
    /// The bell has rung, and the last page comes when all is said.
    pub rung: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Page {
    Title,
    #[default]
    None,
    Pause,
    End,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(third_person::Wish),
    Look(Gaze),
    Use,
    Talk(dialogue::Wish),
    Task(quest::Wish),
    Page(Page),
    /// The last word of the talk.
    TheEnd,
    Again,
}

impl Demo {
    fn waits(&self) -> bool {
        self.dialogue.holds() || self.quests.holds() || self.page != Page::None
    }
}

impl Game for Demo {
    const NAME: &str = "noon";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Five to Seven".into();
        settings.theme = Some(&THEME);
        third_person::keys(&mut settings.bindings);
        dialogue::keys(&mut settings.bindings);
        quest::keys(&mut settings.bindings);
        pickup::keys(&mut settings.bindings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("system/quest")?,
            physics: Physics::default(),
            dialogue: Dialogue::new(start),
            quests: Quests::default(),
            page: Page::Title,
            rung: false,
        })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.page != Page::None {
            return;
        }
        send.extend(self.dialogue.read(&self.world, input).into_iter().map(Command::Talk));
        if self.dialogue.holds() {
            return;
        }
        send.extend(self.quests.read(input).into_iter().map(Command::Task));
        if self.quests.holds() {
            return;
        }
        if input.pressed("use") {
            send.push(Command::Use);
        }
        if input.pressed("escape") || input.pressed("pad start") {
            send.push(Command::Page(Page::Pause));
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(third_person::Wish::read(&self.world, input).map(Command::Move));
    }

    fn step(&mut self, step: &mut Step<Command>) {
        let player = self.world.find("player");
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Use => drop(player.and_then(|who| pickup::touch(&mut self.world, who))),
                Command::Talk(wish) => self.dialogue.wish(wish),
                Command::Task(wish) => self.quests.wish(wish),
                Command::Page(page) => self.page = *page,
                Command::TheEnd => self.rung = true,
                Command::Again => match Self::new(&mut step.start(1, None)) {
                    Ok(new) => *self = Self { page: Page::None, ..new },
                    Err(fault) => step.fault(fault),
                },
            }
        }
        step.music(if self.dialogue.story.is(&self.world, "rung") { "victory" } else { "cheeky" });
        // The nearer the bell, the more of it plays.
        step.heat(self.quests.all.get("noon").map_or(0., |noon| noon.done.len() as f32 * 0.11));
        // Behind the first page and the last one the village lives.
        if self.page == Page::Pause {
            return;
        }
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);

        let told = self.dialogue.step(&mut self.world, step);
        // What a talk sends is a command of the game.
        for command in told.iter().filter_map(story::command::<Command>) {
            match command {
                Ok(Command::TheEnd) => self.rung = true,
                Ok(_) => {}
                Err(fault) => step.fault(fault),
            }
        }
        for taken in pickup::step(&mut self.world, step) {
            self.quests.count(&self.world, &taken.what, taken.count);
        }
        for news in self.quests.step(&mut self.world, step, &mut self.dialogue, &told) {
            if let News::Done(name) = news {
                step.log(format!("{name} is done"));
            }
        }

        // Five days are made up for in three seconds.
        if self.dialogue.story.is(&self.world, "rung") {
            self.world.each::<&mut Clock>(|_, clock| clock.hour += (12. - clock.hour).clamp(0., 1.8) * step.seconds);
        }
        clock::step(&mut self.world, step);
        if self.rung && !self.dialogue.is_open() && self.quests.notices.is_empty() {
            (self.rung, self.page) = (false, Page::End);
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn draw(&self, frame: &mut Frame) {
        if self.page == Page::None {
            self.quests.draw(&self.world, frame);
        }
        self.dialogue.draw(&self.world, frame);
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        match self.page {
            Page::None => {}
            Page::Title => return title(ui, send),
            Page::Pause => return self.pause(ui, send),
            Page::End => return self.end(ui, send),
        }
        send.extend(self.quests.ui(&self.world, ui).into_iter().map(Command::Task));
        send.extend(self.dialogue.ui(&self.world, ui).into_iter().map(Command::Talk));
        if let Some(player) = self.world.find("player").filter(|_| !self.waits()) {
            pickup::prompt(&self.world, player, ui);
        }
    }
}

fn title(ui: &mut Ui, send: &mut Vec<Command>) {
    let mut open = true;
    ui.width(520).modal("Five to Seven", &mut open, |ui| {
        ui.text_size(18).paragraph("It is Friday. It has been five to seven since Tuesday, and lunch is at noon.");
        ui.space(6);
        if ui.primary().autofocus().width(Length::Part(1.)).button("Good morning").clicked() {
            ui.close();
        }
    });
    if !open {
        send.push(Command::Page(Page::None));
    }
}

impl Demo {
    fn pause(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let mut open = true;
        ui.width(560).modal("Still five to seven", &mut open, |ui| {
            let high = (ui.size().y - 250.).min(440.);
            ui.max_height(high).scroll(|ui| {
                ui.gap(10).column(|ui| {
                    ui.preferences(&[Preference::Volume, Preference::Music]);
                    send.extend(self.dialogue.settings(ui).into_iter().map(Command::Talk));
                    ui.keys();
                });
            });
            if ui.primary().autofocus().button("Go on").clicked() {
                ui.close();
            }
        });
        if !open {
            send.push(Command::Page(Page::None));
        }
    }

    fn end(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let is_done = |quest: &str| self.quests.state(quest) == Some(quest::State::Done);
        let soup = match is_done("soup") {
            true => "The soup was three days late, and tasted of mushrooms, the edge of the wood, and relief.",
            false => "The soup was three days late. It would have liked a mushroom, but nobody mentioned it twice.",
        };
        let mut open = true;
        ui.width(600).modal("Lunch", &mut open, |ui| {
            ui.text_size(18).paragraph(soup);
            ui.text_size(18).paragraph(
                "Edda looked at the tower all afternoon, and it was always later. The tulips will come again. The Duchess \
                 has applied for the post of bell.",
            );
            ui.text_size(18).color(Tone::Accent).label("She has got it.");
            ui.space(6);
            ui.gap(10).row(|ui| {
                if ui.primary().autofocus().button("Stay for a walk").clicked() {
                    ui.close();
                }
                if ui.button("Tuesday again").clicked() {
                    send.push(Command::Again);
                }
            });
        });
        if !open {
            send.push(Command::Page(Page::None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::dialogue::Doing;
    use crate::kit::quest::{Progress, Quest, Sign, State};

    fn begun() -> Play<Demo> {
        let mut play = Play::new(1).unwrap();
        play.send(Command::Page(Page::None)).step(20);
        play
    }
    /// Stand before somebody or a thing, and look there.
    fn go(play: &mut Play<Demo>, to: &str) {
        let world = &play.game().world;
        let at = world.global(world.find(to).unwrap()).origin;
        let from = world.global(world.find("player").unwrap()).origin;
        let way = Vec3::new(from.x - at.x, 0., from.z - at.z).normalized();
        let near = at + way * 1.35;
        for (axis, value) in [("x", near.x), ("y", near.y + 0.1), ("z", near.z)] {
            play.set(&format!("world/player/transform/position/{axis}"), value).unwrap();
        }
        let yaw = f64::from(way.x).atan2(f64::from(way.z)).to_degrees();
        play.set("world/camera/rig/yaw", yaw).unwrap();
        play.step(12);
    }
    /// Go there, talk, and always take the choice with one of these words. What was said comes back.
    fn talk(play: &mut Play<Demo>, with: &str, choices: &[&str]) -> String {
        go(play, with);
        let before = play.game().dialogue.said.len();
        play.press("use").step(3);
        assert!(play.game().dialogue.now.is_some(), "{with} does not talk: {:?}", play.log());
        for _ in 0..80 {
            let Some(now) = &play.game().dialogue.now else { break };
            if now.doing != Doing::Asks {
                play.press("talk_next").step(2);
                continue;
            }
            let meant = now.choices.iter().position(|one| choices.iter().any(|word| one.text.contains(word)));
            let meant = meant
                .unwrap_or_else(|| panic!("{:?} {}", now.choices, play.game().dialogue.story.facts["quest"]["noon"]));
            play.send(Command::Talk(dialogue::Wish::Choose(meant as u32))).step(2);
        }
        assert!(play.game().dialogue.now.is_none(), "it never ends");
        play.step(2);
        play.game().dialogue.said[before..].iter().map(|one| format!("{}: {}\n", one.name, one.text)).collect()
    }
    /// The next tulip.
    fn pick(play: &mut Play<Demo>) {
        let there = ["tulip", "tulip-2", "tulip-3"].into_iter().find(|name| play.game().world.find(name).is_some());
        go(play, there.unwrap());
        play.press("use").step(50);
    }
    fn signs(play: &Play<Demo>) -> Vec<(String, Sign)> {
        let game = play.game();
        game.quests.marks.iter().map(|mark| (game.world.label(mark.at), mark.sign)).collect()
    }
    fn step_of(play: &Play<Demo>, quest: &str) -> String {
        play.game().dialogue.story.facts["quest"][quest]["step"].as_str().unwrap_or("").into()
    }

    #[test]
    fn noon_is_found_and_all_have_lunch() {
        let mut play = begun();
        assert_eq!(signs(&play), [("edda".to_owned(), Sign::New)]);
        assert!(!talk(&mut play, "bruno", &["When"]).contains("mushroom"), "he waits for the other one");
        assert!(talk(&mut play, "tower", &[]).contains("nothing on it"));
        let said = talk(&mut play, "edda", &["say that it is noon", "I will find"]);
        assert!(said.contains("looked at me") && said.contains("Ask Bruno"), "{said}");
        assert_eq!(play.game().quests.state("noon"), Some(State::Open));
        assert!(play.shows("Ask Bruno, who hears everything").unwrap(), "{}", play.ui().unwrap());
        assert_eq!(signs(&play), [("bruno".to_owned(), Sign::Waits)]);

        let said = talk(&mut play, "bruno", &["Have you heard", "Moo?", "What does it need"]);
        assert!(said.contains("First *ding*. Then *moo*."), "{said}");
        assert_eq!((step_of(&play, "noon").as_str(), step_of(&play, "soup").as_str()), ("duchess", "mushroom"));
        assert!(play.shows("0/3").unwrap() && play.shows("Something with taste").unwrap(), "{}", play.ui().unwrap());
        talk(&mut play, "duchess", &["May I have it"]);
        talk(&mut play, "duchess", &["Good day"]);
        assert_eq!(step_of(&play, "noon"), "pip");
        let said = talk(&mut play, "pip", &["What does she say", "Where are there"]);
        assert!(said.contains("At the moment."), "{said}");

        // Two are not three.
        pick(&mut play);
        pick(&mut play);
        assert_eq!(play.game().quests.bag.get("tulip"), Some(&2));
        assert!(play.shows("2/3").unwrap());
        assert!(talk(&mut play, "duchess", &[]).contains("She means *three*."));
        assert!(talk(&mut play, "edda", &["a duchess"]).contains("stand up straight"));
        pick(&mut play);
        assert_eq!(signs(&play).iter().find(|(_, sign)| *sign == Sign::Waits).unwrap().0, "duchess");
        let said = talk(&mut play, "duchess", &[]);
        assert!(said.contains("You have a bell now."), "{said}");
        assert_eq!(play.game().quests.bag.get("bell"), Some(&1));
        assert_eq!(play.game().quests.bag.get("tulip"), None, "she has eaten them");

        for mushroom in ["mushroom", "mushroom-2", "mushroom-3", "mushroom-4"] {
            if play.game().world.find(mushroom).is_some() {
                go(&mut play, mushroom);
                play.axis("ahead", 1.).step(30).axis("ahead", 0.).step(30);
            }
        }
        assert!(talk(&mut play, "bruno", &["I have eaten"]).contains("Ha?"));
        assert_eq!(play.game().quests.state("soup"), Some(State::Done));

        play.until(900, |game| game.quests.notices.is_empty()).unwrap();
        let said = talk(&mut play, "tower", &["Hang up"]);
        assert!(said.contains("It is *twelve*!") && said.contains("She says you are late."), "{said}");
        assert_eq!(play.game().quests.state("noon"), Some(State::Done));
        play.step(30);
        assert!(play.shows("Noon is missing").unwrap() && play.shows("Lunch").unwrap(), "{}", play.ui().unwrap());
        play.until(900, |game| game.page == Page::End).unwrap();
        assert!(play.shows("tasted of mushrooms").unwrap());
        assert!(play.get("world/sky/clock/hour").unwrap() > 11.);
        let hangs = |bell| play.get(&format!("world/{bell}/transform/position/y")).unwrap();
        assert!(hangs("tower.bell") > 2. && hangs("duchess.bell") < -5.);
        let wrong: Vec<_> =
            play.log().into_iter().filter(|line| line.contains("error") || line.contains("warn")).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        play.click("lunch/stay-for-a-walk").unwrap().step(3);
        assert!(play.game().page == Page::None && signs(&play).is_empty());
        play.check().unwrap();
    }

    /// Everything that a step can want, in a world with these tasks instead.
    fn with(files: &[(&str, &str)]) -> Play<Demo> {
        let play = begun();
        let texts: Vec<[String; 3]> = files.iter().map(|(name, text)| file(name, text)).collect();
        let faults = play.game().world.types().take_files("quests", &texts);
        assert!(faults.is_empty(), "{faults:?}");
        play
    }
    fn file(name: &str, text: &str) -> [String; 3] {
        [name.into(), format!("assets/quests/{name}.toml"), text.into()]
    }
    fn state(play: &Play<Demo>, quest: &str) -> Progress {
        play.game().quests.all.get(quest).cloned().unwrap_or_default()
    }

    /// Behind a door there is another world, and its mark is on the door. A list with one task has the last one.
    #[test]
    fn a_mark_can_stand_on_a_door_and_the_list_can_be_short() {
        let mut play = with(&[
            ("far", "title = 'Far away'\nstart = true\n[[steps]]\ngo = 'castle'"),
            ("near", "title = 'Near by'\nstart = true\n[[steps]]\ngo = 'duchess'"),
        ]);
        play.step(20);
        let duchess = ("duchess".to_owned(), Sign::There);
        assert_eq!(signs(&play), std::slice::from_ref(&duchess));
        play.game_mut().quests.behind.insert("castle".into(), "tower".into());
        play.game_mut().quests.brief = true;
        play.until(900, |game| game.quests.notices.is_empty()).unwrap();
        assert_eq!(signs(&play), [("tower".to_owned(), Sign::There), duchess]);
        assert!(play.shows("Near by").unwrap() && !play.shows("Far away").unwrap(), "{}", play.ui().unwrap());
        play.game_mut().quests.follows = Some("far".into());
        play.step(1);
        assert!(!play.shows("Near by").unwrap() && play.shows("Far away").unwrap(), "{}", play.ui().unwrap());
    }

    #[test]
    fn every_kind_of_step() {
        let mut play = with(&[
            (
                "wide",
                "title = 'Wide'\nstart = true\nnext = 'after'\nreward = { coin = 5 }\n
                [[steps]]\ngo = 'duchess'\nnear = 4\n
                [[steps]]\ndefeat = 'wolf'\ncount = 2\n
                [[steps]]\ncollect = 'jump'\ncount = 3\nalso = true\n
                [[steps]]\ncollect = 'song'\nalso = true\noptional = true\n
                [[steps]]\nbring = 'key'\n
                [[steps]]\nwhen = 'seen.village/edda > 0'\nname = 'met'",
            ),
            ("after", "title = 'After'\n[[steps]]\nname = 'told'"),
        ]);
        play.step(2);
        assert_eq!(signs(&play), [("duchess".to_owned(), Sign::There)]);
        // One was down before, one falls now, and one is of the team.
        let wolf = |play: &mut Play<Demo>, name: &str, lost: f32, team: &str| {
            let world = &mut play.game_mut().world;
            let wolf = world.spawn(name);
            let health = crate::kit::health::Health { most: 2., lost, team: team.into(), ..Default::default() };
            world.with(wolf, Transform::default()).with(wolf, health);
            wolf
        };
        wolf(&mut play, "wolf", 2., "");
        go(&mut play, "duchess");
        assert_eq!(state(&play, "wide").done, ["duchess"]);
        let (second, third) = (wolf(&mut play, "wolf-2", 0., ""), wolf(&mut play, "grey", 0., "wolf"));
        play.step(13);
        assert!(
            matches!(signs(&play)[..], [(ref name, Sign::There)] if name == "wolf-2" || name == "grey"),
            "{:?}",
            signs(&play)
        );
        play.set("world/wolf-2/health/lost", 2).unwrap();
        play.step(5);
        assert_eq!(state(&play, "wide").counts.get("wolf"), Some(&1), "{:?}", state(&play, "wide"));
        // Counted by the game, which takes it away at once. Twice is once.
        let game = play.game_mut();
        game.quests.defeat(&game.world, second);
        game.quests.defeat(&game.world, third);
        game.quests.defeat(&game.world, third);
        game.world.despawn(third);
        game.quests.count(&game.world, "jump", 1);
        play.step(2);
        assert_eq!(state(&play, "wide").done, ["duchess", "wolf"]);
        assert!(play.shows("1/3").unwrap() && play.shows("if you like").unwrap(), "{}", play.ui().unwrap());
        let game = play.game_mut();
        game.quests.count(&game.world, "jump", 2);
        game.quests.count(&game.world, "key", 1);
        play.step(3);
        assert_eq!(
            state(&play, "wide").done,
            ["duchess", "wolf", "jump", "key"],
            "a thing that is there already is found"
        );
        assert_eq!(play.game().quests.bag.get("key"), Some(&1), "nobody wanted to have it");
        play.game_mut().dialogue.story.seen.insert("village/edda".into(), 1);
        play.step(2);
        assert_eq!((state(&play, "wide").state, play.game().quests.bag.get("coin")), (State::Done, Some(&5)));
        assert_eq!(play.game().quests.state("after"), Some(State::Open), "the next one has begun");
        assert!(play.log().iter().all(|line| !line.contains("error")), "{:?}", play.log());
    }

    #[test]
    fn a_game_with_a_bag_a_time_that_runs_out_and_another_try() {
        let mut play = with(&[(
            "late",
            "title = 'Late'\nseconds = 2\n[[steps]]\nbring = 'corn'\ncount = 2\nto = 'edda'\nkeep = true",
        )]);
        play.game_mut().dialogue.story.tell("bag", json!({ "corn": 7 }));
        play.send(Command::Task(quest::Wish::Begin("late".into()))).step(15);
        assert_eq!(signs(&play), [("edda".to_owned(), Sign::Waits)]);
        assert_eq!(play.game().dialogue.story.facts["quest"]["late"]["ready"], "edda");
        assert!(play.shows("2/2").unwrap() && play.shows("0:02").unwrap(), "{}", play.ui().unwrap());
        play.step(120);
        assert_eq!(state(&play, "late").state, State::Failed);
        play.send(Command::Task(quest::Wish::Begin("late".into()))).step(1);
        assert_eq!(state(&play, "late").state, State::Open);
        assert_eq!(play.game().quests.bag.get("corn"), Some(&7));
        let wrong = Command::Task(quest::Wish::Begin("lat".into()));
        play.send(wrong).step(1);
        assert!(play.log().iter().any(|line| line.contains("did you mean `late`?")), "{:?}", play.log());
    }

    #[test]
    fn the_journal_shows_what_is_looked_at_and_the_world_waits() {
        let mut play = with(&[
            ("one", "title = 'The first'\nabout = 'Because.'\nstart = true\n[[steps]]\ntalk = 'edda'"),
            ("two", "title = 'The second'\nstart = true\n[[steps]]\ngo = 'tower'\nnear = 1"),
        ]);
        play.step(2).press("journal").step(3);
        assert!(play.game().waits() && play.shows("The second").unwrap());
        play.click("journal/list/one").unwrap().step(3);
        assert!(play.shows("Because.").unwrap() && play.shows("Talk to Edda").unwrap(), "{}", play.ui().unwrap());
        play.click("journal/follow").unwrap().step(3);
        play.press("escape").step(3);
        assert!(!play.game().quests.open);
        assert_eq!(signs(&play), [("edda".to_owned(), Sign::Waits)], "only the marks of one");
    }

    #[test]
    fn mistakes_are_told_with_their_file() {
        let mut types = Types::new();
        crate::kit::types(&mut types);
        let talks = [[
            "inn".to_owned(),
            "assets/dialogues/inn.txt".into(),
            "== a\n[quest cat foud]\nif quest.cat.fund:\n    : A\n[quest cat]\n: B\n".into(),
        ]];
        assert!(types.take_files("dialogues", &talks).is_empty());
        let good = "title = 'C'\n[[steps]]\ntalk = 'mira'\n[[steps]]\nname = 'found'\n";
        types.take_files("quests", &[file("cat", good)]);
        let told = |types: &Types| types.mistakes_in_files().iter().map(ToString::to_string).collect::<Vec<_>>();
        let all = told(&types);
        assert_eq!(all.len(), 2, "{all:#?}");
        assert!(
            all[0].contains("inn.txt:2: the task `cat` has no step `foud`") && all[0].contains("`found`"),
            "{all:#?}"
        );
        assert!(all[1].contains("inn.txt:3: `quest.cat.fund` is nothing") && all[1].contains("`found`"), "{all:#?}");

        types.take_files("dialogues", &[]);
        let bad =
            "next = 'dog'\nneeds = 'bag.a >'\n[[steps]]\ntalk = 'a'\ngo = 'b'\n[[steps]]\n[[steps]]\ntalk = 'done'\n
            [[steps]]\nwhen = 'quest.dgo.open'\n[[steps]]\ngo = 'a'\n[[steps]]\ntalk = 'a'";
        types.take_files("quests", &[file("cat", bad), file("dig", "title = 'D'\nstart = true")]);
        let all = told(&types).join("\n");
        for part in [
            "assets/quests/cat.toml: it has no `title`",
            "there is no task `dog` (fix: did you mean `dig`?)",
            "warning: nobody begins it",
            "step 1 has two goals, `go` and `talk`",
            "nothing can finish step 2",
            "step 3 cannot be called `done`",
            "step 4 has `when`, but no name",
            "two steps are called `a`",
            "`bag.a >`",
            "assets/quests/dig.toml: it has no steps",
        ] {
            assert!(all.contains(part), "{part} is not in\n{all}");
        }
    }

    #[test]
    fn a_file_that_changes_goes_on_where_it_was() {
        let play = &mut with(&[("one", "title = '1'\nstart = true\n[[steps]]\ntalk = 'edda'\n[[steps]]\nname = 'b'")]);
        play.step(2);
        play.game_mut().quests.all.get_mut("one").unwrap().done.push("edda".into());
        play.step(2);
        let more =
            "title = '1'\nstart = true\n[[steps]]\nname = 'new'\n[[steps]]\ntalk = 'edda'\n[[steps]]\nname = 'b'";
        play.game().world.types().take_files("quests", &[file("one", more)]);
        play.step(2);
        assert_eq!(step_of(play, "one"), "new");
        assert!(play.game().world.files::<Quest>().contains_key("one"));
    }
}
