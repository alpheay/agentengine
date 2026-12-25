//! Buying and selling. A merchant has a `bag` with his wares and a `shop`, and is asked with the key of
//! `system/pickup`. All rules are functions that a test, an agent or somebody else in the world can use without the page.
use super::inventory::{self, At, Bag, Items, No, Thing, item};
use super::moves;
use super::pickup::{self, Usable};
use agentengine_game::canvas::Image;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Device, Key, Length, Pad, Tone};
use std::collections::BTreeMap;

/// Somebody who sells what is in the `bag` beside it, and buys: `shop = {}`, with `usable = { text = "Trade" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Shop {
    /// The money, by the name of its file in `assets/items`. A merchant with some in the purse of his `bag` can run out
    /// of it. Others pay for everything.
    pub money: String,
    /// A thing costs what it is worth times this.
    #[reflect(min = 0)]
    pub asks: f32,
    /// He pays what it is worth times this. With 0 he buys nothing.
    #[reflect(min = 0)]
    pub pays: f32,
    /// Other prices than the worth of a thing: `prices = { bread = 3 }`. He pays the same part of them.
    pub prices: BTreeMap<String, u32>,
    /// He buys only these, by name or kind: `["weapon", "gem"]`. Empty is everything that is worth something.
    pub wants: Vec<String>,
    /// His wares never run out.
    pub endless: bool,
    /// So many seconds after the last visit he has again what he began with. 0 is never.
    #[reflect(min = 0)]
    pub again: f32,
    pub says: Says,
    /// The world stands still while the page is open: see [`is_paused`].
    pub pauses: bool,

    /// Who looks at his wares.
    #[reflect(live)]
    pub guest: Option<Entity>,
    /// What the page shows in the middle: [`At::Other`] is a ware, [`At::Bag`] a thing of the guest.
    #[reflect(live)]
    pub chosen: Option<At>,
    /// And how many of it.
    #[reflect(live)]
    pub count: u32,
    /// What the guest wants. [`step`] does it.
    #[reflect(live)]
    pub wishes: Vec<Wish>,
    /// What he has said last.
    #[reflect(live)]
    pub said: String,
    #[reflect(memory)]
    pub now: Now,
}
impl Default for Shop {
    fn default() -> Self {
        Self {
            money: "coin".into(),
            asks: 1.2,
            pays: 0.5,
            prices: BTreeMap::new(),
            wants: Vec::new(),
            endless: false,
            again: 0.,
            says: Says::default(),
            pauses: false,
            guest: None,
            chosen: None,
            count: 1,
            wishes: Vec::new(),
            said: String::new(),
            now: Now::default(),
        }
    }
}

/// The words of a merchant.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Says {
    pub greets: String,
    /// When something was bought from him, and when he has bought it.
    pub sold: String,
    pub bought: String,
    /// The guest has not enough money, or no room.
    pub poor: String,
    pub full: String,
    /// He does not buy such things, or cannot pay for it himself.
    pub unwanted: String,
    pub broke: String,
}
impl Default for Says {
    fn default() -> Self {
        let say = str::to_owned;
        Self {
            greets: say("Take your time. Looking costs nothing."),
            sold: say("A good choice. Take care of it."),
            bought: say("I will find somebody who needs that."),
            poor: say("That costs more than you have with you."),
            full: say("You cannot carry any more, my friend."),
            unwanted: say("Keep that. I have no use for it."),
            broke: say("You have emptied my purse already."),
        }
    }
}

/// What a [`Shop`] keeps in mind.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// With what he began.
    stock: Option<(Vec<Thing>, BTreeMap<String, u32>)>,
    /// Ticks since the last visit.
    alone: u32,
    /// Where he looks when nobody is there.
    home: Option<Quat>,
}

