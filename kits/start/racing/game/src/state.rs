//! The state of the game, what changes it, and in which order a tick goes.
use super::items;
use super::race::{self, Entrant, Ghost, LIGHTS, Mode, RULES, Race};
use super::{bots, pages, rivals, signs, view};
use crate::kit::car::{self, Car, Event, Wish};
use crate::kit::driver::{self, Driver, Racer};
use crate::kit::engines::{self, Motor};
use crate::kit::hud::{Chart, Hud};
use crate::kit::menus::{self, Level, Menus};
use crate::kit::{ambience, track};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;
use std::cmp::Reverse;

/// Everything that a later tick depends on. Agents see it and set it by path.
#[derive(Clone, Reflect)]
pub struct State {
    pub world: World,
    pub physics: Physics,
    pub menus: Menus,
    pub hud: Hud,
    pub random: Random,
    pub choice: Choice,
    /// Which race of the cup it is, from 0, and the points so far, the best first.
    pub round: usize,
    pub cup: Vec<Score>,
    /// The next race of the cup comes, so the points of this one count. Whoever begins it again loses them.
    pub next: bool,
    pub race: Race,
    /// The player looks back.
    pub back: bool,
    /// How many drifts were good for a boost. The hint goes away after some of them.
    pub drifts: u32,
}

/// What the player chooses in the garage.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Choice {
    pub mode: Mode,
    pub class: usize,
    pub track: usize,
    pub pilot: String,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Score {
    pub pilot: String,
    pub points: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Drive(Wish),
    Item,
    Horn,
    LookBack(bool),
    /// Not the whole flight over the track.
    Skip,
    Choose(Choice),
    /// From the garage into the race, and from a result to whatever comes next.
    Go,
    Menu(menus::Command),
}

pub const GARAGE: &str = "garage";
pub const PODIUM: &str = "podium";

impl Game for State {
    const NAME: &str = "racing";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Turbo Cup".into();
        settings.quick_effects = true;
        settings.tables.push(&RULES);
        settings.overlays.push("course".into());
        let keys = &mut settings.bindings;
        car::keys(keys);
        keys.label("gas", "Brake/Gas")
            .label("steer", "Left/Right")
            .label("drift", "Drift")
            .label("back", "To the road");
        keys.action("item", ["e", "shift", "pad west"]).label("item", "Use item");
        keys.action("look_back", ["c", "pad left shoulder"]).label("look_back", "Look back");
        keys.action("horn", ["h", "pad down"]).label("horn", "Horn");
        menus::settings(settings);
    }

    fn types(types: &mut Types) {
        crate::kit::types(types);
        race::types(types);
        items::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let menus = Menus::new(start);
        let world = match start.scene.clone() {
            Some(scene) => start.load(&scene)?,
            None => start.load(&menus::TABLE.scene)?,
        };
        let pilot = start.kept::<String>("pilot").unwrap_or_else(|| race::pilots(&world)[0].0.clone());
        let mut own = Self {
            world,
            physics: Physics::new(),
            menus,
            hud: Hud::default(),
            random: start.random.clone(),
            choice: Choice { mode: Mode::Cup, class: 0, track: 0, pilot },
            round: 0,
            cup: Vec::new(),
            next: false,
            race: Race::default(),
            back: false,
            drifts: start.kept("drifts").unwrap_or(0),
        };
        own.arrive(start)?;
        Ok(own)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        self.back = false;
        for command in step.commands {
            match command {
                Command::Drive(wish) => wish.give(&mut self.world),
                Command::Item => self.fire(step),
                Command::Horn => self.horn(step),
                Command::LookBack(back) => self.back = *back,
                Command::Skip => self.race.skip(),
                Command::Choose(choice) => {
                    if choice.pilot != self.choice.pilot {
                        step.keep("pilot", choice.pilot.clone());
                    }
                    self.choice = choice.clone();
                }
                Command::Go => self.go(step),
                Command::Menu(command) => self.menus.obey(command, step),
            }
        }
        if self.menus.step(&mut self.world, step) {
            if let Err(fault) = self.arrive(&step.start(0, None)) {
                step.fault(fault);
            }
            self.race.ghost = step.kept::<Ghost>(&self.ghost_name());
            self.race.haunted(&mut self.world, step, self.choice.mode);
        }
        // Behind the title the others race on.
        if self.menus.is_paused() && !self.menus.playing.is_empty() {
            return;
        }
        self.hud.step(step.seconds);
        if self.race.on {
            self.drive(step);
        } else {
            pages::show(self, step);
        }
        ambience::step(&mut self.world, step);
        view::music(self, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    /// What the player does becomes commands, so that agents and recordings can do the same.
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !self.race.on && !self.menus.playing.is_empty() && !self.menus.is_paused() {
            // The garage and the podium are pages themselves. Nothing there has to stop.
            if input.pressed("pause") {
                send.push(Command::Menu(menus::Command::Title));
            }
            return;
        }
        if !self.menus.controls(input, send, Command::Menu) || !self.race.on {
            return;
        }
        if self.race.clock < -LIGHTS && (input.pressed("drift") || input.pressed("item")) {
            send.push(Command::Skip);
        }
        if self.race.is_over() {
            return;
        }
        send.extend(Wish::read(&self.world, input).map(Command::Drive));
        if input.pressed("item") {
            send.push(Command::Item);
        }
        if input.pressed("horn") {
            send.push(Command::Horn);
        }
        if input.held("look_back") {
            send.push(Command::LookBack(true));
        }
    }

    fn mouse(&self) -> Mouse {
        if self.menus.is_open() || !self.race.on || self.race.is_over() { Mouse::Visible } else { Mouse::Hidden }
    }
    fn preferences(&self) -> Preferences {
        self.menus.preferences()
    }

    fn draw(&self, frame: &mut Frame) {
        signs::draw(self, frame);
    }
    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        if !self.menus.is_open() {
            pages::ui(self, ui, send);
        }
        self.menus.ui(ui, send, Command::Menu);
    }

    fn playtest(&self, bot: &mut Bot) {
        bots::playtest(self, bot);
    }
}

