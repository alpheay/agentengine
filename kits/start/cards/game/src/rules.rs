//! The rules, without a picture: cards, the island, and a duel of two sides over it. Everything that happens is told in
//! its order as [`Told`], for the picture, for the preview, and for whoever thinks about a move.
use crate::kit::board::Cell;
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

/// All cards, `assets/cards.toml`.
pub static CARDS: Tuning<BTreeMap<String, Card>> =
    Tuning::new("assets/cards.toml", include_str!("../assets/cards.toml"));

/// What a card says. Its text is made of what it does, so it is always true.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Card {
    pub name: String,
    #[reflect(max = 9)]
    pub cost: u32,
    /// A being has one. Without it the card is a spell.
    pub strength: Option<i32>,
    /// Where a spell can be cast.
    pub on: On,
    pub does: Vec<Does>,
    /// An image below `assets`, a frame of it, and how high it is on the card, in widths of the card.
    pub image: String,
    pub frame: String,
    pub tint: Color,
    pub high: f32,
    /// The frame of the card, its stone, and the colour behind the picture: see `flat/cards`.
    pub body: String,
    pub gem: String,
    pub ground: Color,
}

impl Default for Card {
    fn default() -> Self {
        let [name, image, frame, gem] = [(); 4].map(|()| String::new());
        let (tint, ground, body) = (Color::WHITE, Color::hex(0x7fa06aff), "silver".into());
        Self {
            name,
            cost: 0,
            strength: None,
            on: On::Table,
            does: vec![],
            image,
            frame,
            tint,
            high: 0.5,
            body,
            gem,
            ground,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum On {
    /// Anywhere: it needs no cell.
    #[default]
    Table,
    Friend,
    Foe,
    /// A cell of water with nobody in it.
    Water,
    /// A cell of land that is nobody's home.
    Land,
}

/// All that cards can do. A new one is a line here, one in [`Isle::play`] or [`Isle::rises`], and its words in
/// [`Card::text`].
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Does {
    /// Nobody can take it.
    Steady,
    /// It goes on any free cell, and not only beside its own side.
    Flies,
    /// It goes on water too, and does not drown.
    Swims,
    /// Stronger by so much at the start of each turn of its side.
    Grows(i32),
    /// When it comes, everybody of its side beside it is stronger, and every foe beside it weaker.
    Cheers(i32),
    Scares(i32),
    /// Stronger as long as it stands on this land.
    Likes {
        land: String,
        by: i32,
    },
    /// The player draws so many cards.
    Draws(u32),
    /// Of spells: whom it is cast on is stronger, or weaker below 0. `Around` is for those of the same side beside it too.
    Strength(i32),
    Around(i32),
    /// It takes the weaker foes beside it again.
    Strikes,
    /// The cell becomes this land: a letter, see `flat/board`.
    Becomes(String),
}

pub fn land(letter: &str) -> &'static str {
    match letter {
        "w" => "water",
        "h" => "hills",
        "f" => "forest",
        "d" => "sand",
        "s" => "snow",
        _ => "meadow",
    }
}

impl Card {
    pub fn text(&self) -> String {
        let one = |does: &Does| match does {
            Does::Steady => "Nobody can take it.".into(),
            Does::Flies => "Lands on any free cell.".into(),
            Does::Swims => "Goes on water too.".into(),
            Does::Grows(by) => format!("+{by} each turn."),
            Does::Cheers(by) => format!("+{by} to friends beside it."),
            Does::Scares(by) => format!("\u{2212}{by} to foes beside it."),
            Does::Likes { land, by } => format!("+{by} on {}.", self::land(land)),
            Does::Draws(1) => "Draw a card.".into(),
            Does::Draws(count) => format!("Draw {count} cards."),
            Does::Strength(by) if *by < 0 => format!("\u{2212}{} to a foe. At 0 it leaves.", -by),
            Does::Strength(by) => format!("+{by} to a friend."),
            Does::Around(by) => format!("\u{2212}{} to a foe and the foes beside it.", -by),
            Does::Strikes => "It takes weaker foes beside it.".into(),
            Does::Becomes(letter) if letter == "w" => "A cell sinks, with whoever is there.".into(),
            Does::Becomes(letter) if self.on == On::Water => format!("Water becomes {}.", land(letter)),
            Does::Becomes(letter) if letter == "s" => "Snow on a cell: \u{2212}1 to whoever is there.".into(),
            Does::Becomes(letter) => format!("A cell becomes {}.", land(letter)),
        };
        let text = self.does.iter().map(one).collect::<Vec<_>>().join(" ");
        if text.is_empty() { "Takes weaker foes beside it.".into() } else { text }
    }
    fn swims(&self) -> bool {
        self.does.contains(&Does::Swims)
    }
    /// What the land adds to its strength: one more on hills, one less on snow, and what the card itself says.
    fn likes(&self, on: char) -> i32 {
        let likes = |does: &Does| match does {
            Does::Likes { land, by } if land.starts_with(on) => *by,
            _ => 0,
        };
        self.does.iter().map(likes).sum::<i32>() + i32::from(on == 'h') - i32::from(on == 's')
    }
}
pub fn card(name: &str) -> &'static Card {
    static NONE: std::sync::LazyLock<Card> = std::sync::LazyLock::new(Card::default);
    CARDS.get().get(name).unwrap_or(&NONE)
}

/// The two sides. The foe begins each round, so the player has the last word.
pub const YOU: usize = 0;
pub const FOE: usize = 1;
/// The card of the flag from which a side begins.
pub const HOME: &str = "home";

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Being {
    pub card: String,
    pub side: usize,
    pub strength: i32,
}

/// One thing that has happened.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Told {
    Round(u32),
    Turn(usize),
    Draws {
        side: usize,
        card: String,
    },
    /// The card at this place of the hand is played.
    Plays {
        side: usize,
        index: usize,
        card: String,
        at: Option<Cell>,
    },
    Lands {
        at: Cell,
        being: Being,
    },
    Strength {
        at: Cell,
        now: i32,
    },
    Takes {
        at: Cell,
        side: usize,
    },
    Leaves(Cell),
    Becomes {
        at: Cell,
        land: String,
    },
    /// At the end everybody is counted, those of the foe first.
    Counts {
        at: Cell,
        side: usize,
    },
    Over,
}

