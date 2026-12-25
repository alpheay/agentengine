//! A small game with cards: click one or drag it upwards, and beat two monsters.
use crate::kit::cards::{self, Card, Event};
use crate::kit::icons;
use agentengine_game::prelude::*;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub random: Random,
    pub energy: i32,
    pub hero: Fighter,
    pub foes: Vec<Fighter>,
    /// Ticks until the monsters strike, one after the other, and then until the next hand is dealt.
    pub wait: u32,
    /// Where a card was taken.
    pub taken: Vec2,
    pub pointer: Vec2,
    /// Ticks since it was won or lost.
    pub over: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Fighter {
    pub life: i32,
    pub most: i32,
    /// Keeps blows off until its next turn.
    pub shield: i32,
    /// What a monster will do.
    pub strikes: i32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Point(Vec2),
    Press,
    Release,
    End,
}

/// What a card does.
#[derive(Clone, Copy)]
struct Rule {
    name: &'static str,
    cost: i32,
    text: &'static str,
    icon: &'static str,
    /// Its body, its rarity and the colour behind its picture.
    look: (&'static str, &'static str, u32),
    blow: i32,
    all: bool,
    shield: i32,
    heals: i32,
    draws: usize,
}

const NONE: Rule = Rule {
    name: "",
    cost: 1,
    text: "",
    icon: "",
    look: ("red", "", 0),
    blow: 0,
    all: false,
    shield: 0,
    heals: 0,
    draws: 0,
};
const RULES: [Rule; 8] = [
    Rule { name: "Strike", text: "6 damage", icon: "sword", look: ("red", "", 0xc0453cff), blow: 6, ..NONE },
    Rule { name: "Guard", text: "6 shield", icon: "shield", look: ("blue", "", 0x3f7fc4ff), shield: 6, ..NONE },
    Rule {
        name: "Fireball",
        cost: 2,
        text: "15 damage to one enemy. It will feel that.",
        icon: "fire",
        look: ("red", "ruby", 0xe0702aff),
        blow: 15,
        ..NONE
    },
    Rule {
        name: "Blizzard",
        cost: 2,
        text: "7 damage to each enemy",
        icon: "snow",
        look: ("silver", "diamond", 0x4f9ed0ff),
        blow: 7,
        all: true,
        ..NONE
    },
    Rule {
        name: "Spark",
        cost: 0,
        text: "3 damage. Draw a card.",
        icon: "bolt",
        look: ("violet", "amethyst", 0x7a4fc0ff),
        blow: 3,
        draws: 1,
        ..NONE
    },
    Rule {
        name: "Healing Draught",
        text: "Get back 7 life",
        icon: "potion",
        look: ("green", "emerald", 0x3f9a58ff),
        heals: 7,
        ..NONE
    },
    Rule {
        name: "Shield Bash",
        cost: 2,
        text: "8 damage and 8 shield",
        icon: "armour",
        look: ("gold", "sun", 0xb98524ff),
        blow: 8,
        shield: 8,
        ..NONE
    },
    Rule {
        name: "Study",
        text: "Draw 3 cards",
        icon: "book-open",
        look: ("violet", "star", 0x5a5fc8ff),
        draws: 3,
        ..NONE
    },
];
fn card_of(rule: &Rule) -> Card {
    let (body, gem, ground) = rule.look;
    Card {
        name: rule.name.into(),
        text: rule.text.into(),
        kind: if rule.blow > 0 { "Attack" } else { "Skill" }.into(),
        cost: Some(rule.cost),
        picture: "sprites/icons.webp".into(),
        frame: rule.icon.into(),
        body: body.into(),
        gem: gem.into(),
        ground: Color::hex(ground),
        ..Card::default()
    }
}
/// How often each is in the deck.
const DECK: [usize; 16] = [0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 4, 4, 5, 6, 7, 7];
const HAND: usize = 5;

fn rule(card: &Card) -> Rule {
    RULES.into_iter().find(|rule| rule.name == card.name).unwrap_or(NONE)
}

