//! Tasks as files: what there is to do, how far it is, and what the player sees of it: a list, marks in the world, a
//! short celebration and a journal. What is said about them is in the talks, see `system/story`.
use super::dialogue::{self, Dialogue, Speaker, apart, runs, words};
use super::story::{self, Act, Expr, Story, Talk, Told};
use agentengine_game::canvas::Image;
use agentengine_game::prelude::*;
use agentengine_game::reflect::closest;
use agentengine_game::ui::{Align, Icon, Length, Run, Tone};
use agentengine_game::world::Files;
use agentengine_game::{Spot, canvas::Align as Side, canvas::Canvas, fonts, math::real};
use std::collections::BTreeMap;
use std::ops::Range;

/// A file of `assets/quests`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Quest {
    pub title: String,
    /// Why, as the journal tells it.
    pub about: String,
    /// Who has it, by the name of the entity. A `!` stands over the head for as long as it is on offer.
    pub giver: String,
    /// It is on offer only if this is so, written as behind an `if` in a talk: `quest.cat.done and bag.lamp`.
    pub needs: String,
    /// It is open from the beginning.
    pub start: bool,
    /// The one that begins when this one is done.
    pub next: String,
    /// It has failed if it takes longer. 0 is as long as one likes.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// What there is for it: `{ coin = 10 }`.
    pub reward: BTreeMap<String, u32>,
    /// One after the other. Each has one of `go`, `talk`, `bring`, `defeat`, `collect` and `when`, or only a `name` for a
    /// talk that says `[quest cat NAME]`.
    pub steps: Vec<Goal>,
}

/// A step of a [`Quest`].
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Goal {
    /// What the list says. Without it, it is made of the rest: `Talk to Mira`.
    pub text: String,
    /// For talks: `quest.cat.step == "found"`. Without it, it is what is wanted: `mira` for `talk = "mira"`.
    pub name: String,
    /// Be near this entity.
    pub go: String,
    /// Talk with this entity. It is done at the end of the talk.
    pub talk: String,
    /// Have so many of a thing, and give them to `to` if there is somebody.
    pub bring: String,
    pub to: String,
    /// Whoever gets it only looks at it.
    pub keep: bool,
    /// So many with this name are down: `wolf` is `wolf`, `wolf-2` and every `health.team = "wolf"`.
    pub defeat: String,
    /// What the game counts with `quests.count("jump", 1)`.
    pub collect: String,
    /// Until this is so, written as behind an `if` in a talk: `gate/opens/open`.
    pub when: String,
    #[reflect(min = 1)]
    pub count: u32,
    /// How near `go` means, in metres.
    #[reflect(min = 0)]
    pub near: f32,
    /// The entity with the mark, if it is another one, or if nothing says where it is.
    pub mark: String,
    /// Open together with the step before.
    pub also: bool,
    /// It goes on without it.
    pub optional: bool,
}
impl Default for Goal {
    fn default() -> Self {
        let none = String::new;
        Self {
            text: none(),
            name: none(),
            go: none(),
            talk: none(),
            bring: none(),
            to: none(),
            keep: false,
            defeat: none(),
            collect: none(),
            when: none(),
            count: 1,
            near: 3.,
            mark: none(),
            also: false,
            optional: false,
        }
    }
}

/// What a step wants.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Want<'a> {
    Go(&'a str),
    Talk(&'a str),
    Bring(&'a str),
    Defeat(&'a str),
    Collect(&'a str),
    When(&'a str),
    /// Only a talk or the game says that it is done.
    Told,
}

impl Goal {
    fn wants(&self) -> Vec<(&'static str, Want<'_>)> {
        let all = [
            ("go", Want::Go(&self.go), &self.go),
            ("talk", Want::Talk(&self.talk), &self.talk),
            ("bring", Want::Bring(&self.bring), &self.bring),
            ("defeat", Want::Defeat(&self.defeat), &self.defeat),
            ("collect", Want::Collect(&self.collect), &self.collect),
            ("when", Want::When(&self.when), &self.when),
        ];
        all.into_iter().filter(|(.., what)| !what.is_empty()).map(|(name, want, _)| (name, want)).collect()
    }
    fn want(&self) -> Want<'_> {
        self.wants().first().map_or(Want::Told, |(_, want)| *want)
    }
    /// What talks call it.
    fn key(&self) -> &str {
        match self.want() {
            _ if !self.name.is_empty() => &self.name,
            Want::Go(it) | Want::Talk(it) | Want::Bring(it) | Want::Defeat(it) | Want::Collect(it) => it,
            Want::When(_) | Want::Told => "",
        }
    }
    fn says(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        match self.want() {
            Want::Go(it) => format!("Go to {}", plain(it)),
            Want::Talk(it) => format!("Talk to {}", words(it)),
            Want::Bring(it) if self.to.is_empty() => format!("Find {}", plain(it)),
            Want::Bring(it) => format!("Bring {} to {}", plain(it), words(&self.to)),
            Want::Defeat(it) => format!("Defeat {}", plain(it)),
            Want::Collect(it) => sentence(it),
            Want::When(_) | Want::Told => sentence(self.key()),
        }
    }
}

impl Quest {
    /// The steps that are open together, with those of them that are done. Empty at the end.
    fn open(&self, done: &[String]) -> Range<usize> {
        let mut from = 0;
        while from < self.steps.len() {
            let to = (from + 1..self.steps.len()).find(|i| !self.steps[*i].also).unwrap_or(self.steps.len());
            if self.steps[from..to].iter().any(|one| !one.optional && !done.iter().any(|own| own == one.key())) {
                return from..to;
            }
            from = to;
        }
        from..from
    }
    /// The steps that are open now and not done.
    fn left<'a, 'b>(&'a self, progress: &'b Progress) -> impl Iterator<Item = &'a Goal> + use<'a, 'b> {
        let open = if progress.state == State::Open { self.open(&progress.done) } else { 0..0 };
        self.steps[open].iter().filter(|one| !progress.has(one))
    }
}

/// All tasks of the player. Keep it in the state, beside a [`Dialogue`].
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Quests {
    /// How far each one is, by the name of its file. What is not in here has not begun.
    pub all: BTreeMap<String, Progress>,
    /// Only this one has marks in the world, and it is the first of the list. `null` is all of them.
    pub follows: Option<String>,
    /// The list on the screen has only one task: the one that is followed, or else the one that began last.
    #[reflect(added)]
    pub brief: bool,
    /// Where the mark stands of somebody who is not in this world, such as the door to the room in which he is:
    /// `quests.behind.insert("gus".into(), "door-west".into())`, by the names of the entities.
    #[reflect(added)]
    pub behind: BTreeMap<String, String>,
    /// The journal is open.
    pub open: bool,
    /// What the journal shows.
    pub shows: Option<String>,
    /// What the player has. A game with a bag tells it to the talks, with `story.tell("bag", ..)`, and this is a copy.
    /// Without one it is what was counted, and what talks and tasks have given.
    pub bag: BTreeMap<String, u32>,
    /// What is still to be shown in the middle, one after the other.
    pub notices: Vec<Notice>,
    pub marks: Vec<Mark>,
    /// Of the marks in the world.
    pub color: Color,
    /// The movement of the player when something is done. Empty for a figure without one.
    pub cheers: String,
    /// What the player wants, until the next step.
    pub wishes: Vec<Wish>,
    /// The game has a bag of its own, because the talks know another one than this.
    theirs: bool,
    told: BTreeMap<String, u32>,
    /// Which steps a talk will finish that goes on now.
    asked: Vec<[String; 2]>,
    /// A talk goes on, and nothing else is said.
    hushed: bool,
    /// Who the player is.
    you: Option<Entity>,
    /// Ticks until it looks again where the marks are.
    #[reflect(live)]
    looks: u32,
}
impl Default for Quests {
    fn default() -> Self {
        Self {
            all: BTreeMap::new(),
            follows: None,
            brief: false,
            behind: BTreeMap::new(),
            open: false,
            shows: None,
            bag: BTreeMap::new(),
            notices: Vec::new(),
            marks: Vec::new(),
            color: Color::hex(0xffc84aff),
            cheers: CHEER.into(),
            wishes: Vec::new(),
            theirs: false,
            told: BTreeMap::new(),
            asked: Vec::new(),
            hushed: false,
            you: None,
            looks: 0,
        }
    }
}

/// How far a task is.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Progress {
    pub state: State,
    /// So many had begun before it.
    pub number: u32,
    /// The steps that are done, as talks call them.
    pub done: Vec<String>,
    /// What was counted for steps with `defeat` and `collect`.
    pub counts: BTreeMap<String, u32>,
    /// Since it began.
    pub seconds: f32,
    /// Since the last step was done.
    pub since: f32,
    /// The steps that were open once.
    begun: Vec<String>,
    /// Who is down and was counted, or was so before.
    fallen: Vec<Entity>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum State {
    #[default]
    Open,
    Done,
    Failed,
}
impl Progress {
    fn has(&self, goal: &Goal) -> bool {
        self.done.iter().any(|own| own == goal.key())
    }
}

/// Something that is shown in the middle for a moment.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Notice {
    pub quest: String,
    pub what: State,
    pub age: f32,
}

/// Where something is to be done.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Mark {
    pub at: Entity,
    pub sign: Sign,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Sign {
    /// Go there.
    There,
    /// Somebody has a new task.
    New,
    /// Somebody waits, and nothing else is missing.
    Waits,
}

/// What has happened, for the rest of the game.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum News {
    Began(String),
    /// A step is done.
    Step {
        quest: String,
        step: String,
    },
    Done(String),
    Failed(String),
    /// For the bag of the player: from a talk, as a reward, or what a step wanted.
    Give {
        item: String,
        count: u32,
    },
    Take {
        item: String,
        count: u32,
    },
}

/// What the player wants. Agents and tests send the same.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Wish {
    /// Open or close the journal.
    Journal(bool),
    /// Show this one in the journal.
    Look(String),
    /// Only the marks of this one, or of all.
    Follow(Option<String>),
    Begin(String),
}

