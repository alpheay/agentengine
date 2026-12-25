//! A tale on a page: the story alone, without anybody who stands somewhere and says it.
use crate::kit::story::{self, At, Choice, Next, Story};
use agentengine_game::prelude::*;
use agentengine_game::ui::Run;

const TALE: &str = "lighthouse";

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub story: Story,
    pub at: At,
    /// All that was read so far. What the reader said begins with `> `.
    pub page: Vec<String>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Reflect)]
pub enum Command {
    Choose(u32),
    Again,
}

impl Demo {
    /// Read on up to the next choice.
    fn read(&mut self) {
        loop {
            match self.story.next(&mut self.world, &mut self.at) {
                Next::Say(line) => self.page.push(line.text),
                Next::Ask(choices) => return self.choices = choices,
                Next::Do(_) => {}
                Next::End => return self.page.push("~The end.~".into()),
                Next::Lost(fault) => return self.page.push(fault.cause),
            }
        }
    }
    fn begin(&mut self) -> Result<()> {
        (self.story, self.page) = (Story::default(), Vec::new());
        self.at = self.story.begin(&self.world, TALE)?;
        self.read();
        Ok(())
    }
}

fn runs(text: &str, tone: Color) -> Vec<Run> {
    let run = |span: story::Span| {
        let run = Run::new(span.text).color(if span.strong { Color::hex(0xb3402aff) } else { tone });
        let run = if span.waves { run.color(Color::hex(0x2f6d86ff)) } else { run };
        if span.shakes { run.shakes() } else { run }
    };
    story::spans(text).into_iter().map(run).collect()
}

