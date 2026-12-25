//! The road: a company that goes from battle to battle, and gets better on the way. It lies over the game of single
//! battles, which knows nothing of it but the lines that are marked with `ROAD`. `sh without-road.sh` takes all of it out.
use super::dice;
use super::files::{self, Field, Kind, Level};
use super::pages::{HINTS, LIGHT};
use super::rules::{Battle, Event, Side};
use super::show;
use super::state::{Command, Page, State, Tally};
use crate::kit::grid::Cell;
use crate::kit::icons;
use crate::kit::transition::Transition;
use agentengine_game::Bot;
use agentengine_game::canvas::Image;
use agentengine_game::prelude::*;
use agentengine_game::reflect::closest;
use agentengine_game::ui::Align;
use std::collections::BTreeMap;

pub static ROAD: Tuning<Road> = Tuning::new("assets/road.toml", include_str!("../assets/road.toml"));

/// `assets/road.toml`: the way from battle to battle.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Road {
    /// Who begins it.
    pub team: Vec<String>,
    /// Told at the end of it, and the light that the road has then.
    pub end: String,
    pub end_light: String,
    /// The first is where it begins. Whatever leads nowhere is the end.
    pub stops: Vec<Stop>,
    /// A board like that of a battle. Its letters `A` to `H` are the stops, and the company begins at `1`, `2` ..
    pub map: Field,
    /// The names in `assets/menus.toml` of a battle that is another one each day, and of one by chance.
    pub day: String,
    pub chance: String,
}
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Stop {
    /// Its letter in the map.
    pub at: String,
    pub battle: String,
    /// The letters of those that come after it.
    pub leads: Vec<String>,
    /// Who comes along after this battle: the first of these who is not there yet.
    pub joins: Vec<String>,
}

impl Road {
    /// The stops on a way to the first that fits, without that one.
    pub fn way(&self, from: &Stop, fits: impl Fn(&Stop) -> bool + Copy) -> Option<Vec<Stop>> {
        if fits(from) {
            return Some(Vec::new());
        }
        let next = from.leads.iter().filter_map(|at| self.stop(at));
        next.filter_map(|next| self.way(next, fits)).next().map(|rest| [vec![from.clone()], rest].concat())
    }
    /// Who is there after these stops.
    pub fn team_after(&self, way: &[Stop]) -> Vec<String> {
        let mut team = self.team.clone();
        for stop in way {
            team.extend(stop.joins.iter().find(|name| !team.contains(name)).cloned());
        }
        team
    }
    pub fn stop(&self, at: &str) -> Option<&Stop> {
        self.stops.iter().find(|stop| stop.at == at)
    }
}

/// Something that makes a hero better: `assets/gifts/*.toml`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Gift {
    pub name: String,
    pub about: String,
    pub icon: String,
    /// The kind that gets it.
    pub who: String,
    /// What is added to its numbers, by their path in the file of the kind, or what they become: `"body/heavy" = true`.
    pub add: BTreeMap<String, Value>,
}

impl Gift {
    /// Numbers are added, and all else is replaced.
    pub fn give(&self, kind: &mut Kind) -> Result<()> {
        for (path, more) in &self.add {
            let old = agentengine_game::reflect::find(kind, path)?.pop().map(|(_, old)| old);
            let sum = old.and_then(|old| old.as_i64()).zip(more.as_i64()).map(|(old, more)| json!(old + more));
            agentengine_game::reflect::write_value(kind, path, &sum.unwrap_or_else(|| more.clone()))?;
        }
        Ok(())
    }
}

/// The heroes with what they have been given.
pub fn company(world: &World, team: &[String], gifts: &[String]) -> Vec<(String, Kind)> {
    let (mut team, all) = (files::company(world, team), world.files::<Gift>());
    for gift in gifts.iter().filter_map(|name| all.get(name)) {
        for (_, kind) in team.iter_mut().filter(|(name, _)| *name == gift.who) {
            // Whatever does not fit was told by `check`.
            let _ = gift.give(kind);
        }
    }
    team
}

impl Field {
    /// Where a letter stands in `things`.
    pub fn find(&self, letter: &str) -> Option<[i32; 2]> {
        let rows: Vec<&str> = self.things.lines().filter(|row| !row.is_empty()).collect();
        let (y, x) = rows.iter().enumerate().find_map(|(y, row)| Some((y, row.find(letter)?)))?;
        Some([x as i32, (rows.len() - 1 - y) as i32])
    }
}