/// How long a notice stays, in seconds.
const STAYS: [f32; 3] = [3.2, 4.4, 3.2];
/// What was in the middle for so long is not shown again after a talk.
const READ: f32 = 0.8;
/// The list shows so long that a step is done, before the next one comes.
const TICKED: f32 = 1.3;
/// So many tasks are in the list.
const LISTED: usize = 3;
/// Words that a talk asks of a task, so no step is called like them.
const TOLD: [&str; 8] = ["new", "open", "done", "failed", "step", "ready", "count", "start"];
/// What all people of `animation/person` can do with their arms.
const CHEER: &str = "cheer";
const DARK: Color = Color::rgb(0.13, 0.09, 0.07);

/// Lets the game read `assets/quests/*.toml`, again whenever one changes, and tell what is wrong in them.
pub fn types(types: &mut Types) {
    types.files::<Quest>("quests").check_files("quests", check);
}

/// Adds the key that is missing: J opens the journal. On the gamepad it is the small button on the left, or the cross down
/// in a game with a bag, which has that button.
pub fn keys(bindings: &mut Bindings) {
    if !bindings.actions().contains_key("journal") {
        let has_bag = bindings.actions().get("bag").is_some_and(|keys| keys.iter().any(|key| key == "pad select"));
        let pad = if has_bag && bindings.free("pad down") { "pad down" } else { "pad select" };
        bindings.action("journal", ["j", pad]).label("journal", "Journal");
    }
}

impl Quests {
    /// Begin one in the next step. Talks do it with `[quest cat]`.
    pub fn begin(&mut self, quest: &str) {
        self.wishes.push(Wish::Begin(quest.into()));
    }
    /// Something was found or done: for steps with `collect`, and for `bring` in a game without a bag.
    pub fn count(&mut self, world: &World, what: &str, count: u32) {
        let files = world.files::<Quest>();
        for (name, progress) in &mut self.all {
            let Some(quest) = files.get(name) else { continue };
            let keys: Vec<String> = quest
                .left(progress)
                .filter(|one| one.want() == Want::Collect(what))
                .map(|one| one.key().to_owned())
                .collect();
            for key in keys {
                *progress.counts.entry(key).or_default() += count;
            }
        }
        self.give(what, count);
    }
    /// Somebody was defeated. [`step`](Self::step) sees by itself who has a `health` and is down, so this is for a game
    /// that takes them away at once, or has no `health`.
    pub fn defeat(&mut self, world: &World, who: Entity) {
        let files = world.files::<Quest>();
        for (name, progress) in &mut self.all {
            let Some(quest) = files.get(name).filter(|_| !progress.fallen.contains(&who)) else { continue };
            let is_meant = |one: &&Goal| matches!(one.want(), Want::Defeat(what) if is_one(world, who, what));
            let keys: Vec<String> = quest.left(progress).filter(is_meant).map(|one| one.key().to_owned()).collect();
            if !keys.is_empty() {
                progress.fallen.push(who);
            }
            for key in keys {
                *progress.counts.entry(key).or_default() += 1;
            }
        }
    }
    /// How far one is, if it has begun.
    pub fn state(&self, quest: &str) -> Option<State> {
        self.all.get(quest).map(|own| own.state)
    }
    /// The rest of the game should wait.
    pub fn holds(&self) -> bool {
        self.open
    }
    /// What the keys and the pad say.
    pub fn read(&self, input: &Controls) -> Vec<Wish> {
        // In the open journal the cross goes through the page.
        let turns = self.open && input.last_pressed().is_some_and(|key| key == "pad down");
        if input.pressed("journal") && !turns { vec![Wish::Journal(!self.open)] } else { Vec::new() }
    }
    /// Take what the player wants. It happens in [`step`](Self::step).
    pub fn wish(&mut self, wish: &Wish) {
        self.wishes.push(wish.clone());
    }

