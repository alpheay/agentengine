//! Draws the pages of a small pretend game without a window.
//!
//! `cargo run --release -p agentengine-ui --example gallery -- pictures` writes them into a folder, with a contact
//! sheet. `-- cost` measures how long a frame takes.
mod scenes;

use agentengine_core::{Fault, Result, Vec2};
use agentengine_testkit::Image;
use agentengine_ui::*;
use scenes::{Game, Page, Stage};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("cost") => {
            cost();
            Ok(())
        }
        Some(folder) => pictures(Path::new(folder)),
        None => Err(Fault::new("nothing to do").fix("give it a folder for the pictures, or `cost`")),
    }
}

type Prepare = fn(&mut Stage, &mut Game);
/// What the player does before each picture.
const SHOTS: [(&str, Page, f32, Prepare); 12] = [
    ("menu", Page::Menu, 0.15, |stage, _| {
        stage.ui.input(Event::key(Key::Down));
    }),
    ("quit", Page::Menu, 0.15, |stage, game| {
        stage.ui.act("menu/quit", Act::Click).expect("it is there");
        stage.frame(|ui| game.describe(ui));
        stage.ui.input(Event::key(Key::Right));
    }),
    ("video", Page::Settings, 0.55, |stage, _| {
        let at = stage.center("settings/video/quality");
        stage.ui.input(Event::Pointer(at));
    }),
    ("dropdown", Page::Settings, 0.55, |stage, _| {
        stage.ui.act("settings/video/window", Act::Click).expect("it is there");
    }),
    ("audio", Page::Settings, 0.55, |stage, game| {
        game.tab = 1;
        stage.frame(|ui| game.describe(ui));
        stage.ui.act("audio/music", Act::Focus).expect("it is there");
    }),
    ("controls", Page::Settings, 0.55, |stage, game| {
        game.tab = 2;
        stage.frame(|ui| game.describe(ui));
        stage.ui.act("controls/interact", Act::Click).expect("it is there");
    }),
    ("player", Page::Settings, 0.55, |stage, game| {
        game.tab = 3;
        stage.frame(|ui| game.describe(ui));
        stage.ui.act("player/name", Act::Focus).expect("it is there");
        stage.ui.input(Event::chord(Key::Char('A'), Mods { command: true, ..Mods::default() }));
    }),
    ("inventory", Page::Inventory, 0.55, |stage, game| {
        let (from, to) = (stage.center("bag/slot-13"), stage.center("bag/slot-15"));
        stage.ui.input(Event::Pointer(from));
        stage.ui.input(Event::Button { button: Button::Left, down: true });
        stage.ui.input(Event::Pointer(from.lerp(to, 0.5)));
        stage.ui.input(Event::Pointer(to));
        stage.frame(|ui| game.describe(ui));
    }),
    ("item", Page::Inventory, 0.55, |stage, _| {
        stage.ui.act("bag/slot-8", Act::RightClick).expect("it is there");
    }),
    ("hud", Page::Hud, 0., |_, _| {}),
    ("wheel", Page::Hud, 0., |stage, game| {
        game.wheel = true;
        stage.frame(|ui| ui.color(Tone::Good).icon_before(Icon::Check).toast("Saved at the campfire"));
        stage.frame(|ui| game.describe(ui));
        stage.ui.input(Event::Stick(Vec2::new(0.9, -0.5)));
    }),
    ("journal", Page::Journal, 0.55, |stage, _| {
        stage.ui.act("journal/things/rows/5000", Act::Click).expect("it is there");
    }),
];

fn shoot(width: u32, height: u32, shot: usize) -> Result<(Image, Stage)> {
    let (_, page, dim, prepare) = SHOTS[shot];
    let mut stage = Stage::new(width, height);
    let mut game = Game::at(page);
    stage.frame(|ui| game.describe(ui));
    prepare(&mut stage, &mut game);
    for _ in 0..40 {
        stage.frame(|ui| game.describe(ui));
    }
    Ok((stage.picture(dim)?, stage))
}