/// How far the company has come. It is a part of the state.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Run {
    /// The letter of the stop where the company is, and of those that are won.
    pub at: String,
    pub won: Vec<String>,
    pub gifts: Vec<String>,
    /// Of all battles together, for the end.
    pub tally: Tally,
    /// The gifts to choose from.
    pub offers: Vec<String>,
    /// Covers the picture on the way to another page.
    pub veil: Transition,
    pub goes: Option<Page>,
    /// The number of the day, for the battle of the day.
    pub today: u64,
}

/// Mistakes in `assets/gifts` and `assets/road.toml`.
pub fn check(world: &World) -> Vec<Fault> {
    let (kinds, battles) = (files::kinds(world), world.files::<Field>());
    let mut faults = Vec::new();
    let mut tell = |file: String, fault: Fault| faults.push(fault.at(file, 0));
    let nobody = |name: &str| {
        Fault::new(format!("there is no kind `{name}`")).fix(closest(name, kinds.keys().map(String::as_str)))
    };
    for (name, gift) in world.files::<Gift>().iter() {
        let done = kinds.get(&gift.who).ok_or_else(|| nobody(&gift.who)).and_then(|kind| gift.give(&mut kind.clone()));
        if let Err(fault) = done {
            tell(format!("assets/gifts/{name}.toml"), fault);
        }
    }
    if let Err(fault) = Battle::new(&ROAD.map, &files::company(world, &[]), &kinds, &Level::default()) {
        tell("assets/road.toml".into(), fault);
    }
    for name in
        ROAD.team.iter().chain(ROAD.stops.iter().flat_map(|stop| &stop.joins)).filter(|name| !kinds.contains_key(*name))
    {
        tell("assets/road.toml".into(), nobody(name));
    }
    for stop in &ROAD.stops {
        let (at, battle) = (&stop.at, &stop.battle);
        if !battles.contains_key(battle) {
            let fix = closest(battle, battles.keys().map(String::as_str));
            tell(
                "assets/road.toml".into(),
                Fault::new(format!("the stop {at} has a battle `{battle}`, which is no file")).fix(fix),
            );
        }
        for lost in stop.leads.iter().filter(|to| ROAD.stop(to).is_none()) {
            tell(
                "assets/road.toml".into(),
                Fault::new(format!("the stop {at} leads to `{lost}`, which is no stop"))
                    .fix("write `[[stops]]` with this `at`"),
            );
        }
        if ROAD.map.find(at).is_none() {
            tell(
                "assets/road.toml".into(),
                Fault::new(format!("the stop {at} is not in `things` of the `map`")).fix("write its letter there"),
            );
        }
    }
    faults
}