impl State {
    /// Another scene is there: put into it whatever the game adds.
    pub fn arrive(&mut self, start: &Start) -> Result<()> {
        if std::mem::take(&mut self.next) {
            self.cup = self.points();
            self.round += 1;
        }
        (self.physics, self.hud, self.race) = (Physics::new(), Hud::default(), Race::default());
        let level = |scene: &str, name: &str| Level { scene: scene.into(), name: name.into(), ..Level::default() };
        let playing = self.menus.playing.clone();
        // The title needs no page with levels, because the garage is one. While a race loads, its number is shown.
        self.menus.levels = match playing.as_str() {
            "" | GARAGE => vec![level(GARAGE, "Garage")],
            PODIUM => vec![level(PODIUM, "Podium")],
            _ => RULES.tracks.iter().map(|own| level(&own.scene, &own.name)).collect(),
        };
        if let Some(track) = RULES.tracks.iter().position(|own| own.scene == playing) {
            self.choice.track = track;
        }
        if playing == GARAGE {
            (self.round, self.cup) = (0, Vec::new());
            // The title says what is played. From a race one comes back for the same again.
            self.choice.mode = match self.menus.mode.as_str() {
                "cup" => Mode::Cup,
                "trial" => Mode::Trial,
                "practice" => Mode::Practice,
                _ => self.choice.mode,
            };
        }
        if self.world.first::<super::course::Course>().is_none() {
            self.menus.fresh = false;
            return pages::arrive(self, start);
        }
        // Only a cup is worth a place of its own among the saved games.
        self.menus.fresh &= self.choice.mode == Mode::Cup;
        let me = (!playing.is_empty()).then(|| self.choice.pilot.clone());
        let order = match self.choice.mode {
            Mode::Cup => race::grid(&self.world, me.as_deref(), &self.cup),
            Mode::Trial | Mode::Practice if me.is_some() => me.iter().cloned().collect(),
            _ => race::grid(&self.world, None, &[]),
        };
        let class = self.class();
        self.race = Race::begin(start, &mut self.world, &order, me.as_deref(), class, &mut self.random)?;
        if me.is_none() {
            // They are on their way already.
            self.race.clock = 0.;
        }
        super::course::soak(&mut self.world);
        view::arrive(self, start)
    }

