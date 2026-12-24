//! The pages of a game that does not exist. The example, its timing and the tests share them.
use agentengine_canvas::{Canvas, Fonts, Tessellator, rasterize};
use agentengine_core::{Color, Rect2, Result, Vec2};
use agentengine_testkit::Image;
use agentengine_ui::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Menu,
    Settings,
    Inventory,
    Hud,
    Journal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub name: &'static str,
    pub icon: Icon,
    pub count: u32,
    pub tone: Tone,
    pub about: &'static str,
}
const fn item(name: &'static str, icon: Icon, count: u32, tone: Tone, about: &'static str) -> Option<Item> {
    Some(Item { name, icon, count, tone, about })
}

pub struct Game {
    pub page: Page,
    pub tab: usize,
    pub quality: usize,
    pub window: usize,
    pub scale: f32,
    pub sync: bool,
    pub rays: bool,
    pub grain: bool,
    pub master: f32,
    pub music: f32,
    pub effects: f32,
    pub voices: bool,
    pub jump: Binding,
    pub interact: Binding,
    pub invert: bool,
    pub speed: f32,
    pub name: String,
    pub notes: String,
    pub level: u8,
    pub lives: u32,
    /// The first 4 are worn, the next 24 are carried.
    pub items: Vec<Option<Item>>,
    pub picked: usize,
    pub health: f32,
    pub stamina: f32,
    pub quit: bool,
    pub quits: bool,
    pub played: u32,
    pub sort: (usize, bool),
    pub row: Option<usize>,
    /// The wheel with weapons is open.
    pub wheel: bool,
    pub weapon: usize,
}

impl Default for Game {
    fn default() -> Self {
        let mut items = vec![None; 28];
        items[0] = item("Warden's blade", Icon::Sword, 1, Tone::Accent, "Glows when wolves are near.");
        items[1] = item("Oak shield", Icon::Shield, 1, Tone::Plain, "Scratched, but it holds.");
        items[4] = item("Red draught", Icon::Potion, 3, Tone::Bad, "Heals 40 health over 5 seconds.");
        items[5] = item("Moss tonic", Icon::Potion, 1, Tone::Good, "Stamina comes back twice as fast.");
        items[6] = item("Old map", Icon::Map, 1, Tone::Plain, "Somebody marked a cave in the north.");
        items[8] = item("Cellar key", Icon::Key, 1, Tone::Warn, "Cold, even in summer.");
        items[11] = item("Silver coin", Icon::Coin, 128, Tone::Plain, "Good in every village.");
        items[13] = item("Storm shard", Icon::Bolt, 2, Tone::Accent, "Hums before the rain.");
        items[17] = item("Star flower", Icon::Star, 7, Tone::Warn, "The healer pays well for them.");
        Self {
            page: Page::Menu,
            tab: 0,
            quality: 2,
            window: 1,
            scale: 1.,
            sync: true,
            rays: false,
            grain: true,
            master: 0.8,
            music: 0.55,
            effects: 0.7,
            voices: true,
            jump: Binding::Key(Key::Space),
            interact: Binding::Key(Key::Char('e')),
            invert: false,
            speed: 1.2,
            name: "Rowan".into(),
            notes: "The bridge is out.\nAsk the miller about the northern path.".into(),
            level: 1,
            lives: 3,
            items,
            picked: 4,
            health: 0.72,
            stamina: 0.45,
            quit: false,
            quits: false,
            played: 0,
            sort: (0, true),
            row: Some(2),
            wheel: false,
            weapon: 1,
        }
    }
}

impl Game {
    pub fn at(page: Page) -> Self {
        Self { page, ..Self::default() }
    }