impl Game for Demo {
    const NAME: &str = "story";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "The lighthouse".into();
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let (story, at) = (Story::default(), At::default());
        let mut demo = Self { world: start.load("system/story")?, story, at, page: Vec::new(), choices: Vec::new() };
        demo.begin()?;
        Ok(demo)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Choose(number) => {
                    let choices = std::mem::take(&mut self.choices);
                    match choices.get(*number as usize).filter(|one| one.locked.is_none()) {
                        Some(one) => {
                            self.page.push(format!("> {}", one.text));
                            self.story.choose(&mut self.at, one);
                            self.read();
                        }
                        None => self.choices = choices,
                    }
                }
                Command::Again => drop(self.begin()),
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, _: &Controls, _: &mut Vec<Command>) {}

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let (ink, faint) = (Color::hex(0x2b2a33ff), Color::hex(0x8a8375ff));
        if ui.theme().colors.text != ink {
            let mut theme = Theme::default();
            let c = &mut theme.colors;
            (c.background, c.surface, c.raised) =
                (Color::hex(0x16303cff), Color::hex(0xf4ecd8ff), Color::hex(0xe6dabdff));
            (c.text, c.muted, c.line) = (ink, Color::hex(0x6d675cff), Color::hex(0x2b2a3322));
            (c.accent, c.on_accent, c.focus) = (Color::hex(0x2f6d86ff), Color::hex(0xfffaf0ff), Color::hex(0xb3402aff));
            ui.set_theme(theme);
        }
        ui.anchor(Anchor::Center).width(720).padding_xy(46, 30).gap(10).id("page").panel(|ui| {
            ui.heading("The lighthouse");
            // The last part of what was read. All else would be a book.
            let from = self.page.len().saturating_sub(5);
            let last = self.page.iter().rposition(|text| text.starts_with("> ")).unwrap_or(0);
            for (number, text) in self.page.iter().enumerate().skip(from) {
                let tone = if number < last { faint } else { ink };
                ui.text_size(19).rich(&runs(text, tone));
            }
            ui.divider();
            for (number, one) in self.choices.iter().enumerate() {
                if number == 0 {
                    ui.autofocus();
                }
                let locked = one.locked.is_some();
                ui.disabled(locked).id(format!("choice-{number}")).text_size(18);
                if ui.menu_item(story::plain(&one.text)).clicked() {
                    send.push(Command::Choose(number as u32));
                }
                if let Some(why) = &one.locked {
                    ui.offset(22., -10.).caption(why);
                }
            }
            if self.choices.is_empty() && ui.autofocus().text_size(18).menu_item("Read it again").clicked() {
                send.push(Command::Again);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::story::{Act, Expr, Talk, Told};

    /// A story with these files, and nothing else in the world.
    fn story(files: &[(&str, &str)]) -> (Story, World, Vec<Fault>) {
        let mut types = Types::new();
        story::types(&mut types);
        let texts: Vec<[String; 3]> = files
            .iter()
            .map(|(name, text)| [(*name).into(), format!("assets/dialogues/{name}.txt"), (*text).into()])
            .collect();
        let mut faults = types.take_files("dialogues", &texts);
        faults.extend(types.mistakes_in_files());
        (Story::default(), World::with_types(types), faults)
    }
    /// Go through a talk and take these choices. What was said comes back, choices in brackets.
    fn go(story: &mut Story, world: &mut World, talk: &str, take: &[&str]) -> Vec<String> {
        let mut at = story.begin(world, talk).unwrap();
        let (mut out, mut take) = (Vec::new(), take.iter());
        loop {
            match story.next(world, &mut at) {
                Next::Say(line) => out.push(format!("{}: {}", line.who, line.text)),
                Next::Ask(all) => {
                    let mark = |one: &Choice| format!("{}{}", one.text, if one.locked.is_some() { "!" } else { "" });
                    out.push(format!("[{}]", all.iter().map(mark).collect::<Vec<_>>().join(", ")));
                    let Some(next) = take.next() else { return out };
                    let one =
                        all.iter().find(|one| one.text.starts_with(next)).unwrap_or_else(|| panic!("{next}: {out:?}"));
                    story.choose(&mut at, one);
                }
                Next::Do(act) => out.push(format!("{act:?}")),
                Next::End => return out,
                Next::Lost(fault) => panic!("{fault}"),
            }
        }
    }

    #[test]
    fn whether_choices_come_next_is_known_before() {
        let (mut story, mut world, faults) = story(&[(
            "mira",
            "mira: One.\n-> two\n\
             == two\n\
             once: mira: Two.\n\
             > Again?\n    -> two\n\
             > A bell. [sound bell]\n    -> three\n\
             == three\n\
             [set bells += 1]\n\
             > More. -> three\n\
             > No. -> end\n",
        )]);
        assert!(faults.is_empty(), "{faults:?}");
        let mut at = story.begin(&world, "mira").unwrap();
        let mut said = Vec::new();
        for take in [0, 1] {
            let choices = loop {
                match story.next(&mut world, &mut at) {
                    Next::Say(line) => said.push((line.text, story.asks(&world, &at))),
                    Next::Ask(choices) => break choices,
                    other => panic!("{other:?}"),
                }
            };
            let before = story.clone();
            assert!(story.asks(&world, &at) && before == story);
            story.choose(&mut at, &choices[take]);
            said.push((choices[take].text.clone(), story.asks(&world, &at)));
        }
        let known: Vec<(&str, bool)> = said.iter().map(|(text, asks)| (text.as_str(), *asks)).collect();
        // The first time `two` says something before it asks. The bell and the count are things that happen.
        assert_eq!(known, [("One.", false), ("Two.", true), ("Again?", true), ("A bell.", false)]);
    }

    #[test]
    fn a_talk_with_choices_values_and_things_that_are_said_only_once() {
        let (mut story, mut world, faults) = story(&[(
            "mira",
            "[set coins = 1]\n\
             == hello\n\
             once:\n    mira (wave): Hello, *you*.\n\
             else: mira: You again.\n\
             > A coin? [set coins += 1]\n    mira: {coins == 1: One coin | {coins} coins}.\n    -> hello\n\
             > A cat? [once]\n    mira: She is grey\n        and round.\n\
             > The door. [needs coins >= 3: {3 - coins} more]\n    -> mira/door\n\
             > Bye. [bye]\n    -> end\n\
             mira: So long.\n\
             == door\n\
             : It opens. [sound door]\n\
             [set gate/open = true] [send enter cellar]\n",
        )]);
        assert!(faults.is_empty(), "{faults:?}");
        let said = go(&mut story, &mut world, "mira", &["A coin", "A cat"]);
        assert_eq!(
            said[..4],
            ["mira: Hello, *you*.", "[A coin?, A cat?, The door.!, Bye.]", "mira: 2 coins.", "mira: You again."]
        );
        // What stands below all choices is for those that go nowhere.
        assert_eq!(said[5..], ["mira: She is grey and round.", "mira: So long."]);
        let said = go(&mut story, &mut world, "mira", &["A coin", "The door"]);
        assert_eq!(said[1], "[A coin?, The door.!, Bye.]", "a cat was asked for once");
        assert_eq!(said[4], "[A coin?, The door., Bye.]");
        assert_eq!(said[5], ": It opens. ");
        // What the story cannot do comes back.
        assert!(said[6].starts_with("Set") && said[7].starts_with("Send"), "{said:?}");
        assert_eq!((story.seen["mira/hello"], story.is(&world, "seen.mira/door and coins == 3")), (4, true));
    }

    #[test]
    fn ways_come_by_chance_or_in_turn() {
        let text = "== a\nin turn:\n    - x: one\n    - x: two\nrandom:\n    - x: red\n    - x: blue\n      x: and white\n    - x: green\n";
        let (mut story, mut world, faults) = story(&[("a", text)]);
        assert!(faults.is_empty(), "{faults:?}");
        let mut all = Vec::new();
        for _ in 0..30 {
            all.push(go(&mut story, &mut world, "a", &[]));
        }
        assert_eq!((&*all[0][0], &*all[1][0], &*all[2][0]), ("x: one", "x: two", "x: two"));
        assert!(all.windows(2).all(|two| two[0][1] != two[1][1]), "never the same twice in a row");
        assert!(["x: red", "x: blue", "x: green"].iter().all(|way| all.iter().any(|said| said[1] == *way)));
        // The same from the beginning.
        let (mut again, mut world, _) = self::story(&[("a", text)]);
        assert_eq!(go(&mut again, &mut world, "a", &[]), all[0]);
    }

    #[test]
    fn names_are_values_facts_places_and_paths() {
        let (mut story, mut world, faults) = story(&[("a", "[set mood = 2]\nx: Hm.")]);
        assert!(faults.is_empty(), "{faults:?}");
        let hero = world.spawn("hero");
        world.insert(hero, Transform::at(Vec3::new(1., 0., 5.)));
        story.tell("bag", json!({"apple": 2}));
        story.tell("quest", json!({"cat": {"open": true, "done": false}}));
        for (test, is) in [
            ("bag.apple >= 2 and quest.cat.open and not quest.cat.done", true),
            ("bag.pear or quest.dog", false),
            ("not bag.apple > 1", false),
            ("mood * 2 + 1 == 5", true),
            ("hero/transform/position/z > 4", true),
            ("nobody/at/all == 0", true),
            ("'a' == \"b\" or 1 + 1 != 3", true),
        ] {
            assert_eq!(story.is(&world, test), is, "{test} {:?}", Expr::read(test));
        }
        let told = Told::Send(story.send(
            &world,
            "a",
            "go",
            &[("x".into(), Expr::read("mood").unwrap()), ("to".into(), Expr::read("cellar").unwrap())],
        ));
        #[derive(Debug, PartialEq, Reflect)]
        enum Command {
            Go { x: u32, to: String },
        }
        assert_eq!(story::command::<Command>(&told).unwrap().unwrap(), Command::Go { x: 2, to: "cellar".into() });
        assert!(matches!(Act::read("give apple 2"), Ok(Act::Give { .. })));
    }

    #[test]
    fn a_mistake_names_its_line_its_column_and_what_was_meant() {
        for (text, line, column, cause, fix) in [
            ("== a\nmira Hello.", 2, 1, "nothing that a talk knows", "mira: Hello."),
            ("== a\nmira: Hello *you.", 2, 13, "never closed", "\\*"),
            ("== a\nmira: Hello\n    there {coins", 3, 11, "never closed", "}"),
            ("== a\nmira: A.\n    > B", 3, 5, "farther right", "below the line before"),
            ("== a\n[giv apple]", 2, 2, "cannot `giv`", "`give`"),
            ("== a\nif coins = 3:\n    x: A.", 2, 10, "compares nothing", "=="),
            ("== a\n> Go. [onse]", 2, 8, "cannot `onse`", "[once]"),
            ("== a\n-> b c", 2, 1, "no place", "-> bye"),
            ("== a\n-> end\nx: Never.", 3, 1, "nobody gets here", "take it away"),
            ("== a\n\n== b\nx: B.", 1, 1, "nothing happens", "a line below it"),
        ] {
            let faults = Talk::read("a.txt", text).unwrap_err();
            let fault = &faults[0];
            assert_eq!(fault.line, line, "{text}: {fault}");
            assert!(
                fault.cause.contains(cause) && fault.cause.ends_with(&format!("(column {column})")),
                "{text}: {fault}"
            );
            assert!(fault.fix.contains(fix), "{text}: {fault}");
        }
    }

    #[test]
    fn mistakes_between_the_talks_are_found_before_anybody_talks() {
        let (.., faults) = story(&[
            (
                "gus",
                "== hello  # A note.\ngus: Hm # 1.  # Another.\n-> mira/helo\n== lost\ngus: Nobody hears this.\n== shed [start]\ngus: Mine.",
            ),
            (
                "mira",
                "== hello\nif seen.shop and coin > 2:\n    -> loop\n> A. [once]\n    mira: B.\n== loop\n[set coins = 2]\n-> loop",
            ),
        ]);
        let all: Vec<String> = faults
            .iter()
            .map(|fault| format!("{}:{} {} | {}", fault.file, fault.line, fault.cause, fault.fix))
            .collect();
        for (at, cause, fix) in [
            ("gus.txt:3", "there is no place `mira/helo`", "`hello`"),
            ("gus.txt:4", "warning: nobody gets to `lost`", "[start]"),
            ("mira.txt:2", "there is no place `shop`", ""),
            ("mira.txt:2", "warning: nobody ever sets `coin`", "`coins`"),
            ("mira.txt:4", "none of these choices is left", "[bye]"),
            ("mira.txt:6", "goes round for ever", "say something"),
        ] {
            let found = all.iter().any(|one| one.contains(at) && one.contains(cause) && one.contains(fix));
            assert!(found, "{at} {cause}: {all:#?}");
        }
        assert_eq!(all.len(), 6, "{all:#?}");
    }

    #[test]
    fn the_whole_language_as_it_is_described_can_be_read() {
        assert!(Talk::read("about.txt", story::ABOUT).is_ok(), "{:?}", Talk::read("about.txt", story::ABOUT));
    }

    /// The tale has an end, also for whoever goes round in it.
    #[test]
    fn the_tale_can_be_read_to_its_end() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(2);
        for choice in ["Look into", "Read the back", "Say something", "\"One round", "Climb"] {
            let found = play.game().choices.iter().position(|one| one.text.starts_with(choice));
            let number = found.unwrap_or_else(|| panic!("{choice}: {:?}", play.game().choices));
            play.click(&format!("page/choice-{number}"))?.step(2);
        }
        assert!(play.game().page.iter().any(|text| text.contains("Beginner's luck")), "{:?}", play.game().page);
        play.click("page/read-it-again")?.step(2);
        assert_eq!(play.game().page.len(), 3);
        play.check()
    }
}