/// What the game calls, in its lines with `ROAD`.
impl State {
    /// Where the company can go now.
    pub fn ways(&self) -> Vec<&'static Stop> {
        let road = ROAD.get();
        match road.stop(&self.run.at) {
            None => road.stops.first().into_iter().collect(),
            Some(stop) if !self.run.won.contains(&stop.at) => vec![stop],
            Some(stop) => stop.leads.iter().filter_map(|at| road.stop(at)).collect(),
        }
    }
    /// Who comes along after the battle of a stop.
    fn joins(&self, stop: &'static Stop) -> Option<&'static String> {
        stop.joins.iter().find(|name| !self.team.contains(name))
    }

    /// From the title: the battle of the day, one by chance, or the road.
    pub fn begin_road(&mut self, start: &Start) -> Result<()> {
        // "Start over" in the middle of it: what was reached stays.
        match self.page {
            Page::Gifts => return Ok(()),
            Page::Road if !self.ways().is_empty() => return self.open_road(start),
            _ => {}
        }
        self.run = Run { today: self.run.today, ..Run::default() };
        let (day, chance) = (self.menus.playing == ROAD.day, self.menus.playing == ROAD.chance);
        if day || chance {
            let seed = if day { self.run.today } else { self.random.bits() };
            (self.field, self.team, self.run.gifts) = dice::battle(seed, &self.world, self.level())?;
            self.field.name.clone_from(&self.menus.playing);
            return self.open_battle(start);
        }
        self.team.clone_from(&ROAD.team);
        self.open_road(start)
    }
    /// Somebody has asked for one battle of the road, which goes on after it: with the company that has come so far.
    pub fn is_on_road(&mut self, battle: &str) {
        let Some(way) = ROAD.stops.first().and_then(|first| ROAD.way(first, |stop| stop.battle == battle)) else {
            return;
        };
        self.team = ROAD.team_after(&way);
        self.run.won = way.into_iter().map(|stop| stop.at).collect();
        self.run.at =
            ROAD.stops.iter().find(|stop| stop.battle == battle).map_or(String::new(), |stop| stop.at.clone());
        self.menus.playing = self.menus.all().first().map_or(String::new(), |level| level.key().into());
    }

    fn open_road(&mut self, start: &Start) -> Result<()> {
        let mut field = ROAD.map.clone();
        let done = self.ways().is_empty();
        if done {
            field.light.clone_from(&ROAD.end_light);
        }
        let mut battle = Battle::new(&field, &self.company(), &files::kinds(&self.world), self.level())?;
        if let Some(at) = field.find(&self.run.at).filter(|_| !self.run.at.is_empty()) {
            for (who, cell) in around(&battle, at, self.team.len()).into_iter().enumerate() {
                battle.pieces[who].cell = cell;
            }
        }
        self.show_board(start, Page::Road, field, battle)?;
        if done {
            // Everybody looks at what they have done, before the page with the numbers comes.
            self.show.queue.pause(0.6);
            self.show.queue.push(Event::Over { won: true }, 4.);
        }
        for stop in &ROAD.stops {
            let lit = done || self.run.won.contains(&stop.at);
            let Some(cell) = self.field.find(&stop.at) else { continue };
            let at = show::place(&self.battle, cell) + Vec3::new(0.7, 0., -0.7);
            let post = if lit { "thing/lantern" } else { "thing/lantern-dark" };
            start.spawn(&mut self.world, post, &format!("stop-{}", stop.at), at)?;
        }
        Ok(())
    }

    /// The picture closes, and behind it is another page.
    fn leave(&mut self, page: Page) {
        self.run.goes = Some(page);
        self.run.veil = Transition { close: 0.4, hold: 0.25, open: 0.5, ..Transition::default() };
        self.run.veil.start();
    }
    pub fn step_road(&mut self, step: &mut Step<Command>) {
        if !self.run.veil.step(step.seconds) {
            return;
        }
        let Some(page) = self.run.goes.take() else { return };
        let start = step.start(self.random.bits(), None);
        let done = if page == Page::Battle {
            let stop = ROAD.stop(&self.run.at).map_or("", |stop| &stop.battle);
            self.field = self.world.files::<Field>().get(stop).cloned().unwrap_or_default();
            self.open_battle(&start)
        } else {
            self.open_road(&start)
        };
        if let Err(fault) = done {
            step.fault(fault);
            self.run.at = self.run.won.last().cloned().unwrap_or_default();
        }
        self.menus.saves.checkpoint(step);
        if page == Page::Battle {
            // The road has said it already, and here its sign would lie on a button.
            self.menus.saves.sign = 0.;
        }
    }
    /// The company has arrived, or stands at the end.
    pub fn settle_road(&mut self, step: &mut Step<Command>) {
        if self.page != Page::Road {
            return;
        }
        if self.ways().is_empty() {
            let end = self.run.tally.outcome(self.menus.played).title("The road is lit").text(&ROAD.end);
            self.menus.win(step, end);
        } else if self.ways().iter().any(|stop| stop.at == self.run.at) && self.run.goes.is_none() {
            self.leave(Page::Battle);
        }
    }

    /// A battle is won. `false` if it was none of the road.
    pub fn is_stop_won(&mut self, tally: &Tally) -> bool {
        let Some(stop) = ROAD.stop(&self.run.at) else { return false };
        self.run.tally.add(tally);
        self.run.won.push(stop.at.clone());
        if stop.leads.is_empty() {
            // The end: the road once more, with all of its lanterns.
            self.leave(Page::Road);
            return true;
        }
        self.team.extend(self.joins(stop).cloned());
        let gifts = self.world.files::<Gift>();
        let fits = |name: &String, gift: &Gift| self.team.contains(&gift.who) && !self.run.gifts.contains(name);
        let mut offers: Vec<String> =
            gifts.iter().filter(|(name, gift)| fits(name, gift)).map(|(name, _)| name.clone()).collect();
        self.random.shuffle(&mut offers);
        offers.truncate(1 + tally.kept as usize);
        (self.run.offers, self.page) = (offers, Page::Gifts);
        self.field.music.clone_from(&ROAD.map.music);
        true
    }

    /// A command, if the company is on its way. `false` leaves it to the battle.
    pub fn obey_road(&mut self, command: &Command, step: &mut Step<Command>) -> bool {
        match (self.page, command) {
            _ if self.run.veil.is_running() => {}
            (Page::Road, Command::Go(at)) if self.ways().iter().any(|stop| stop.at == *at) => self.go(at, step),
            (Page::Road, Command::Click) => {
                let cursor = self.choice.cursor;
                let near = |stop: &&&Stop| {
                    self.field
                        .find(&stop.at)
                        .is_some_and(|at| (at[0] - cursor[0]).abs() + (at[1] - cursor[1]).abs() <= 1)
                };
                if let Some(at) = self.ways().iter().find(near).map(|stop| stop.at.clone()) {
                    self.go(&at, step);
                }
            }
            (Page::Gifts, Command::Take(name)) if self.run.offers.contains(name) => {
                self.run.gifts.push(name.clone());
                self.run.offers.clear();
                step.sound("level-up", ());
                self.leave(Page::Road);
            }
            (page, _) => return page != Page::Battle,
        }
        true
    }
    fn go(&mut self, at: &str, step: &mut Step<Command>) {
        if self.run.at == at && !self.ways().iter().any(|stop| stop.at == at) || self.show.is_busy() {
            return;
        }
        step.sound("confirm", ());
        self.run.at = at.to_string();
        let to = around(&self.battle, self.field.find(at).unwrap_or_default(), self.team.len());
        for (who, cell) in to.into_iter().enumerate() {
            self.battle.pieces[who].body.steps = 99;
            self.battle.walk(who, cell);
        }
        self.show.tell(&self.world, &mut self.battle);
        self.show.queue.pause(1.6);
    }

    /// What a bot of `agentengine playtest` presses here.
    pub fn play_road(&self, bot: &mut Bot) {
        if self.page == Page::Road {
            let ways = self.ways();
            let way = ways[bot.random().whole(0, ways.len() as i64 - 1) as usize];
            bot.click(&format!("road/ways/{}", way.at));
        } else {
            let gift = bot.random().pick(&self.run.offers).cloned().unwrap_or_default();
            bot.click(&format!("gifts/offers/{gift}"));
        }
    }

    /// Over the stops where the company can go.
    pub fn road_signs(&self, frame: &mut Frame) {
        for stop in self.ways() {
            let Some(at) = self.field.find(&stop.at) else { continue };
            let all = self.world.files::<Field>();
            let name = all.get(&stop.battle).map_or("", |field| &field.name);
            let key = self.with_keys("{choose}", &frame.grip());
            let place = show::place(&self.show.seen, at) + Vec3::UP * 2.6;
            HINTS.sign(frame, place, key.trim_matches(['{', '}']), name);
        }
    }

    pub fn road_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let ways = self.ways();
        if self.show.is_busy() || self.run.goes.is_some() || ways.is_empty() {
            return;
        }
        // Not to what was used last: that was how hard it is, and the first key would have changed it.
        ui.focus("road/ways");
        ui.anchor(Anchor::TopRight).id("hard").padding_xy(16, 12).width(332).panel(|ui| self.hard_rows(ui, send));
        let gifts = self.world.files::<Gift>();
        if !self.run.gifts.is_empty() {
            ui.anchor(Anchor::TopLeft).id("have").padding_xy(16, 12).gap(6).panel(|ui| {
                ui.strong().label("What you have");
                for gift in self.run.gifts.iter().filter_map(|name| gifts.get(name)) {
                    ui.gap(8).align(Align::Center).row(|ui| {
                        icons::show(ui, &gift.icon, 22., ui.theme().colors.accent);
                        ui.label(&gift.name);
                    });
                }
            });
        }
        ui.anchor(Anchor::Bottom).id("road").gap(12).align(Align::Center).column(|ui| {
            if ways.len() > 1 {
                ui.padding_xy(18, 8).panel(|ui| ui.heading("Which way?"));
            }
            ui.id("ways").gap(16).align(Align::Stretch).row(|ui| {
                for (n, stop) in ways.iter().enumerate() {
                    let Some(field) = self.world.files::<Field>().get(&stop.battle).cloned() else {
                        continue;
                    };
                    if n == 0 {
                        ui.autofocus();
                    }
                    ui.id(&stop.at).width(440).padding_xy(22, 16);
                    let card = ui.clickable(&field.name, |ui| {
                        ui.width(396).gap(7).column(|ui| {
                            ui.text_size(26).heading(&field.name);
                            ui.paragraph(&field.text);
                            ui.gap(8).align(Align::Center).row(|ui| {
                                icons::show(ui, "flag", 22., LIGHT);
                                ui.strong().label(self.goal_words(&field.goal));
                            });
                            if let Some(joins) = self.joins(stop) {
                                ui.gap(8).align(Align::Center).row(|ui| {
                                    icons::show(ui, "person", 22., LIGHT);
                                    ui.strong().label(format!("{} waits there", show::kind(&self.world, joins).name));
                                });
                            }
                        });
                    });
                    if card.clicked() {
                        send.push(Command::Go(stop.at.clone()));
                    }
                }
            });
        });
    }

    pub fn gifts_page(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if self.run.offers.is_empty() {
            return;
        }
        let gifts = self.world.files::<Gift>();
        ui.focus("gifts/offers");
        ui.anchor(Anchor::Center).id("gifts").gap(14).align(Align::Center).column(|ui| {
            ui.banner("The lanterns burn");
            let kept = self.battle.lanterns();
            let from = match kept {
                0 => "No lantern was kept, so there is one gift and no choice.".to_string(),
                1 => "One lantern was kept, so there are two gifts to choose from.".into(),
                n => format!("{n} lanterns were kept, so there are {} gifts to choose from.", n + 1),
            };
            ui.padding_xy(18, 8).panel(|ui| ui.label(from));
            ui.id("offers").gap(16).align(Align::Stretch).row(|ui| {
                for (n, name) in self.run.offers.iter().enumerate() {
                    let Some(gift) = gifts.get(name) else { continue };
                    let who: Kind = show::kind(&self.world, &gift.who);
                    if n == 0 {
                        ui.autofocus();
                    }
                    ui.id(name).width(250).padding_xy(18, 18);
                    let card = ui.clickable(&gift.name, |ui| {
                        ui.width(214).gap(10).align(Align::Center).column(|ui| {
                            icons::show(ui, &gift.icon, 84., LIGHT);
                            ui.text_align(Align::Center).text_size(23).heading(&gift.name);
                            ui.text_align(Align::Center).paragraph(&gift.about);
                            let face = self.show.seen.side(Side::Us).find(|(_, piece)| piece.kind == gift.who);
                            ui.gap(10).align(Align::Center).row(|ui| {
                                if let Some((one, _)) = face {
                                    let face = Image::new(format!("face:p{one}#3a4a63"), 128, 128);
                                    ui.width(48).height(48).radius(8).image(&face);
                                }
                                ui.strong().label(format!("For {}", who.name));
                            });
                        });
                    });
                    if card.clicked() {
                        send.push(Command::Take(name.clone()));
                    }
                }
            });
            if let Some(new) = self.team.get(self.battle.side(Side::Us).filter(|(who, _)| *who < 6).count()) {
                let name = show::kind(&self.world, new).name;
                ui.padding_xy(18, 8).panel(|ui| ui.strong().label(format!("{name} comes along.")));
            }
        });
    }
}