    /// Once in each step, behind [`Dialogue::step`] and with what it has told.
    pub fn step<C>(
        &mut self,
        world: &mut World,
        step: &mut Step<C>,
        dialogue: &mut Dialogue,
        told: &[Told],
    ) -> Vec<News> {
        let files = world.files::<Quest>();
        self.you = dialogue.player(world);
        let mut now = Now { files: &files, step, news: Vec::new() };
        if let Some(bag) = dialogue.story.facts.get("bag") {
            self.theirs |= *bag != json!(self.told);
            if self.theirs {
                let all = bag.as_object().into_iter().flatten();
                self.bag = all.map(|(item, count)| (item.clone(), story::number(count).max(0.) as u32)).collect();
            }
        }
        for wish in std::mem::take(&mut self.wishes) {
            match wish {
                Wish::Journal(open) => {
                    self.open = open;
                    now.step.sound(if open { "ui/open" } else { "ui/close" }, ()).volume = 0.5;
                }
                Wish::Look(quest) => self.shows = Some(quest),
                Wish::Follow(quest) => (self.follows, self.looks) = (quest, 0),
                Wish::Begin(quest) => self.start(world, &mut now, &quest),
            }
        }
        let starts: Vec<_> = files.iter().filter(|(name, own)| own.start && !self.all.contains_key(*name)).collect();
        starts.into_iter().for_each(|(name, _)| self.start(world, &mut now, name));
        for one in told {
            self.hear(world, &mut now, one);
        }
        let seconds = now.step.seconds as f32;
        let open = self.all.iter().filter(|(_, own)| own.state == State::Open).map(|(name, _)| name.clone());
        for name in open.collect::<Vec<_>>() {
            let Some(quest) = files.get(&name) else { continue };
            self.go_on(world, &mut now, &dialogue.story, &name, quest);
            let Some(own) = self.all.get_mut(&name).filter(|own| own.state == State::Open) else { continue };
            own.seconds += seconds;
            if quest.seconds > 0. && own.seconds >= quest.seconds {
                self.end(world, &mut now, &name, State::Failed);
            }
        }
        self.all.values_mut().for_each(|own| own.since += seconds);
        let news = now.news;
        if !self.theirs {
            self.told.clone_from(&self.bag);
            dialogue.story.tell("bag", json!(self.bag));
        }
        dialogue.story.tell("quest", self.facts(world, &files, &dialogue.story));

        self.hushed = dialogue.is_open();
        self.show(world, step);
        if self.looks == 0 || !news.is_empty() || !told.is_empty() {
            self.marks = self.look(world, &files, &dialogue.story);
            self.looks = 12;
        }
        self.looks -= 1;
        news
    }

    fn start<C>(&mut self, world: &World, now: &mut Now<C>, name: &str) {
        let quest = match now.files.find(name) {
            Ok(quest) => quest,
            Err(fault) => return now.step.fault(fault),
        };
        if self.state(name).is_some_and(|state| state != State::Failed) {
            return;
        }
        let number = self.all.values().map(|own| own.number + 1).max().unwrap_or(0);
        self.all.insert(name.into(), Progress { number, since: TICKED, ..Progress::default() });
        self.shows = Some(name.into());
        self.notices.push(Notice { quest: name.into(), what: State::Open, age: 0. });
        now.news.push(News::Began(name.into()));
        // A name that is nearly right is a mistake. Another one may be somewhere else, or come later.
        let near = |name: &str| {
            let fix = closest(name, world.entities().filter_map(|who| world.name(who)));
            (!name.is_empty() && world.find(name).is_none() && fix.starts_with("did you mean")).then_some(fix)
        };
        for goal in &quest.steps {
            for who in [&goal.go, &goal.talk, &goal.to, &goal.mark] {
                if let Some(fix) = near(who) {
                    now.step.fault(
                        Fault::new(format!("the task `{name}` wants `{who}`, and nobody is called so")).fix(fix),
                    );
                }
            }
        }
    }

    fn end<C>(&mut self, world: &World, now: &mut Now<C>, name: &str, state: State) {
        let Some(own) = self.all.get_mut(name).filter(|own| own.state == State::Open) else { return };
        (own.state, own.since) = (state, 0.);
        if self.follows.as_deref() == Some(name) {
            self.follows = None;
        }
        self.notices.push(Notice { quest: name.into(), what: state, age: 0. });
        if state == State::Failed {
            return now.news.push(News::Failed(name.into()));
        }
        now.news.push(News::Done(name.into()));
        let Some(quest) = now.files.get(name) else { return };
        for (item, count) in &quest.reward {
            self.give(item, *count);
            now.news.push(News::Give { item: item.clone(), count: *count });
        }
        if !quest.next.is_empty() {
            self.start(world, now, &quest.next);
        }
    }

    /// What a talk has said.
    fn hear<C>(&mut self, world: &World, now: &mut Now<C>, told: &Told) {
        match told {
            Told::Began { with, .. } => {
                let mut asked = Vec::new();
                for (name, own) in &self.all {
                    let Some(quest) = now.files.get(name) else { continue };
                    let meant = quest.left(own).filter(|one| with.is_some_and(|with| self.waits(world, one, with)));
                    asked.extend(meant.map(|one| [name.clone(), one.key().to_owned()]));
                }
                self.asked = asked;
            }
            // What the talk itself has opened is not done by it.
            Told::Ended { with, .. } => {
                for [name, key] in std::mem::take(&mut self.asked) {
                    let goal = now.files.get(&name).and_then(|quest| quest.steps.iter().find(|one| one.key() == key));
                    if goal.is_some_and(|goal| with.is_some_and(|with| self.waits(world, goal, with))) {
                        self.done(now, &name, &key);
                    }
                }
            }
            Told::Give { item, count } => {
                self.give(item, *count);
                now.news.push(News::Give { item: item.clone(), count: *count });
            }
            Told::Take { item, count } => {
                self.take(item, *count);
                now.news.push(News::Take { item: item.clone(), count: *count });
            }
            Told::Quest { name, what } => match what.as_str() {
                "start" => self.start(world, now, name),
                "done" => self.end(world, now, name, State::Done),
                "failed" => self.end(world, now, name, State::Failed),
                key => self.done(now, name, key),
            },
            Told::Send(_) => {}
        }
    }