/// What a guest does. The page, an agent and a test all send the same.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Wish {
    /// The player looks at the wares of this one.
    Open(Entity),
    Shut,
    /// Look at a thing: [`At::Other`] is a ware, [`At::Bag`] an own thing.
    Choose(At),
    Count(u32),
    /// So many of what lies in a place of the merchant, or as many of them as are possible.
    Buy {
        place: u32,
        count: u32,
    },
    /// The same from a place of the own bag.
    Sell {
        place: u32,
        count: u32,
    },
}
impl Wish {
    /// To the shop in which the player is.
    pub fn give(&self, world: &mut World) {
        let it = if let Self::Open(it) = self { Some(*it) } else { open(world).map(|(it, _)| it) };
        if let Some(shop) = it.and_then(|it| world.get_mut::<Shop>(it)) {
            shop.wishes.push(self.clone());
        }
    }
}

/// Something happened in a shop.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Done {
    pub shop: Entity,
    pub who: Entity,
    pub what: Deal,
    /// The name of its file, or empty.
    pub item: String,
    pub count: u32,
    /// For all of them.
    pub price: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Deal {
    Opened,
    Shut,
    Bought,
    Sold,
    Refused(No),
}

pub fn types(types: &mut Types) {
    types.add::<Shop>();
}

/// The shop in which the player is.
pub fn open(world: &World) -> Option<(Entity, &Shop)> {
    let player = inventory::player(world).map(|(who, _)| who)?;
    world.all::<Shop>().find(|(_, shop)| shop.guest == Some(player))
}
/// Whether the page is open. The mouse is for the page then, and the hero stands still.
pub fn is_open(world: &World) -> bool {
    open(world).is_some()
}
/// Whether the world waits meanwhile, as with [`inventory::is_paused`].
pub fn is_paused(world: &World) -> bool {
    open(world).is_some_and(|(_, shop)| shop.pauses)
}

impl Shop {
    /// What one of them costs.
    pub fn cost(&self, items: &Items, name: &str) -> u32 {
        if let Some(price) = self.prices.get(name) {
            return *price;
        }
        let worth = item(items, name).worth;
        if worth == 0 { 0 } else { ((worth as f32 * self.asks).round() as u32).max(1) }
    }
    /// What he pays for one. 0 if he does not want it.
    pub fn offer(&self, items: &Items, name: &str) -> u32 {
        let own = item(items, name);
        let wants = self.wants.is_empty() || self.wants.iter().any(|want| want == name || *want == own.kind);
        if !wants || name == self.money {
            return 0;
        }
        let worth = self.prices.get(name).copied().unwrap_or(own.worth);
        // Never more than he asks for it, or one could live from it.
        ((worth as f32 * self.pays) as u32).min(self.cost(items, name))
    }
}

/// Buy so many of what lies in this place of the merchant, or as many as money, wares and room allow. Returns how many,
/// and the price of all.
pub fn buy(shop: &Shop, his: &mut Bag, own: &mut Bag, items: &Items, place: u32, count: u32) -> Result<(u32, u32), No> {
    let ware = his.at(&At::Bag(place)).ok_or(No::Nothing)?.clone();
    let cost = shop.cost(items, &ware.item);
    let there = if shop.endless { u32::MAX } else { ware.count };
    let most = own.count(&shop.money).checked_div(cost).unwrap_or(u32::MAX);
    if most == 0 {
        return Err(No::Money);
    }
    let count = count.max(1).min(there).min(most);
    let count = count.min(own.room(items, &Thing { count, ..ware.clone() }));
    if count == 0 {
        return Err(own.why_not(items, &ware));
    }
    own.take(&shop.money, cost * count)?;
    own.put(items, Thing { count, ..ware });
    if !shop.endless {
        his.lift(place, count)?;
    }
    if let Some(purse) = his.purse.get_mut(&shop.money) {
        *purse += cost * count;
    }
    Ok((count, cost * count))
}

