//! A shop, the bars of a hero and a belt, in four themes that can be changed with a click.
use crate::kit::icons;
use agentengine_game::prelude::*;
use agentengine_game::ui::{Align, Length, Tone};

static WOOD: Tuning<Theme> = Tuning::new("assets/ui/wood.toml", include_str!("../assets/ui/wood.toml"));
static IRON: Tuning<Theme> = Tuning::new("assets/ui/iron.toml", include_str!("../assets/ui/iron.toml"));
static ROYAL: Tuning<Theme> = Tuning::new("assets/ui/royal.toml", include_str!("../assets/ui/royal.toml"));
static FROST: Tuning<Theme> = Tuning::new("assets/ui/frost.toml", include_str!("../assets/ui/frost.toml"));
static THEMES: [&Tuning<Theme>; 4] = [&WOOD, &IRON, &ROYAL, &FROST];

/// Its picture and colour, its name, price, strength, what it does, and how rare it is.
type Ware = (&'static str, u32, &'static str, u32, f64, &'static str, Option<u32>);
#[rustfmt::skip]
const WARES: [Ware; 12] = [
    ("sword", 0x7b8ea3ff, "Traveller's Sword", 60, 0.55, "Light and quick. It has seen three owners, and all of them came home.", None),
    ("axe", 0x9a6a3cff, "Woodcutter's Axe", 45, 0.7, "Slow, but few things stand up again after it.", None),
    ("bow", 0xa5703aff, "Hunter's Bow", 80, 0.45, "Reaches the other side of the lake.", None),
    ("wand", 0x9152d6ff, "Wand of Embers", 160, 0.85, "Warm in the hand. Keep it away from the hay.", Some(0x9152d6ff)),
    ("shield", 0x4a86c8ff, "Round Shield", 70, 0.5, "Oak with a rim of iron.", None),
    ("armour", 0x6d8c9eff, "Padded Coat", 90, 0.6, "Keeps the cold out, and most of the teeth.", None),
    ("boot", 0x8a5a34ff, "Quick Boots", 55, 0.35, "One step in them is one and a half.", Some(0x3f9a58ff)),
    ("potion", 0xd2483fff, "Healing Draught", 15, 0.3, "Tastes of cherries and iron.", None),
    ("potion", 0x3f86d0ff, "Clear Mind", 25, 0.4, "For those who cast too much and sleep too little.", None),
    ("apple", 0xc23b2eff, "Red Apple", 3, 0.1, "From the tree behind the inn.", None),
    ("key", 0xcf9a2cff, "Old Key", 120, 0.2, "Nobody knows its door. Nobody but one.", Some(0xd99a2bff)),
    ("scroll", 0xb88a4aff, "Torn Map", 35, 0.25, "The left half. The right one costs extra.", None),
];

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub page: Page,
    pub gold: u32,
    /// How many of each ware the player has.
    pub bag: Vec<u32>,
    pub time: f64,
}
/// What is chosen on the page. The widgets change a copy, and the copy comes back as a command.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Page {
    pub theme: usize,
    pub tab: usize,
    pub ware: usize,
    pub count: u32,
    pub wrapped: bool,
    pub music: f64,
    pub hints: bool,
    pub damage: bool,
    pub level: usize,
    pub plays_with: usize,
}

#[derive(Clone, Reflect)]
pub enum Command {
    Page(Page),
    Buy,
}

impl Demo {
    fn price(&self) -> u32 {
        WARES[self.page.ware].3 * self.page.count + if self.page.wrapped { 2 } else { 0 }
    }