    /// Whether this person waits for the player, with nothing missing but a word.
    fn waits(&self, world: &World, goal: &Goal, who: Entity) -> bool {
        self.waiting(goal).is_some_and(|name| is_one(world, who, name))
    }
    fn waiting<'a>(&self, goal: &'a Goal) -> Option<&'a str> {
        match goal.want() {
            Want::Talk(who) => Some(who),
            Want::Bring(item) if !goal.to.is_empty() => (self.has(item) >= goal.count).then_some(goal.to.as_str()),
            _ => None,
        }
    }

    /// Finish a step, by its name.
    fn done<C>(&mut self, now: &mut Now<C>, name: &str, key: &str) {
        let goal = now.files.get(name).and_then(|quest| quest.steps.iter().find(|one| one.key() == key));
        let Some(goal) = goal else {
            let fix = match now.files.find(name) {
                Ok(quest) => closest(key, quest.steps.iter().map(Goal::key)),
                Err(fault) => return now.step.fault(fault),
            };
            return now.step.fault(Fault::new(format!("the task `{name}` has no step `{key}`")).fix(fix));
        };
        let own = self.all.get_mut(name).filter(|own| own.state == State::Open && !own.has(goal));
        let Some(own) = own else { return };
        own.done.push(key.into());
        own.since = 0.;
        now.news.push(News::Step { quest: name.into(), step: key.into() });
        now.step.sound("ui/confirm", ()).volume = 0.55;
        if let Want::Bring(item) = goal.want()
            && !(goal.to.is_empty() || goal.keep)
        {
            self.take(item, goal.count);
            now.news.push(News::Take { item: item.into(), count: goal.count });
        }
    }

    /// Look what is done by now, until something is left to do.
    fn go_on<C>(&mut self, world: &World, now: &mut Now<C>, story: &Story, name: &str, quest: &Quest) {
        for _ in 0..=quest.steps.len() {
            let Some(own) = self.all.get_mut(name).filter(|own| own.state == State::Open) else { return };
            if quest.open(&own.done).is_empty() {
                return self.end(world, now, name, State::Done);
            }
            let left: Vec<&Goal> = quest.left(own).collect();
            if left.iter().any(|one| matches!(one.want(), Want::Defeat(_))) {
                Self::fell(world, own, &left);
            }
            let own = &self.all[name];
            let full = left.iter().filter(|one| match one.want() {
                Want::Go(to) => self
                    .you
                    .zip(world.find(to))
                    .and_then(|(you, to)| way(world, you, to))
                    .is_some_and(|far| far <= one.near),
                Want::Bring(item) => one.to.is_empty() && self.has(item) >= one.count,
                Want::Defeat(_) | Want::Collect(_) => {
                    own.counts.get(one.key()).is_some_and(|count| *count >= one.count)
                }
                Want::When(test) => story.is(world, test),
                Want::Talk(_) | Want::Told => false,
            });
            let full: Vec<String> = full.map(|one| one.key().to_owned()).collect();
            if full.is_empty() {
                return;
            }
            full.iter().for_each(|key| self.done(now, name, key));
        }
    }

    /// Count who is down. Whoever lay there before the step began does not count.
    fn fell(world: &World, own: &mut Progress, left: &[&Goal]) {
        own.fallen.retain(|who| world.contains(*who) && is_down(world, *who));
        for goal in left {
            let Want::Defeat(what) = goal.want() else { continue };
            let is_new = !own.begun.iter().any(|key| key == goal.key());
            if is_new {
                own.begun.push(goal.key().into());
            }
            for who in world.entities().filter(|who| is_down(world, *who) && is_one(world, *who, what)) {
                if !own.fallen.contains(&who) {
                    own.fallen.push(who);
                    *own.counts.entry(goal.key().into()).or_default() += u32::from(!is_new);
                }
            }
        }
    }

    fn has(&self, item: &str) -> u32 {
        self.bag.get(item).copied().unwrap_or(0)
    }
    fn give(&mut self, item: &str, count: u32) {
        *self.bag.entry(item.into()).or_default() += count;
    }
    fn take(&mut self, item: &str, count: u32) {
        if let Some(own) = self.bag.get_mut(item) {
            *own = own.saturating_sub(count);
        }
        self.bag.retain(|_, count| *count > 0);
    }

    /// So much of what a step wants is there.
    fn counted(&self, own: &Progress, goal: &Goal) -> u32 {
        match goal.want() {
            _ if own.has(goal) => goal.count,
            Want::Bring(item) => self.has(item).min(goal.count),
            Want::Defeat(_) | Want::Collect(_) => own.counts.get(goal.key()).copied().unwrap_or(0).min(goal.count),
            _ => 0,
        }
    }

    /// What talks can ask: `quest.cat.open`, and `quest.cat.found` for a step that is done.
    fn facts(&self, world: &World, files: &Files<Quest>, story: &Story) -> Value {
        let one = |(name, quest): (&String, &Quest)| {
            let own = self.all.get(name);
            let is = |state: State| own.is_some_and(|own| own.state == state);
            let mut all = json!({
                "new": self.is_new(world, story, name, quest),
                "open": is(State::Open),
                "done": is(State::Done),
                "failed": is(State::Failed),
            });
            if let Some((own, goal)) = own.and_then(|own| Some((own, quest.left(own).next()?))) {
                all["step"] = json!(goal.key());
                all["count"] = json!(self.counted(own, goal));
                all["ready"] = json!(quest.left(own).find_map(|one| self.waiting(one)));
            }
            own.into_iter().flat_map(|own| &own.done).for_each(|key| all[key] = json!(true));
            (name.clone(), all)
        };
        Value::Object(files.iter().map(one).collect())
    }
    fn is_new(&self, world: &World, story: &Story, name: &str, quest: &Quest) -> bool {
        !self.all.contains_key(name) && (quest.needs.is_empty() || story.is(world, &quest.needs))
    }

    /// Those that are open, in the order in which the list has them.
    fn listed(&self) -> Vec<(&String, &Progress)> {
        let mut all: Vec<_> =
            self.all.iter().filter(|(_, own)| own.state == State::Open || own.since < TICKED).collect();
        all.sort_by_key(|(name, own)| (self.follows.as_ref() != Some(name), own.number));
        if self.brief {
            let one =
                if all.first().is_some_and(|(name, _)| self.follows.as_ref() == Some(name)) { 0 } else { all.len() };
            all = all.into_iter().skip(one.saturating_sub(1)).take(1).collect();
        }
        all.truncate(LISTED);
        all
    }

    /// Where the marks are.
    fn look(&self, world: &World, files: &Files<Quest>, story: &Story) -> Vec<Mark> {
        let (you, mut out) = (self.you, Vec::<Mark>::new());
        let mut add = |at: Option<Entity>, sign| {
            if let Some(at) = at.filter(|at| Some(*at) != you && out.iter().all(|one| one.at != *at)) {
                out.push(Mark { at, sign });
            }
        };
        let find = |name: &str| world.find(name).or_else(|| world.find(self.behind.get(name)?));
        let near = |is_meant: &dyn Fn(Entity) -> bool| {
            let far = |who: Entity| you.and_then(|you| way(world, you, who)).unwrap_or(0.);
            world.entities().filter(|who| is_meant(*who)).min_by(|a, b| far(*a).total_cmp(&far(*b)))
        };
        for (name, own) in self.all.iter().filter(|(name, _)| self.follows.as_ref().is_none_or(|one| one == *name)) {
            for goal in files.get(name).into_iter().flat_map(|quest| quest.left(own)) {
                if let Some(who) = self.waiting(goal) {
                    add(find(who), Sign::Waits);
                    continue;
                }
                let at = match goal.want() {
                    _ if !goal.mark.is_empty() => find(&goal.mark),
                    Want::Go(to) => find(to),
                    Want::Bring(item) | Want::Collect(item) => near(&|who| lies(world, who, item)),
                    Want::Defeat(what) => {
                        near(&|who| is_one(world, who, what) && !is_down(world, who) && has_place(world, who))
                    }
                    Want::Talk(_) | Want::When(_) | Want::Told => None,
                };
                add(at, Sign::There);
            }
        }
        for (name, quest) in files.iter().filter(|(_, quest)| !quest.giver.is_empty()) {
            if self.is_new(world, story, name, quest) {
                add(find(&quest.giver), Sign::New);
            }
        }
        out
    }

    /// The time of what is told in the middle. It waits for the end of a talk.
    fn show<C>(&mut self, world: &mut World, step: &mut Step<C>) {
        if self.hushed || self.open {
            // What was read already does not come again.
            self.notices.retain(|one| one.age < READ);
            return;
        }
        let Some(one) = self.notices.first_mut() else { return };
        if one.age == 0. {
            let (sound, volume) = [("ui/notice", 0.6), ("ui/win", 0.8), ("ui/lose", 0.7)][one.what as usize];
            step.sound(sound, ()).volume = volume;
            let can = self.you.is_some_and(|you| dialogue::has_arms(world, you) || self.cheers != CHEER);
            if one.what == State::Done && !self.cheers.is_empty() && can {
                dialogue::play(world, step, self.you, &self.cheers);
            }
        }
        one.age += step.seconds as f32;
        if one.age >= STAYS[one.what as usize] {
            self.notices.remove(0);
        }
    }
}

