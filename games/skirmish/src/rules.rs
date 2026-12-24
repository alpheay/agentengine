//! The rules, without pictures, time or input. An act changes a [`Battle`] at once and tells in events what
//! happened, so that the board can show it one after the other.
use crate::data::{Army, Card, Data, Ground, Target};
use agentengine_game::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Reflect)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}
impl Cell {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub fn far(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
    fn plus(self, by: Self) -> Self {
        Self::new(self.x + by.x, self.y + by.y)
    }
    /// As on a chess board: the lower left one is `a1`.
    pub fn name(self) -> String {
        format!("{}{}", (b'a' + self.x.clamp(0, 25) as u8) as char, self.y + 1)
    }
}
const AROUND: [Cell; 4] = [Cell { x: 1, y: 0 }, Cell { x: 0, y: 1 }, Cell { x: -1, y: 0 }, Cell { x: 0, y: -1 }];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
pub enum Side {
    #[default]
    You,
    They,
}
impl Side {
    pub fn other(self) -> Self {
        if self == Self::You { Self::They } else { Self::You }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
pub struct Tile {
    pub ground: Ground,
    /// What comes back when a wall falls or a fire goes out.
    pub below: Ground,
    /// Turns until then. 0 is for ever.
    pub left: u32,
}

#[derive(Clone, PartialEq, Debug, Reflect)]
pub struct Piece {
    pub kind: String,
    pub side: Side,
    pub at: Cell,
    /// Not above 0: it is out.
    pub health: i32,
    pub shield: i32,
    /// It has walked in this turn.
    pub moved: bool,
}
impl Piece {
    pub fn alive(&self) -> bool {
        self.health > 0
    }
}

#[derive(Clone, PartialEq, Debug, Default, Reflect)]
pub struct Cards {
    /// The next one is the last.
    pub deck: Vec<String>,
    pub hand: Vec<String>,
    pub used: Vec<String>,
}

#[derive(Clone, Reflect)]
pub struct Battle {
    pub board: usize,
    pub width: i32,
    pub height: i32,
    /// Row by row from below.
    pub tiles: Vec<Tile>,
    pub pieces: Vec<Piece>,
    pub you: Cards,
    pub they: Cards,
    pub turn: Side,
    pub round: u32,
    pub energy: i32,
    /// Who has won.
    pub over: Option<Side>,
    pub random: Random,
}

#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
pub enum Act {
    Walk {
        piece: usize,
        to: Cell,
    },
    /// `card` is its place in the hand, `piece` who plays it.
    Play {
        card: usize,
        piece: usize,
        at: Cell,
    },
    End,
}

/// What happened, in the order in which it is shown.
#[derive(Clone, PartialEq, Debug, Reflect)]
pub enum Event {
    Turn {
        side: Side,
        round: u32,
    },
    Drew {
        side: Side,
        card: String,
    },
    /// The hand goes away at the end of a turn.
    Dropped {
        side: Side,
    },
    /// `card` is its place in the hand.
    Played {
        side: Side,
        card: usize,
        name: String,
        piece: usize,
        at: Cell,
    },
    Walked {
        piece: usize,
        way: Vec<Cell>,
    },
    Struck {
        by: usize,
        target: usize,
        far: bool,
    },
    Hurt {
        piece: usize,
        health: i32,
        shield: i32,
    },
    Shielded {
        piece: usize,
        shield: i32,
    },
    /// Its shield is gone, because its turn begins.
    Bare {
        piece: usize,
    },
    Healed {
        piece: usize,
        health: i32,
    },
    Pushed {
        piece: usize,
        to: Cell,
        crash: bool,
    },
    Changed {
        at: Cell,
        ground: Ground,
    },
    Burned {
        piece: usize,
    },
    Froze {
        piece: usize,
    },
    Fell {
        piece: usize,
    },
    Won {
        side: Side,
    },
}

type Events = Vec<Event>;

impl Battle {
    pub fn new(data: &Data, board: usize, seed: u64) -> Self {
        let plan = data.board(board);
        let height = plan.rows.len() as i32;
        let width = plan.rows.iter().map(|row| row.chars().count()).max().unwrap_or(0) as i32;
        let mut battle = Self {
            board,
            width,
            height,
            tiles: vec![Tile::default(); (width * height) as usize],
            pieces: Vec::new(),
            you: Cards::default(),
            they: Cards::default(),
            turn: Side::You,
            round: 1,
            energy: 0,
            over: None,
            random: Random::new(seed),
        };
        for (row, y) in plan.rows.iter().zip((0..height).rev()) {
            for (sign, x) in row.chars().zip(0..) {
                let at = Cell::new(x, y);
                let ground = match sign {
                    '~' => Ground::Water,
                    '#' => Ground::Rock,
                    'f' => Ground::Fire,
                    '"' => Ground::Thicket,
                    _ => Ground::Plain,
                };
                let index = battle.index(at);
                battle.tiles[index].ground = ground;
                let small = sign.to_ascii_lowercase().to_string();
                let kind = data.pieces.iter().find(|(_, kind)| kind.letter == small && ground == Ground::Plain);
                if let Some((name, kind)) = kind {
                    let side = if sign.is_ascii_uppercase() { Side::You } else { Side::They };
                    battle.pieces.push(Piece {
                        kind: name.clone(),
                        side,
                        at,
                        health: kind.health,
                        shield: 0,
                        moved: false,
                    });
                }
            }
        }
        for side in [Side::You, Side::They] {
            let deck = &battle.army(data, side).deck;
            let mut cards: Vec<String> =
                deck.iter().flat_map(|(name, count)| (0..*count).map(move |_| name.clone())).collect();
            battle.random.shuffle(&mut cards);
            if side == Side::You {
                for wanted in &plan.first {
                    if let Some(place) = cards.iter().position(|card| card == wanted) {
                        let card = cards.remove(place);
                        cards.push(card);
                    }
                }
                // The next one is the last.
                let top = cards.len() - plan.first.len().min(cards.len());
                cards[top..].reverse();
            }
            battle.cards_mut(side).deck = cards;
        }
        battle
    }

    pub fn army<'a>(&self, data: &'a Data, side: Side) -> &'a Army {
        let board = data.board(self.board);
        if side == Side::You { &board.you } else { &board.they }
    }
    pub fn cards(&self, side: Side) -> &Cards {
        if side == Side::You { &self.you } else { &self.they }
    }
    fn cards_mut(&mut self, side: Side) -> &mut Cards {
        if side == Side::You { &mut self.you } else { &mut self.they }
    }
    pub fn inside(&self, at: Cell) -> bool {
        (0..self.width).contains(&at.x) && (0..self.height).contains(&at.y)
    }
    pub fn index(&self, at: Cell) -> usize {
        (at.y * self.width + at.x) as usize
    }
    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let (width, height) = (self.width, self.height);
        (0..height).flat_map(move |y| (0..width).map(move |x| Cell::new(x, y)))
    }
    /// Beyond the edge everything is rock.
    pub fn ground(&self, at: Cell) -> Ground {
        if self.inside(at) { self.tiles[self.index(at)].ground } else { Ground::Rock }
    }
    fn solid(&self, at: Cell) -> bool {
        matches!(self.ground(at), Ground::Rock | Ground::Wall)
    }
    pub fn who(&self, at: Cell) -> Option<usize> {
        self.pieces.iter().position(|piece| piece.alive() && piece.at == at)
    }
    pub fn side(&self, side: Side) -> impl Iterator<Item = (usize, &Piece)> {
        self.pieces.iter().enumerate().filter(move |(_, piece)| piece.alive() && piece.side == side)
    }