/// Sell him so many of what lies in this place of the own bag, or as many as he can pay for. Returns how many, and what
/// he paid.
pub fn sell(
    shop: &Shop,
    his: &mut Bag,
    own: &mut Bag,
    items: &Items,
    place: u32,
    count: u32,
) -> Result<(u32, u32), No> {
    let thing = own.at(&At::Bag(place)).ok_or(No::Nothing)?.clone();
    let offer = shop.offer(items, &thing.item);
    if offer == 0 {
        return Err(No::Kind);
    }
    let most = his.purse.get(&shop.money).map_or(u32::MAX, |money| money / offer);
    let count = count.max(1).min(thing.count).min(most);
    if count == 0 {
        return Err(No::Money);
    }
    let sold = own.lift(place, count)?;
    own.put(items, Thing::new(shop.money.clone(), offer * count));
    if let Some(purse) = his.purse.get_mut(&shop.money) {
        *purse -= offer * count;
    }
    // What he has no place for he takes away.
    if !shop.endless || his.find(&sold.item).is_none() {
        his.put(items, sold);
    }
    Ok((count, offer * count))
}

// ---------------------------------------------------------------------------------------------------------- the step

/// Once in each step, before `inventory::step`. Tells what was bought and sold.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Done> {
    let items = inventory::items(world);
    let mut done = Vec::new();
    let waits = is_paused(world) || step.is_frozen(world);
    let all: Vec<Entity> = world.all::<Shop>().map(|(it, _)| it).collect();
    for it in all {
        let mut tell = |who, what, item: &str, count, price| {
            done.push(Done { shop: it, who, what, item: item.into(), count, price });
        };
        let mut shop = world.get::<Shop>(it).unwrap().clone();
        if shop.now.stock.is_none() {
            shop.now.stock = world.get::<Bag>(it).map(|bag| (bag.things.clone(), bag.purse.clone()));
        }
        let mut wishes = std::mem::take(&mut shop.wishes);
        let asks = pickup::answer(world, it);
        if asks.is_some() {
            wishes.push(Wish::Open(it));
        }
        for wish in wishes {
            let guest = shop.guest;
            match (wish, guest) {
                (Wish::Open(_), None) => {
                    let Some(who) = asks.or(inventory::player(world).map(|(who, _)| who)) else { continue };
                    let wares = world.get::<Bag>(it).map(|bag| bag.things.iter().position(|thing| !thing.is_empty()));
                    shop.chosen = wares.flatten().map(|place| At::Other(place as u32));
                    (shop.guest, shop.count, shop.said) = (Some(who), 1, shop.says.greets.clone());
                    if let Some(bag) = world.get_mut::<Bag>(who) {
                        bag.wishes.push(inventory::Wish::Shut);
                    }
                    moves::play(world, step, it, &["wave", "talk"], 0.15);
                    step.sound("open", ()).volume = 0.7;
                    tell(who, Deal::Opened, "", 0, 0);
                }
                (Wish::Shut, Some(who)) => {
                    shop.guest = None;
                    step.sound("close", ()).volume = 0.7;
                    tell(who, Deal::Shut, "", 0, 0);
                }
                (Wish::Choose(at), _) => (shop.chosen, shop.count) = (Some(at), 1),
                (Wish::Count(count), _) => shop.count = count.max(1),
                (Wish::Buy { place, count }, Some(who)) => {
                    let ware = world.get::<Bag>(it).and_then(|bag| bag.at(&At::Bag(place))).cloned();
                    let name = ware.map_or(String::new(), |ware| ware.item);
                    match trade(world, &shop, (it, who), &items, (true, place, count)) {
                        Ok((count, price)) => {
                            shop.said.clone_from(&shop.says.sold);
                            moves::play(world, step, it, &["yes", "talk"], 0.12);
                            step.sound("coins", ());
                            tell(who, Deal::Bought, &name, count, price);
                        }
                        Err(no) => {
                            shop.said = if no == No::Money { &shop.says.poor } else { &shop.says.full }.clone();
                            moves::play(world, step, it, &["no"], 0.12);
                            step.sound("refuse", ());
                            tell(who, Deal::Refused(no), &name, 0, 0);
                        }
                    }
                    shop.count = 1;
                }
                (Wish::Sell { place, count }, Some(who)) => {
                    let thing = world.get::<Bag>(who).and_then(|bag| bag.at(&At::Bag(place))).cloned();
                    let name = thing.map_or(String::new(), |thing| thing.item);
                    match trade(world, &shop, (it, who), &items, (false, place, count)) {
                        Ok((count, price)) => {
                            shop.said.clone_from(&shop.says.bought);
                            moves::play(world, step, it, &["yes", "talk"], 0.12);
                            step.sound("coins", ());
                            tell(who, Deal::Sold, &name, count, price);
                        }
                        Err(no) => {
                            shop.said = if no == No::Money { &shop.says.broke } else { &shop.says.unwanted }.clone();
                            moves::play(world, step, it, &["no"], 0.12);
                            step.sound("refuse", ());
                            tell(who, Deal::Refused(no), &name, 0, 0);
                        }
                    }
                    shop.count = 1;
                }
                _ => {}
            }
        }
        // When the last one is gone the page shows the next.
        if let (Some(at @ (At::Other(place) | At::Bag(place))), Some(who)) = (&shop.chosen, shop.guest) {
            let bag = world.get::<Bag>(if matches!(at, At::Other(_)) { it } else { who });
            let there = |place: &u32| bag.is_some_and(|bag| bag.at(&At::Bag(*place)).is_some());
            if !there(place) {
                let next = (*place..place + 60).find(there).or_else(|| (0..*place).rev().find(there));
                shop.chosen = next.map(|next| if matches!(at, At::Other(_)) { At::Other(next) } else { At::Bag(next) });
            }
        }
        // Whoever walks away has shut it too.
        if let Some(who) = shop.guest
            && !is_near(world, it, who)
        {
            shop.guest = None;
            tell(who, Deal::Shut, "", 0, 0);
        }
        if !waits {
            look(world, it, &mut shop);
            shop.now.alone = if shop.guest.is_some() { 0 } else { shop.now.alone.saturating_add(1) };
            if shop.again > 0.
                && f64::from(shop.now.alone) * step.seconds >= f64::from(shop.again)
                && let (Some((things, purse)), Some(bag)) = (&shop.now.stock, world.get_mut::<Bag>(it))
                && (bag.things != *things || bag.purse != *purse)
            {
                (bag.things, bag.purse) = (things.clone(), purse.clone());
            }
        }
        *world.get_mut::<Shop>(it).unwrap() = shop;
    }
    done
}

