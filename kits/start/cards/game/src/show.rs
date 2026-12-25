//! What one sees and hears: cards that fly and turn, beings that land and change the side, what a card would do, and what
//! stands beside the island.
use super::duels::{Foe, TUNE};
use super::rules::{self, Card, FOE, HOME, Told, YOU, card};
use super::state::{Command, State};
use crate::kit::board::{self, Board, Cell, Piece};
use crate::kit::cards::{self, Event};
use crate::kit::icons;
use crate::kit::menus::Page;
use crate::kit::prompts::Prompts;
use crate::kit::queue::Moment;
use agentengine_game::prelude::*;
use agentengine_game::ui::Align;
use std::collections::BTreeMap;

/// A being on the island, with its parts that change.
#[derive(Clone, Reflect, Component)]
#[component(name = "holm_token")]
pub struct Token {
    pub side: usize,
    pub base: Entity,
    pub figure: Entity,
    pub number: Entity,
}

pub fn types(types: &mut Types) {
    types.add::<Token>();
}

/// Of you and of the foe.
const COLORS: [u32; 2] = [0x3d8bf0ff, 0xe8484aff];
/// The cells that they hold: a blue that water does not have.
const LANDS: [u32; 2] = [0x3a5cffff, 0xe8484aff];
const INK: u32 = 0x2b2630ff;
const PAPER: u32 = 0xfff3dcff;
const GOLD: u32 = 0xffcf5aff;
pub static THEME: Tuning<Theme> = Tuning::new("assets/ui/wood.toml", include_str!("../assets/ui/wood.toml"));
const HINTS: Prompts = Prompts::new(30.);
/// Where the numbers beside the island are.
const SCORE: f32 = 5.45;
/// How large a being is, compared to its picture.
const SMALL: f32 = 0.6;

fn ink(color: u32) -> Color {
    Color::hex(color)
}
fn name_of(at: Cell) -> String {
    format!("being-{}-{}", at[0], at[1])
}

/// The face of a card.
fn face(name: &str) -> cards::Card {
    let card = card(name);
    cards::Card {
        name: card.name.clone(),
        text: card.text(),
        kind: if card.strength.is_some() { "Being" } else { "Spell" }.into(),
        cost: Some(card.cost as i32),
        strikes: card.strength,
        picture: card.image.clone(),
        frame: card.frame.clone(),
        tint: card.tint,
        picture_size: card.high,
        ground: card.ground,
        body: card.body.clone(),
        gem: card.gem.clone(),
        ..cards::Card::default()
    }
}

/// The picture of a card as a sprite, which moves if its sheet has a clip.
fn figure(world: &mut World, who: Entity, name: &str, side: usize) {
    let card = card(name);
    // Its layer and its size stay.
    let mut sprite = world.get::<Sprite>(who).cloned().unwrap_or_default();
    (sprite.image, sprite.tint, sprite.flip_x, sprite.visible) = (card.image.clone(), card.tint, side == FOE, true);
    // A sheet of a being says where its feet are. A single picture stands on its lower edge.
    (sprite.frame, sprite.pivot) = (0.into(), None);
    if !card.frame.is_empty() {
        (sprite.frame, sprite.pivot) = (card.frame.as_str().into(), Some(Vec2::new(0.5, 0.07)));
    }
    let clip = match name {
        HOME => ["flag-blue", "flag-red"][side],
        _ if card.frame.is_empty() => "idle",
        _ => "",
    };
    if clip.is_empty() {
        world.remove::<SpriteAnimation>(who);
    } else {
        world.insert(who, SpriteAnimation::new(clip));
    }
    world.insert(who, sprite);
}