fn pictures(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|e| Fault::new(format!("cannot make {}: {e}", folder.display())))?;
    let sizes = [(1280, 720), (2560, 1440), (540, 960)];
    let jobs: Vec<_> = sizes.iter().flat_map(|size| (0..SHOTS.len()).map(move |shot| (*size, shot))).collect();
    // No picture needs another one, so a few threads share them.
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![None; jobs.len()]);
    let work = || -> Result<()> {
        while let Some(((width, height), shot)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (image, stage) = shoot(*width, *height, *shot)?;
            let name = SHOTS[*shot].0;
            image.write_png(folder.join(format!("{name}-{width}.png")))?;
            let told: String =
                stage.ui.problems().iter().map(|problem| format!("{width}x{height} {name}: {problem}\n")).collect();
            let place = sizes.iter().position(|size| size.0 == *width).unwrap_or(0) * SHOTS.len() + shot;
            done.lock().expect("no thread has failed")[place] = Some((image, told));
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        threads.into_iter().try_for_each(|thread| thread.join().expect("a picture"))
    })?;
    let done: Vec<(Image, String)> = done.into_inner().expect("all threads are done").into_iter().flatten().collect();
    done.iter().for_each(|(_, told)| print!("{told}"));
    for ((width, height), shots) in sizes.iter().zip(done.chunks(SHOTS.len())) {
        let images: Vec<Image> = shots.iter().map(|(image, _)| image.clone()).collect();
        let columns = if width < height { 6 } else { 4 };
        Image::contact_sheet(&images, columns)?.write_png(folder.join(format!("sheet-{width}.png")))?;
    }
    Ok(())
}

/// Middle of many frames in microseconds: the description with layout and drawing, and the triangles after it.
fn cost() {
    let mut rows = 0;
    let list = |ui: &mut Ui| {
        ui.fill().row_height(30).list("rows", 10_000, |ui, row| {
            rows += 1;
            ui.row(|ui| {
                ui.width(18).icon(Icon::Star);
                ui.grow(1).label(format!("Row {row}"));
                let _ = ui.quiet().height(26).button("Buy");
            });
        });
    };
    let mut hud = Game::at(Page::Hud);
    let mut settings = Game::at(Page::Settings);
    let mut table = Game::at(Page::Journal);
    measure("HUD", |ui| hud.describe(ui));
    measure("settings page", |ui| settings.describe(ui));
    measure("table of 10,000 rows", |ui| table.describe(ui));
    measure("list of 10,000 rows", list);
    println!("rows of the list described per frame: {}", rows / (WARM + FRAMES));
}
const WARM: usize = 60;
const FRAMES: usize = 600;

fn measure(name: &str, mut describe: impl FnMut(&mut Ui)) {
    let mut stage = Stage::new(1920, 1080);
    let mut times: [Vec<f64>; 2] = Default::default();
    for frame in 0..WARM + FRAMES {
        // The pointer moves and the wheel turns, so that nothing can be kept from the last frame.
        let at = Vec2::new(600. + (frame * 7 % 700) as f32, 300. + (frame * 5 % 400) as f32);
        stage.ui.input(Event::Pointer(at));
        stage.ui.input(Event::Wheel(Vec2::new(0., if frame / 40 % 2 == 0 { -1. } else { 0.5 })));
        let start = Instant::now();
        stage.frame(&mut describe);
        let described = start.elapsed();
        let geometry = stage.tessellator.tessellate(&stage.canvas, stage.ui.view(), Some(&mut stage.fonts));
        std::hint::black_box(geometry.expect("geometry"));
        if frame >= WARM {
            times[0].push(described.as_secs_f64() * 1e6);
            times[1].push((start.elapsed() - described).as_secs_f64() * 1e6);
        }
    }
    let [[a, a99], [b, b99]] = times.map(|mut times| {
        times.sort_by(f64::total_cmp);
        [times[FRAMES / 2], times[FRAMES * 99 / 100]]
    });
    let widgets = stage.ui.tree().0.len();
    println!("{name}: interface {a:.0} us (99%: {a99:.0}), triangles {b:.0} us (99%: {b99:.0}), {widgets} widgets");
}