/// What one step of all tasks works with.
struct Now<'a, 'b, C> {
    files: &'a Files<Quest>,
    step: &'a mut Step<'b, C>,
    news: Vec<News>,
}

// Looking for mistakes.

/// What is wrong in the tasks, and in what the talks say about them.
pub fn check(world: &World) -> Vec<Fault> {
    let (files, talks) = (world.files::<Quest>(), world.files::<Talk>());
    let items = world.names_of_files("items");
    let mut faults = Vec::new();
    for (name, quest) in files.iter() {
        let mut tell = |cause: String, fix: String| {
            faults.push(Fault::new(cause).fix(fix).at(format!("assets/quests/{name}.toml"), 0));
        };
        if quest.title.is_empty() {
            tell(
                "it has no `title`".into(),
                "write `title = \"The lost cat\"`, as the list and the journal show it".into(),
            );
        }
        if quest.steps.is_empty() {
            tell(
                "it has no steps".into(),
                "write `[[steps]]` and below it `talk = \"mira\"`, or another thing to do".into(),
            );
        }
        if !quest.next.is_empty() && !files.contains_key(&quest.next) {
            tell(format!("there is no task `{}`", quest.next), closest(&quest.next, files.keys().map(String::as_str)));
        }
        let begins = quest.start
            || files.values().any(|other| other.next == *name)
            || talks.values().any(|talk| talk.acts().any(|(_, act)| is_start(&act, name)));
        if !begins {
            let fix = format!(
                "write `[quest {name}]` in a talk, `start = true` here, or `next = \"{name}\"` in another one, if no \
                 `quests.begin(\"{name}\")` is in the code"
            );
            tell("warning: nobody begins it".into(), fix);
        }
        let brings = quest.steps.iter().filter(|one| !one.bring.is_empty()).map(|one| &one.bring);
        for item in quest.reward.keys().chain(brings) {
            if let Some(all) = items.as_ref().filter(|all| !all.contains(item)) {
                tell(format!("there is no thing `{item}`"), closest(item, all.iter().map(String::as_str)));
            }
        }
        for (i, goal) in quest.steps.iter().enumerate() {
            let (number, key, wants) = (i + 1, goal.key(), goal.wants());
            if let [(one, _), (two, _), ..] = wants[..] {
                let fix = "make two steps of it. The second one has `also = true` if both are open together";
                tell(format!("step {number} has two goals, `{one}` and `{two}`"), fix.into());
            }
            if key.is_empty() {
                let fix = format!(
                    "give it `go`, `talk`, `bring`, `defeat`, `collect` or `when`. One that only a talk can finish, with \
                     `[quest {name} found]`, needs `name = \"found\"`"
                );
                match wants.is_empty() {
                    true => tell(format!("nothing can finish step {number}"), fix),
                    false => tell(
                        format!("step {number} has `when`, but no name"),
                        "add `name = \"open\"`, or another word".into(),
                    ),
                }
            } else if quest.steps[..i].iter().any(|other| other.key() == key) {
                let fix = format!("give one of them a name of its own, such as `name = \"{key}-again\"`");
                tell(format!("two steps are called `{key}`"), fix);
            }
            if TOLD.contains(&key) {
                let fix = format!("give it another `name`. `quest.{name}.{key}` is something else already");
                tell(format!("step {number} cannot be called `{key}`"), fix);
            }
            if quest.open(&[]).is_empty() && i == 0 {
                tell(
                    "all steps are optional, so it is done at once".into(),
                    "take `optional = true` from one of them".into(),
                );
            }
        }
        for test in std::iter::once(&quest.needs).chain(quest.steps.iter().map(|one| &one.when)) {
            match Expr::read(test) {
                _ if test.is_empty() => {}
                Err(fault) => tell(format!("`{test}`: {}", fault.cause), fault.fix),
                Ok(expr) => asked(&files, &expr).into_iter().for_each(|(cause, fix)| tell(cause, fix)),
            }
        }
    }
    for (name, talk) in talks.iter() {
        let mut tell = |line: u32, cause: String, fix: String| {
            faults.push(Fault::new(cause).fix(fix).at(format!("assets/dialogues/{name}.txt"), line));
        };
        for (line, act) in talk.acts() {
            let Act::Quest { name, what } = act else { continue };
            let Some(quest) = files.get(&name) else { continue };
            let keys = || quest.steps.iter().map(Goal::key);
            if !["start", "done", "failed"].contains(&what.as_str()) && keys().all(|key| key != what) {
                tell(
                    line,
                    format!("the task `{name}` has no step `{what}`"),
                    closest(&what, keys().chain(["done", "failed"])),
                );
            }
        }
        for (line, expr) in talk.exprs() {
            asked(&files, expr).into_iter().for_each(|(cause, fix)| tell(line, cause, fix));
        }
    }
    faults
}
fn is_start(act: &Act, quest: &str) -> bool {
    matches!(act, Act::Quest { name, what } if name == quest && what == "start")
}
/// What is asked of a task that nobody can answer. That there is no such task, `system/story` tells.
fn asked(files: &Files<Quest>, expr: &Expr) -> Vec<(String, String)> {
    let mut names = Vec::new();
    expr.names(&mut names);
    let wrong = |asked: &str| {
        let rest = asked.strip_prefix("quest.")?;
        let (name, what) = rest.split_once('.').unwrap_or((rest, ""));
        let known = || {
            TOLD[..7].iter().copied().chain(files.get(name).into_iter().flat_map(|own| own.steps.iter().map(Goal::key)))
        };
        if !files.contains_key(name) || known().any(|own| own == what) {
            return None;
        }
        let fix = match what {
            "" => format!("say what about it: `quest.{name}.open`, `.done`, `.new`, `.failed`, or `.ready`"),
            _ => closest(what, known()),
        };
        Some((format!("`{asked}` is nothing that a task tells"), fix))
    };
    names.into_iter().filter_map(wrong).collect()
}