impl State {
    /// The table for this duel.
    pub fn lay(&mut self, foe: &Foe) {
        let world = &mut self.world;
        let rows = rules::rows(&self.duel.isle);
        let (high, wide) = (rows.lines().count() as f32, rows.lines().map(str::len).max().unwrap_or(0) as f32);
        let cell = 0.95;
        let size = Vec2::new((wide - 0.5) * cell, (1.5 * (high - 1.) + 2.) * 0.577 * cell);
        let board = world.spawn("board");
        world.insert(board, Transform2::at(Vec2::new(-0.3, 0.98) - size * 0.5));
        world.insert(board, Board { rows, cell, layer: 1, ..Board::default() });
        board::settle(world);
        let beings: Vec<_> = self.duel.isle.beings().map(|(at, being)| (at, being.clone())).collect();
        for (at, being) in beings {
            self.land(at, &being);
        }
        // No card has a face before it is drawn.
        for (side, deck) in [(YOU, "deck"), (FOE, "foe-deck")] {
            let pile = self.pile(deck);
            for _ in 0..self.duel.sides[side].deck.len() {
                let back = ["back-gold", "back-violet"][side].into();
                let card = cards::make(&mut self.world, cards::Card { back, ..cards::Card::default() }, Vec2::ZERO);
                cards::give(&mut self.world, card, pile);
            }
        }
        self.world.each::<&mut cards::Card>(|_, card| card.way.wait = 0);
        cards::settle(&mut self.world);
        let face = self.pile("face");
        figure(&mut self.world, face, &foe.face, FOE);
        self.world.get_mut::<Sprite>(face).into_iter().for_each(|sprite| sprite.pivot = Some(Vec2::splat(0.5)));
        let playing = !self.menus.playing.is_empty();
        for (entity, text) in [("face-name", &foe.name), ("bubble-text", &String::new())] {
            let entity = self.pile(entity);
            if let Some(shown) = self.world.get_mut::<Text2>(entity) {
                (shown.text, shown.visible) = (text.clone(), playing);
            }
        }
        // Behind the title there is nobody, and the table makes room for the menu.
        let away: &[(&str, f32)] = if playing {
            &[]
        } else {
            &[
                ("camera", -2.7),
                ("candle", 11.4),
                ("glow", 11.4),
                ("flame", 11.4),
                ("die", -9.),
                ("gem", -9.),
                ("foe-deck", 9.),
                ("foe-hand", 99.),
                ("deck", -9.),
                ("stage", 9.4),
            ]
        };
        for (name, x) in away {
            let one = self.pile(name);
            self.world.get_mut::<Transform2>(one).into_iter().for_each(|one| one.position.x += x);
        }
        for one in ["face", "face-disc"] {
            let one = self.pile(one);
            self.world.get_mut::<Sprite>(one).into_iter().for_each(|sprite| sprite.visible = playing);
            self.world.get_mut::<Shape2>(one).into_iter().for_each(|shape| shape.visible = playing);
        }
    }

    /// A being hops onto its cell.
    fn land(&mut self, at: Cell, being: &rules::Being) {
        let world = &mut self.world;
        let who = world.spawn(&name_of(at));
        let from = board::middle(world, at) + Vec2::new(0., -0.16);
        let way = board::Way { cells: vec![at], from, placed: true, ..board::Way::default() };
        let piece =
            Piece { cell: Some(at), spot: Vec2::new(0., -0.16), hop: 0.7, seconds: 0.3, way, ..Piece::default() };
        world.with(who, piece).with(who, Transform2::at(from));
        // Whoever stands lower is in front.
        let order = (40 - at[1]) as f32 * 10.;
        let mut part = |name: &str, parent: Entity, place: Vec2| {
            let one = world.spawn(name);
            let _ = world.attach(one, Some(parent));
            world.insert(one, Transform2::at(place));
            one
        };
        let shadow = part("shadow", who, Vec2::new(0.02, -0.03));
        let body = part("body", who, Vec2::ZERO);
        let base = part("base", body, Vec2::ZERO);
        let figure_ = part("figure", body, Vec2::new(-0.03, 0.02));
        let badge = part("badge", body, Vec2::new(0.3, -0.03));
        let number = part("number", body, Vec2::new(0.3, -0.03));
        let picture = |frame: &str, tint: Color, order: f32, stretch: Vec2| {
            let mut sprite = Sprite::new("sprites/board/pieces.webp");
            (sprite.frame, sprite.tint, sprite.layer) = (frame.into(), tint, 3);
            (sprite.order, sprite.stretch) = (order, stretch);
            sprite
        };
        world.insert(shadow, picture("shadow", Color::hex(0xffffffcc), order, Vec2::new(1.06, 1.)));
        world.insert(base, picture("chip-lying", ink(COLORS[being.side]), order + 1., Vec2::new(1.1, 0.96)));
        figure(world, figure_, &being.card, being.side);
        if let Some(sprite) = world.get_mut::<Sprite>(figure_) {
            (sprite.layer, sprite.order, sprite.stretch) = (3, order + 2., Vec2::splat(SMALL));
        }
        let disc = agentengine_game::sprite::Shape2 {
            form: agentengine_game::sprite::Form::Circle { radius: 0.172 },
            fill: ink(INK),
            edge: ink(PAPER),
            edge_width: 0.022,
            layer: 3,
            order: order + 3.,
            ..Default::default()
        };
        world.insert(badge, disc);
        let mut text = Text2::new(being.strength.to_string(), 0.28).layer(3);
        text.order = order + 4.;
        world.insert(number, text);
        world.insert(who, Token { side: being.side, base, figure: figure_, number });
    }