    fn goods(&self, ui: &mut Ui, page: &mut Page, buys: &mut bool) {
        ui.gap(22).row(|ui| {
            ui.gap(8).grid(4, |ui| {
                for (number, (icon, tint, _, _, _, _, rare)) in WARES.into_iter().enumerate() {
                    if let Some(rare) = rare {
                        ui.color(Color::hex(rare));
                    }
                    let slot = ui.selected(page.ware == number).slot(number as u64, |ui| {
                        ui.anchor(Anchor::Center);
                        icons::show(ui, icon, 40., Color::hex(tint));
                        if self.bag[number] > 0 {
                            ui.anchor(Anchor::BottomRight).offset(5., 3.).badge(self.bag[number].to_string());
                        }
                    });
                    if slot.clicked() {
                        (page.ware, page.count) = (number, 1);
                    }
                }
            });
            let (_, _, name, price, strength, text, _) = WARES[page.ware];
            ui.width(300).gap(8).column(|ui| {
                ui.strong().text_size(22).label(name);
                ui.height(58).paragraph(text);
                ui.gap(10).align(Align::Center).row(|ui| {
                    ui.width(70).caption("Strength");
                    ui.color(Tone::Bad).width(Length::Grow(1.)).height(16).progress("Strength", strength);
                });
                ui.gap(10).align(Align::Center).row(|ui| {
                    ui.width(70).caption("Quality");
                    ui.color(Tone::Accent).width(Length::Grow(1.)).height(16).progress("Quality", 0.3 + strength * 0.7);
                });
                ui.stepper("How many", &mut page.count, 1..=9);
                ui.check("Wrap it as a gift", &mut page.wrapped);
                ui.gap(10).row(|ui| {
                    let cost = price * page.count + if page.wrapped { 2 } else { 0 };
                    ui.primary().grow(1).disabled(cost > self.gold);
                    *buys |= ui.id("buy").button(format!("Buy for {cost}")).clicked();
                    if ui.width(100).button("Haggle").clicked() {
                        ui.color(Tone::Warn).toast("He shakes his head and polishes the counter");
                    }
                });
            });
        });
    }

    fn options(&self, ui: &mut Ui, page: &mut Page) {
        ui.width(618).gap(6).column(|ui| {
            ui.slider("Music", &mut page.music, 0.0..=1.);
            ui.toggle("Show hints", &mut page.hints);
            ui.toggle("Numbers when something is hit", &mut page.damage);
            ui.dropdown("How hard", &mut page.level, &["A walk", "An adventure", "A bad idea"]);
            ui.gap(18).row(|ui| {
                for (number, name) in ["Mouse", "Keys", "Gamepad"].into_iter().enumerate() {
                    ui.radio(name, &mut page.plays_with, number);
                }
            });
            ui.gap(10).row(|ui| {
                if ui.button("Reset").clicked() {
                    (page.music, page.hints, page.damage, page.level) = (0.7, true, false, 1);
                }
                if ui.danger().button("Delete the saved game").clicked() {
                    ui.color(Tone::Bad).toast("There is none in a demo");
                }
                if ui.color(Color::hex(0x1f7a6dff)).button("In a colour of its own").clicked() {
                    ui.color(Tone::Good).toast("Any colour will do");
                }
            });
        });
    }
}