/// Places for so many around a cell, the nearest first.
fn around(battle: &Battle, at: Cell, count: usize) -> Vec<Cell> {
    let far = |cell: &Cell| (cell[0] - at[0]).abs() * 2 + (cell[1] - at[1]).abs() * 2 + i32::from(cell[1] > at[1]);
    let free = |cell: &Cell| {
        let thing = battle.at(*cell).is_some_and(|who| battle.pieces[who].side == Side::Nobody);
        !battle.spot(*cell).ground.is_deadly() && !thing && *cell != at
    };
    let mut cells: Vec<Cell> = battle.cells().filter(free).collect();
    cells.sort_by_key(far);
    cells.truncate(count);
    cells
}

/// For the measure of how hard a battle is: the company with as many gifts, by chance, as it has by then.
#[cfg(test)]
pub fn with_gifts(
    world: &World,
    battle: &str,
    mut team: Vec<(String, Kind)>,
    random: &mut Random,
) -> Result<Vec<(String, Kind)>> {
    let way = ROAD.way(&ROAD.stops[0], |stop| stop.battle == battle).unwrap_or_default();
    let all = world.files::<Gift>();
    let mut gifts: Vec<&Gift> = all.values().filter(|gift| team.iter().any(|(name, _)| *name == gift.who)).collect();
    random.shuffle(&mut gifts);
    for gift in gifts.iter().take(way.len()) {
        team.iter_mut().filter(|(name, _)| *name == gift.who).try_for_each(|(_, kind)| gift.give(kind))?;
    }
    Ok(team)
}