    /// What there is to see, with its time.
    pub fn tell(&mut self, told: Vec<Told>) {
        let seconds = &TUNE.get().seconds;
        for one in told {
            let time = match &one {
                Told::Round(_) if !self.menus.playing.is_empty() => seconds.round,
                Told::Plays { side: FOE, card, .. } if self.known.contains(card) => seconds.foe_known,
                Told::Plays { side: FOE, card, .. } => {
                    self.known.push(card.clone());
                    seconds.foe_card
                }
                Told::Plays { .. } => seconds.card,
                Told::Lands { .. } => seconds.lands,
                Told::Takes { .. } => seconds.takes,
                Told::Leaves(_) | Told::Becomes { .. } => seconds.land,
                Told::Strength { .. } => seconds.strength,
                Told::Draws { .. } => seconds.draws,
                Told::Counts { .. } => seconds.counts,
                Told::Over => 2.2,
                Told::Round(_) | Told::Turn(_) => 0.12,
            };
            self.queue.push(one, time);
        }
    }

    pub fn show(&mut self, step: &mut Step<Command>, told: &Told, at: Moment) {
        if let Told::Plays { side, index, card, at: cell } = told {
            return self.show_card(step, (*side, *index, card, *cell), at);
        }
        if !at.begins {
            return;
        }
        let middle = |state: &Self, at: Cell| board::middle(&state.world, at);
        let quiet = if self.menus.playing.is_empty() { 0. } else { 1. };
        match told {
            Told::Draws { side, card } => {
                let [deck, hand] = [["deck", "hand"], ["foe-deck", "foe-hand"]][*side].map(|name| self.pile(name));
                if let Some(entity) = cards::draw(&mut self.world, deck, hand)
                    && let Some(own) = self.world.get_mut::<cards::Card>(entity)
                {
                    *own = cards::Card { way: own.way.clone(), back: own.back.clone(), ..face(card) };
                }
            }
            Told::Lands { at, being } => self.land(*at, being),
            Told::Strength { at, now } => {
                let Some(token) = self.world.find(&name_of(*at)).and_then(|who| self.world.get::<Token>(who)).cloned()
                else {
                    return;
                };
                let text = self.world.get_mut::<Text2>(token.number);
                let before = text.as_ref().map_or(0, |text| text.text.parse().unwrap_or(0));
                text.into_iter().for_each(|text| text.text = now.to_string());
                let up = *now >= before;
                let effect = if up { "healing" } else { "sparks" };
                let place = middle(self, *at);
                self.shine(step, effect, place, 0.45);
                step.sound(if up { "count" } else { "hurt" }, ()).volume = 0.45 * quiet;
            }
            Told::Takes { at, side } => {
                let Some(who) = self.world.find(&name_of(*at)) else { return };
                let Some(token) = self.world.get::<Token>(who).cloned() else { return };
                self.world.get_mut::<Token>(who).into_iter().for_each(|token| token.side = *side);
                board::go(&mut self.world, who, &[*at]);
                self.world.get_mut::<Sprite>(token.base).into_iter().for_each(|base| base.tint = ink(COLORS[*side]));
                self.world.get_mut::<Sprite>(token.figure).into_iter().for_each(|one| one.flip_x = *side == FOE);
                let sound = step.sound(if *side == YOU { "star-1" } else { "tab" }, ());
                (sound.volume, sound.pitch) = (0.6 * quiet, 1. + (at[0] + at[1]) as f32 % 4. * 0.06);
                if quiet > 0. {
                    let says = self.foe().says;
                    self.speech = (if *side == FOE { says.takes } else { says.loses }, 2.6);
                }
            }
            Told::Leaves(at) => {
                if let Some(who) = self.world.find(&name_of(*at)) {
                    self.world.despawn(who);
                }
                let place = middle(self, *at);
                step.effect(&mut self.world, "dust", place);
                step.sound("splash", ()).volume = 0.5 * quiet;
            }
            Told::Becomes { at, land } => {
                board::change(&mut self.world, *at, land.chars().next().unwrap_or('g'));
                let place = middle(self, *at);
                step.effect(&mut self.world, if land == "w" { "splash" } else { "dust" }, place);
                step.sound(if land == "w" { "splash" } else { "step-grass" }, ()).volume = 0.7 * quiet;
            }
            Told::Round(_) => step.sound("page", ()).volume = 0.5 * quiet,
            Told::Turn(YOU) => step.sound("notice", ()).volume = 0.35 * quiet,
            Told::Counts { at, side } => {
                self.counted[*side] += 1;
                if let Some(who) = self.world.find(&name_of(*at)) {
                    board::go(&mut self.world, who, &[*at]);
                }
                let sound = step.sound("count", ());
                (sound.volume, sound.pitch) = (0.5 * quiet, 0.9 + self.counted[*side] as f32 * 0.035);
            }
            Told::Over if quiet > 0. => {
                let (won, says) = (self.duel.winner() == YOU, self.foe().says);
                self.speech = (if won { says.lost } else { says.won }, if won { 2.2 } else { 9. });
                if won {
                    step.sound("win", ());
                    step.effect(&mut self.world, "holm-paper", Vec2::new(0., 5.));
                }
            }
            Told::Turn(_) | Told::Over | Told::Plays { .. } => {}
        }
    }