impl Demo {
    fn pile(&self, name: &str) -> Entity {
        self.world.find(name).expect("it is in the scene")
    }
    fn deal(&mut self, count: usize) {
        let [deck, hand, used] = ["deck", "hand", "used"].map(|name| self.pile(name));
        for _ in 0..count {
            if cards::cards(&self.world, deck).is_empty() {
                cards::pour(&mut self.world, used, deck);
                cards::shuffle(&mut self.world, &mut self.random, deck);
            }
            cards::draw(&mut self.world, deck, hand);
        }
    }
    fn is_turn(&self) -> bool {
        self.wait == 0 && self.over == 0
    }

    fn clip(&mut self, who: &str, clip: &str, then: Option<&str>) {
        let animation = self.world.find(who).and_then(|who| self.world.get_mut::<SpriteAnimation>(who));
        if let Some(animation) = animation {
            animation.restart(clip);
            animation.then = then.map(str::to_owned);
        }
    }

    fn play(&mut self, step: &mut Step<Command>, card: Entity) {
        let Some(rule) = self.world.get::<Card>(card).map(rule).filter(|rule| rule.cost <= self.energy) else {
            step.sound("blip", ()).pitch = 0.6;
            cards::nudge(&mut self.world, card, Vec2::new(0.5, 0.));
            return;
        };
        self.energy -= rule.cost;
        let used = self.pile("used");
        cards::give(&mut self.world, card, used);
        self.hero.shield += rule.shield;
        self.hero.life = (self.hero.life + rule.heals).min(self.hero.most);
        let middle = Vec2::new(-3.9, 0.1);
        if rule.heals > 0 {
            step.effect_for(&mut self.world, "healing", middle, 0.4);
            step.sound("power", ());
        } else if rule.shield > 0 {
            step.sound("hit", ()).pitch = 0.7;
        }
        if rule.blow > 0 {
            self.clip("hero", if rule.cost > 1 { "throw" } else { "strike" }, Some("idle"));
            let alive: Vec<usize> = (0..2).filter(|foe| self.foes[*foe].life > 0).collect();
            for foe in alive.into_iter().take(if rule.all { 2 } else { 1 }) {
                self.hit(step, foe, rule.blow);
            }
        }
        self.deal(rule.draws);
        if self.foes.iter().all(|foe| foe.life <= 0) {
            self.over = 1;
            self.clip("hero", "cheer", None);
            step.sound("win", ());
        }
    }
    fn hit(&mut self, step: &mut Step<Command>, foe: usize, blow: i32) {
        let one = &mut self.foes[foe];
        one.life = (one.life - blow).max(0);
        let dies = one.life == 0;
        let name = format!("foe-{}", foe + 1);
        self.clip(&name, if dies { "die" } else { "hurt" }, if dies { None } else { Some("idle") });
        step.effect(&mut self.world, "sparks", Vec2::new(2.5 + 2.3 * foe as f32, -0.3));
        step.sound(if dies { "explosion" } else { "hurt" }, ()).volume = 0.7;
    }

    fn end(&mut self) {
        let [hand, used] = ["hand", "used"].map(|name| self.pile(name));
        cards::pour(&mut self.world, hand, used);
        self.wait = 150;
    }
    /// The monsters strike, and then there is a new hand.
    fn wait(&mut self, step: &mut Step<Command>) {
        self.wait -= 1;
        let foe = [100, 60].iter().position(|at| *at == self.wait);
        if let Some(foe) = foe.filter(|foe| self.foes[*foe].life > 0) {
            let blow = self.foes[foe].strikes;
            let through = (blow - self.hero.shield).max(0);
            self.hero.shield = (self.hero.shield - blow).max(0);
            self.hero.life = (self.hero.life - through).max(0);
            self.clip(&format!("foe-{}", foe + 1), if foe == 0 { "jump" } else { "walk" }, Some("idle"));
            self.clip("hero", if self.hero.life == 0 { "die" } else { "hurt" }, (self.hero.life > 0).then_some("idle"));
            step.sound(if through > 0 { "hurt" } else { "hit" }, ());
            self.foes[foe].strikes = self.random.whole(4, 9) as i32;
            if self.hero.life == 0 {
                (self.over, self.wait) = (1, 0);
                step.sound("lose", ());
            }
        }
        if self.wait == 0 && self.over == 0 {
            (self.energy, self.hero.shield) = (3, 0);
            self.deal(HAND);
        }
    }