    pub fn class(&self) -> usize {
        self.choice.class.min(RULES.classes.len() - 1)
    }
    pub fn ghost_name(&self) -> String {
        format!("ghost-{}-{}", self.menus.playing, RULES.classes[self.class()].name.to_lowercase())
    }

    /// The points of the cup with those of this race, the best first. With the same points the player is in front.
    pub fn points(&self) -> Vec<Score> {
        let mut all = self.cup.clone();
        for line in &self.race.results {
            match all.iter_mut().find(|score| score.pilot == line.pilot) {
                Some(score) => score.points += line.points,
                None => all.push(Score { pilot: line.pilot.clone(), points: line.points }),
            }
        }
        let me = &self.choice.pilot;
        all.sort_by_key(|score| (Reverse(score.points), score.pilot != *me, score.pilot.clone()));
        all
    }

    /// What comes after this page.
    fn go(&mut self, step: &mut Step<Command>) {
        let tracks = &RULES.tracks;
        let scene = match (self.menus.playing.as_str(), self.choice.mode) {
            (GARAGE, Mode::Cup) => tracks[0].scene.clone(),
            (GARAGE, _) => tracks[self.choice.track.min(tracks.len() - 1)].scene.clone(),
            (PODIUM, _) => GARAGE.into(),
            (_, Mode::Cup) if self.race.is_over() => {
                self.next = true;
                tracks.get(self.round + 1).map_or(PODIUM.into(), |track| track.scene.clone())
            }
            (playing, _) if self.race.is_over() => playing.to_owned(),
            _ => return,
        };
        self.menus.obey(&menus::Command::Play(scene), step);
    }

    fn fire(&mut self, step: &mut Step<Command>) {
        let Some(player) = race::player(&self.world).filter(|_| self.race.is_running() && !self.race.is_over()) else {
            return;
        };
        if self.world.get::<Entrant>(player).is_some_and(|own| own.item.is_none()) {
            step.sound("refuse", ()).volume = 0.5;
        }
        items::fire(&mut self.world, step, player);
    }
    fn horn(&mut self, step: &mut Step<Command>) {
        if race::player(&self.world).is_some() {
            step.sound("horn", ());
        }
    }

    /// One tick of a race. The order matters: first what everybody wants, then the cars, then what one sees.
    fn drive(&mut self, step: &mut Step<Command>) {
        if step.is_frozen(&self.world) {
            return;
        }
        let class = &RULES.classes[self.class()];
        let player = race::player(&self.world);
        self.race.clock += step.seconds;
        let clock = self.race.clock;
        view::lights(self, step);

        let way = player.and_then(|player| self.world.get::<Racer>(player)).map(|racer| racer.way);
        rivals::step(&mut self.world, &mut self.random, class, way, clock, step.seconds);
        let laps = driver::step(&mut self.world, step);
        if let Some(player) = player {
            self.race.start(&mut self.world, step, player);
            if self.race.is_running() && !self.race.is_over() {
                race::help(&mut self.world, player, class.help);
            }
        }
        if self.race.is_running() {
            race::rescue(&mut self.world, step);
        }
        for lap in laps {
            self.lap(step, &lap, player);
        }
        for who in rivals::use_items(&self.world) {
            items::fire(&mut self.world, step, who);
        }
        for news in items::step(&mut self.world, step) {
            view::tell(self, step, &news, player);
        }
        for taken in track::step(&mut self.world, step) {
            let order = Race::order(&self.world);
            let place = order.iter().position(|car| *car == taken.car).unwrap_or(0);
            let item = items::draw(&mut self.random, place, order.len());
            let waits = class.items * self.random.range(0.5, 1.4);
            let Some(own) = self.world.get_mut::<Entrant>(taken.car).filter(|own| own.item.is_none()) else { continue };
            (own.item, own.waits) = (Some(item), waits);
            if Some(taken.car) == player {
                step.sound("mystery", ());
            }
        }

        let events = car::step(&mut self.world, step, &self.physics);
        items::show(&mut self.world);
        for event in &events {
            self.feel(step, event, player);
        }
        step.physics(&mut self.world, &mut self.physics);
        self.world.each::<(&Car, &mut Motor)>(|_, (car, motor)| {
            motor.gas = Some(car.wish.gas.max(0.));
        });
        engines::step(&mut self.world, step);
        if let Some(player) = player {
            self.race.haunt(&mut self.world, step, player);
        }
        view::step(self, step, player);
    }