    pub fn describe(&mut self, ui: &mut Ui) {
        match self.page {
            Page::Menu => self.menu(ui),
            Page::Settings => self.settings(ui),
            Page::Inventory => self.inventory(ui),
            Page::Hud => {
                self.hud(ui);
                self.weapons(ui);
            }
            Page::Journal => self.journal(ui),
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        ui.anchor(Anchor::Left).offset(40, 0).width(340).gap(4).on_picture().id("menu").column(|ui| {
            ui.caption("A tale of the northern woods");
            ui.title("Emberwood");
            ui.space(22);
            if ui.autofocus().menu_item("Continue").clicked() {
                self.page = Page::Hud;
            }
            if ui.menu_item("New game").clicked() {
                self.played += 1;
                self.page = Page::Hud;
            }
            let _ = ui.disabled(true).menu_item("Load game");
            if ui.menu_item("Settings").clicked() {
                self.page = Page::Settings;
            }
            if ui.menu_item("Quit").clicked() || ui.back() {
                self.quit = true;
            }
        });
        ui.anchor(Anchor::BottomLeft).offset(40, 0).gap(22).on_picture().row(|ui| {
            ui.prompt(Key::Enter, Pad::A, "Choose");
            ui.prompt(Key::Escape, Pad::B, "Quit");
        });
        ui.anchor(Anchor::BottomRight).on_picture().row(|ui| ui.caption("Version 0.4"));
        ui.max_width(420).modal("Quit the game?", &mut self.quit, |ui| {
            ui.color(Tone::Muted).paragraph("Your last campfire was 4 minutes ago. What happened since then is lost.");
            ui.space(4);
            ui.justify(Justify::End).row(|ui| {
                if ui.autofocus().button("Stay").clicked() {
                    ui.close();
                }
                if ui.danger().button("Quit").clicked() {
                    self.quits = true;
                    ui.close();
                }
            });
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.anchor(Anchor::Center).width(Length::Part(1.)).max_width(760).height(Length::Part(1.)).max_height(600);
        ui.id("settings").panel(|ui| {
            ui.align(Align::Center).row(|ui| {
                ui.heading("Settings");
                ui.spacer();
                if ui.quiet().icon_button(Icon::Close, "Close").clicked() || ui.back() {
                    self.page = Page::Menu;
                }
            });
            let tabs = ["Video", "Audio", "Controls", "Player"];
            let tab = ui.tabs("pages", &mut self.tab, &tabs);
            ui.divider();
            ui.grow(1).gap(4).id(tabs[tab]).scroll(|ui| match tab {
                0 => {
                    ui.dropdown("Window", &mut self.window, &["Window", "Without borders", "Full screen"]);
                    ui.dropdown("Quality", &mut self.quality, &["Low", "Medium", "High", "Ultra"]);
                    ui.step(0.05).slider("Resolution", &mut self.scale, 0.5..=1.0);
                    ui.tip("Prevents torn pictures, but reacts a little later.")
                        .toggle("Vertical sync", &mut self.sync);
                    ui.disabled(true).toggle("Ray tracing", &mut self.rays);
                    ui.toggle("Film grain", &mut self.grain);
                }
                1 => {
                    ui.slider("Master", &mut self.master, 0.0..=1.0);
                    ui.slider("Music", &mut self.music, 0.0..=1.0);
                    ui.slider("Effects", &mut self.effects, 0.0..=1.0);
                    ui.toggle("Voices", &mut self.voices);
                }
                2 => {
                    ui.binding("Jump", &mut self.jump);
                    ui.binding("Interact", &mut self.interact);
                    ui.step(0.1).unit("x").slider("Look speed", &mut self.speed, 0.2..=3.0);
                    ui.toggle("Invert up and down", &mut self.invert);
                }
                _ => {
                    ui.placeholder("Your name").text_field("Name", &mut self.name);
                    ui.number("Lives", &mut self.lives, 1..=99);
                    ui.stepper("Slots", &mut self.picked, 0..=27);
                    ui.space(6);
                    ui.gap(4).wrap().row(|ui| {
                        for (i, name) in ["Story", "Normal", "Hard"].into_iter().enumerate() {
                            ui.radio(name, &mut self.level, i as u8);
                        }
                    });
                    ui.height(96).text_area("Notes", &mut self.notes);
                }
            });
            ui.divider();
            ui.row(|ui| {
                if ui.quiet().hold(0.6).tip("Hold it").button("Reset").clicked() {
                    *self = Self { page: self.page, tab: self.tab, ..Self::default() };
                    ui.color(Tone::Good).toast("Everything is as it was at first");
                }
                ui.spacer();
                if ui.primary().min_width(120).button("Done").clicked() {
                    self.page = Page::Menu;
                }
            });
        });
    }

    fn slot(&mut self, ui: &mut Ui, i: usize, empty: Option<Icon>) {
        let thing = self.items[i];
        ui.selected(self.picked == i && thing.is_some());
        if let Some(icon) = empty {
            ui.icon_before(icon);
        }
        let slot = ui.slot(i as u64, |ui| {
            if let Some(thing) = thing {
                ui.anchor(Anchor::Center).width(34).color(thing.tone).icon(thing.icon);
                if thing.count > 1 {
                    ui.anchor(Anchor::BottomRight).offset(6, 3).text_size(13).strong().label(thing.count.to_string());
                }
            }
        });
        if slot.clicked() || slot.focused() && thing.is_some() {
            self.picked = i;
        }
        if let Some(from) = slot.dropped() {
            self.items.swap(from as usize, i);
            self.picked = i;
        }
        if let Some(thing) = thing {
            ui.tooltip(&slot, |ui| {
                ui.strong().label(thing.name);
                ui.color(Tone::Muted).text_size(14).paragraph(thing.about);
            });
            ui.context_menu(&slot, |ui| {
                if ui.icon_before(Icon::Check).menu_item("Use").clicked() {
                    self.items[i] = (thing.count > 1).then_some(Item { count: thing.count - 1, ..thing });
                }
                if ui.color(Tone::Bad).icon_before(Icon::Trash).menu_item("Throw away").clicked() {
                    self.items[i] = None;
                }
            });
        }
    }

    fn inventory(&mut self, ui: &mut Ui) {
        ui.anchor(Anchor::Center).width(Length::Part(1.)).max_width(940).height(Length::Part(1.)).max_height(560);
        ui.id("bag").panel(|ui| {
            ui.align(Align::Center).row(|ui| {
                ui.heading("Inventory");
                ui.spacer();
                ui.width(20).color(Tone::Warn).icon(Icon::Coin);
                ui.strong().label("128");
                ui.space(10);
                if ui.quiet().icon_button(Icon::Close, "Close").clicked() || ui.back() {
                    self.page = Page::Hud;
                }
            });
            ui.divider();
            ui.grow(1).scroll(|ui| {
                ui.wrap().gap(26).row(|ui| {
                    ui.width(250).grow(1).gap(12).column(|ui| {
                        ui.caption("Worn");
                        ui.gap(8).row(|ui| {
                            for (i, icon) in
                                [Icon::Sword, Icon::Shield, Icon::Heart, Icon::Star].into_iter().enumerate()
                            {
                                self.slot(ui, i, Some(icon));
                            }
                        });
                        ui.space(6);
                        for (name, value, part, tone) in [
                            ("Health", "72 / 100", self.health, Tone::Bad),
                            ("Stamina", "45 / 100", self.stamina, Tone::Good),
                            ("Weight", "18 / 40 kg", 0.45, Tone::Muted),
                        ] {
                            ui.gap(5).id(format!("{name} row")).column(|ui| {
                                ui.row(|ui| {
                                    ui.text_size(14).label(name);
                                    ui.spacer();
                                    ui.text_size(14).color(Tone::Muted).label(value);
                                });
                                ui.color(tone).height(8).progress(name, part);
                            });
                        }
                    });
                    ui.gap(12).column(|ui| {
                        ui.caption("Carried");
                        ui.gap(8).grid(6, |ui| {
                            for i in 4..28 {
                                self.slot(ui, i, None);
                            }
                        });
                    });
                });
            });
            ui.divider();
            ui.min_height(44).align(Align::Center).gap(14).row(|ui| match self.items[self.picked] {
                Some(thing) => {
                    ui.width(28).color(thing.tone).icon(thing.icon);
                    ui.grow(1).gap(2).column(|ui| {
                        ui.strong().label(thing.name);
                        ui.color(Tone::Muted).text_size(14).label(thing.about);
                    });
                    ui.prompt(Key::Enter, Pad::A, "Move");
                }
                None => ui.color(Tone::Muted).label("Nothing chosen"),
            });
        });
    }

    fn hud(&mut self, ui: &mut Ui) {
        let narrow = ui.size().x < 900.;
        ui.id("hud").hud(|ui| {
            ui.anchor(Anchor::TopLeft).width(260).gap(7).column(|ui| {
                ui.gap(8).align(Align::Center).row(|ui| {
                    ui.strong().label("Rowan");
                    ui.badge("12");
                });
                ui.color(Tone::Bad).height(14).progress("Health", self.health);
                ui.color(Tone::Good).width(190).height(8).progress("Stamina", self.stamina);
            });
            ui.anchor(Anchor::TopRight).align(Align::End).gap(12).column(|ui| {
                ui.canvas(168, 168, minimap);
                ui.width(250).padding(14).gap(4).background(Color::hex(0x0b1014d8)).radius(10).id("quest").panel(
                    |ui| {
                        ui.color(Tone::Accent).text_size(13).strong().label("The quiet mill");
                        ui.text_size(14).paragraph("Find out why the wheel stopped turning.");
                        ui.space(2);
                        ui.gap(8).align(Align::Center).row(|ui| {
                            ui.width(16).color(Tone::Good).icon(Icon::Check);
                            ui.color(Tone::Muted).text_size(14).label("Talk to the miller");
                        });
                        ui.gap(8).align(Align::Center).row(|ui| {
                            ui.width(16).color(Tone::Muted).icon(Icon::Target);
                            ui.text_size(14).label("Look below the wheel  0/1");
                        });
                    },
                );
            });
            ui.anchor(Anchor::Bottom).align(Align::Center).gap(16).column(|ui| {
                ui.rich(&[Run::new("Press "), Run::key(self.interact), Run::new(" to open the door")]);
                ui.gap(6).row(|ui| {
                    for i in 0..6 {
                        let thing = self.items[[0, 4, 5, 13, 2, 3][i]];
                        ui.selected(i == 0).width(54).height(54).id(format!("quick {}", i + 1)).slot(
                            100 + i as u64,
                            |ui| {
                                if let Some(thing) = thing {
                                    ui.anchor(Anchor::Center).width(28).color(thing.tone).icon(thing.icon);
                                    if thing.count > 1 {
                                        ui.anchor(Anchor::BottomRight)
                                            .offset(5, 2)
                                            .text_size(12)
                                            .strong()
                                            .label(thing.count.to_string());
                                    }
                                }
                            },
                        );
                    }
                });
            });
            ui.anchor(Anchor::BottomLeft).offset(0, if narrow { 130 } else { 0 }).gap(3).column(|ui| {
                ui.text_size(14).color(Tone::Muted).label("The rain is getting stronger.");
                ui.text_size(14).label("Picked up 2 storm shards.");
            });
            ui.anchor(Anchor::BottomRight).align(Align::End).gap(0).column(|ui| {
                ui.text_size(34).heading("24");
                ui.color(Tone::Muted).text_size(14).label("Arrows");
            });
        });
    }

    fn weapons(&mut self, ui: &mut Ui) {
        ui.max_width(420).modal("Weapon", &mut self.wheel, |ui| {
            let wheel = ui.align_self(Align::Center).autofocus().radial(
                "weapons",
                &mut self.weapon,
                &["Blade", "Bow", "Torch", "Axe", "Spear", "Sling"],
            );
            if wheel.clicked() {
                ui.color(Tone::Good).toast("The bow is ready");
                ui.close();
            }
        });
    }

    fn journal(&mut self, ui: &mut Ui) {
        ui.anchor(Anchor::Center).width(Length::Part(1.)).max_width(1000).height(Length::Part(1.)).max_height(600);
        ui.id("journal").panel(|ui| {
            ui.heading("Journal");
            ui.grow(1).align(Align::Stretch).gap(24).row(|ui| {
                // There is not enough room for both in a narrow window.
                if ui.size().x < 700. {
                    return self.things(ui);
                }
                ui.width(230).gap(2).id("places").scroll(|ui| {
                    ui.open(true).branch("Woods", |ui| {
                        ui.open(true).branch("Mill", |ui| {
                            let _ = ui.selectable("Wheel", true);
                            let _ = ui.selectable("Cellar", false);
                        });
                        ui.branch("Camp", |ui| ui.label("Nothing"));
                    });
                    ui.branch("Coast", |ui| ui.label("Nothing"));
                });
                self.things(ui);
            });
        });
    }

    fn things(&mut self, ui: &mut Ui) {
        let up = |i: usize| (self.sort.0 == i).then_some(self.sort.1);
        let columns = [
            Column::new("Name").sorted(up(0)),
            Column::new("Kind").width(110).sorted(up(1)),
            Column::new("Price").width(80).right().sorted(up(2)),
        ];
        let kinds = [("Herb", Icon::Star), ("Weapon", Icon::Sword), ("Drink", Icon::Potion)];
        let row = |row: usize| if self.sort.1 { row } else { 9_999 - row };
        let used = ui.grow(1).table("things", &columns, 10_000, self.row, |ui, line, column| {
            let n = row(line);
            let (kind, icon) = kinds[n % 3];
            match column {
                0 => {
                    ui.width(18).color(Tone::Muted).icon(icon);
                    ui.label(format!("{kind} number {}", n + 1));
                }
                1 => ui.color(Tone::Muted).label(kind),
                _ => ui.label((n * 37 % 900 + 5).to_string()),
            }
        });
        if let Some(column) = used.header {
            self.sort = (column, self.sort.0 != column || !self.sort.1);
        }
        self.row = used.row.or(self.row);
    }
}

/// A map that the game draws itself.
fn minimap(canvas: &mut Canvas, size: Vec2) {
    let (middle, radius) = (size * 0.5, size.x * 0.5 - 1.);
    canvas.draw_circle(middle, radius, Color::hex(0x0b1014c8), true, -1., true);
    let path = [(-0.7, 0.4), (-0.3, 0.25), (0., 0.05), (0.2, -0.3), (0.1, -0.75)];
    let path: Vec<Vec2> = path.iter().map(|(x, y)| middle + Vec2::new(*x, *y) * f64::from(radius)).collect();
    canvas.draw_polyline(&path, Color::hex(0xc9b48a88), 5., true);
    canvas.draw_circle(middle + Vec2::new(26., -34.), 4., Color::hex(0xf2b04bff), true, -1., true);
    let arrow = [(0., -8.), (6., 7.), (0., 3.5), (-6., 7.)];
    let arrow: Vec<Vec2> = arrow.iter().map(|(x, y)| middle + Vec2::new(*x, *y)).collect();
    canvas.draw_colored_polygon(&arrow, Color::hex(0xeef2f3ff), &[], None);
    canvas.draw_circle(middle, radius, Color::hex(0xffffff38), false, 1.5, true);
}

/// Something behind the interface, in place of a game: hills in the evening.
pub fn backdrop(canvas: &mut Canvas, size: Vec2, dim: f32) {
    let shade = |hex: u32| Color::hex(hex << 8 | 255).lerp(Color::hex(0x080c10ff), f64::from(dim));
    let all = |y0: f32, y1: f32, a: Color, b: Color, canvas: &mut Canvas| {
        let corners = [Vec2::new(0., y0), Vec2::new(size.x, y0), Vec2::new(size.x, y1), Vec2::new(0., y1)];
        canvas.draw_primitive(&corners, &[a, a, b, b], &[], None);
    };
    let horizon = size.y * 0.62;
    all(0., horizon, shade(0x1b2c3d), shade(0xc47f52), canvas);
    all(horizon, size.y, shade(0xc47f52), shade(0x2a2f30), canvas);
    let sun = Vec2::new(size.x * 0.7, size.y * 0.47);
    for k in 0..12 {
        let glow = Color { a: 0.035, ..Color::hex(0xffd9a0ff).lerp(Color::BLACK, f64::from(dim)) };
        canvas.draw_circle(sun, size.y * (0.04 + 0.022 * k as f32), glow, true, -1., true);
    }
    canvas.draw_circle(sun, size.y * 0.04, shade(0xffe3b5), true, -1., true);
    for (layer, (base, color)) in [(0.55, 0x7a5a55), (0.66, 0x45474c), (0.8, 0x1f2a2b)].into_iter().enumerate() {
        let steps = 48;
        let mut points = vec![Vec2::new(0., size.y)];
        for k in 0..=steps {
            let x = k as f32 / steps as f32;
            let at = x * (5. + 3. * layer as f32) + layer as f32 * 1.7;
            // Without a wave from the standard library, which differs between computers.
            let wave = |t: f32| 1. - 4. * (t.rem_euclid(1.) - 0.5) * (t.rem_euclid(1.) - 0.5) * 2.;
            let y = base - 0.07 * wave(at * 0.31) - 0.025 * wave(at * 1.13 + 0.4);
            points.push(Vec2::new(x * size.x, y * size.y));
        }
        points.push(Vec2::new(size.x, size.y));
        canvas.draw_colored_polygon(&points, shade(color), &[], None);
    }
}

/// Everything that a frame needs.
pub struct Stage {
    pub ui: Ui,
    pub fonts: Fonts,
    pub canvas: Canvas,
    pub tessellator: Tessellator,
    pub screen: Screen,
}
impl Stage {
    pub fn new(width: u32, height: u32) -> Self {
        let mut fonts = Fonts::new().expect("the built-in symbols");
        let faces = Faces::bundled(&mut fonts).expect("the fonts are part of the crate");
        Self {
            ui: Ui::new(faces),
            fonts,
            canvas: Canvas::default(),
            tessellator: Tessellator::default(),
            screen: Screen::new(width, height, 0.),
        }
    }
    /// One frame, 1/60 of a second after the last one.
    pub fn frame(&mut self, describe: impl FnMut(&mut Ui)) {
        self.canvas.clear();
        self.ui.frame(&self.screen, &mut self.fonts, &mut self.canvas, describe).expect("a frame");
        self.screen.time += 1. / 60.;
    }
    /// The last frame as a picture, over the backdrop.
    pub fn picture(&mut self, dim: f32) -> Result<Image> {
        let (width, height) = (self.screen.size.x as u32, self.screen.size.y as u32);
        let mut rgba = vec![255; (width * height * 4) as usize];
        let mut behind = Canvas::default();
        backdrop(&mut behind, self.screen.size, dim);
        for (canvas, view) in [(&behind, Default::default()), (&self.canvas, self.ui.view())] {
            let geometry = self.tessellator.tessellate(canvas, view, Some(&mut self.fonts))?;
            rasterize(geometry, width as usize, height as usize, &mut rgba, &self.fonts.atlases, |_| None)?;
        }
        Ok(Image { width, height, rgba })
    }
    pub fn center(&self, path: &str) -> Vec2 {
        let rect: Rect2 = self.ui.get(path).expect("the widget exists").rect;
        rect.get_center() * f64::from(self.screen.scale())
    }
}
