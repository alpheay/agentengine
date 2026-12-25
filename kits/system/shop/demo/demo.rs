//! A merchant behind his table, a chest with something to sell, and a dummy to try what one has bought.
use crate::kit::fight::{self, Wish as Blow};
use crate::kit::inventory::{self, Wish as Hand};
use crate::kit::shoot::{self, Wish as Shot};
use crate::kit::shop::{self, Done, Wish as Trade};
use crate::kit::third_person::{self, Wish as Move};
use crate::kit::{health, hit, numbers, pickup};
use agentengine_game::physics::Physics;
use agentengine_game::prelude::*;

static THEME: Tuning<Theme> =
    Tuning::new("assets/ui/wood.toml", include_str!("../../../ui/adventure/assets/ui/wood.toml"));

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    /// What was bought and sold, newest last.
    pub done: Vec<Done>,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Move(Move),
    Look(Gaze),
    Fight(Blow),
    Shoot(Shot),
    /// Talk, open, take: whatever is nearest.
    Use,
    Bag(Hand),
    Trade(Trade),
}

impl Demo {
    fn is_page(&self) -> bool {
        inventory::is_open(&self.world) || shop::is_open(&self.world)
    }
}

impl Game for Demo {
    const NAME: &str = "shop";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn settings(settings: &mut Settings) {
        settings.title = "The Shop".into();
        settings.theme = Some(&THEME);
        let keys = &mut settings.bindings;
        third_person::keys(keys);
        Blow::keys(keys);
        Shot::keys(keys);
        pickup::keys(keys);
        Hand::keys(keys);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let scene = start.scene.clone().unwrap_or("system/shop".into());
        Ok(Self { world: start.load(&scene)?, physics: Physics::default(), done: Vec::new() })
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if !shop::is_open(&self.world) {
            send.extend(Hand::read(&self.world, input).into_iter().map(Command::Bag));
        }
        if self.is_page() {
            return;
        }
        send.extend(Gaze::read(&self.world, input).map(Command::Look));
        send.extend(Move::read(&self.world, input).map(Command::Move));
        if inventory::shoots(&self.world) {
            send.extend(Shot::read(&self.world, input).map(Command::Shoot));
        } else {
            send.extend(Blow::read(&self.world, input).map(Command::Fight));
        }
        if input.pressed("use") {
            send.push(Command::Use);
        }
    }
    fn mouse(&self) -> Mouse {
        if self.is_page() { Mouse::Visible } else { Mouse::Captured }
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Look(look) => look.turn(&mut self.world),
                Command::Move(wish) => wish.give(&mut self.world),
                Command::Fight(wish) => wish.give(&mut self.world),
                Command::Shoot(wish) => wish.give(&mut self.world),
                Command::Bag(wish) => wish.give(&mut self.world),
                Command::Trade(wish) => wish.give(&mut self.world),
                Command::Use => {
                    let hero = self.world.find("hero");
                    hero.and_then(|hero| pickup::touch(&mut self.world, hero));
                }
            }
        }
        if !inventory::is_paused(&self.world) && !shop::is_paused(&self.world) {
            let told = third_person::step(&mut self.world, step);
            step.physics(&mut self.world, &mut self.physics);
            third_person::show(&mut self.world, step, &told);
            let mut hits = fight::step(&mut self.world, step, &self.physics);
            hits.extend(shoot::step(&mut self.world, step, &self.physics));
            hits.extend(health::step(&mut self.world));
            hit::show(&mut self.world, step, &hits);
            numbers::show(&mut self.world, step.tick, &hits);
        }
        self.done.extend(shop::step(&mut self.world, step));
        inventory::step(&mut self.world, step);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn draw(&self, frame: &mut Frame) {
        if !self.is_page() {
            numbers::draw(&self.world, frame);
            shoot::draw(&self.world, frame);
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let (mut hand, mut trade) = (Vec::new(), Vec::new());
        if !shop::is_open(&self.world) {
            if let Some(hero) = self.world.find("hero").filter(|_| !inventory::is_open(&self.world)) {
                pickup::prompt(&self.world, hero, ui);
            }
            inventory::bar(&self.world, ui, &mut hand);
            inventory::ui(&self.world, ui, &mut hand);
        }
        shop::ui(&self.world, ui, &mut trade);
        send.extend(hand.into_iter().map(Command::Bag));
        send.extend(trade.into_iter().map(Command::Trade));
    }
}

#[cfg(test)]
use crate::kit::inventory::{At, Bag, No, Thing};
#[cfg(test)]
use crate::kit::shop::{Deal, Shop};

#[cfg(test)]
fn parts(play: &Play<Demo>) -> (&Shop, &Bag, &Bag) {
    let world = &play.game().world;
    let merchant = world.find("merchant").unwrap();
    (world.get(merchant).unwrap(), world.get(merchant).unwrap(), inventory::player(world).unwrap().1)
}