/// [`buy`] and [`sell`] between two entities.
fn trade(
    world: &mut World,
    shop: &Shop,
    (it, who): (Entity, Entity),
    items: &Items,
    (buys, place, count): (bool, u32, u32),
) -> Result<(u32, u32), No> {
    let mut his = world.get::<Bag>(it).ok_or(No::Nothing)?.clone();
    let mut own = world.get::<Bag>(who).ok_or(No::Nothing)?.clone();
    let deal = if buys { buy } else { sell };
    let done = deal(shop, &mut his, &mut own, items, place, count)?;
    *world.get_mut::<Bag>(it).unwrap() = his;
    *world.get_mut::<Bag>(who).unwrap() = own;
    Ok(done)
}

fn is_near(world: &World, it: Entity, who: Entity) -> bool {
    if !world.contains(it) || !world.contains(who) {
        return false;
    }
    let place = |one: Entity| match world.get::<Transform2>(one) {
        Some(own) => Vec3::new(own.position.x, own.position.y, 0.),
        None => world.global(one).origin,
    };
    let reach = world.get::<Usable>(it).map_or(3., |own| f64::from(own.reach) + 1.2);
    (place(it) - place(who)).length() < reach
}

/// A merchant with a figure turns to the guest, and back when they have gone.
fn look(world: &mut World, it: Entity, shop: &mut Shop) {
    if moves::figure(world, it).is_none() || !world.has::<Transform>(it) || !world.component(it, "path").is_none() {
        return;
    }
    let here = world.global(it).origin;
    let own = world.get::<Transform>(it).unwrap().rotation;
    let home = *shop.now.home.get_or_insert(own);
    let to = shop.guest.map(|who| world.global(who).origin - here).filter(|to| to.x.abs() + to.z.abs() > 0.1);
    let to = to.map_or(home, |to| {
        Quat::from_axis_angle(Vec3::UP, agentengine_game::math::real::atan2(-f64::from(to.x), -f64::from(to.z)))
    });
    if own.dot(to).abs() < 0.99999 {
        world.get_mut::<Transform>(it).unwrap().rotation = own.slerp(to, 0.12);
    }
}