#[cfg(test)]
pub mod tests {
    use super::super::mind;
    use super::*;
    use crate::kit::menus;

    /// Goes on, or takes a gift.
    pub fn go_on(play: &mut Play<State>) -> Result<()> {
        play.until(2400, |game| !game.run.veil.is_running() && game.run.goes.is_none())?;
        let game = play.game();
        match game.page {
            // At the end of the road there is nowhere to go.
            Page::Road if game.ways().is_empty() => drop(play.step(5)),
            Page::Road => {
                let at = game.ways()[0].at.clone();
                play.send(Command::Go(at)).until(2400, |game| game.page == Page::Battle)?;
            }
            _ => {
                // With the key alone, as with a gamepad: it takes what has the focus, and then goes on.
                let level = game.hard;
                play.step(5).press("space").until(600, |game| game.page == Page::Road)?;
                play.until(600, |game| !game.run.veil.is_running())?;
                play.step(5).press("space").until(2400, |game| game.page == Page::Battle)?;
                assert_eq!(play.game().hard, level, "the key has changed how hard it is");
            }
        }
        Ok(())
    }

    #[test]
    fn the_whole_road() -> Result<()> {
        let mut play = Play::<State>::new(3)?;
        play.send(Command::Menu(menus::Command::Play("The old road".into()))).step(150);
        play.send(Command::Level(0)).send(Command::Fast(true)).step(2);
        let mut few = 1;
        for _ in 0..1500 {
            let (over, won) = (play.game().menus.is_over(), play.game().battle.won);
            match won {
                // The road, with all of its lanterns.
                None if over => break,
                // Who has lost tries that battle again, and does something else.
                Some(false) if over => {
                    few += 1;
                    play.step(120).send(Command::Menu(menus::Command::Retry)).step(200);
                }
                _ => super::super::tests::play_on(&mut play, few)?,
            }
        }
        assert_eq!((play.game().menus.is_over(), play.game().run.won.len()), (true, 5), "{}", play.log().join("\n"));
        assert!(play.mistakes().is_empty(), "{:?}", play.mistakes());
        // The recording of it plays back.
        play.check()
    }

