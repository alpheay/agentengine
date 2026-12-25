//! Fallen stars: a whole small game in the pages of `system/menus`. A ranger gathers all stars before the light is gone,
//! in three places, of which one opens the next.
use crate::kit::hud::Hud;
use crate::kit::menus::{self, Level, Menus, Outcome, Style};
#[cfg(test)]
use crate::kit::menus::{End, Page, Question};
use crate::kit::third_person::{self, Wish};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

/// The scene, the name, and how many seconds there are.
const LEVELS: [(&str, &str, f64); 3] = [
    ("system/menus", "The camp", 70.),
    ("system/menus-park", "The old park", 60.),
    ("system/menus-winter", "The first snow", 60.),
];

/// What `Style::Game` shows: a theme of `ui/adventure`.
static WOOD: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ui/wood.toml")));

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub menus: Menus,
    pub hud: Hud,
    pub taken: u32,
    pub left: f64,
    /// The light stays. A row of its own in the settings.
    pub calm: bool,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Wish),
    Look(Gaze),
    Menu(menus::Command),
    /// Another look: calm, playful, dark, or that of the game.
    Style(Style),
    Calm(bool),
}

impl Game for Demo {
    const NAME: &str = "menus";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "Fallen Stars".into();
        third_person::keys(&mut settings.bindings);
        settings.theme = Some(&WOOD);
        menus::settings(settings);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut menus = Menus::new(start);
        let level = |(scene, name, _): &(&str, &str, f64)| Level {
            scene: (*scene).into(),
            name: (*name).into(),
            tip: "Stars are easier to find where it is dark. Hold {sprint} to be there sooner.".into(),
            ..Level::default()
        };
        menus.levels = LEVELS.iter().map(level).collect();
        let (world, hud) = (start.load(LEVELS[0].0)?, Hud::default());
        let calm = start.kept("calm").unwrap_or_default();
        Ok(Self { world, physics: Physics::default(), menus, hud, taken: 0, left: LEVELS[0].2, calm })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Menu(command) => self.menus.obey(command, step),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Look(look) => look.turn(&mut self.world),
                Command::Style(style) => self.menus.style = Some(*style),
                Command::Calm(calm) => {
                    self.calm = *calm;
                    step.keep("calm", *calm);
                }
            }
        }
        if self.menus.step(&mut self.world, step) {
            let level = LEVELS.iter().find(|level| level.0 == self.menus.playing);
            (self.physics, self.hud) = (Physics::default(), Hud::default());
            (self.taken, self.left) = (0, level.map_or(0., |level| level.2));
        }
        if self.menus.is_paused() {
            return;
        }
        self.hud.step(step.seconds);
        let told = third_person::step(&mut self.world, step);
        step.physics(&mut self.world, &mut self.physics);
        third_person::show(&mut self.world, step, &told);
        if self.menus.is_over() {
            return;
        }
        self.take_stars(step);
        if !self.calm {
            self.left -= step.seconds;
        }
        let all = self.taken + self.stars();
        self.hud.count("star", self.taken, Some(all));
        self.hud.countdown(self.left);
        if self.stars() == 0 {
            let stars = 1 + u32::from(self.left > 12.) + u32::from(self.left > 24.);
            let points = f64::from(self.taken) * 100. + (self.left * 10.).round() * 10.;
            let outcome = Outcome::new().count_of("Stars", self.taken, all).time(self.menus.played).score(points);
            self.menus
                .win(step, outcome.stars(stars).earns("One for all of them, and more for the light that is left"));
            self.play("cheer");
        } else if self.left <= 0. {
            let text = "The light is gone. The stars wait for you.";
            self.menus.lose(step, Outcome::new().text(text).count_of("Stars", self.taken, all));
            self.play("die");
            step.sound("man-die", ());
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.menus.controls(input, send, Command::Menu) {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Wish::read(&self.world, input).map(Command::Move));
    }
    fn mouse(&self) -> Mouse {
        if self.menus.is_open() { Mouse::Visible } else { Mouse::Captured }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        if !self.menus.is_open() {
            self.hud.draw(frame);
        }
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        // Only the demo changes its look while it runs.
        if self.menus.style == Some(Style::Game) && ui.theme() != WOOD.get() {
            ui.set_theme(WOOD.get().clone());
        }
        self.menus.ui_rows(ui, send, Command::Menu, &|ui, send| {
            let mut calm = self.calm;
            if ui.toggle("Take your time", &mut calm).changed() {
                send.push(Command::Calm(calm));
            }
        });
    }
}

impl Demo {
    /// How many still lie there.
    fn stars(&self) -> u32 {
        self.world.all::<Animator>().filter(|(_, star)| star.graph == "pickup" && star.state != "take").count() as u32
    }

