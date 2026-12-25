//! A walk through three places: each one saves by itself, and the player can save, load and delete.
use crate::kit::saves::{self, Saves};
#[cfg(test)]
use crate::kit::saves::{AUTO, Ask, PROGRESS, Progress, Reached};
use crate::kit::third_person::{self, Wish};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;
use agentengine_game::ui::Length;

const PLACES: [(&str, &str); 3] =
    [("system/menus", "The camp"), ("system/menus-park", "The old park"), ("system/menus-winter", "The first snow")];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub place: usize,
    pub saves: Saves,
    pub page: Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Page {
    Closed,
    Save,
    Load,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    /// To the next place.
    Next,
    Open(Page),
    Saves(saves::Command),
}

impl Game for Demo {
    const NAME: &str = "saves";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Saved games".into();
        third_person::keys(&mut settings.bindings);
        settings.bindings.action("next", ["n", "pad north"]).action("save", ["f5"]).action("load", ["f9"]);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let saves = Saves { level: PLACES[0].1.into(), ..Saves::default() };
        Ok(Self { world: start.load(PLACES[0].0)?, physics: Physics::default(), place: 0, saves, page: Page::Closed })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Next => self.next(step),
                Command::Open(page) => self.page = *page,
                Command::Saves(command) => {
                    if let Some(name) = self.saves.obey(command, step) {
                        step.load(&name);
                    }
                }
            }
        }
        // The world waits while a page is open, and the sign that something was saved goes on.
        if self.page == Page::Closed {
            let told = third_person::step(&mut self.world, step);
            step.physics(&mut self.world, &mut self.physics);
            third_person::show(&mut self.world, step, &told);
            self.saves.step(step.seconds);
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if self.page != Page::Closed {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
        if input.pressed("next") {
            send.push(Command::Next);
        }
        for (key, page) in [("save", Page::Save), ("load", Page::Load)] {
            if input.pressed(key) {
                send.push(Command::Open(page));
            }
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        self.saves.show(ui);
        if self.page == Page::Closed {
            ui.anchor(Anchor::Bottom).id("bar").row(|ui| {
                if ui.button("Next place").clicked() {
                    send.push(Command::Next);
                }
                if ui.button("Save").clicked() {
                    send.push(Command::Open(Page::Save));
                }
                if ui.button("Load").clicked() {
                    send.push(Command::Open(Page::Load));
                }
            });
            return;
        }
        let saving = self.page == Page::Save;
        ui.anchor(Anchor::Center).width(560).id("page").panel(|ui| {
            ui.heading(if saving { "Save game" } else { "Load game" });
            let chosen = ui.max_height(460).scroll(|ui| self.saves.page(ui, saving));
            send.extend(chosen.map(Command::Saves));
            if ui.width(Length::Auto).button("Back").clicked() || ui.back() {
                send.push(Command::Open(Page::Closed));
            }
        });
    }
}

impl Demo {
    fn next<C>(&mut self, step: &mut Step<C>) {
        self.place = (self.place + 1) % PLACES.len();
        let (scene, name) = PLACES[self.place];
        let mut world = step.start(0, None).world();
        if step.load_scene(&mut world, scene) {
            step.cut_all();
            (self.world, self.physics) = (world, Physics::default());
            self.saves.level = name.into();
            self.saves.checkpoint(step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_saves_loads_and_deletes() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(30).click("bar/save")?.step(1).click("page/2/choose")?.step(2);
        assert!(play.shows("Saved")?);
        play.send(Command::Open(Page::Closed)).step(60).press("n").step(2);
        assert_eq!((play.game().place, play.game().saves.level.as_str()), (1, "The old park"));
        // That was saved by itself. A little later more than nothing would be lost, so there is a question.
        play.step(600).click("bar/load")?.step(1);
        assert!(play.shows("Autosave · just now")? && play.shows("Place 2 · just now")?);
        play.click("page/2/choose")?.step(1);
        assert_eq!(play.game().saves.asks, Some(Ask::Load("2".into())));
        assert!(play.shows("The last 10 seconds are not saved and will be lost.")?);
        play.press("escape").step(1);
        assert_eq!((play.game().saves.asks.clone(), play.game().place), (None, 1));
        play.click("page/2/choose")?.step(1).click("question/yes")?.step(2);
        assert_eq!((play.game().place, play.game().page), (0, Page::Save), "as it was saved");
        // A place that is taken is not written over at once, and a deleted one is empty.
        play.click("page/2/choose")?.step(1);
        assert_eq!(play.game().saves.asks, Some(Ask::Overwrite("2".into())));
        play.click("question/yes")?.step(1).click("page/2/delete")?.step(1).click("question/yes")?.step(2);
        assert!(play.shows("Place 2: empty")?);
        Ok(())
    }

    /// All by keys: the focus is there from the beginning, and a dialog begins with what loses nothing.
    #[test]
    fn keys_and_a_gamepad_are_enough() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.press("f5").step(2).press("down").step(1).press("enter").step(2);
        assert!(play.shows("Place 2 · just now")?);
        play.press("pad south").step(1);
        assert_eq!(play.game().saves.asks, Some(Ask::Overwrite("2".into())));
        play.press("pad south").step(1);
        assert_eq!((&play.game().saves.asks, play.game().page), (&None, Page::Save), "No is chosen first");
        play.press("pad east").step(1);
        assert_eq!(play.game().page, Page::Closed);
        Ok(())
    }

    #[test]
    fn times_are_words() {
        let words = saves::Words::default();
        let ago = |seconds: f64| words.ago(seconds);
        assert_eq!([ago(12.), ago(70.), ago(300.)], ["just now", "a minute ago", "5 minutes ago"]);
        assert_eq!([ago(4000.), ago(8. * 3600.), ago(30. * 3600.)], ["an hour ago", "8 hours ago", "yesterday"]);
        assert_eq!(ago(5. * 86400.), "5 days ago");
        let lasts = |seconds: f64| words.lasts(seconds);
        assert_eq!(
            [lasts(1.4), lasts(9.), lasts(754.), lasts(4320.)],
            ["1 second", "9 seconds", "12 min", "1 h 12 min"]
        );
        assert_eq!([words.place(AUTO), words.place("3"), words.place("Castle")], ["Autosave", "Place 3", "Castle"]);
    }

    /// The best stays, also when an old game is loaded.
    #[test]
    fn progress_is_for_good() -> Result<()> {
        #[derive(Clone, Reflect)]
        struct Won {
            records: Vec<saves::Record>,
        }
        impl Game for Won {
            const NAME: &str = "won";
            type Command = Reached;
            fn new(_: &mut Start) -> Result<Self> {
                Ok(Self { records: Vec::new() })
            }
            fn step(&mut self, step: &mut Step<Reached>) {
                for reached in step.commands {
                    self.records.push(saves::won(step, "cellar", reached));
                    saves::open(step, "tower");
                }
            }
        }
        let mut play = Play::<Won>::new(1)?;
        let with = |seconds: f64, stars: u32| Reached { seconds: Some(seconds), stars, ..Reached::default() };
        play.send(with(80., 2)).step(1).send(with(95., 3)).step(1).send(with(61.5, 1)).step(1);
        let told: Vec<(bool, bool)> = play.game().records.iter().map(|new| (new.seconds, new.stars)).collect();
        assert_eq!(told, [(false, false), (false, true), (true, false)]);
        let all: Progress = play.kept(PROGRESS)?.unwrap();
        let best = &all.levels["cellar"];
        assert_eq!((best.seconds, best.stars, best.won, best.open), (Some(61.5), 3, 3, true));
        assert!(all.is_open("tower") && !all.is_won("tower") && !all.is_open("attic"));
        play.check()
    }
}