    /// Escape on the page of the gifts is a pause, and nothing is lost by it, nor by leaving the game there.
    #[test]
    fn a_gift_waits() -> Result<()> {
        let mut play = Play::<State>::scene(1, "ford")?;
        play.until(900, |game| !game.show.is_busy())?;
        play.game_mut().battle.won = Some(true);
        play.until(60, |game| game.page == Page::Gifts)?;
        let offers = play.game().run.offers.clone();
        assert!(offers.len() > 1);
        play.step(30).press("escape").step(30);
        assert_eq!(play.game().menus.page, menus::Page::Pause);
        play.press("escape").step(30).press("backspace").step(30).press("mouse right").step(30);
        assert_eq!((play.game().menus.page, play.game().page), (menus::Page::Game, Page::Gifts));
        assert_eq!((&play.game().run.offers, play.game().run.gifts.len()), (&offers, 0));
        play.press("escape").step(30).send(Command::Menu(menus::Command::Again)).step(200);
        assert_eq!((&play.game().run.offers, play.game().page), (&offers, Page::Gifts));
        Ok(())
    }

    /// The battle of a day is the same for everybody, and a good player can win it.
    #[test]
    fn every_day_has_its_battle() -> Result<()> {
        let play = Play::<State>::new(1)?;
        let world = &play.game().world;
        let (kinds, level) = (files::kinds(world), &files::LEVELS.levels[1]);
        let mut won = 0;
        for day in 20_000..20_010 {
            let (field, team, gifts) = dice::battle(day, world, level)?;
            assert!((field.clone(), team.clone(), gifts.clone()) == dice::battle(day, world, level)?);
            let company = company(world, &team, &gifts);
            let start = Battle::new(&field, &company, &kinds, level)?;
            let end = mind::play_out(start, level.clever, 1, &mut Random::new(day));
            won += i32::from(end.won == Some(true));
        }
        assert!(won >= 8, "{won} of 10");
        Ok(())
    }
}