/// A cell of the island. The land is a letter, see `flat/board`, and a dot where there is none.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Spot {
    pub land: char,
    pub being: Option<Being>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Isle {
    /// Cells in a row, and all of them from the lower left one on.
    pub wide: i32,
    pub spots: Vec<Spot>,
}

impl Isle {
    fn index(&self, [x, y]: Cell) -> Option<usize> {
        let index = usize::try_from(y * self.wide + x).ok().filter(|_| (0..self.wide).contains(&x))?;
        self.spots.get(index).filter(|spot| spot.land != '.').map(|_| index)
    }
    pub fn spot(&self, at: Cell) -> Option<&Spot> {
        self.index(at).map(|index| &self.spots[index])
    }
    fn spot_mut(&mut self, at: Cell) -> Option<&mut Spot> {
        self.index(at).map(|index| &mut self.spots[index])
    }
    pub fn all(&self) -> impl Iterator<Item = (Cell, &Spot)> {
        let cell = |index: usize| [index as i32 % self.wide, index as i32 / self.wide];
        self.spots.iter().enumerate().filter(|(_, spot)| spot.land != '.').map(move |(index, spot)| (cell(index), spot))
    }
    pub fn beings(&self) -> impl Iterator<Item = (Cell, &Being)> {
        self.all().filter_map(|(at, spot)| Some((at, spot.being.as_ref()?)))
    }
    pub fn beside(&self, at: Cell) -> impl Iterator<Item = Cell> + '_ {
        // The six cells of `flat/board`.
        let side = at[1] & 1;
        [[1, 0], [side, 1], [side - 1, 1], [-1, 0], [side - 1, -1], [side, -1]]
            .into_iter()
            .map(move |[x, y]| [at[0] + x, at[1] + y])
            .filter(|cell| self.index(*cell).is_some())
    }
    pub fn being(&self, at: Cell) -> Option<&Being> {
        self.spot(at)?.being.as_ref()
    }
    pub fn held(&self, side: usize) -> i32 {
        self.beings().filter(|(_, being)| being.side == side).count() as i32
    }
    pub fn can(&self, card: &Card, side: usize, at: Cell) -> bool {
        let Some(Spot { land, being }) = self.spot(at) else { return false };
        let being = being.as_ref();
        if card.strength.is_some() {
            return being.is_none()
                && (*land != 'w' || card.swims())
                && (card.does.contains(&Does::Flies)
                    || self.beside(at).any(|cell| self.being(cell).is_some_and(|one| one.side == side)));
        }
        match card.on {
            On::Table => true,
            On::Friend => being.is_some_and(|being| being.side == side),
            On::Foe => being.is_some_and(|being| being.side != side && being.card != HOME),
            On::Water => *land == 'w' && being.is_none(),
            On::Land => *land != 'w' && being.is_none_or(|being| being.card != HOME),
        }
    }
    /// All cells where a card can go.
    pub fn cells(&self, card: &Card, side: usize) -> Vec<Cell> {
        self.all().map(|(at, _)| at).filter(|at| self.can(card, side, *at)).collect()
    }

    /// What a card does to the island. How many cards are drawn comes back.
    pub fn play(&mut self, name: &str, side: usize, at: Cell, told: &mut Vec<Told>) -> u32 {
        let card = card(name);
        let mut draws = 0;
        if let Some((strength, spot)) = card.strength.zip(self.spot_mut(at)) {
            let being = Being { card: name.into(), side, strength: (strength + card.likes(spot.land)).max(1) };
            spot.being = Some(being.clone());
            told.push(Told::Lands { at, being });
        }
        let whose = self.being(at).map_or(side, |being| being.side);
        let near: Vec<Cell> = self.beside(at).collect();
        for does in &card.does {
            match does {
                Does::Cheers(by) => near.iter().for_each(|at| self.rises(*at, side, *by, told)),
                Does::Scares(by) => near.iter().for_each(|at| self.rises(*at, 1 - side, -by, told)),
                Does::Draws(count) => draws += count,
                Does::Strength(by) => self.rises(at, whose, *by, told),
                Does::Around(by) => [at].iter().chain(&near).for_each(|at| self.rises(*at, whose, *by, told)),
                Does::Becomes(letter) => self.become_land(at, letter.chars().next().unwrap_or('g'), told),
                Does::Steady | Does::Flies | Does::Swims | Does::Grows(_) | Does::Likes { .. } | Does::Strikes => {}
            }
        }
        if card.strength.is_some() || card.does.contains(&Does::Strikes) {
            self.take(at, told);
        }
        draws
    }
    /// Everybody weaker beside it changes the side.
    fn take(&mut self, at: Cell, told: &mut Vec<Told>) {
        let Some(being) = self.being(at).cloned() else { return };
        for cell in self.beside(at).collect::<Vec<_>>() {
            let Some(other) = self.spot_mut(cell).and_then(|spot| spot.being.as_mut()) else { continue };
            let steady = card(&other.card).does.contains(&Does::Steady);
            if other.side != being.side && other.strength < being.strength && !steady {
                other.side = being.side;
                told.push(Told::Takes { at: cell, side: being.side });
            }
        }
    }
    /// Somebody of this side gets stronger or weaker, and leaves without any strength.
    fn rises(&mut self, at: Cell, side: usize, by: i32, told: &mut Vec<Told>) {
        let Some(spot) = self.spot_mut(at) else { return };
        let Some(being) = spot.being.as_mut().filter(|being| being.side == side && being.card != HOME) else { return };
        being.strength += by;
        told.push(Told::Strength { at, now: being.strength.max(0) });
        if being.strength <= 0 {
            spot.being = None;
            told.push(Told::Leaves(at));
        }
    }
    fn become_land(&mut self, at: Cell, land: char, told: &mut Vec<Told>) {
        let Some(spot) = self.spot_mut(at) else { return };
        let before = std::mem::replace(&mut spot.land, land);
        told.push(Told::Becomes { at, land: land.into() });
        let Some(being) = self.being(at).cloned() else { return };
        let card = card(&being.card);
        if land == 'w' && !card.swims() {
            self.spot_mut(at).into_iter().for_each(|spot| spot.being = None);
            told.push(Told::Leaves(at));
        } else if card.likes(land) != card.likes(before) {
            self.rises(at, being.side, card.likes(land) - card.likes(before), told);
        }
    }
    /// At the start of a turn.
    fn grow(&mut self, side: usize, told: &mut Vec<Told>) {
        let grows = |being: &Being| {
            let does = card(&being.card).does.iter();
            does.map(|does| if let Does::Grows(by) = does { *by } else { 0 }).sum::<i32>()
        };
        let all: Vec<_> = self.beings().map(|(at, being)| (at, grows(being))).filter(|(_, by)| *by > 0).collect();
        all.into_iter().for_each(|(at, by)| self.rises(at, side, by, told));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Side {
    /// The last one is drawn next.
    pub deck: Vec<String>,
    pub hand: Vec<String>,
    pub energy: u32,
    /// So much more energy in each round, for a strong foe. With any it draws one card more too.
    pub more: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Duel {
    pub isle: Isle,
    pub sides: [Side; 2],
    pub round: u32,
    pub rounds: u32,
    pub turn: usize,
    /// After this round all sand sinks.
    pub tide: Option<u32>,
    pub over: bool,
}

/// Cards in the hand: at first, for each turn, and at most.
const FIRST: usize = 3;
const EACH: usize = 2;
const MOST: usize = 6;

impl Duel {
    /// A plan of letters as in `flat/board`, with `Y` and `F` for the homes of you and the foe.
    pub fn new(rows: &str, rounds: u32, tide: Option<u32>, decks: [Vec<String>; 2], random: &mut Random) -> Self {
        let wide = rows.lines().map(str::len).max().unwrap_or(0);
        let spot = |letter: char| {
            let side = [(YOU, 'Y'), (FOE, 'F')].iter().find(|(_, home)| *home == letter).map(|(side, _)| *side);
            let strength = card(HOME).strength.unwrap_or(0);
            let being = side.map(|side| Being { card: HOME.into(), side, strength });
            Spot { land: if being.is_some() { 'g' } else { letter }, being }
        };
        let row = |row: &str| row.chars().chain(std::iter::repeat('.')).take(wide).map(spot).collect::<Vec<_>>();
        let isle = Isle { wide: wide as i32, spots: rows.lines().rev().flat_map(row).collect() };
        let sides = decks.map(|mut deck| {
            random.shuffle(&mut deck);
            Side { deck, ..Side::default() }
        });
        Self { isle, sides, round: 0, rounds, turn: YOU, tide, over: false }
    }
    pub fn begin(&mut self, told: &mut Vec<Told>) {
        for side in [FOE, YOU] {
            self.draw(side, FIRST, told);
        }
        self.end_turn(told);
    }
    /// How much a side can spend in a round.
    pub fn power(&self, side: usize) -> u32 {
        (self.round as i32 + 1).min(6).saturating_add(self.sides[side].more).max(1) as u32
    }
    fn draw(&mut self, side: usize, count: usize, told: &mut Vec<Told>) {
        let own = &mut self.sides[side];
        for _ in 0..count.min(MOST - own.hand.len().min(MOST)) {
            let Some(card) = own.deck.pop() else { return };
            own.hand.push(card.clone());
            told.push(Told::Draws { side, card });
        }
    }
    pub fn end_turn(&mut self, told: &mut Vec<Told>) {
        if self.over {
            return;
        }
        if self.turn == YOU {
            if self.tide == Some(self.round) {
                let sand: Vec<Cell> = self.isle.all().filter(|(_, spot)| spot.land == 'd').map(|(at, _)| at).collect();
                sand.into_iter().for_each(|at| self.isle.become_land(at, 'w', told));
            }
            if self.round == self.rounds {
                self.over = true;
                let mut all: Vec<_> = self.isle.beings().map(|(at, being)| (being.side, at)).collect();
                // From each home to the middle.
                all.sort_by_key(|(side, at)| (*side == YOU, if *side == YOU { at[1] } else { -at[1] }));
                told.extend(all.into_iter().map(|(side, at)| Told::Counts { at, side }));
                told.push(Told::Over);
                return;
            }
            self.round += 1;
            told.push(Told::Round(self.round));
        }
        self.turn = 1 - self.turn;
        told.push(Told::Turn(self.turn));
        self.sides[self.turn].energy = self.power(self.turn);
        self.isle.grow(self.turn, told);
        self.draw(self.turn, EACH + usize::from(self.sides[self.turn].more > 0), told);
    }
    /// Whether the side whose turn it is can play this card of its hand, and there.
    pub fn can(&self, index: usize, at: Option<Cell>) -> bool {
        let own = &self.sides[self.turn];
        let Some(card) = own.hand.get(index).map(|name| card(name)) else { return false };
        !self.over
            && card.cost <= own.energy
            && match at {
                Some(at) => self.isle.can(card, self.turn, at),
                None => !self.isle.cells(card, self.turn).is_empty(),
            }
    }
    pub fn play(&mut self, index: usize, at: Cell, told: &mut Vec<Told>) -> bool {
        if !self.can(index, Some(at)) {
            return false;
        }
        let side = self.turn;
        let name = self.sides[side].hand.remove(index);
        self.sides[side].energy -= card(&name).cost;
        let to = (card(&name).strength.is_some() || card(&name).on != On::Table).then_some(at);
        told.push(Told::Plays { side, index, card: name.clone(), at: to });
        let draws = self.isle.play(&name, side, at, told);
        self.draw(side, draws as usize, told);
        true
    }
    /// Who has more cells, and if both have the same, who is stronger. Then you.
    pub fn winner(&self) -> usize {
        let count = |side| {
            let own = self.isle.beings().map(|(_, being)| being).filter(|being| being.side == side);
            (self.isle.held(side), own.map(|being| being.strength).sum::<i32>())
        };
        if count(FOE) > count(YOU) { FOE } else { YOU }
    }
}

/// How somebody plays.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Mind {
    /// How far off it judges each move: 0 is never, and 10 is worth a whole cell.
    pub errs: f64,
    /// How much it thinks of what the other side can take next, from 0 to 1.
    pub care: f64,
}

impl Mind {
    /// What the island is worth to a side.
    fn worth(&self, duel: &Duel, isle: &Isle, side: usize) -> f64 {
        let last = duel.round == duel.rounds;
        // Whoever comes last fears nobody.
        let safe = last && side == YOU;
        let mut worth = 0.;
        for (at, being) in isle.beings() {
            let own = if being.side == side { 1. } else { -1. };
            let mut value = 10. + f64::from(being.strength) * 0.45;
            let steady = card(&being.card).does.contains(&Does::Steady);
            if !steady && !(safe && own > 0.) && !(last && side == FOE && own < 0.) {
                let gates = isle
                    .beside(at)
                    .filter_map(|at| isle.spot(at))
                    .filter(|spot| spot.being.is_none() && spot.land != 'w');
                let weak = ((6.5 - f64::from(being.strength)) / 6.).clamp(0., 1.);
                value -= 9. * self.care * weak * (gates.count() as f64 * 0.4).min(1.) * if own > 0. { 1. } else { 0.5 };
            }
            if duel.tide.is_some_and(|tide| tide >= duel.round)
                && isle.spot(at).is_some_and(|spot| spot.land == 'd')
                && !card(&being.card).swims()
            {
                value -= 8. * self.care;
            }
            worth += own * value;
        }
        worth
    }
    /// The best next card of the hand and its cell. `None`: it is better to stop here.
    pub fn think(&self, duel: &Duel, random: &mut Random) -> Option<(usize, Cell)> {
        let (side, now) = (duel.turn, self.worth(duel, &duel.isle, duel.turn));
        let own = &duel.sides[side];
        let mut best: Option<(f64, usize, Cell)> = None;
        for (index, name) in own.hand.iter().enumerate().filter(|(index, name)| !own.hand[..*index].contains(name)) {
            let card = card(name);
            if card.cost > own.energy {
                continue;
            }
            for at in duel.isle.cells(card, side) {
                let mut isle = duel.isle.clone();
                let draws = isle.play(name, side, at, &mut Vec::new());
                let draws = draws.min((MOST + 1).saturating_sub(own.hand.len()) as u32).min(own.deck.len() as u32);
                let gain = self.worth(duel, &isle, side) - now
                    + if duel.round < duel.rounds { f64::from(draws) * 4. } else { 0. }
                    + self.errs * random.range(-1., 1.);
                // A spell waits until it is worth its card.
                let least = if card.strength.is_some() { -4. } else { 2. + f64::from(card.cost) };
                if gain > least && best.is_none_or(|(known, ..)| gain > known) {
                    best = Some((gain, index, at));
                }
                if card.strength.is_none() && card.on == On::Table {
                    break;
                }
            }
        }
        best.map(|(_, index, at)| (index, at))
    }
}

/// The letters of the island for `flat/board`.
pub fn rows(isle: &Isle) -> String {
    let rows = isle.spots.chunks(isle.wide.max(1) as usize).rev();
    rows.map(|row| row.iter().map(|spot| spot.land).collect::<String>()).collect::<Vec<_>>().join("\n")
}