    /// The card of the foe is laid open beside the island first. Then it flies to its cell, as those of the player do.
    fn show_card(&mut self, step: &mut Step<Command>, card: (usize, usize, &str, Option<Cell>), at: Moment) {
        let (side, index, name, cell) = card;
        let place = cell.map_or(Vec2::new(0., 0.8), |cell| board::middle(&self.world, cell));
        let [stage, goes] = ["stage", "goes"].map(|name| self.pile(name));
        self.world.get_mut::<Transform2>(goes).into_iter().for_each(|goes| goes.position = place);
        if at.begins {
            let hand = self.pile(["hand", "foe-hand"][side]);
            let Some(entity) = cards::cards(&self.world, hand).get(index).copied() else { return };
            if side == FOE
                && let Some(own) = self.world.get_mut::<cards::Card>(entity)
            {
                *own = cards::Card { way: own.way.clone(), back: own.back.clone(), ..face(name) };
            }
            cards::give(&mut self.world, entity, if side == FOE { stage } else { goes });
        }
        if at.share > 0.8
            && let Some(entity) = cards::cards(&self.world, stage).first().copied()
        {
            cards::give(&mut self.world, entity, goes);
        }
        if at.ends {
            for entity in cards::cards(&self.world, stage).into_iter().chain(cards::cards(&self.world, goes)) {
                cards::take(&mut self.world, entity);
                self.world.despawn(entity);
            }
            if rules::card(name).strength.is_none() {
                self.shine(step, "magic", place, 1.);
                step.sound("power", ()).volume = if self.menus.playing.is_empty() { 0. } else { 0.5 };
            }
        }
    }

    /// An effect for a moment, also one that would go on by itself.
    fn shine(&mut self, step: &mut Step<Command>, effect: &str, at: Vec2, scale: f32) {
        let effect = step.effect(&mut self.world, effect, at);
        if let Some(one) = self.world.get_mut::<Emitter>(effect) {
            (one.scale, one.until) = (scale, Some(step.tick.0 + 20));
        }
    }

    /// Three cards to choose from.
    pub fn offer(&mut self, step: &mut Step<Command>, gifts: Vec<String>) {
        let pile = self.pile("gifts");
        for (number, name) in gifts.iter().enumerate() {
            let card = cards::Card { back: "back-gold".into(), ..face(name) };
            let card = cards::make(&mut self.world, card, Vec2::new(0., 6. + number as f32));
            self.world.get_mut::<cards::Card>(card).into_iter().for_each(|card| card.way.turned = 0.);
            cards::give(&mut self.world, card, pile);
        }
        self.gifts = gifts;
        step.sound("page", ());
    }
    pub fn put_gifts_away(&mut self, step: &mut Step<Command>) {
        let [gifts, deck, away] = ["gifts", "deck", "foe-deck"].map(|name| self.pile(name));
        for (number, card) in cards::cards(&self.world, gifts).into_iter().enumerate() {
            let own = self.focus == Some(number);
            if let Some(card) = self.world.get_mut::<cards::Card>(card).filter(|_| !own) {
                card.back = "back-violet".into();
            }
            cards::give(&mut self.world, card, if own { deck } else { away });
        }
        self.gifts.clear();
        self.focus = None;
        step.sound("confirm", ());
    }