#[test]
fn prices_money_room_and_wares_have_their_limits() -> Result<()> {
    let play = Play::<Demo>::new(1)?;
    let items = inventory::items(&play.game().world);
    let bag = |things: &[(&str, u32)], money: Option<u32>| Bag {
        places: 3,
        things: things.iter().map(|(name, count)| Thing::new(*name, *count)).collect(),
        purse: money.map(|money| ("coin".into(), money)).into_iter().collect(),
        ..Bag::default()
    };
    let mut shop = Shop { prices: [("bread".to_owned(), 4)].into(), wants: vec!["treasure".into()], ..Shop::default() };
    assert_eq!(["sword", "apple", "bread", "key"].map(|name| shop.cost(&items, name)), [72, 4, 4, 0]);
    assert_eq!(["gem", "sword", "coin"].map(|name| shop.offer(&items, name)), [50, 0, 0]);
    let (mut his, mut own) = (bag(&[("bread", 30), ("sword", 1)], Some(120)), bag(&[("gem", 3)], Some(50)));
    // So many as the money is enough for, and then no more.
    assert_eq!(shop::buy(&shop, &mut his, &mut own, &items, 0, 30), Ok((12, 48)));
    assert_eq!(shop::buy(&shop, &mut his, &mut own, &items, 1, 1), Err(No::Money));
    assert_eq!((own.count("coin"), own.count("bread"), his.count("coin"), his.count("bread")), (2, 12, 168, 18));
    // He has money for three, but not for a fourth, and wants no bread.
    assert_eq!(shop::sell(&shop, &mut his, &mut own, &items, 0, 9), Ok((3, 150)));
    own.put(&items, Thing::new("gem", 1));
    assert_eq!(shop::sell(&shop, &mut his, &mut own, &items, 0, 1), Err(No::Money));
    assert_eq!(shop::sell(&shop, &mut his, &mut own, &items, 1, 1), Err(No::Kind));
    assert_eq!((own.count("coin"), his.count("coin"), his.count("gem")), (152, 18, 3));
    // Without a place nothing is paid.
    own.places = 3;
    own.put(&items, Thing::new("axe", 1));
    assert_eq!((shop::buy(&shop, &mut his, &mut own, &items, 1, 1), own.count("coin")), (Err(No::Room), 152));
    // Endless wares, and a merchant without a purse, who can always pay.
    shop.endless = true;
    let (mut his, mut own) = (bag(&[("arrows", 1)], None), bag(&[("gem", 1)], Some(100)));
    assert_eq!(shop::buy(&shop, &mut his, &mut own, &items, 0, 50), Ok((50, 50)));
    assert_eq!((his.count("arrows"), shop::sell(&shop, &mut his, &mut own, &items, 0, 1)), (1, Ok((1, 50))));
    Ok(())
}

#[test]
fn one_buys_and_sells_on_the_page_and_the_merchant_gets_new_wares() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.set("world/hero/transform/position", json!([9, 0, -10.6]))?;
    play.step(10).press("use").step(5);
    assert!(shop::is_open(&play.game().world) && play.shows("Bram's Wares")? && play.shows("Looking costs nothing")?);
    // Bread is the 14th of his things.
    play.act("shop/place-13/slot-13", "click", ())?.step(2);
    play.act("shop/count", "set", 3)?.step(2).click("shop/trade")?.step(2);
    let done = play.game().done.last().unwrap();
    assert_eq!((done.what, done.item.as_str(), done.count, done.price), (Deal::Bought, "bread", 3, 18));
    assert_eq!((parts(&play).2.count("bread"), parts(&play).2.count("coin")), (3, 242));
    // Two clicks buy or sell one. For what is too dear he shakes his head.
    play.act("shop/place-1001/slot-1001", "double_click", ())?.step(2);
    play.act("shop/place-15/slot-15", "double_click", ())?.step(2);
    assert_eq!((parts(&play).2.count("gem"), parts(&play).2.count("coin")), (1, 292));
    assert!(play.shows("costs more than you have")?, "{}", play.ui()?);
    // The key that opened it closes it. After two minutes everything is as it was.
    play.press("e").step(3);
    assert!(!shop::is_open(&play.game().world));
    assert_eq!(parts(&play).1.count("gem"), 1);
    play.step(120 * 60 + 5);
    let (_, his, _) = parts(&play);
    assert_eq!((his.count("bread"), his.count("gem"), his.count("coin")), (8, 0, 400));
    play.check()
}

#[test]
fn a_gamepad_buys_and_who_walks_away_has_shut_it() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.set("world/hero/transform/position", json!([9, 0, -10.6]))?;
    play.step(10).press("pad west").step(20);
    for button in ["pad right", "pad down", "pad south", "pad south"] {
        play.press(button).step(3);
    }
    assert_eq!(parts(&play).0.chosen, Some(At::Other(7)));
    assert_eq!((parts(&play).2.count("kite-shield"), parts(&play).2.count("coin")), (1, 260 - 168));
    play.set("world/hero/transform/position", json!([9, 0, -5]))?;
    play.step(2);
    assert!(!shop::is_open(&play.game().world));
    Ok(())
}