    /// The card under the pointer comes up, and a held one goes with it.
    fn point(&mut self) {
        let hand = self.pile("hand");
        let over = cards::at(&self.world, self.pointer).filter(|card| cards::pile_of(&self.world, *card) == Some(hand));
        let is_turn = self.is_turn();
        let pointer = self.pointer;
        self.world.each::<&mut cards::Hold>(|_, hold| {
            hold.pointer = pointer;
            hold.over = over.filter(|_| is_turn && hold.held.is_none());
        });
        let held = cards::cards(&self.world, hand);
        let energy = self.energy;
        self.world.each::<&mut Card>(|entity, card| {
            let can = is_turn && rule(card).cost <= energy && held.contains(&entity);
            card.glow = Color::hex(if can { 0x7dff9aff } else { 0x7dff9a00 });
        });
    }
    fn held(&mut self) -> Option<&mut Option<Entity>> {
        let hold = self.world.first::<cards::Hold>()?.0;
        self.world.get_mut::<cards::Hold>(hold).map(|hold| &mut hold.held)
    }
}

impl Game for Demo {
    const NAME: &str = "card-table";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Duel in the meadow".into();
        settings.bindings.action("take", ["mouse left"]).label("take", "Take a card");
        settings.bindings.action("end", ["space", "enter"]).label("end", "End the turn");
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("flat/cards")?;
        let mut random = start.random.clone();
        let deck = world.find("deck").expect("it is in the scene");
        for rule in DECK.map(|number| RULES[number]) {
            let card = cards::make(&mut world, card_of(&rule), Vec2::ZERO);
            cards::give(&mut world, card, deck);
        }
        cards::shuffle(&mut world, &mut random, deck);
        cards::settle(&mut world);
        world.each::<&mut Card>(|_, card| card.way.wait = 0);
        let foe = |most, strikes| Fighter { life: most, most, shield: 0, strikes };
        let mut game = Self {
            world,
            random,
            energy: 3,
            hero: foe(40, 0),
            foes: vec![foe(26, 6), foe(20, 5)],
            wait: 0,
            taken: Vec2::ZERO,
            pointer: Vec2::new(0., 3.),
            over: 0,
        };
        game.deal(HAND);
        Ok(game)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        self.point();
        for command in step.commands {
            match command {
                Command::Point(at) => self.pointer = *at,
                Command::Press if self.is_turn() => {
                    // A finger on a screen was not over anything before.
                    self.point();
                    let over = self.world.first::<cards::Hold>().and_then(|(_, hold)| hold.over);
                    self.taken = self.pointer;
                    if let Some(held) = self.held() {
                        *held = over;
                    }
                }
                Command::Release => {
                    let card = self.held().and_then(Option::take);
                    // A click plays it, and so does a card that was carried upwards.
                    let is_click = self.taken.distance_to(self.pointer) < 0.3;
                    if let Some(card) = card.filter(|_| is_click || self.pointer.y > -0.8) {
                        self.play(step, card);
                    }
                }
                Command::End if self.is_turn() => self.end(),
                Command::Press | Command::End => {}
            }
        }
        if self.wait > 0 {
            self.wait(step);
        }
        for event in cards::step(&mut self.world, step) {
            if let Event::Slides(_) = event {
                step.sound("cards/slide", ()).volume = 0.5;
            }
        }
        if self.over > 0 {
            self.over += 1;
            if self.over > 260 {
                *self = Self::new(&mut step.start(self.random.bits(), None)).expect("it could be loaded before");
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        // As the camera of the scene sees it. `input.pointer2()` is the same, once there was a picture.
        let pointer = input.pointer_in(Vec2::ZERO, 8.6);
        if pointer != self.pointer {
            send.push(Command::Point(pointer));
        }
        send.extend(input.pressed("take").then_some(Command::Press));
        send.extend(input.released("take").then_some(Command::Release));
        send.extend(input.pressed("end").then_some(Command::End));
    }

    fn draw(&self, frame: &mut Frame) {
        // Life over everybody, and what the monsters are up to.
        let all = [(&self.hero, "hero"), (&self.foes[0], "foe-1"), (&self.foes[1], "foe-2")];
        for (one, name) in all.into_iter().filter(|(one, _)| one.life > 0) {
            let Some(who) = self.world.find(name) else { continue };
            let Some(at) = frame.at(frame.place2(who).position + Vec2::new(0., -0.18)) else { continue };
            let size = Vec2::new(130., 18.);
            let corner = at - Vec2::new(size.x * 0.5, 0.);
            let part = one.life as f32 / one.most as f32;
            frame.rounded(Rect2::new(corner - Vec2::splat(3.), size + Vec2::splat(6.)), 12., Color::hex(0x141a26d8));
            let red = if name == "hero" { 0x4fc268ff } else { 0xe0483fff };
            frame.rounded(Rect2::new(corner, Vec2::new(size.x * part, size.y)), 9., Color::hex(red));
            frame.text_centered(&format!("{} / {}", one.life, one.most), at + Vec2::new(0., 1.), 14., Color::WHITE);
            let mark = |frame: &mut Frame, icon: &str, number: i32, at: Vec2, tint: u32| {
                let place = Rect2::new(at, Vec2::splat(30.));
                icons::draw(&mut frame.canvas, icon, place, Color::hex(tint));
                frame.text(&number.to_string(), at + Vec2::new(34., 2.), 22., Color::hex(0x18202cff));
            };
            if one.shield > 0 {
                mark(frame, "shield", one.shield, corner + Vec2::new(size.x + 8., -7.), 0x2f78d0ff);
            }
            if one.strikes > 0 {
                mark(frame, "sword", one.strikes, at + Vec2::new(-28., -150.), 0xc0302aff);
            }
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::BottomLeft).offset(24., 176.).id("energy").hud(|ui| {
            ui.canvas(74., 74., |canvas, size| {
                canvas.draw_circle(size * 0.5, 36., Color::hex(0x141a26ff), true, -1., true);
                canvas.draw_circle(size * 0.5, 32., Color::hex(0x3f8ef0ff), true, -1., true);
                icons::draw(
                    canvas,
                    "bolt",
                    Rect2::new(size * 0.5 - Vec2::new(31., 17.), Vec2::splat(34.)),
                    Color::WHITE,
                );
            });
            ui.anchor(Anchor::Left).offset(41., 0.).strong().text_size(28).label(self.energy.to_string());
        });
        if self.is_turn() {
            ui.anchor(Anchor::BottomRight).offset(24., 176.).id("end").hud(|ui| {
                if ui.primary().button("End turn").clicked() {
                    send.push(Command::End);
                }
            });
        }
        if self.over > 40 {
            let text = if self.hero.life > 0 { "The meadow is safe" } else { "Beaten. Once more!" };
            ui.anchor(Anchor::Top).offset(0., 90.).id("over").panel(|ui| ui.heading(text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(play: &Play<Demo>, name: &str) -> usize {
        cards::cards(&play.game().world, play.game().pile(name)).len()
    }

    /// The mouse over a place in the world. The canvas is 1600 to 900.
    fn point(play: &mut Play<Demo>, at: Vec2) {
        let pixels = 900. / 8.6;
        play.point(800. + at.x * pixels, 450. - at.y * pixels);
    }

    #[test]
    fn cards_go_from_pile_to_pile_and_turn_over() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(1);
        assert_eq!(["deck", "hand", "used"].map(|name| count(&play, name)), [11, 5, 0]);
        let hand = play.game().pile("hand");
        let first = cards::cards(&play.game().world, hand)[0];
        let turned = |play: &Play<Demo>| play.game().world.get::<Card>(first).unwrap().way.turned;
        assert!(turned(&play) < 0.2 && cards::is_moving(&play.game().world));
        play.step(120);
        assert!(turned(&play) == 1. && !cards::is_moving(&play.game().world));
        let world = &play.game().world;
        assert!(world.find(&format!("{}.name", world.label(first))).is_some() || !world.children(first).is_empty());
        // Those further to the right are in front, and all of them are inside of the fan.
        let ways: Vec<_> =
            cards::cards(world, hand).iter().map(|card| world.get::<Card>(*card).unwrap().way.clone()).collect();
        assert!(ways.windows(2).all(|two| two[0].at.x < two[1].at.x && two[0].rank < two[1].rank));
        assert!(ways.iter().all(|way| way.at.x.abs() < 4.75));
        play.check()
    }

    #[test]
    fn a_row_has_gaps_and_a_picture_is_in_the_middle() {
        let mut world = World::new();
        let pile = world.spawn("row");
        let row = cards::Pile { form: cards::Form::Row, open: true, ..cards::Pile::default() };
        world.with(pile, Transform2::default()).with(pile, row);
        for _ in 0..3 {
            let card = Card { picture: "sprites/hero.webp".into(), ..Card::default() };
            let card = cards::make(&mut world, card, Vec2::ZERO);
            cards::give(&mut world, card, pile);
        }
        cards::settle(&mut world);
        let places: Vec<_> = world.all::<Card>().map(|(_, card)| card.way.at.x).collect();
        assert!(places.windows(2).all(|two| (two[1] - two[0]).abs() > 1.05), "{places:?}");
        // The sheet of a figure has its feet as the place it hangs on.
        let mut pictures = world.all::<Sprite>().filter(|(_, sprite)| sprite.image == "sprites/hero.webp");
        assert!(pictures.all(|(_, sprite)| sprite.pivot == Some(Vec2::splat(0.5))));
    }

    #[test]
    fn the_card_under_the_pointer_comes_up_and_a_click_plays_it() -> Result<()> {
        let mut play = Play::<Demo>::new(2)?;
        play.step(120);
        let hand = play.game().pile("hand");
        let world = &play.game().world;
        let card = cards::cards(world, hand).into_iter().find(|card| {
            let card = world.get::<Card>(*card).unwrap();
            rule(card).draws == 0
        });
        let card = card.unwrap();
        let at = world.get::<Card>(card).unwrap().way.at;
        point(&mut play, at + Vec2::new(-0.3, 0.));
        play.step(60);
        let way = play.game().world.get::<Card>(card).unwrap().way.clone();
        assert!(way.size > 1.4 * 1.75 && way.at.y > at.y + 0.4, "{way:?}");
        // It keeps the place below it.
        assert_eq!(cards::at(&play.game().world, at + Vec2::new(-0.3, -0.9)), Some(card));
        play.press("mouse left").step(2);
        assert_eq!((count(&play, "hand"), count(&play, "used")), (4, 1));
        assert_eq!(cards::pile_of(&play.game().world, card), Some(play.game().pile("used")));
        play.check()
    }

    #[test]
    fn a_duel_comes_to_an_end_and_no_card_is_lost() -> Result<()> {
        let mut play = Play::<Demo>::new(4)?;
        let (mut turns, mut played) = (0, 0);
        while play.game().over == 0 && turns < 40 {
            play.step(100);
            for _ in 0..12 {
                let game = play.game();
                let hand = cards::cards(&game.world, game.pile("hand"));
                let can =
                    |card: &Entity| game.world.get::<Card>(*card).is_some_and(|card| rule(card).cost <= game.energy);
                let Some(card) = hand.into_iter().find(can).filter(|_| game.is_turn()) else { break };
                let at = game.world.get::<Card>(card).unwrap().way.at;
                let before = cards::cards(&game.world, game.pile("used")).len();
                point(&mut play, at);
                play.press("mouse left").step(60);
                played += count(&play, "used") - before.min(count(&play, "used"));
            }
            assert_eq!(["deck", "hand", "used"].map(|name| count(&play, name)).iter().sum::<usize>(), DECK.len());
            play.send(Command::End).step(160);
            turns += 1;
        }
        assert!(play.game().over > 0 && played > 5, "after {turns} turns with {played} cards");
        play.check()
    }

    /// Five cards over a hall in space, and nothing of a flat world.
    #[derive(Clone, Reflect)]
    struct Hall {
        world: World,
        hand: Vec<Card>,
        up: Option<usize>,
        used: Vec<String>,
    }
    #[derive(Clone, Reflect)]
    enum Does {
        Up(Option<usize>),
        Use(usize),
    }
    impl Game for Hall {
        const NAME: &str = "cards-in-a-hall";
        type Command = Does;
        fn types(types: &mut Types) {
            crate::kit::types(types);
        }
        fn new(start: &mut Start) -> Result<Self> {
            let hand = [2, 0, 3, 5, 6].map(|number: usize| card_of(&RULES[number])).to_vec();
            Ok(Self { world: start.load("flat/cards-space")?, hand, up: None, used: Vec::new() })
        }
        fn step(&mut self, step: &mut Step<Does>) {
            for command in step.commands {
                match command {
                    Does::Up(up) => self.up = *up,
                    Does::Use(number) if *number < self.hand.len() => {
                        self.used.push(self.hand.remove(*number).name);
                        self.up = None;
                    }
                    Does::Use(_) => {}
                }
            }
        }
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
        fn ui(&self, ui: &mut Ui, send: &mut Vec<Does>) {
            let window = ui.size();
            let fan = cards::Fan { at: Vec2::new(window.x * 0.5, window.y - 95.), ..cards::Fan::default() };
            let picked = cards::hand(ui, "hand", &self.hand, &fan, self.up);
            if picked.over != self.up {
                send.push(Does::Up(picked.over));
            }
            send.extend(picked.clicked.map(Does::Use));
            // A card on a page, such as the last one that was played.
            if let Some(last) = self.used.last().and_then(|name| RULES.iter().find(|rule| rule.name == name)) {
                ui.anchor(Anchor::TopRight).id("last").panel(|ui| cards::one(ui, &card_of(last), 130.));
            }
        }
    }

    /// In space too: the pointer lifts a card, a click plays it, and it is on a page afterwards.
    #[test]
    fn a_hand_lies_over_a_world_in_space() -> Result<()> {
        let mut play = Play::<Hall>::new(1)?;
        play.step(60);
        play.act("hand-2", "hover", ())?.step(3);
        let seen = play.ui()?;
        assert_eq!(play.game().up, Some(2), "{seen}");
        if let Ok(folder) = std::env::var("CARDS_TO") {
            play.shot(format!("{folder}/hand.png"))?;
        }
        play.click("hand-2")?.step(3);
        assert_eq!((play.game().hand.len(), play.game().used.as_slice()), (4, &["Blizzard".to_string()][..]));
        if let Ok(folder) = std::env::var("CARDS_TO") {
            play.shot(format!("{folder}/used.png"))?;
        }
        play.check()
    }

    /// The numbers in the code are those of the sheet, and a fan on the canvas is the one of the flat world.
    #[test]
    fn both_ways_to_show_a_card_agree() -> Result<()> {
        let sheet = std::fs::read_to_string("assets/sprites/cards/cards.toml")?;
        for (name, at) in cards::PARTS_AT {
            let line = format!("{name} = [{}]", at.map(|number| number.to_string()).join(", "));
            assert!(sheet.lines().any(|known| known == line), "not in the sheet: {line}");
        }
        let mut play = Play::<Demo>::new(1)?;
        play.step(120);
        let world = &play.game().world;
        let hand = cards::cards(world, play.game().pile("hand"));
        let pile = world.get::<cards::Pile>(play.game().pile("hand")).unwrap();
        let fan = cards::Fan { size: pile.size, wide: pile.wide, ..cards::Fan::default() };
        for (card, spot) in hand.iter().zip(fan.spots(hand.len(), None)) {
            let way = &world.get::<Card>(*card).unwrap().way;
            assert!(
                (way.at.x - spot.at.x).abs() < 0.05 && (way.degrees - spot.degrees).abs() < 0.2,
                "{way:?} {spot:?}"
            );
        }
        Ok(())
    }
}