    /// What is seen of the choice of the player, and one tick of all pictures.
    pub fn move_all(&mut self, step: &mut Step<Command>) {
        let (turn, gifts) = (self.is_turn(), !self.gifts.is_empty());
        let [hand, offered] = ["hand", "gifts"].map(|name| self.pile(name));
        let hands = cards::cards(&self.world, hand);
        let shown = if gifts { cards::cards(&self.world, offered) } else { hands.clone() };
        let over = self
            .focus
            .filter(|index| !self.held || self.is_for_all(*index))
            .and_then(|index| shown.get(index))
            .copied();
        // While it is carried within the hand it follows the pointer. Over the island one sees the being itself.
        let free = |index: &usize| self.aim.is_none() || self.is_for_all(*index);
        let carried = self.focus.filter(|index| self.held && !self.keys && free(index));
        let carried =
            carried.and_then(|index| hands.get(index)).copied().filter(|_| self.pointer.distance_to(self.taken) > 0.2);
        let pointer = self.pointer;
        self.world.each::<&mut cards::Hold>(|_, hold| (hold.over, hold.held, hold.pointer) = (over, carried, pointer));
        for (index, entity) in hands.iter().enumerate() {
            let glow = match () {
                () if self.held && self.focus == Some(index) => GOLD,
                () if turn && self.duel.can(index, None) => 0x9dff8ae0,
                () => 0xffffff00,
            };
            self.world.get_mut::<cards::Card>(*entity).into_iter().for_each(|card| card.glow = ink(glow));
        }
        let held = self.focus.filter(|index| self.held && turn && !self.is_for_all(*index));
        let own = held.and_then(|index| self.duel.sides[YOU].hand.get(index)).map(|name| (name.clone(), card(name)));
        let cells = own.as_ref().map_or(Vec::new(), |(_, card)| self.duel.isle.cells(card, YOU));
        board::mark(&mut self.world, "can", "ring", ink(0xfff6d8d0), cells);
        board::mark(&mut self.world, "aim", "mark", ink(0xffe27aa0), self.aim.filter(|_| own.is_some()));
        // Whose land it is, twice over each other, so that no meadow shines through.
        for (side, name) in [(YOU, "yours"), (FOE, "theirs"), (YOU, "yours-too"), (FOE, "theirs-too")] {
            let own = self.world.all::<Token>().filter(|(_, token)| token.side == side);
            let own: Vec<_> = own.filter_map(|(who, _)| self.world.get::<Piece>(who)?.cell).collect();
            board::mark(&mut self.world, name, "mark", ink(LANDS[side]), own);
        }
        self.show_look();
        // Where the foe goes, while its card can be read.
        let goes = match self.queue.now() {
            Some(Told::Plays { side: FOE, at, .. }) if !self.menus.playing.is_empty() => *at,
            _ => None,
        };
        board::mark(&mut self.world, "goes", "ring", ink(COLORS[FOE]), goes);
        self.show_ghost(own.filter(|(_, card)| card.strength.is_some()));
        let dim = self.pile("dim");
        self.world
            .get_mut::<Shape2>(dim)
            .into_iter()
            .for_each(|shape| shape.visible = gifts || self.gift.is_some() && self.menus.page == Page::Game);
        // Whose turn it is.
        let (disc, edge) = (self.pile("face-disc"), if self.duel.turn == FOE { GOLD } else { INK });
        self.world.get_mut::<Shape2>(disc).into_iter().for_each(|disc| disc.edge = ink(edge));
        let speaks = self.speech.1 > 0. && !self.speech.0.is_empty() && !gifts;
        let [bubble, text] = ["bubble", "bubble-text"].map(|name| self.pile(name));
        self.world.get_mut::<Shape2>(bubble).into_iter().for_each(|shape| shape.visible = speaks);
        if let Some(shown) = self.world.get_mut::<Text2>(text) {
            (shown.text, shown.visible) = (self.speech.0.clone(), speaks);
        }

        let quiet = if self.menus.playing.is_empty() { 0. } else { 1. };
        for event in cards::step(&mut self.world, step) {
            let sound = step.sound(if matches!(event, Event::Slides(_)) { "cards/slide" } else { "cards/place" }, ());
            sound.volume = 0.35 * quiet;
        }
        for event in board::step(&mut self.world, step) {
            if let board::Event::Landed { cell, .. } = event {
                step.sound("board/chips", ()).volume = 0.5 * quiet;
                let strong = self.duel.isle.being(cell).map_or(0, |being| being.strength);
                if quiet > 0. && !self.duel.over {
                    step.shake(&mut self.world, 0.08 + 0.035 * strong as f32, ());
                }
            }
        }
        if quiet > 0. {
            step.music("puzzle");
            step.heat((self.duel.round as f32 / self.duel.rounds.max(1) as f32).min(1.));
        }
    }
    /// The card of a being on the island that the pointer is over.
    fn show_look(&mut self) {
        let free = !self.queue.is_busy() && !self.duel.over && !self.menus.playing.is_empty();
        let being = self.look.filter(|_| free && !self.held).and_then(|at| self.duel.isle.being(at));
        let wanted = being.filter(|being| being.card != HOME).map(|being| face(&being.card));
        let pile = self.pile("look");
        let shown = cards::cards(&self.world, pile).first().copied();
        let name = shown.and_then(|card| self.world.get::<cards::Card>(card)).map(|card| card.name.clone());
        if name == wanted.as_ref().map(|card| card.name.clone()) {
            return;
        }
        if let Some(card) = shown {
            cards::take(&mut self.world, card);
            self.world.despawn(card);
        }
        if let Some(card) = wanted {
            let place = self.world.get::<Transform2>(pile).map_or(Vec2::ZERO, |pile| pile.position);
            let card = cards::make(&mut self.world, card, place);
            cards::give(&mut self.world, card, pile);
        }
    }
    /// The being where it would land, before the player lets go.
    fn show_ghost(&mut self, held: Option<(String, &Card)>) {
        let ghost = self.pile("ghost");
        let Some((name, _)) = held.filter(|_| self.aim.is_some() || self.pointer.y > -2.2) else {
            self.world.get_mut::<Sprite>(ghost).into_iter().for_each(|sprite| sprite.visible = false);
            return;
        };
        figure(&mut self.world, ghost, &name, YOU);
        let free = self.aim.is_some();
        let place = self
            .aim
            .map_or(self.pointer + Vec2::new(0., -0.3), |at| board::middle(&self.world, at) + Vec2::new(-0.03, -0.1));
        if let Some(sprite) = self.world.get_mut::<Sprite>(ghost) {
            (sprite.layer, sprite.stretch) = (35, Vec2::splat(if free { SMALL * 1.1 } else { SMALL }));
            sprite.tint.a = if free { 0.9 } else { 0.45 };
        }
        self.world.get_mut::<Transform2>(ghost).into_iter().for_each(|ghost| ghost.position = place);
    }