    /// The first turn begins.
    pub fn begin(&mut self, data: &Data) -> Events {
        let mut events = Events::new();
        self.start_turn(data, &mut events);
        events
    }

    /// How a piece gets to every cell within `speed` steps: the cost and where it came from.
    fn walks(&self, from: Cell, speed: i32) -> Vec<Option<(i32, Cell)>> {
        let mut ways: Vec<Option<(i32, Cell)>> = vec![None; self.tiles.len()];
        ways[self.index(from)] = Some((0, from));
        // Few cells and small costs: one round for each cost is enough.
        for cost in 0..speed {
            for cell in self.cells() {
                if ways[self.index(cell)].is_none_or(|(here, _)| here != cost) {
                    continue;
                }
                for next in AROUND.map(|by| cell.plus(by)) {
                    if self.solid(next) || self.who(next).is_some() {
                        continue;
                    }
                    let there = cost + if self.ground(next) == Ground::Water { 2 } else { 1 };
                    let index = self.index(next);
                    if there <= speed && ways[index].is_none_or(|(known, _)| there < known) {
                        ways[index] = Some((there, cell));
                    }
                }
            }
        }
        ways
    }
    /// The cells to which a piece could walk.
    pub fn reachable(&self, piece: usize, speed: i32) -> Vec<Cell> {
        let from = self.pieces[piece].at;
        let ways = self.walks(from, speed);
        self.cells().filter(|cell| *cell != from && ways[self.index(*cell)].is_some()).collect()
    }
    pub fn way(&self, piece: usize, to: Cell, speed: i32) -> Option<Vec<Cell>> {
        let from = self.pieces[piece].at;
        let ways = self.walks(from, speed);
        let mut way = vec![to];
        while *way.last()? != from {
            let (_, before) = ways[self.index(*way.last()?)]?;
            way.push(before);
        }
        way.reverse();
        (way.len() > 1).then_some(way)
    }