// Helpers for the world.

/// `wolf-2` is a `wolf`, and so is everybody of the team `wolf`.
fn is_one(world: &World, who: Entity, what: &str) -> bool {
    let name = world.name(who).unwrap_or("");
    let number = name.strip_prefix(what).and_then(|rest| rest.strip_prefix('-'));
    let mut team = false;
    if let Some(health) = world.component(who, "health") {
        health.with_part("team", &mut |own| team = own.to_value() == *what);
    }
    name == what || team || number.is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}
/// It has a `health`, and nothing is left of it.
fn is_down(world: &World, who: Entity) -> bool {
    let Some(health) = world.component(who, "health") else { return false };
    let part = |name: &str| {
        let mut found = 0.;
        health.with_part(name, &mut |own| found = own.to_value().as_f64().unwrap_or(0.));
        found
    };
    part("lost") >= part("most")
}
/// It lies there and wants to be taken, see `system/pickup`, or has this name.
fn lies(world: &World, who: Entity, item: &str) -> bool {
    let Some(thing) = world.component(who, "pickup") else {
        return is_one(world, who, item) && has_place(world, who);
    };
    let is = |name: &str, what: &str| {
        let mut found = false;
        thing.with_part(name, &mut |own| found = own.to_value() == *what);
        found
    };
    is("what", item) && is("state", "Lies")
}
fn has_place(world: &World, who: Entity) -> bool {
    world.has::<Transform>(who) || world.has::<Transform2>(who)
}

// What the player sees.

impl Quests {
    /// The list, what is new or done, and the journal. Call it in `ui`, and send what comes back.
    pub fn ui(&self, world: &World, ui: &mut Ui) -> Vec<Wish> {
        let mut out = Vec::new();
        if self.open {
            self.page(world, ui, &mut out);
        } else if !self.hushed {
            let wide = (ui.size().x * 0.3).clamp(210., 310.);
            if !self.listed().is_empty() {
                ui.hud(|ui| {
                    ui.anchor(Anchor::TopRight).width(wide).id("tasks").column(|ui| {
                        self.list(world, ui);
                    });
                });
            }
            self.notice(world, ui);
        }
        out
    }

    /// Only the list of what is open, for a page of your own.
    pub fn list(&self, world: &World, ui: &mut Ui) {
        let files = world.files::<Quest>();
        ui.gap(14).column(|ui| {
            for (name, own) in self.listed() {
                let Some(quest) = files.get(name) else { continue };
                ui.gap(5).id(name).column(|ui| {
                    ui.strong().text_size(19).color(self.color).paragraph(&quest.title);
                    // A step that is done stays for a moment, with a tick.
                    let last = own.done.last().filter(|_| own.since < TICKED || own.state != State::Open);
                    let was = last.and_then(|last| quest.steps.iter().position(|one| one.key() == last));
                    let open = match was {
                        Some(was) => {
                            let until = own.done.len() - 1;
                            let before = quest.open(&own.done[..until]);
                            if before.contains(&was) { before } else { was..was + 1 }
                        }
                        None => quest.open(&own.done),
                    };
                    for goal in &quest.steps[open] {
                        self.goal(ui, own, goal, 16., self.color.into());
                    }
                    if quest.seconds > 0. && own.state == State::Open {
                        let left = (quest.seconds - own.seconds).max(0.).ceil() as u32;
                        ui.icon_before(Icon::Clock).text_size(16).label(format!("{}:{:02}", left / 60, left % 60));
                    }
                });
            }
        });
    }

    /// One line: a box with or without a tick, what is to do, and how much of it is there.
    fn goal(&self, ui: &mut Ui, own: &Progress, goal: &Goal, size: f64, strong: Tone) {
        let (is_done, color) = (own.has(goal), self.color);
        ui.gap(9).align(Align::Start).row(|ui| {
            ui.canvas(size, size * 1.25, |canvas, area| tick(canvas, area, is_done, color));
            let [tone, strong] = if is_done { [Tone::Muted; 2] } else { [Tone::Plain, strong] };
            let mut runs = runs(&goal.says(), tone, strong);
            if goal.count > 1 {
                runs.push(Run::new(format!("  {}/{}", self.counted(own, goal), goal.count)).strong());
            }
            if goal.optional && !is_done {
                runs.push(Run::new("  if you like").color(Tone::Muted));
            }
            ui.grow(1).text_size(size).rich(&runs);
        });
    }

    fn notice(&self, world: &World, ui: &mut Ui) {
        let Some(one) = self.notices.first() else { return };
        let files = world.files::<Quest>();
        let Some(quest) = files.get(&one.quest) else { return };
        let there = there(one);
        let what = ["New task", "Done", "Failed"][one.what as usize];
        ui.hud(|ui| {
            ui.anchor(Anchor::Top).offset(0., 210. * there - 130.).id("notice").align(Align::Center).gap(8).column(
                |ui| {
                    ui.strong().text_size(19).color(self.color).label(what);
                    if one.what == State::Done {
                        ui.text_size(34).banner(&quest.title);
                        ui.gap(18).row(|ui| {
                            for (item, count) in &quest.reward {
                                ui.strong().text_size(20).label(reward(item, *count));
                            }
                        });
                    } else {
                        ui.text_size(32).heading(&quest.title);
                    }
                },
            );
        });
    }