    /// What the held card would do where it is aimed at.
    pub fn preview(&self) -> Vec<Told> {
        let mut told = Vec::new();
        if let (true, Some(index), Some(at)) = (self.held && self.is_turn(), self.focus, self.aim) {
            self.duel.clone().play(index, at, &mut told);
        }
        told
    }

    pub fn draw_table(&self, frame: &mut Frame) {
        if !self.gifts.is_empty() {
            let mut paint = frame.over();
            return paint.text(
                "The island is yours. Take a card for your deck.",
                Vec2::new(0., 2.75),
                0.46,
                ink(PAPER),
            );
        }
        let world = &self.world;
        // The numbers over the cells that a card would change, and both sums with it.
        let seen: BTreeMap<Cell, usize> = world
            .all::<Token>()
            .filter_map(|(who, token)| Some((world.get::<Piece>(who)?.cell?, token.side)))
            .collect();
        let mut will = seen.clone();
        for told in self.preview() {
            let (at, text, color) = match told {
                Told::Lands { at, being } => {
                    will.insert(at, being.side);
                    (at, being.strength.to_string(), GOLD)
                }
                Told::Strength { at, now } => (at, format!("\u{2192} {now}"), GOLD),
                Told::Takes { at, side } => {
                    will.insert(at, side);
                    (at, "Yours".into(), 0x9fd0ffff)
                }
                Told::Leaves(at) => {
                    will.remove(&at);
                    (at, "Gone".into(), 0xffb0a0ff)
                }
                _ => continue,
            };
            let mut paint = frame.over();
            let place = board::middle(world, at) + Vec2::new(0., 0.52);
            let wide = 0.2 + text.chars().count() as f32 * 0.125;
            paint.rounded(place, Vec2::new(wide.max(0.36), 0.32), 0.16, ink(0x2b2630f0));
            paint.text(&text, place, 0.24, ink(color));
        }
        // Who holds how many cells.
        let foe = self.foe();
        let count = |seen: &BTreeMap<Cell, usize>, side| seen.values().filter(|one| **one == side).count();
        let ended = self.duel.over && !matches!(self.queue.now(), Some(Told::Counts { .. }));
        for (side, y) in [(FOE, 1.72), (YOU, 0.1)] {
            let (now, then) = (count(&seen, side), count(&will, side));
            // At the end they are counted once more.
            let (now, then) =
                if self.duel.over { (self.counted[side] as usize, self.counted[side] as usize) } else { (now, then) };
            let at = Vec2::new(SCORE, y);
            let won = ended && self.duel.winner() == side;
            let mut paint = frame.over();
            paint.circle(at + Vec2::new(0.03, -0.07), 0.62, ink(0x00000050));
            paint.circle(at, if won { 0.7 } else { 0.62 }, ink(if won { GOLD } else { INK }));
            paint.circle(at, 0.55, ink(COLORS[side]));
            paint.text(&now.to_string(), at + Vec2::new(0., -0.02), 0.62, Color::WHITE);
            let (name, up) = if side == FOE { (&*foe.name, 0.86) } else { ("You", -0.86) };
            paint.text(name, at + Vec2::new(0., up), 0.27, ink(PAPER));
            if now != then {
                let more = then as i32 - now as i32;
                let text = if more > 0 { format!("+{more}") } else { format!("\u{2212}{}", -more) };
                paint.rounded(at + Vec2::new(0.42, 0.46), Vec2::new(0.6, 0.36), 0.19, ink(INK));
                paint.text(&text, at + Vec2::new(0.42, 0.46), 0.28, ink(GOLD));
            }
        }
        if self.is_evening() {
            let text = format!("Foe {}, {} points", self.evening.wins + 1, self.evening.points);
            frame.over().text(&text, Vec2::new(SCORE, -1.12), 0.24, ink(GOLD));
        }
        // The rounds, with the tide.
        let rounds = self.duel.rounds;
        for round in 1..=rounds {
            let at = Vec2::new(SCORE + (round as f32 - (rounds as f32 + 1.) * 0.5) * 0.205, 0.91);
            let color = if round < self.duel.round {
                0xc99a5cff
            } else if round == self.duel.round {
                GOLD
            } else {
                0x4a3226ff
            };
            let mut paint = frame.over();
            paint.circle(at, if round == self.duel.round { 0.13 } else { 0.10 }, ink(INK));
            paint.circle(at, if round == self.duel.round { 0.10 } else { 0.07 }, ink(color));
            if self.duel.tide == Some(round) {
                icon(frame, "drop", at + Vec2::new(0., -0.25), 0.27, 0x8fd0ffff);
            }
        }
        // Energy: full ones can be spent, and those that the held card takes are bright.
        let (own, power) = (&self.duel.sides[YOU], self.duel.power(YOU));
        let costs = self.focus.filter(|_| self.gifts.is_empty()).and_then(|index| own.hand.get(index));
        let costs = costs.map_or(0, |name| card(name).cost);
        for number in 0..power {
            let at = Vec2::new(-5.75 + number as f32 * 0.42, -2.12);
            let left = own.energy.saturating_sub(costs.min(own.energy));
            let color = if number < left {
                0x5cb0ffff
            } else if number < own.energy {
                GOLD
            } else {
                0x4a3a34ff
            };
            let mut paint = frame.over();
            paint.circle(at, 0.215, ink(INK));
            paint.circle(at, 0.175, ink(color));
            icon(frame, "bolt", at, 0.27, if number < own.energy { 0xffffffff } else { 0x7a665cff });
        }
        // What is left of the deck.
        let left = world.get::<Transform2>(self.pile("deck")).map_or(Vec2::ZERO, |deck| deck.position);
        if !own.deck.is_empty() {
            frame.over().text(&own.deck.len().to_string(), left + Vec2::new(0., -0.52), 0.26, ink(PAPER));
        }
        // The round, for a moment.
        if let Some(Told::Round(round)) = self.queue.now() {
            let share = self.queue.share_at(frame.weight) as f32;
            let alpha = (share * 6.).min((1. - share) * 5.).clamp(0., 1.);
            let last = *round == rounds;
            let mut paint = frame.over();
            let ground = Color { a: 0.82 * alpha, ..ink(INK) };
            let text = match () {
                () if last => "The last round".into(),
                () if self.duel.tide == Some(*round) => format!("Round {round}. Then comes the tide"),
                () => format!("Round {round} of {rounds}"),
            };
            paint.rounded(Vec2::new(0., 0.8), Vec2::new(0.8 + text.chars().count() as f32 * 0.31, 1.15), 0.3, ground);
            paint.text(&text, Vec2::new(0., 0.8), 0.62, Color { a: alpha, ..ink(PAPER) });
        }
    }