// ---------------------------------------------------------------------------------------------------------- the page

/// The numbers of the slots of the guest begin here.
const OWN: u64 = 1000;

/// The page of the shop in which the player is. Call it in `ui`: `shop::ui(&self.world, ui, &mut wishes)`.
pub fn ui(world: &World, ui: &mut Ui, send: &mut Vec<Wish>) {
    let Some((it, shop)) = open(world) else { return };
    let (Some(his), Some((_, own))) = (world.get::<Bag>(it), inventory::player(world)) else { return };
    let items = inventory::items(world);
    let room = ui.size();
    let side = if room.x < 1150. || room.y < 640. { 52. } else { 64. };
    let page = Page { world, items: &items, it, shop, his, own, side };
    let label = world.get::<Usable>(it).map(|own| own.name.as_str()).filter(|name| !name.is_empty());
    let title = if his.title.is_empty() { label.unwrap_or("Shop") } else { &his.title };
    let mut is_open = true;
    ui.id("shop").max_width(1240).modal(title, &mut is_open, |ui| {
        let high = (room.y - 300.).clamp(170., 460.);
        ui.gap(22).row(|ui| {
            if room.x < 980. {
                ui.gap(12).column(|ui| page.both(ui, send, high));
                ui.gap(12).column(|ui| page.card(ui, send, high));
                return;
            }
            ui.gap(12).column(|ui| page.wares(ui, send, high));
            ui.gap(12).column(|ui| page.card(ui, send, high));
            ui.gap(12).column(|ui| page.things(ui, send, high));
        });
        page.hints(ui);
        if inventory::is_shut_by_use(ui) || ui.pressed("bag") {
            ui.close();
        }
    });
    if !is_open {
        send.push(Wish::Shut);
    }
}