    fn page(&self, world: &World, ui: &mut Ui, out: &mut Vec<Wish>) {
        let files = world.files::<Quest>();
        let mut all: Vec<_> = self.all.iter().filter_map(|(name, own)| Some((name, own, files.get(name)?))).collect();
        all.sort_by_key(|(_, own, _)| own.number);
        let first = all.iter().find(|(_, own, _)| own.state == State::Open).or(all.last()).map(|(name, ..)| *name);
        let shown = self.shows.as_ref().filter(|name| self.all.contains_key(*name)).or(first);
        let size = ui.size();
        let (wide, high) = ((size.x - 48.).min(880.), (size.y - 260.).clamp(200., 440.));
        let mut open = true;
        ui.id("journal").width(wide).max_width(wide).modal("Journal", &mut open, |ui| {
            if ui.pressed("journal") {
                ui.close();
            }
            if all.is_empty() {
                ui.paragraph("Nothing yet. Whoever has a ! over the head can change that.");
            }
            ui.gap(26).align(Align::Start).row(|ui| {
                if all.is_empty() {
                    return;
                }
                ui.width((wide * 0.32).min(270.)).max_height(high).id("list").scroll(|ui| {
                    ui.gap(3).column(|ui| {
                        for (head, state) in [("Open", State::Open), ("Done", State::Done), ("Failed", State::Failed)] {
                            let of = all.iter().filter(|(_, own, _)| own.state == state);
                            for (i, (name, _, quest)) in of.enumerate() {
                                if i == 0 {
                                    ui.strong().caption(head);
                                }
                                let is_shown = shown == Some(*name);
                                if is_shown {
                                    ui.autofocus();
                                }
                                let one = ui.id(*name).width(Length::Part(1.)).selectable(&quest.title, is_shown);
                                if (one.clicked() || one.focused()) && !is_shown {
                                    out.push(Wish::Look((*name).clone()));
                                }
                            }
                        }
                    });
                });
                let one = all.iter().find(|(name, ..)| shown == Some(*name));
                if let Some((name, own, quest)) = one {
                    ui.grow(1)
                        .min_height(230.)
                        .max_height(high)
                        .id("details")
                        .scroll(|ui| self.details(world, ui, name, own, quest));
                }
            });
            ui.gap(10).row(|ui| {
                let own = shown.and_then(|name| Some((name, self.all.get(name)?)));
                if let Some((name, _)) = own.filter(|(_, own)| own.state == State::Open) {
                    let follows = self.follows.as_ref() == Some(name);
                    let does = if follows { "Show the marks of all" } else { "Show only its marks" };
                    if ui.id("follow").button(does).clicked() {
                        out.push(Wish::Follow((!follows).then(|| name.clone())));
                    }
                }
                ui.spacer();
                if ui.id("back").button("Back").clicked() {
                    ui.close();
                }
            });
        });
        if !open {
            out.push(Wish::Journal(false));
        }
    }

    fn details(&self, world: &World, ui: &mut Ui, name: &str, own: &Progress, quest: &Quest) {
        ui.gap(14).column(|ui| {
            ui.gap(18).align(Align::Center).row(|ui| {
                let giver = world.find(&quest.giver);
                if let Some(face) = giver.and_then(|giver| dialogue::portrait(world, giver, "")) {
                    let color = giver.map_or(self.color, |giver| dialogue::title(world, giver).1);
                    ui.background(color).padding(4).radius(14).id("face").panel(|ui| {
                        ui.width(96).height(96).image(&Image::new(face, 256, 256));
                    });
                }
                ui.grow(1).gap(3).column(|ui| {
                    ui.text_size(25).heading(&quest.title);
                    if let Some(giver) = giver {
                        ui.caption(format!("From {}", dialogue::title(world, giver).0));
                    }
                });
            });
            if !quest.about.is_empty() {
                ui.text_size(17).rich(&runs(&quest.about, Tone::Plain, Tone::Accent));
            }
            ui.gap(7).id(format!("steps-{name}")).column(|ui| {
                let open = quest.open(&own.done);
                for (i, goal) in quest.steps.iter().enumerate() {
                    if own.has(goal) || own.state == State::Open && open.contains(&i) {
                        self.goal(ui, own, goal, 17., Tone::Accent);
                    }
                }
            });
            if !quest.reward.is_empty() {
                let all: Vec<String> = quest.reward.iter().map(|(item, count)| reward(item, *count)).collect();
                let runs = [Run::new("For it: ").color(Tone::Muted), Run::new(all.join(", ")).strong()];
                ui.text_size(17).rich(&runs);
            }
        });
    }

    /// The marks in the world, and the rays behind what is done. Call it in `draw`.
    pub fn draw(&self, world: &World, frame: &mut Frame) {
        if self.open || self.hushed {
            return;
        }
        for mark in &self.marks {
            self.mark(world, frame, mark);
        }
        if let Some(one) = self.notices.first().filter(|one| one.what == State::Done) {
            self.shine(frame, one);
        }
    }