    /// Whether something flies from one cell to the other without meeting a wall.
    pub fn sees(&self, from: Cell, to: Cell) -> bool {
        // Points between the middles, in whole numbers. One that lies on a corner touches nothing.
        let steps = 2 * (to.x - from.x).abs().max((to.y - from.y).abs());
        (1..steps).all(|i| {
            let on = |a: i32, b: i32| {
                let (doubled, whole) = (2 * (a * steps + (b - a) * i) + steps, 2 * steps);
                (doubled.rem_euclid(whole) != 0).then(|| doubled.div_euclid(whole))
            };
            match (on(from.x, to.x), on(from.y, to.y)) {
                (Some(x), Some(y)) => {
                    let cell = Cell::new(x, y);
                    cell == from || cell == to || !self.solid(cell)
                }
                _ => true,
            }
        })
    }

    pub fn speed(&self, data: &Data, piece: usize) -> i32 {
        data.kind(&self.pieces[piece].kind).speed
    }

    /// Where a card can be played by a piece.
    pub fn targets(&self, data: &Data, card: &Card, piece: usize) -> Vec<Cell> {
        let Some(actor) = self.pieces.get(piece).filter(|piece| piece.alive()) else { return Vec::new() };
        let kind = data.kind(&actor.kind);
        let reach = if card.reach > 0 { card.reach } else { kind.reach };
        let near = |cell: &Cell| cell.far(actor.at) <= reach && self.sees(actor.at, *cell);
        match card.target {
            Target::Enemy => {
                self.side(actor.side.other()).map(|(_, other)| other.at).filter(|cell| near(cell)).collect()
            }
            Target::Friend => self.side(actor.side).map(|(_, other)| other.at).collect(),
            Target::Cell => self.cells().filter(|cell| !self.solid(*cell) && near(cell)).collect(),
            Target::Free => self.cells().filter(|c| !self.solid(*c) && near(c) && self.who(*c).is_none()).collect(),
            Target::Walk => self.reachable(piece, card.walk),
            Target::None => vec![actor.at],
        }
    }