struct Page<'a> {
    world: &'a World,
    items: &'a Items,
    it: Entity,
    shop: &'a Shop,
    his: &'a Bag,
    own: &'a Bag,
    /// How large a place is.
    side: f32,
}
impl Page<'_> {
    /// How wide so many places are.
    fn wide(&self, columns: usize) -> f32 {
        columns as f32 * (self.side + 10.) + 4.
    }
    fn price(&self, ui: &mut Ui, price: u32, size: f32, tone: Tone) {
        ui.gap(3).align(Align::Center).row(|ui| {
            let money = item(self.items, &self.shop.money);
            let side = f64::from(size) + 4.;
            ui.canvas(side, side, |canvas, size| inventory::icon(canvas, money, Rect2::new(Vec2::ZERO, size), 1.));
            ui.color(tone).strong().text_size(size).label(price.to_string());
        });
    }
    /// The purse of somebody.
    fn purse(&self, ui: &mut Ui, bag: &Bag) {
        self.price(ui, bag.count(&self.shop.money), 19., Tone::Plain);
    }

    /// One place with its price below.
    fn slot(&self, ui: &mut Ui, send: &mut Vec<Wish>, at: &At, thing: Option<&Thing>) {
        let (number, is_ware) = match at {
            At::Other(place) => (u64::from(*place), true),
            At::Bag(place) => (OWN + u64::from(*place), false),
            _ => return,
        };
        ui.id(format!("place-{number}")).width(self.side + 2.).gap(1).align(Align::Center).column(|ui| {
            let is_chosen = self.shop.chosen.as_ref() == Some(at);
            if is_chosen {
                ui.selected(true);
            }
            if self.shop.chosen.as_ref().map_or(number == 0, |_| is_chosen) {
                ui.autofocus();
            }
            let slot = inventory::slot(ui, self.items, number, thing, self.side);
            let trade = |place: u64| {
                let place = (place % OWN) as u32;
                if is_ware { Wish::Sell { place, count: 1 } } else { Wish::Buy { place, count: 1 } }
            };
            if let Some(from) = slot.dropped().filter(|from| (*from < OWN) != is_ware) {
                send.push(trade(from));
            }
            let Some(thing) = thing else {
                ui.space(20);
                return;
            };
            if (slot.clicked() || slot.focused() && ui.device() != Device::Mouse) && !is_chosen {
                send.push(Wish::Choose(at.clone()));
            }
            if slot.double_clicked() {
                let place = (number % OWN) as u32;
                send.push(if is_ware { Wish::Buy { place, count: 1 } } else { Wish::Sell { place, count: 1 } });
            }
            let price = if is_ware {
                self.shop.cost(self.items, &thing.item)
            } else {
                self.shop.offer(self.items, &thing.item)
            };
            if price == 0 && !is_ware {
                ui.height(20).caption("-");
            } else {
                let poor = is_ware && price > self.own.count(&self.shop.money);
                self.price(ui, price, 14., if poor { Tone::Bad } else { Tone::Plain });
            }
        });
    }
    fn grid(&self, ui: &mut Ui, send: &mut Vec<Wish>, bag: &Bag, (columns, high): (usize, f32), at: fn(u32) -> At) {
        // Empty places are there to put something in, but a merchant does not show all of his.
        let filled = bag.things.iter().rposition(|thing| !thing.is_empty()).map_or(0, |last| last + 1);
        let places = if at(0) == At::Bag(0) { bag.places as usize } else { filled.max(1) };
        let places = places.max(columns * 3).next_multiple_of(columns).min(places.max(bag.places as usize));
        ui.height(high).width(self.wide(columns)).scroll(|ui| {
            ui.gap(8).padding_xy(3, 3).grid(columns, |ui| {
                for place in 0..places as u32 {
                    self.slot(ui, send, &at(place), bag.at(&At::Bag(place)));
                }
            });
        });
    }

    /// The merchant, and what he says.
    fn merchant(&self, ui: &mut Ui, wide: f32) {
        ui.gap(12).height(84).align(Align::Center).row(|ui| {
            let name = self.world.name(self.it).filter(|_| moves::figure(self.world, self.it).is_some());
            if let Some(name) = name {
                let face = inventory::alive(ui, &format!("face:{name}"));
                ui.width(84).height(84).stack(|ui| {
                    ui.width(84).height(84).image(&Image::new(face.as_str(), 168, 168));
                    ui.canvas(84., 84., |canvas, size| {
                        let edge = Rect2::new(Vec2::splat(1.), size - Vec2::splat(2.));
                        canvas.draw_rect(edge, Color::new(0.05, 0.03, 0.02, 0.55), false, 2., true);
                    });
                });
            }
            ui.gap(4).width(if name.is_some() { wide - 104. } else { wide - 10. }).column(|ui| {
                ui.id("says").text_size(17).paragraph(&self.shop.said);
                if self.his.purse.contains_key(&self.shop.money) {
                    self.purse(ui, self.his);
                }
            });
        });
    }
    fn wares(&self, ui: &mut Ui, send: &mut Vec<Wish>, high: f32) {
        self.merchant(ui, self.wide(5));
        self.grid(ui, send, self.his, (5, high), At::Other);
    }
    /// In a small window one sees either his things or the own ones.
    fn both(&self, ui: &mut Ui, send: &mut Vec<Wish>, high: f32) {
        self.merchant(ui, self.wide(6));
        let is_own = matches!(self.shop.chosen, Some(At::Bag(_)));
        ui.width(self.wide(6)).gap(12).align(Align::Center).row(|ui| {
            let mut tab = usize::from(is_own);
            if ui.tabs("sides", &mut tab, &["Buy", "Sell"]) != usize::from(is_own) {
                send.push(Wish::Choose(if is_own { At::Other(0) } else { At::Bag(0) }));
            }
            ui.spacer();
            self.purse(ui, self.own);
        });
        let (bag, at): (_, fn(u32) -> At) = if is_own { (self.own, At::Bag) } else { (self.his, At::Other) };
        self.grid(ui, send, bag, (6, high - 50.), at);
    }
    /// The own bag, and what he would pay.
    fn things(&self, ui: &mut Ui, send: &mut Vec<Wish>, high: f32) {
        ui.width(self.wide(5)).height(84).gap(6).justify(agentengine_game::ui::Justify::End).column(|ui| {
            ui.width(Length::Grow(1.)).gap(12).align(Align::Center).row(|ui| {
                ui.strong().text_size(19).label("Your bag");
                ui.spacer();
                if self.own.most_weight > 0. {
                    let weight = self.own.weight(self.items);
                    ui.caption(format!("Weight {} / {}", weight.round(), self.own.most_weight.round()));
                }
                self.purse(ui, self.own);
            });
        });
        self.grid(ui, send, self.own, (5, high), At::Bag);
    }

    /// The thing that was chosen, and the button.
    fn card(&self, ui: &mut Ui, send: &mut Vec<Wish>, high: f32) {
        let wide = if self.side < 60. { 260. } else { 290. };
        ui.width(wide).height(high + 96.).gap(12).column(|ui| {
            let (thing, place, buys) = match &self.shop.chosen {
                Some(At::Other(place)) => (self.his.at(&At::Bag(*place)), *place, true),
                Some(At::Bag(place)) => (self.own.at(&At::Bag(*place)), *place, false),
                _ => (None, 0, true),
            };
            let Some(thing) = thing else {
                ui.color(Tone::Muted).paragraph("Choose something to see what it is.");
                return;
            };
            let one = Thing { count: 1, ..thing.clone() };
            let own = item(self.items, &thing.item);
            let rival = self.own.rival(self.items, &thing.item);
            if high > 330. {
                ui.canvas(wide, 148., |canvas, size| {
                    // A light behind it in the colour of its rank.
                    let shine = Color::hex(inventory::RANKS[own.rank.min(4) as usize].1).with_alpha(0.16);
                    canvas.draw_rect(Rect2::new(Vec2::ZERO, size), shine, true, -1., false);
                    let place = Rect2::new(size * 0.5 - Vec2::splat(66.), Vec2::splat(132.));
                    inventory::icon(canvas, own, place, 1.);
                });
                inventory::title_of(ui, self.items, &one);
                inventory::details(ui, self.items, &one, rival);
                ui.spacer();
            } else {
                ui.width(wide).height(Length::Grow(1.)).scroll(|ui| {
                    inventory::describe(ui, self.items, &one, rival);
                });
            }
            let each =
                if buys { self.shop.cost(self.items, &thing.item) } else { self.shop.offer(self.items, &thing.item) };
            if each == 0 && !buys {
                ui.color(Tone::Muted).paragraph("Nobody buys that here.");
                return;
            }
            let money = self.own.count(&self.shop.money);
            let most = if buys {
                let there = if self.shop.endless { 99 } else { thing.count };
                there.min(money.checked_div(each).unwrap_or(u32::MAX)).min(self.own.room(self.items, thing))
            } else {
                let paid = self.his.purse.get(&self.shop.money).map_or(u32::MAX, |money| money / each);
                thing.count.min(paid)
            };
            let mut count = self.shop.count.min(most.max(1));
            if most > 1 {
                ui.width(Length::Grow(1.)).id("count").stepper("How many", &mut count, 1..=most);
                if count != self.shop.count {
                    send.push(Wish::Count(count));
                }
            }
            ui.width(Length::Grow(1.)).align(Align::Center).row(|ui| {
                ui.label(if buys { "Price" } else { "You get" });
                ui.spacer();
                self.price(ui, each * count, 22., if buys && each > money { Tone::Bad } else { Tone::Plain });
            });
            ui.width(Length::Grow(1.)).height(46).disabled(most == 0);
            if ui.id("trade").primary().button(if buys { "Buy" } else { "Sell" }).clicked() {
                send.push(if buys { Wish::Buy { place, count } } else { Wish::Sell { place, count } });
            }
        });
    }
    fn hints(&self, ui: &mut Ui) {
        ui.id("keys").gap(22).row(|ui| {
            match ui.device() {
                Device::Mouse => {
                    ui.caption("Click: look at it");
                    ui.caption("Two clicks: buy or sell one");
                }
                _ => ui.prompt(Key::Enter, Pad::A, "Twice: buy or sell one"),
            }
            ui.prompt(Key::Escape, Pad::B, "Close");
        });
    }
}