    /// Somebody has crossed the line.
    fn lap(&mut self, step: &mut Step<Command>, lap: &driver::Lap, player: Option<Entity>) {
        let mine = Some(lap.car) == player;
        if mine {
            self.race.lapped(step, lap.seconds, &self.choice.pilot, &self.ghost_name());
        }
        let all = self.choice.mode != Mode::Practice && lap.lap >= self.race.laps as usize;
        let clock = self.race.clock;
        let Some(own) = self.world.get_mut::<Entrant>(lap.car).filter(|own| all && own.done.is_none()) else { return };
        own.done = Some(clock);
        if !mine || self.race.is_over() {
            return;
        }
        // The race of the player is over. From here the computer drives the car home, and the others finish too.
        self.race.finish(&self.world);
        self.world.insert(lap.car, Driver::default());
        view::finish(self, step, lap.car);
        let place = self.race.place();
        step.log(json!({"race": self.menus.playing.clone(), "place": place, "seconds": clock}));
    }

    /// What happens to the car of the player is heard, and felt in the hands.
    fn feel(&mut self, step: &mut Step<Command>, event: &Event, player: Option<Entity>) {
        let is = |car: &Entity| Some(*car) == player;
        let place = |world: &World, car: &Entity| world.global(*car).origin;
        match event {
            Event::Landed { car, speed, .. } if *speed > 4. => {
                step.sound("thud", place(&self.world, car)).volume = (speed / 16.).min(1.);
                if is(car) {
                    step.shake(&mut self.world, (speed * 0.03).min(0.5), ());
                    step.rumble((speed * 0.04).min(0.7), 0.14);
                }
            }
            Event::Bumped { car, at, speed, .. } if *speed > 2. => {
                let name = if *speed > 9. { "crash" } else { "bump" };
                step.sound(name, *at).volume = (speed / 12.).clamp(0.25, 1.);
                if is(car) {
                    step.shake(&mut self.world, (speed * 0.04).min(0.6), ());
                    step.rumble((speed * 0.06).min(0.9), 0.18);
                }
            }
            Event::Boosted { car, level } => {
                let sound = step.sound("boost", place(&self.world, car));
                (sound.volume, sound.pitch) = (0.5 + 0.15 * *level as f32, 0.9 + 0.1 * *level as f32);
                if is(car) {
                    step.punch(&mut self.world, 0.05 * *level as f32);
                    step.rumble(0.4, 0.2);
                    self.drifts += 1;
                    if self.drifts <= 4 {
                        step.keep("drifts", self.drifts);
                    }
                }
            }
            Event::Back { car } => {
                self.race.backs += 1;
                // For whoever builds a track: where nobody gets through.
                let way = self.world.get::<Racer>(*car).map_or(0., |racer| racer.way.rem_euclid(self.race.long));
                step.log(json!({"back": self.world.label(*car), "metres": way}));
                race::put_back(&mut self.world, *car);
            }
            _ => {}
        }
    }

    /// The road for the small map.
    pub fn chart(&self) -> Chart {
        match self.world.first::<super::course::Course>() {
            Some((entity, course)) => {
                let origin = self.world.global(entity).origin;
                let points: Vec<Vec3> = course.points().iter().map(|at| *at + origin).collect();
                Chart::way(points, 9.)
            }
            None => Chart::default(),
        }
    }
}