    /// Do it, or tell in a few words why not. Then nothing has changed.
    pub fn act(&mut self, data: &Data, act: &Act) -> std::result::Result<Events, &'static str> {
        if self.over.is_some() {
            return Err("The battle is over");
        }
        let mut events = Events::new();
        match act {
            Act::Walk { piece, to } => {
                let walker = self.own(*piece)?;
                if walker.moved {
                    return Err("It has walked in this turn already");
                }
                if self.energy < data.rules.move_cost {
                    return Err("Not enough energy to walk");
                }
                let way = self.way(*piece, *to, self.speed(data, *piece)).ok_or("It cannot walk there")?;
                self.energy -= data.rules.move_cost;
                self.pieces[*piece].moved = true;
                self.pieces[*piece].at = *to;
                events.push(Event::Walked { piece: *piece, way });
            }
            Act::Play { card, piece, at } => {
                self.own(*piece)?;
                let side = self.turn;
                let name = self.cards(side).hand.get(*card).ok_or("There is no such card")?.clone();
                let what = data.card(&name);
                if self.energy < what.cost {
                    return Err("Not enough energy for this card");
                }
                if !self.targets(data, what, *piece).contains(at) {
                    return Err(match what.target {
                        Target::Enemy => "No enemy in reach there",
                        Target::Friend => "Choose one of yours",
                        Target::Walk => "It cannot walk there",
                        _ => "That is out of reach",
                    });
                }
                self.energy -= what.cost;
                self.cards_mut(side).hand.remove(*card);
                self.cards_mut(side).used.push(name.clone());
                events.push(Event::Played { side, card: *card, name, piece: *piece, at: *at });
                self.play(data, what, *piece, *at, &mut events);
            }
            Act::End => {
                self.end_turn(data, &mut events);
            }
        }
        Ok(events)
    }
    fn own(&self, piece: usize) -> std::result::Result<&Piece, &'static str> {
        let own = self.pieces.get(piece).filter(|piece| piece.alive()).ok_or("There is nobody")?;
        if own.side == self.turn { Ok(own) } else { Err("It is not yours") }
    }

    fn play(&mut self, data: &Data, card: &Card, piece: usize, at: Cell, events: &mut Events) {
        let from = self.pieces[piece].at;
        let target = self.who(at);
        let base = if card.strength { data.kind(&self.pieces[piece].kind).strength } else { 0 };
        if let Some(target) = target.filter(|_| card.target == Target::Enemy) {
            events.push(Event::Struck { by: piece, target, far: from.far(at) > 1 });
            self.hit(data, target, base + card.damage, events);
            if card.splash > 0 {
                for cell in AROUND.map(|by| at.plus(by)) {
                    if let Some(near) = self.who(cell).filter(|near| self.pieces[*near].side != self.turn) {
                        self.hit(data, near, card.splash, events);
                    }
                }
            }
            if card.push > 0 && self.pieces[target].alive() {
                self.push(data, target, from, card.push, events);
            }
        }
        if let Some(friend) = target.filter(|_| card.target == Target::Friend) {
            let most = data.kind(&self.pieces[friend].kind).health;
            let own = &mut self.pieces[friend];
            if card.shield > 0 {
                own.shield += card.shield;
                events.push(Event::Shielded { piece: friend, shield: own.shield });
            }
            if card.heal > 0 {
                own.health = (own.health + card.heal).min(most.max(own.health));
                events.push(Event::Healed { piece: friend, health: own.health });
            }
        }
        if card.target == Target::Walk
            && let Some(way) = self.way(piece, at, card.walk)
        {
            self.pieces[piece].at = at;
            events.push(Event::Walked { piece, way });
        }
        if let Some(ground) = card.ground {
            self.change(at, ground, card.lasts, events);
        }
        for _ in 0..card.draw {
            self.draw_card(self.turn, events);
        }
        self.judge(events);
    }

    /// Away from `from`, along the longer way of the two.
    fn push(&mut self, data: &Data, piece: usize, from: Cell, far: i32, events: &mut Events) {
        let at = self.pieces[piece].at;
        let (x, y) = (at.x - from.x, at.y - from.y);
        let by = if x.abs() >= y.abs() { Cell::new(x.signum(), 0) } else { Cell::new(0, y.signum()) };
        let (mut to, mut crash, mut other) = (at, false, None);
        for _ in 0..far {
            let next = to.plus(by);
            other = self.who(next);
            if self.solid(next) || other.is_some() {
                crash = true;
                break;
            }
            to = next;
        }
        self.pieces[piece].at = to;
        events.push(Event::Pushed { piece, to, crash });
        if crash {
            self.hit(data, piece, data.rules.crash, events);
            if let Some(other) = other {
                self.hit(data, other, data.rules.crash, events);
            }
        }
    }

    fn hit(&mut self, data: &Data, piece: usize, damage: i32, events: &mut Events) {
        let cover = if self.ground(self.pieces[piece].at) == Ground::Thicket { data.rules.cover } else { 0 };
        self.lose(piece, (damage - cover).max(0), true, events);
    }
    fn lose(&mut self, piece: usize, damage: i32, shield: bool, events: &mut Events) {
        let own = &mut self.pieces[piece];
        let held = if shield { damage.min(own.shield) } else { 0 };
        own.shield -= held;
        own.health -= damage - held;
        events.push(Event::Hurt { piece, health: own.health.max(0), shield: own.shield });
        if !own.alive() {
            events.push(Event::Fell { piece });
        }
    }

    fn change(&mut self, at: Cell, ground: Ground, lasts: u32, events: &mut Events) {
        let index = self.index(at);
        let tile = &mut self.tiles[index];
        // Water puts out a fire at once.
        if tile.ground == Ground::Rock || (tile.ground == Ground::Water && ground == Ground::Fire) {
            return;
        }
        let below = if tile.left > 0 { tile.below } else { tile.ground };
        *tile = Tile { ground, below: if below == Ground::Fire { Ground::Plain } else { below }, left: lasts * 2 };
        events.push(Event::Changed { at, ground });
    }

    fn draw_card(&mut self, side: Side, events: &mut Events) {
        if self.cards(side).deck.is_empty() {
            let mut used = std::mem::take(&mut self.cards_mut(side).used);
            self.random.shuffle(&mut used);
            self.cards_mut(side).deck = used;
        }
        if let Some(card) = self.cards_mut(side).deck.pop() {
            self.cards_mut(side).hand.push(card.clone());
            events.push(Event::Drew { side, card });
        }
    }

    fn start_turn(&mut self, data: &Data, events: &mut Events) {
        let side = self.turn;
        events.push(Event::Turn { side, round: self.round });
        self.energy = self.army(data, side).energy;
        for (piece, own) in self.pieces.iter_mut().enumerate().filter(|(_, piece)| piece.side == side) {
            own.moved = false;
            if std::mem::take(&mut own.shield) > 0 && own.alive() {
                events.push(Event::Bare { piece });
            }
        }
        for _ in self.cards(side).hand.len()..data.rules.hand as usize {
            self.draw_card(side, events);
        }
    }

    fn end_turn(&mut self, data: &Data, events: &mut Events) {
        let side = self.turn;
        let cards = self.cards_mut(side);
        let hand = std::mem::take(&mut cards.hand);
        cards.used.extend(hand);
        events.push(Event::Dropped { side });
        for piece in 0..self.pieces.len() {
            if self.pieces[piece].alive() && self.ground(self.pieces[piece].at) == Ground::Fire {
                events.push(Event::Burned { piece });
                self.lose(piece, data.rules.burn, true, events);
            }
        }
        if self.round >= data.rules.night {
            for piece in 0..self.pieces.len() {
                if self.pieces[piece].alive() && self.pieces[piece].side == side {
                    events.push(Event::Froze { piece });
                    self.lose(piece, 1, false, events);
                }
            }
        }
        for at in self.cells() {
            let index = self.index(at);
            let tile = &mut self.tiles[index];
            if tile.left > 0 {
                tile.left -= 1;
                if tile.left == 0 {
                    tile.ground = std::mem::take(&mut tile.below);
                    events.push(Event::Changed { at, ground: tile.ground });
                }
            }
        }
        self.judge(events);
        if self.over.is_none() {
            self.turn = side.other();
            self.round += u32::from(self.turn == Side::You);
            self.start_turn(data, events);
        }
    }

    fn judge(&mut self, events: &mut Events) {
        // Who makes the last move and falls with the others still wins.
        let lost = |side: Side| self.side(side).next().is_none();
        let (own, other) = (self.turn, self.turn.other());
        self.over = if lost(other) {
            Some(own)
        } else if lost(own) {
            Some(other)
        } else {
            None
        };
        if let Some(side) = self.over {
            events.push(Event::Won { side });
        }
    }

    /// Everything that the side whose turn it is could do, without ending the turn.
    pub fn acts(&self, data: &Data) -> Vec<Act> {
        let mut acts = Vec::new();
        for (piece, own) in self.side(self.turn) {
            if !own.moved && self.energy >= data.rules.move_cost {
                acts.extend(
                    self.reachable(piece, self.speed(data, piece)).into_iter().map(|to| Act::Walk { piece, to }),
                );
            }
        }
        let hand = &self.cards(self.turn).hand;
        for (card, name) in hand.iter().enumerate() {
            let what = data.card(name);
            // Two equal cards do the same.
            if self.energy < what.cost || hand[..card].contains(name) {
                continue;
            }
            for (piece, _) in self.side(self.turn) {
                acts.extend(self.targets(data, what, piece).into_iter().map(|at| Act::Play { card, piece, at }));
                // It does not matter who plays these.
                if matches!(what.target, Target::Friend | Target::None) {
                    break;
                }
            }
        }
        acts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::DATA;

    /// A battle from a drawing, where it is your turn and you hold these cards.
    fn drawn(rows: &[&str], hand: &[&str]) -> Battle {
        let mut data = DATA.get().clone();
        data.boards[0].rows = rows.iter().map(|row| (*row).to_owned()).collect();
        let mut battle = Battle::new(&data, 0, 1);
        battle.begin(&data);
        battle.you.hand = hand.iter().map(|card| (*card).to_owned()).collect();
        battle.energy = 9;
        battle
    }
    fn play(battle: &mut Battle, card: usize, piece: usize, x: i32, y: i32) -> Result<Vec<Event>, &'static str> {
        battle.act(&DATA, &Act::Play { card, piece, at: Cell::new(x, y) })
    }

    #[test]
    fn walls_stop_feet_and_arrows_and_water_takes_two_steps() {
        let mut battle = drawn(&["A.#.r", "..#..", "~...."], &["shot"]);
        let near = battle.reachable(0, 3);
        assert!(near.contains(&Cell::new(1, 0)) && !near.contains(&Cell::new(3, 2)));
        // Down is water: one step beside it and two into it.
        assert!(near.contains(&Cell::new(0, 0)) && !battle.reachable(0, 2).contains(&Cell::new(0, 0)));
        assert!(!battle.sees(Cell::new(0, 2), Cell::new(4, 2)) && battle.sees(Cell::new(0, 0), Cell::new(4, 0)));
        assert_eq!(play(&mut battle, 0, 0, 4, 2), Err("No enemy in reach there"));
        assert_eq!(battle.you.hand.len(), 1);
        // Seeing goes both ways.
        for a in battle.cells() {
            for b in battle.cells() {
                assert_eq!(battle.sees(a, b), battle.sees(b, a), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_walk_costs_energy_and_happens_once_a_turn() {
        let mut battle = drawn(&["W...r"], &[]);
        battle.energy = 1;
        let walk = |x| Act::Walk { piece: 0, to: Cell::new(x, 0) };
        assert_eq!(battle.act(&DATA, &walk(3)), Err("It cannot walk there"));
        battle.act(&DATA, &walk(2)).unwrap();
        assert_eq!((battle.energy, battle.pieces[0].at.x), (0, 2));
        battle.energy = 1;
        assert_eq!(battle.act(&DATA, &walk(1)), Err("It has walked in this turn already"));
        assert_eq!(battle.act(&DATA, &Act::Walk { piece: 1, to: Cell::new(3, 0) }), Err("It is not yours"));
    }

    #[test]
    fn a_shield_takes_the_blow_first_and_a_thicket_a_part_of_it() {
        let mut battle = drawn(&["Wr..."], &["strike", "strike"]);
        let (full, strength) = (battle.pieces[1].health, DATA.kind("warden").strength);
        battle.pieces[1].shield = 1;
        play(&mut battle, 0, 0, 1, 0).unwrap();
        assert_eq!((battle.pieces[1].health, battle.pieces[1].shield), (full - strength + 1, 0));
        battle.tiles[1].ground = Ground::Thicket;
        play(&mut battle, 0, 0, 1, 0).unwrap();
        assert_eq!(battle.pieces[1].health, full - 2 * strength + 1 + DATA.rules.cover);
    }

    #[test]
    fn a_push_ends_at_a_wall_and_hurts_both_who_collide() {
        let shove = DATA.card("shove");
        let mut battle = drawn(&["Ar..."], &["shove"]);
        play(&mut battle, 0, 0, 1, 0).unwrap();
        assert_eq!(battle.pieces[1].at, Cell::new(1 + shove.push, 0));
        let mut battle = drawn(&["Arr.."], &["shove"]);
        let full = battle.pieces[1].health;
        play(&mut battle, 0, 0, 1, 0).unwrap();
        assert_eq!(battle.pieces[1].at, Cell::new(1, 0));
        assert_eq!(battle.pieces[1].health, full - shove.damage - DATA.rules.crash);
        assert_eq!(battle.pieces[2].health, full - DATA.rules.crash);
    }

    #[test]
    fn fire_burns_at_the_end_of_a_turn_and_goes_out() {
        let mut battle = drawn(&["A.r.~"], &["ember", "ember"]);
        let full = battle.pieces[1].health;
        play(&mut battle, 0, 0, 2, 0).unwrap();
        assert_eq!(battle.pieces[1].health, full);
        battle.act(&DATA, &Act::End).unwrap();
        assert_eq!(battle.pieces[1].health, full - DATA.rules.burn);
        battle.pieces[1].at = Cell::new(3, 0);
        for _ in 0..3 {
            battle.act(&DATA, &Act::End).unwrap();
        }
        assert_eq!(battle.ground(Cell::new(2, 0)), Ground::Plain);
    }

    #[test]
    fn the_last_one_standing_wins_and_every_card_stays_in_the_game() {
        let mut battle = drawn(&["Wr..."], &["strike"]);
        let count = |cards: &Cards| cards.deck.len() + cards.hand.len() + cards.used.len();
        let cards = count(&battle.they);
        battle.act(&DATA, &Act::End).unwrap();
        battle.act(&DATA, &Act::End).unwrap();
        assert_eq!((count(&battle.they), battle.round), (cards, 2));
        assert_eq!(battle.you.hand.len(), DATA.rules.hand as usize);
        battle.you.hand = vec!["strike".into()];
        battle.pieces[1].health = 1;
        battle.pieces[1].shield = 0;
        battle.pieces[1].at = Cell::new(1, 0);
        battle.pieces[0].at = Cell::new(0, 0);
        let events = play(&mut battle, 0, 0, 1, 0).unwrap();
        assert_eq!((battle.over, events.last()), (Some(Side::You), Some(&Event::Won { side: Side::You })));
        assert_eq!(battle.act(&DATA, &Act::End), Err("The battle is over"));
    }

    #[test]
    fn whatever_is_offered_can_be_done() {
        for (board, plan) in DATA.boards.iter().enumerate() {
            let mut battle = Battle::new(&DATA, board, 7);
            battle.begin(&DATA);
            let acts = battle.acts(&DATA);
            assert!(acts.len() > 10);
            for act in acts {
                battle.clone().act(&DATA, &act).unwrap();
            }
            // Every name in the decks is a card.
            for army in [&plan.you, &plan.they] {
                assert!(army.deck.keys().all(|card| DATA.cards.contains_key(card)));
            }
        }
    }
}