impl Game for Demo {
    const NAME: &str = "ui-adventure";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Shop in the village".into();
        settings.theme = Some(&WOOD);
    }
    fn types(types: &mut Types) {
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let mut bag = vec![0; WARES.len()];
        (bag[0], bag[7], bag[9]) = (1, 3, 5);
        let page = Page {
            theme: 0,
            tab: 0,
            ware: 3,
            count: 1,
            wrapped: true,
            music: 0.7,
            hints: true,
            damage: false,
            level: 1,
            plays_with: 1,
        };
        Ok(Self { world: start.load("ui/adventure")?, page, gold: 240, bag, time: 0. })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        self.time += step.seconds;
        for command in step.commands {
            match command {
                Command::Page(page) => self.page = page.clone(),
                Command::Buy if self.price() <= self.gold => {
                    self.gold -= self.price();
                    self.bag[self.page.ware] += self.page.count;
                    self.page.count = 1;
                    step.sound("coin", ());
                }
                Command::Buy => {}
            }
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, _input: &Controls, _send: &mut Vec<Command>) {}

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        let (mut page, mut buys) = (self.page.clone(), false);
        // The settings name the first theme. Another one can be taken at any time.
        let theme = THEMES[page.theme].get();
        if ui.theme() != theme {
            ui.set_theme(theme.clone());
        }

        ui.hud(|ui| {
            // Whoever walks there: a face, life and what they can still cast.
            ui.anchor(Anchor::TopLeft).offset(18., 18.).padding(12).id("hero").panel(|ui| {
                ui.gap(12).align(Align::Center).row(|ui| {
                    ui.slot(100, |ui| {
                        ui.anchor(Anchor::Center);
                        icons::show(ui, "person", 42., Color::hex(0x3f86c0ff));
                    });
                    ui.gap(6).width(190).column(|ui| {
                        ui.strong().label("Hanna, level 12");
                        ui.color(Tone::Bad).height(16).progress("Life", 0.72);
                        ui.color(Color::hex(0x4a9be8ff)).height(16).progress("Magic", 0.45);
                    });
                });
            });
            ui.anchor(Anchor::TopRight).offset(18., 18.).padding_xy(18, 12).id("purse").panel(|ui| {
                ui.gap(8).align(Align::Center).row(|ui| {
                    icons::show(ui, "coin", 26., Color::hex(0xd9a02eff));
                    ui.strong().text_size(22).label(self.gold.to_string());
                });
            });
            ui.anchor(Anchor::Bottom).offset(0., 14.).gap(6).id("belt").row(|ui| {
                for (number, ware) in [(0, Some(0)), (1, Some(4)), (2, Some(7)), (3, Some(9)), (4, None), (5, None)] {
                    ui.width(54).height(54).selected(number == 0).slot(200 + number, |ui| {
                        if let Some((icon, tint, ..)) = ware.map(|ware: usize| WARES[ware]) {
                            ui.anchor(Anchor::Center);
                            icons::show(ui, icon, 32., Color::hex(tint));
                        }
                    });
                }
            });
        });

        let mut open = true;
        ui.max_width(760).modal("The Merchant", &mut open, |ui| {
            ui.gap(12).align(Align::Center).row(|ui| {
                ui.tabs("pages", &mut page.tab, &["Goods", "Settings"]);
                ui.spacer();
                for (number, name) in ["Wood", "Iron", "Royal", "Frost"].into_iter().enumerate() {
                    if ui.selected(page.theme == number).button(name).clicked() {
                        page.theme = number;
                    }
                }
            });
            match page.tab {
                0 => self.goods(ui, &mut page, &mut buys),
                _ => self.options(ui, &mut page),
            }
        });
        if page != self.page {
            send.push(Command::Page(page));
        }
        send.extend(buys.then_some(Command::Buy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_are_read_and_nothing_on_the_page_is_wrong() -> Result<()> {
        for theme in THEMES {
            let pictures = &theme.get().pictures;
            let parts = pictures.to_value();
            let there = parts.as_object().unwrap().values().filter(|part| part["at"][2].as_f64() > Some(0.)).count();
            assert_eq!(there, 21, "{}", pictures.image);
        }
        let mut play = Play::<Demo>::new(1)?;
        play.step(2).click("the-merchant/buy")?.step(2);
        assert_eq!((play.game().gold, play.game().bag[3]), (78, 1));
        let mut wrong = String::new();
        for theme in ["wood", "iron", "royal", "frost"] {
            play.click(theme)?.step(2);
            for tab in ["goods", "settings"] {
                play.click(tab)?.step(30);
                play.ui()?
                    .lines()
                    .filter(|line| line.contains("problem"))
                    .for_each(|line| wrong += &format!("{theme} {line}\n"));
            }
        }
        assert_eq!(wrong, "");
        play.check()
    }
}