    pub fn pages(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.set_theme(THEME.get().clone());
        if self.menus.page == Page::Title && self.menus.asks.is_none() {
            let sign = ui.anchor(Anchor::TopRight).offset(16., 12.).id("ease").gap(8).align(Align::Center);
            sign.background(ink(0xfff3dcf4)).radius(12.).padding_xy(14, 8).row(|ui| {
                ui.label(&self.ease().about);
                for (number, ease) in TUNE.get().ease.iter().enumerate() {
                    if ui.selected(number == self.ease).button(&ease.name).clicked() {
                        send.push(Command::Ease(number));
                    }
                }
            });
        }
        if !self.menus.is_open() && !self.duel.over {
            self.signs(ui, send);
        }
        self.menus.ui(ui, send, Command::Menu);
    }
    /// What a land does, if it does anything.
    fn tells_of(&self, land: char) -> Option<String> {
        Some(match (land, self.duel.tide) {
            ('h', _) => "Hills: whoever comes here is 1 stronger.".into(),
            ('s', _) => "Snow: whoever comes here is 1 weaker.".into(),
            ('w', _) => "Water: only for those who swim.".into(),
            ('d', Some(tide)) if tide >= self.duel.round => format!("Sand: it sinks after round {tide}."),
            _ => return None,
        })
    }
    /// The button, and what to do now.
    fn signs(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let own = &self.duel.sides[YOU];
        let stuck = !(0..own.hand.len()).any(|index| self.duel.can(index, None));
        // With keys there are two of them to be seen.
        let wide = if self.held && self.keys { 330. } else { 268. };
        ui.anchor(Anchor::BottomRight).offset(26., 26.).id("turn").width(wide).gap(10).align(Align::End).column(|ui| {
            // Of a card that costs more than there is.
            let dear = self.focus.filter(|index| self.is_turn() && !self.duel.can(*index, None));
            let dear =
                dear.and_then(|index| own.hand.get(index)).map(|name| card(name)).filter(|card| card.cost > own.energy);
            let land = self.look.and_then(|at| self.duel.isle.spot(at)).filter(|spot| spot.being.is_none());
            let land = land.and_then(|spot| self.tells_of(spot.land)).filter(|_| self.is_turn() && !self.held);
            if self.duel.round <= 2 || self.held || dear.is_some() || land.is_some() {
                let tells = match () {
                    () if let Some(land) = land => land,
                    () if let Some(card) = dear => {
                        format!("{} costs {}, and you have {}.", card.name, card.cost, own.energy)
                    }
                    () if self.held && self.keys && self.focus.is_some_and(|index| self.is_for_all(index)) => {
                        "It needs no cell.".into()
                    }
                    () if self.held && self.keys => "Choose a bright cell for it.".into(),
                    () if self.held && self.focus.is_some_and(|index| self.is_for_all(index)) => {
                        "Let it go over the island.".into()
                    }
                    () if self.held => "Let it go on a bright cell.".into(),
                    () if self.duel.turn == FOE => self.foe().tells,
                    () if self.keys && !stuck => {
                        "Up takes the card. It goes beside your own, and takes weaker foes.".into()
                    }
                    () if stuck => "Nothing left to play. End your turn.".into(),
                    () => "Drag a card to the island. It goes beside your own, and takes weaker foes.".into(),
                };
                ui.id("tells").width(wide).background(ink(0xfff3dcf0)).radius(12.).padding_xy(14, 10).column(|ui| {
                    ui.paragraph(tells);
                });
            }
            ui.gap(8).align(Align::Center).row(|ui| {
                if self.held && self.keys {
                    HINTS.show(ui, "choose");
                    ui.on_picture().color(Color::WHITE).label("Play it");
                }
                HINTS.show(
                    ui,
                    match self.held {
                        true if self.keys && ui.grip().device == agentengine_game::Device::Keyboard => "x",
                        true => "drop",
                        false => "end",
                    },
                );
                if stuck && self.is_turn() {
                    ui.primary();
                }
                let (name, does) = if self.held { ("Put it back", Command::Drop) } else { ("End turn", Command::End) };
                if ui.id("end").min_width(150.).enabled(self.is_turn()).no_focus().button(name).clicked() {
                    send.push(does);
                }
            });
        });
    }
}

fn icon(frame: &mut Frame, name: &str, at: Vec2, size: f32, color: u32) {
    let flat = frame.over().flat;
    let side = Vec2::splat(size) * flat.scale;
    icons::draw(&mut frame.canvas, name, Rect2::new(flat.to_canvas(at) - side * 0.5, side), ink(color));
}