    fn take_stars(&mut self, step: &mut Step<Command>) {
        let Some(player) = self.world.find("player") else { return };
        let me = self.world.global(player).origin;
        let mut gone = Vec::new();
        self.world.each::<(&Transform, &mut Animator)>(|entity, (place, star)| {
            if star.graph != "pickup" {
                return;
            }
            if star.state != "take" && (place.position - me).length() < 1.4 {
                star.play("take", 0.);
                self.taken += 1;
                step.sound("secret", place.position);
            }
            if star.has_fired("taken") {
                gone.push(entity);
            }
        });
        for star in gone {
            self.world.despawn(star);
        }
    }

    fn play(&mut self, name: &str) {
        let player = self.world.find("player");
        if let Some(animator) = player.and_then(|player| self.world.get_mut::<Animator>(player)) {
            animator.play(name, 0.2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(play: &Play<Demo>) -> Page {
        play.game().menus.page
    }
    /// Until the picture is open again and the player plays.
    fn begins(play: &mut Play<Demo>) -> Result<u64> {
        play.until(300, |game| !game.menus.is_paused() && !game.menus.transition.is_covered() && !game.menus.fresh)
    }
    fn take_all(play: &mut Play<Demo>) {
        let world = &mut play.game_mut().world;
        let me = world.global(world.find("player").unwrap()).origin;
        world.each::<(&mut Transform, &Animator)>(|_, (place, star)| {
            if star.graph == "pickup" {
                place.position = me;
            }
        });
    }

    /// From the title to a won level and the next one, only with keys.
    #[test]
    fn a_game_from_its_beginning_to_the_next_level() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(40);
        assert!(page(&play) == Page::Title && play.shows("Fallen Stars")? && !play.shows("Continue")?);
        // Play has the focus, and all keys work.
        play.press("enter").step(2);
        begins(&mut play)?;
        assert_eq!((page(&play), play.game().menus.playing.as_str()), (Page::Game, "system/menus"));
        let left = play.step(60).game().left;
        play.press("escape").step(30);
        let hash = |play: &Play<Demo>| (play.game().left, play.get("world/player/transform/position/x").unwrap());
        let stands = hash(&play);
        assert!(page(&play) == Page::Pause && play.game().left > left - 0.1 && play.shows("The camp · ")?);
        assert_eq!(hash(play.step(90)), stands, "the game stands still");
        play.press("escape").step(2);
        assert_eq!(page(&play), Page::Game);

        take_all(&mut play);
        play.step(10);
        assert!(play.game().menus.is_over() && page(&play) == Page::Game, "the last moment is seen");
        play.step(60);
        assert!(page(&play) == Page::End && play.shows("You did it")?);
        // The first press shows all numbers, the second one goes on.
        play.press("enter").step(2);
        assert!(page(&play) == Page::End && play.shows("10 / 10")? && play.shows("Next level")?);
        // Whoever comes back to them from another page does not wait for them again.
        let menu = |command| Command::Menu(command);
        play.send(menu(menus::Command::Open(Page::Levels))).step(20).send(menu(menus::Command::Back)).step(2);
        assert!(page(&play) == Page::End && play.shows("10 / 10")? && play.game().menus.time > 1.);
        play.press("enter").step(30);
        assert!(play.shows("The old park")?, "its name while the picture is closed");
        begins(&mut play)?;
        assert_eq!((play.game().menus.playing.as_str(), play.game().taken), ("system/menus-park", 0));
        play.check()
    }

    /// A time trial or a game for two, beside the levels.
    /// One press is enough for whoever has waited until all lines and stars stand there.
    #[test]
    fn a_result_that_is_whole_goes_on_at_once() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "system/menus")?;
        play.step(30);
        take_all(&mut play);
        play.until(200, |game| game.menus.page == Page::End)?;
        play.step(175);
        assert!(play.shows("Next level")? && !play.shows("To the camp")?);
        // The last button is there for a game that goes on elsewhere, and leads to the title in all others.
        play.game_mut().menus.outcome.as_mut().unwrap().next = "To the camp".into();
        play.step(1);
        assert!(play.shows("To the camp")? && !play.shows("Next level")?);
        play.press("enter").step(2);
        assert!(play.game().menus.goes.is_some(), "{} s", play.game().menus.time);
        Ok(())
    }

    #[test]
    fn a_game_has_entries_of_its_own() -> Result<()> {
        static OWN: Tuning<menus::Table> = Tuning::new(
            "menus.toml",
            "aside = -0.25\nhidden = ['play']\n[[entries]]\nname = 'trial'\nlabel = 'Time trial'\nlevel = 'system/menus-park'",
        );
        assert_eq!((OWN.entries[0].level.as_str(), OWN.hidden.len(), OWN.aside), ("system/menus-park", 1, -0.25));
        let mut play = Play::<Demo>::new(1)?;
        play.step(40).send(Command::Menu(menus::Command::Entry("trial".into()))).step(1);
        assert_eq!((play.game().menus.mode.as_str(), page(&play)), ("trial", Page::Title));
        play.send(Command::Menu(menus::Command::Play("system/menus".into()))).step(60);
        assert_eq!(play.game().menus.mode, "");
        play.check()
    }