    fn mark(&self, world: &World, frame: &mut Frame, mark: &Mark) {
        let flat = world.has::<Transform2>(mark.at);
        let head = match world.get::<Speaker>(mark.at) {
            Some(own) => own.head + 0.3,
            None if world.component(mark.at, "pickup").is_some() => 1.,
            None => 1.9,
        };
        let you = match flat {
            true => Spot::Flat(frame.place2(mark.at).position + Vec2::new(0., head)),
            false => Spot::Space(frame.place(mark.at).origin + Vec3::UP * f64::from(head)),
        };
        let Some(far) = self.you.and_then(|you| way(world, you, mark.at)) else { return };
        // Whoever stands before it needs no sign.
        let near = if flat { 1. } else { ((far - 2.4) / 1.2).clamp(0., 1.) };
        if near <= 0. {
            return;
        }
        let size = frame.size;
        let edge = Vec2::new(54., 54.);
        let place = frame.at(you);
        let inside =
            place.filter(|at| at.x > edge.x && at.y > edge.y && at.x < size.x - edge.x && at.y < size.y - edge.y);
        let unit = 17. * frame.preferences.interface;
        let bob = real::sin(frame.time * 3.) as f32 * unit * 0.14;
        let (at, way) = match inside {
            Some(at) => (at - Vec2::new(0., unit * 1.2 - bob), None),
            None => {
                let way = match (you, &frame.eye, place) {
                    (Spot::Space(to), Some(eye), _) => {
                        let local = eye.place.orthonormalized().basis.inverse() * (to - eye.place.origin);
                        // What is behind is more to the side than above or below.
                        let up = if local.z() > 0. { local.y() * 0.2 - local.z().abs() * 0.4 } else { local.y() };
                        Vec2::new(local.x() as f32, -up as f32)
                    }
                    (_, _, Some(at)) => at - size * 0.5,
                    _ => return,
                };
                if way.length() < 1e-4 {
                    return;
                }
                let way = way.normalized();
                let half = size * 0.5 - edge;
                let along = (half.x / way.x.abs().max(1e-4)).min(half.y / way.y.abs().max(1e-4));
                (size * 0.5 + way * f64::from(along), Some(way))
            }
        };
        frame.canvas.group(Color::WHITE.with_alpha(f64::from(near)), None);
        if let Some(way) = way {
            let side = Vec2::new(-way.y, way.x);
            let point = at + way * f64::from(unit * 1.75);
            let foot = at + way * f64::from(unit * 1.1);
            let half = side * f64::from(unit * 0.55);
            frame.canvas.draw_colored_polygon(&[foot + half, foot - half, point], self.color, &[], None);
        }
        frame.circle(at + Vec2::new(0., unit * 0.14), unit * 1.06, Color::new(0., 0., 0., 0.3));
        if mark.sign == Sign::There {
            diamond(frame, at, unit * 1.02, DARK);
            diamond(frame, at, unit * 0.8, self.color);
            diamond(frame, at, unit * 0.32, DARK);
        } else {
            frame.circle(at, unit, DARK);
            frame.circle(at, unit * 0.86, self.color);
            let (sign, high) = (if mark.sign == Sign::New { "!" } else { "?" }, unit * 1.45);
            frame.write(fonts::TITLE, sign, at - Vec2::new(0., high * 0.62), high, DARK, Side::Center);
        }
        if far > 4. || way.is_some() {
            let text = if flat { format!("{far:.0}") } else { format!("{far:.0} m") };
            let (high, below) = ((unit * 0.95).round(), at + Vec2::new(0., unit * 1.1));
            for off in [Vec2::new(1.5, 1.5), Vec2::new(-1., 1.), Vec2::new(1., -1.), Vec2::new(-1., -1.)] {
                frame.text_centered(&text, below + off, high, Color::new(0., 0., 0., 0.8));
            }
            frame.text_centered(&text, below, high, Color::WHITE);
        }
        frame.canvas.end_group();
    }

    /// Rays that turn, and stars that fly out of them.
    fn shine(&self, frame: &mut Frame, one: &Notice) {
        let there = there(one) as f32;
        let age = f64::from(one.age) + (frame.weight - 1.) * Tick::DT;
        let middle = Vec2::new(frame.size.x * 0.5, 128. * there);
        let far = f64::from(frame.size.y) * 0.34 * (1. - (1. - (age / 0.5).clamp(0., 1.)).powi(3));
        for i in 0..14 {
            let turn = f64::from(i) * std::f64::consts::TAU / 14. + age * 0.35;
            let ray = |by: f64| middle + Vec2::new(real::cos(turn + by) as f32, real::sin(turn + by) as f32) * far;
            let strength = 0.34 * f64::from(there) * if i % 2 == 0 { 1. } else { 0.55 };
            let (full, none) = (self.color.with_alpha(strength), self.color.with_alpha(0.));
            frame.canvas.draw_polygon(&[middle, ray(-0.11), ray(0.11)], &[full, none, none], &[], None);
        }
        for i in 0..22 {
            // Each has its own way and speed, always the same.
            let seed = f64::from(i) * 2.399;
            let (speed, delay) = (250. + 170. * real::sin(seed * 7.).abs(), 0.12 * real::sin(seed * 3.).abs());
            let t = age - delay;
            if !(0. ..=1.7).contains(&t) {
                continue;
            }
            let out = speed * (1. - real::exp(-2.4 * t)) / 1.3;
            let at = middle
                + Vec2::new((real::cos(seed) * out * 1.5) as f32, (real::sin(seed) * out * 0.7 + 150. * t * t) as f32);
            let color = if i % 3 == 0 { Color::WHITE } else { self.color };
            let fades = (1.7 - t).clamp(0., 0.6) / 0.6;
            star(frame, at, 9. + (i % 4) as f32 * 2., seed + t * 3., color.with_alpha(fades));
        }
    }
}

/// How much of a notice is there: it comes from above, and goes there.
fn there(one: &Notice) -> f64 {
    let left = STAYS[one.what as usize] - one.age;
    let part = f64::from((one.age / 0.4).min(left / 0.3).clamp(0., 1.));
    1. - (1. - part) * (1. - part) * (1. - part)
}
/// How far it is to walk there. A tower has its middle high above who stands before it.
fn way(world: &World, you: Entity, to: Entity) -> Option<f32> {
    let far = apart(world, you, to)?;
    if world.has::<Transform2>(to) {
        return Some(far);
    }
    let way = world.global(to).origin - world.global(you).origin;
    let above = (way.y().abs() - 3.).max(0.);
    Some((way.x() * way.x() + way.z() * way.z() + above * above).sqrt() as f32)
}
/// `second-helping` is a second helping.
fn plain(name: &str) -> String {
    words(name).to_lowercase()
}
fn sentence(name: &str) -> String {
    let name = plain(name);
    name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect()
}
fn reward(item: &str, count: u32) -> String {
    if count == 1 { sentence(item) } else { format!("{count} x {}", plain(item)) }
}
fn tick(canvas: &mut Canvas, area: Vec2, is_done: bool, color: Color) {
    let (middle, r) = (area * 0.5, area.x * 0.4);
    let dark = Color::new(0., 0., 0., 0.35);
    canvas.draw_circle(middle, r + 1.5, dark, true, -1., true);
    if !is_done {
        return canvas.draw_arc(middle, r - 1., 0., std::f64::consts::TAU, 28, color, 2., true);
    }
    canvas.draw_circle(middle, r, color, true, -1., true);
    let points = [Vec2::new(-0.5, 0.02), Vec2::new(-0.12, 0.4), Vec2::new(0.5, -0.36)];
    canvas.draw_polyline(&points.map(|point| middle + point * f64::from(r)), DARK, 2.4, true);
}
fn diamond(frame: &mut Frame, at: Vec2, size: f32, color: Color) {
    let points = [Vec2::new(0., -size), Vec2::new(size, 0.), Vec2::new(0., size), Vec2::new(-size, 0.)];
    frame.canvas.draw_colored_polygon(&points.map(|point| at + point), color, &[], None);
}
fn star(frame: &mut Frame, at: Vec2, size: f32, turn: f64, color: Color) {
    let points: Vec<Vec2> = (0..10)
        .map(|i| {
            let (turn, r) =
                (turn + f64::from(i) * std::f64::consts::PI / 5., if i % 2 == 0 { size } else { size * 0.45 });
            at + Vec2::new(real::cos(turn) as f32 * r, real::sin(turn) as f32 * r)
        })
        .collect();
    frame.canvas.draw_colored_polygon(&points, color, &[], None);
}