    /// A row of the settings that only this game has, and what it changes stays with the player.
    #[test]
    fn a_game_has_settings_of_its_own() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(40).send(Command::Menu(menus::Command::Open(Page::Settings))).step(10);
        play.click("take-your-time")?.step(2);
        assert_eq!((play.game().calm, play.kept::<bool>("calm")?), (true, Some(true)));
        play.send(Command::Menu(menus::Command::Play("system/menus".into()))).step(60);
        play.until(120, |game| !game.menus.is_paused())?;
        play.step(60);
        assert_eq!(play.game().left, 70.);
        play.check()
    }

    /// Everything can be reached with a gamepad, and back always leads one page back.
    #[test]
    fn a_gamepad_is_enough() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(40);
        for (downs, opens) in [(1, Page::Levels), (2, Page::Settings), (3, Page::Credits)] {
            for _ in 0..downs {
                play.press("pad down").step(4);
            }
            play.press("pad south").step(10);
            assert_eq!(page(&play), opens);
            play.press("pad east").step(10);
            assert_eq!(page(&play), Page::Title);
            for _ in 0..downs {
                play.press("pad up").step(4);
            }
        }
        play.press("pad south").step(2);
        begins(&mut play)?;
        play.press("pad start").step(10);
        assert_eq!(page(&play), Page::Pause);
        play.press("pad down").step(4).press("pad south").step(10);
        assert_eq!(page(&play), Page::Save);
        // The first place is empty, so there is no question.
        play.press("pad south").step(4);
        assert!(play.shows("Place 1 · just now")?);
        play.press("pad east").step(4).press("pad start").step(4);
        assert_eq!(page(&play), Page::Game);
        play.check()
    }

    /// Where a level has begun and what it asks before something is lost.
    #[test]
    fn nothing_is_lost_without_a_question() -> Result<()> {
        let mut play = Play::<Demo>::scene(1, "system/menus")?;
        assert_eq!(page(&play), Page::Game, "a scene that was asked for has no title before it");
        play.step(400).press("escape").step(10).click("pause/entries/leave")?.step(10);
        assert_eq!(play.game().menus.asks, Some(Question::Leave));
        assert!(play.shows("The last 6 seconds are not saved and will be lost.")?);
        play.press("enter").step(10);
        assert_eq!((page(&play), play.game().menus.asks), (Page::Pause, None), "No has the focus");
        play.click("pause/entries/save")?.step(10).click("saves/places/2/choose")?.step(4).press("escape").step(4);
        play.click("pause/entries/leave")?.step(120);
        assert_eq!(page(&play), Page::Title, "all is saved, so there is no question");
        // Continue is the newest one, with everything as it was.
        assert!(play.shows("The camp · just now")?);
        play.click("title/entries/resume")?.step(60);
        play.until(120, |game| !game.menus.is_paused())?;
        assert_eq!((page(&play), play.game().menus.playing.as_str()), (Page::Game, "system/menus"));
        assert!((play.game().left - (70. - 400. / 60.)).abs() < 1., "{}", play.game().left);
        Ok(())
    }

    /// A lost level goes on from the last flag, and without one from its beginning.
    #[test]
    fn a_lost_level_goes_on_where_it_was_saved() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(40).press("enter").step(2);
        begins(&mut play)?;
        let lose = |play: &mut Play<Demo>| {
            play.game_mut().left = 0.01;
            play.step(80);
            let outcome = play.game().menus.outcome.as_ref().map(|outcome| outcome.end);
            assert_eq!((page(play), outcome), (Page::End, Some(End::Lost)));
            play.press("enter").step(4).press("enter").step(4);
            begins(play)
        };
        play.step(120);
        lose(&mut play)?;
        assert!(play.game().left > 69., "{}", play.game().left);
        play.step(120)
            .send(Command::Menu(menus::Command::Saves(crate::kit::saves::Command::Save("1".into()))))
            .step(60);
        let left = play.game().left;
        lose(&mut play)?;
        assert!((play.game().left - left).abs() < 1.6, "{} and {left}", play.game().left);
        Ok(())
    }

    /// All pages can be read: nothing covered, cut off or without contrast, in each style.
    #[test]
    fn every_page_is_in_order() -> Result<()> {
        for style in [Style::Calm, Style::Playful, Style::Dark] {
            let mut play = Play::<Demo>::scene(1, "system/menus")?;
            play.send(Command::Style(style)).step(5);
            for page in [Page::Pause, Page::Save, Page::Load, Page::Settings, Page::Levels, Page::Credits, Page::Title]
            {
                play.send(Command::Menu(menus::Command::Open(page))).step(60);
                let told = play.ui()?;
                // Lines of the credits come and go at the edges of the window, and are hard to read there.
                let fine = |line: &str| page == Page::Credits && !line.contains("outside");
                let bad = told.lines().find(|line| line.starts_with("problem") && !fine(line));
                assert!(bad.is_none(), "{style:?} {page:?}: {told}");
                play.send(Command::Menu(menus::Command::Back)).step(2);
            }
        }
        Ok(())
    }
}
