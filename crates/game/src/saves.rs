//! The saved games of a player: the files, what a page wants to know about them, and a small picture of each.
//!
//! The text of a large game takes many times as long as a tick. So a tick only copies the game, and a [`Pen`] beside it
//! makes the text and writes the files.
use crate::crash::guard;
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reflect, Value, serde_json};
use agentengine_render::{Format, Pixels, Texture, TextureKind};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Pixels of the picture of a saved game.
pub(crate) const PICTURE: [u32; 2] = [384, 216];
/// Pictures of saved games have names that begin so, and belong to no file below `assets`.
pub(crate) const PREFIX: &str = "saved:";
/// How often a page looks whether somebody has changed the folder.
const OFTEN: Duration = Duration::from_secs(1);
/// So many files wait at most. Each can have a copy of the game in it. Who saves faster than that waits, as for a disk.
const MOST: usize = 6;

/// A saved game, for a page that lets the player choose one: [`ui.saved()`](crate::Pages::saved).
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Saved {
    /// For [`Step::load`](crate::Step::load) and [`Step::delete_save`](crate::Step::delete_save).
    pub name: String,
    /// What the game has said about it, see [`Step::save_with`](crate::Step::save_with).
    pub about: Value,
    /// When it was saved, in seconds since 1970. 0 if the file does not say it.
    pub when: f64,
    /// The seconds since then.
    pub ago: f64,
    /// For `Image::new(&saved.picture, 384, 216)`. Empty without one.
    pub picture: String,
    /// Why it cannot be loaded. Empty if nothing is known to be wrong.
    pub fault: String,
}

/// As exactly as a file has it.
pub(crate) fn now() -> f64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    time.as_millis() as f64 / 1000.
}

/// Makes the text of a saved game, on any thread and at any time: what it needs of the game is a copy.
pub(crate) type Make = Box<dyn FnOnce() -> Vec<u8> + Send>;

/// Where the files go.
#[derive(Clone)]
enum Place {
    Folder(PathBuf),
    /// For tests, which must not see each other's, and for looks into the future. Most are never read, so nobody makes
    /// their text before.
    Memory(BTreeMap<String, Arc<LazyLock<Vec<u8>, Make>>>),
}

/// How a file was when it was read: its time and its length.
type Stamp = (Option<SystemTime>, u64);

/// What became of a file that a pen has written.
struct Done {
    name: String,
    /// That of the saved game. A picture has none.
    stamp: Result<Option<Stamp>>,
}

/// Writes one file after the other on a thread beside the game. Whoever drops it waits for that, so a game that ends has
/// all its files.
#[derive(Default)]
struct Pen {
    /// The last one waits for the one before it, and has what became of all.
    last: Option<JoinHandle<Vec<Done>>>,
    waiting: usize,
}

impl Pen {
    /// `write` does not begin before everything else is written. One that is `beside` a file does not come without it.
    fn write(
        &mut self,
        name: String,
        beside: bool,
        write: impl FnOnce() -> Result<Option<Stamp>> + Send + 'static,
    ) -> Result<()> {
        let before = self.last.take();
        let work = move || {
            let mut all = before.map_or_else(Vec::new, |before| before.join().unwrap_or_default());
            if !(beside && all.iter().rfind(|done| done.name == name).is_some_and(|done| done.stamp.is_err())) {
                all.push(Done { name, stamp: guard(write).and_then(|done| done) });
            }
            all
        };
        let thread = std::thread::Builder::new().name("saves".into()).stack_size(agentengine_core::jobs::STACK);
        self.last = Some(thread.spawn(work)?);
        self.waiting += 1;
        Ok(())
    }
    /// What has become of everything, or nothing if it still writes and nobody wants to `wait`.
    fn take(&mut self, wait: bool) -> Vec<Done> {
        if !wait && self.last.as_ref().is_some_and(|last| !last.is_finished()) {
            return Vec::new();
        }
        self.waiting = 0;
        self.last.take().and_then(|last| last.join().ok()).unwrap_or_default()
    }
}
impl Drop for Pen {
    fn drop(&mut self) {
        self.take(true).into_iter().filter_map(|done| done.stamp.err()).for_each(|fault| eprintln!("{fault}"));
    }
}
/// What one has to write is no business of a copy.
impl Clone for Pen {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// Write the file of a saved game, whose picture is then that of the game before it.
fn put(file: &Path, bytes: &[u8]) -> Result<Stamp> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // A crash while writing leaves the old one.
    let new = file.with_extension("tmp");
    std::fs::write(&new, bytes)
        .and_then(|()| std::fs::rename(&new, file))
        .map_err(|e| Fault::from(e).at(file.display().to_string(), 0).fix("check the disk and its permissions"))?;
    drop(std::fs::remove_file(file.with_extension("png")));
    Ok(stamp_of(file))
}

#[derive(Clone)]
struct Known {
    stamp: Stamp,
    saved: Saved,
}

/// A picture that can still be on its way from the graphics card. Whoever needs it first waits for it.
pub(crate) type Coming = Arc<LazyLock<Result<crate::picture::Pixels>, MakePicture>>;
pub(crate) type MakePicture = Box<dyn FnOnce() -> Result<crate::picture::Pixels> + Send>;

/// A picture in memory or in a file, read when somebody wants to see it.
#[derive(Clone, Debug)]
pub(crate) enum Shown {
    File(PathBuf),
    Pixels(Coming),
    /// In place of the file that a game without a graphics card does not write. Its pages have the same room for it.
    Blank,
}

impl Shown {
    pub fn texture(&self) -> Result<Texture> {
        let read;
        let picture = match self {
            Self::Pixels(pixels) => (**pixels).as_ref().map_err(Fault::clone)?,
            Self::File(file) => {
                read = crate::picture::Pixels::read_png(file)?;
                &read
            }
            Self::Blank => return Ok(Texture::White),
        };
        let size = [picture.width, picture.height, 1];
        let bytes = picture.rgba.clone();
        Texture::mipmapped(Pixels { size, kind: TextureKind::D2, format: Format::Rgba8, bytes }, 1)
    }
}

#[derive(Clone)]
pub(crate) struct Saves {
    place: Place,
    /// Reading a large state takes a moment, so a file is only read again when it is another one.
    known: BTreeMap<String, Known>,
    pictures: BTreeMap<String, Shown>,
    looked: Option<Instant>,
    pen: Pen,
    /// Of files that could not be written, until somebody tells them.
    faults: Vec<Fault>,
}

/// The page and the session have the same.
pub(crate) fn shared(saves: Saves) -> Rc<RefCell<Saves>> {
    Rc::new(RefCell::new(saves))
}

impl Saves {
    pub fn folder(folder: PathBuf) -> Self {
        Self::at(Place::Folder(folder))
    }
    pub fn memory() -> Self {
        Self::at(Place::Memory(BTreeMap::new()))
    }
    fn at(place: Place) -> Self {
        let (known, pictures) = (BTreeMap::new(), BTreeMap::new());
        Self { place, known, pictures, looked: None, pen: Pen::default(), faults: Vec::new() }
    }
    /// For a copy of the game that looks into the future: it shows the same page, and writes nothing.
    pub fn branch(&self) -> Self {
        let looked = Some(Instant::now() + Duration::from_secs(3600));
        Self { known: self.known.clone(), pictures: self.pictures.clone(), looked, ..Self::memory() }
    }

    /// For somebody who comes back to this moment. The files of a player are nobody's business there.
    #[cfg(not(feature = "packaged"))]
    pub fn kept(&self) -> Self {
        if matches!(self.place, Place::Memory(_)) { self.clone() } else { Self::memory() }
    }

    fn file(folder: &Path, name: &str) -> PathBuf {
        folder.join(format!("{}.json", plain(name)))
    }

    /// It is in the list at once, and in its file soon after. See [`take_faults`](Self::take_faults).
    pub fn write(&mut self, saved: Saved, make: Make) {
        let name = plain(&saved.name);
        self.pictures.remove(&name);
        match &mut self.place {
            Place::Memory(all) => drop(all.insert(name.clone(), Arc::new(LazyLock::new(make)))),
            Place::Folder(folder) => {
                let file = Self::file(folder, &name);
                self.send(name.clone(), false, move || put(&file, &make()).map(Some));
            }
        }
        self.known.insert(name.clone(), Known { stamp: (None, 0), saved: Saved { name, ..saved } });
    }
    /// Beside the file of that name. Without a picture only the list has one, and no file is written.
    pub fn write_picture(&mut self, name: &str, picture: Option<&Coming>) {
        let name = plain(name);
        let Some(known) = self.known.get_mut(&name) else { return };
        known.saved.picture = picture_of(&known.saved);
        let shown = picture.map_or(Shown::Blank, |picture| Shown::Pixels(picture.clone()));
        self.pictures.insert(name.clone(), shown);
        if let (Place::Folder(folder), Some(picture)) = (&self.place, picture) {
            let file = Self::file(folder, &name).with_extension("png");
            let picture = picture.clone();
            let write = move || (**picture).as_ref().map_err(Fault::clone)?.write_png(&file).map(|()| None);
            self.send(name, true, write);
        }
    }
    fn send(&mut self, name: String, beside: bool, write: impl FnOnce() -> Result<Option<Stamp>> + Send + 'static) {
        self.settle(self.pen.waiting >= MOST);
        if let Err(fault) = self.pen.write(name, beside, write) {
            self.faults.push(fault);
        }
    }
    /// Learn what has become of the files, if they are all written or somebody has to `wait` for them.
    fn settle(&mut self, wait: bool) {
        for Done { name, stamp } in self.pen.take(wait) {
            match (stamp, self.known.get_mut(&name)) {
                (Ok(Some(stamp)), Some(known)) => known.stamp = stamp,
                (Ok(_), _) => {}
                (Err(fault), _) => {
                    self.faults.push(fault);
                    // The next look finds the one that was there before.
                    self.known.remove(&name);
                    self.looked = None;
                }
            }
        }
    }
    /// What could not be written, each once. With `wait` also what is still being written.
    pub fn take_faults(&mut self, wait: bool) -> Vec<Fault> {
        self.settle(wait);
        std::mem::take(&mut self.faults)
    }
    /// It waits for a file that is still being written.
    pub fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        self.settle(true);
        match &self.place {
            Place::Memory(all) => all.get(&plain(name)).map(|bytes| bytes.to_vec()),
            Place::Folder(folder) => std::fs::read(Self::file(folder, name)).ok(),
        }
    }
    pub fn delete(&mut self, name: &str) -> Result<()> {
        self.settle(true);
        let name = plain(name);
        self.known.remove(&name);
        self.pictures.remove(&name);
        match &mut self.place {
            Place::Memory(all) => drop(all.remove(&name)),
            Place::Folder(folder) => {
                let file = Self::file(folder, &name);
                drop(std::fs::remove_file(file.with_extension("png")));
                match std::fs::remove_file(&file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(Fault::from(e).at(file.display().to_string(), 0));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    /// It could not be loaded. A page tells it from now on, until the file is another one.
    pub fn fail(&mut self, name: &str, cause: &str) {
        if let Some(known) = self.known.get_mut(&plain(name)) {
            known.saved.fault = cause.into();
        }
    }

    /// All of them, the newest first.
    pub fn list(&mut self) -> Vec<Saved> {
        self.settle(self.looked.is_none());
        // While a file is being written the folder has less to tell than what is known.
        let quiet = self.pen.waiting == 0;
        if quiet && self.looked.is_none_or(|looked| looked.elapsed() > OFTEN && looked <= Instant::now()) {
            self.looked = Some(Instant::now());
            self.look();
        }
        let now = now();
        let mut all: Vec<Saved> = self.known.values().map(|known| known.saved.clone()).collect();
        all.iter_mut().for_each(|saved| saved.ago = (now - saved.when).max(0.));
        all.sort_by(|a, b| b.when.total_cmp(&a.when).then_with(|| a.name.cmp(&b.name)));
        all
    }
    fn look(&mut self) {
        let Place::Folder(folder) = &self.place else { return };
        let mut found = BTreeMap::new();
        for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = item.path();
            // The settings of the player lie here too, and have a dot in their name.
            let name = file.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".json"));
            let Some(name) = name.filter(|name| !name.contains('.')) else { continue };
            let stamp = stamp_of(&file);
            let known = self.known.remove(name).filter(|known| known.stamp == stamp);
            let known = known.unwrap_or_else(|| {
                let bytes = std::fs::read(&file).unwrap_or_default();
                Known { stamp, saved: read(name, &bytes) }
            });
            found.insert(name.to_owned(), known);
        }
        self.known = found;
        for (name, known) in &mut self.known {
            let picture = Self::file(folder, name).with_extension("png");
            let is_file = picture.is_file();
            if is_file {
                self.pictures.insert(name.clone(), Shown::File(picture));
            }
            let has_one = is_file || matches!(self.pictures.get(name), Some(Shown::Blank));
            known.saved.picture = if has_one { picture_of(&known.saved) } else { String::new() };
        }
        self.pictures.retain(|name, _| self.known.contains_key(name));
    }
    /// What the names in [`Saved::picture`] stand for.
    pub fn pictures(&self) -> BTreeMap<String, Shown> {
        let named =
            |(name, shown): (&String, &Shown)| Some((self.known.get(name)?.saved.picture.clone(), shown.clone()));
        self.pictures.iter().filter_map(named).collect()
    }
}

/// Another picture has another name, so that nobody shows the old one.
fn picture_of(saved: &Saved) -> String {
    format!("{PREFIX}{}@{}", saved.name, (saved.when * 1000.) as u64)
}

fn stamp_of(file: &Path) -> Stamp {
    std::fs::metadata(file).map_or((None, 0), |data| (data.modified().ok(), data.len()))
}

/// What a file says about itself. One that is damaged stays in the list, so that the player hears of it.
fn read(name: &str, bytes: &[u8]) -> Saved {
    let mut saved = Saved { name: name.into(), ..Saved::default() };
    match serde_json::from_slice::<Value>(bytes) {
        Ok(mut value) if value["state"].is_object() => {
            saved.when = value["when"].as_f64().unwrap_or(0.);
            saved.about = value["about"].take();
        }
        Ok(_) => saved.fault = "this is no saved game".into(),
        Err(e) => saved.fault = format!("the file is damaged: {e}"),
    }
    saved
}

/// What comes before the state in the file of a player.
pub(crate) fn head(about: &Value, when: f64) -> String {
    let about = if about.is_null() { String::new() } else { format!(",\"about\":{about}") };
    format!(",\"when\":{when:.3}{about}")
}

/// A name of a save cannot leave its folder.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::json;

    /// What takes a moment to write, as a large game does.
    fn save(saves: &mut Saves, name: &str, level: &str) {
        let saved = Saved { name: name.into(), about: json!({"level": level}), when: now(), ..Saved::default() };
        let head = head(&saved.about, saved.when);
        let make = move || {
            std::thread::sleep(Duration::from_millis(30));
            format!("{{\"game\":\"a\"{head},\"state\":{{\"x\":1}}}}").into_bytes()
        };
        saves.write(saved, Box::new(make));
    }

    /// A small picture of one color.
    fn picture(part: u8) -> Coming {
        let make = move || Ok(crate::picture::Pixels { width: 2, height: 1, rgba: vec![part; 8] });
        Arc::new(LazyLock::new(Box::new(make)))
    }

    #[test]
    fn a_page_sees_what_lies_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let mut saves = Saves::folder(folder.path().join("saves"));
        assert!(saves.list().is_empty());
        save(&mut saves, "auto", "cellar");
        saves.write_picture("auto", Some(&picture(255)));
        // The page has it at once, and a program that ends has written all of it.
        let first = saves.list();
        assert!(!folder.path().join("saves/auto.json").exists() && !first[0].picture.is_empty(), "{first:?}");
        drop(saves);
        std::fs::write(folder.path().join("saves/player.profile.json"), "{}").unwrap();
        std::fs::write(folder.path().join("saves/2.json"), "{\"game\":\"a\",\"sta").unwrap();
        // Another run of the program.
        let mut saves = Saves::folder(folder.path().join("saves"));
        let all = saves.list();
        assert_eq!((&all[0].about, all[0].when, &all[0].picture), (&first[0].about, first[0].when, &first[0].picture));
        assert_eq!((all.len(), all[0].name.as_str(), &all[0].about["level"]), (2, "auto", &json!("cellar")));
        assert!(all[0].ago < 60. && all[0].fault.is_empty() && all[1].fault.contains("damaged"), "{all:?}");
        assert_eq!(saves.pictures().into_keys().collect::<Vec<_>>(), [all[0].picture.clone()]);
        assert!(all[1].picture.is_empty());
        // The picture belongs to the file, and goes with it.
        save(&mut saves, "auto", "roof");
        assert!(saves.list()[0].picture.is_empty());
        // Whoever reads it waits for it.
        assert!(String::from_utf8(saves.read("auto").unwrap()).unwrap().contains("roof"));
        assert!(!folder.path().join("saves/auto.png").exists());
        saves.fail("auto", "too old");
        assert_eq!(saves.list()[0].fault, "too old");
        saves.delete("auto").unwrap();
        saves.delete("2").unwrap();
        assert!(saves.list().is_empty() && saves.read("auto").is_none());
    }

    #[test]
    fn files_are_written_one_after_the_other_and_one_that_fails_leaves_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let mut saves = Saves::folder(folder.path().to_owned());
        for level in 1..=2 * MOST {
            save(&mut saves, "auto", &level.to_string());
        }
        assert!(saves.pen.waiting <= MOST && saves.take_faults(true).is_empty());
        assert_eq!(saves.list()[0].about["level"], (2 * MOST).to_string());
        assert!(!folder.path().join("auto.tmp").exists());
        saves.write_picture("auto", Some(&picture(255)));
        assert!(saves.take_faults(true).is_empty());
        let before = std::fs::read(folder.path().join("auto.png")).unwrap();
        // Something is in the way of the new one.
        std::fs::create_dir(folder.path().join("auto.tmp")).unwrap();
        save(&mut saves, "auto", "never");
        saves.write_picture("auto", Some(&picture(0)));
        let faults = saves.take_faults(true);
        assert!(
            faults.len() == 1 && faults[0].fix.contains("disk") && faults[0].file.ends_with("auto.json"),
            "{faults:?}"
        );
        assert!(saves.take_faults(true).is_empty());
        let old = &saves.list()[0];
        assert_eq!((&old.about["level"], old.picture.is_empty()), (&json!((2 * MOST).to_string()), false));
        assert_eq!(std::fs::read(folder.path().join("auto.png")).unwrap(), before);
        // A game that cannot say what it is does not take the program with it.
        saves.write(Saved { name: "b".into(), ..Saved::default() }, Box::new(|| panic!("no words")));
        assert!(saves.take_faults(true)[0].cause.contains("no words"));
    }

    /// A game with a page, as a player uses it.
    #[derive(Clone, Reflect)]
    struct Diary {
        world: crate::world::World,
        pages: u32,
        seen: u32,
    }
    #[derive(Clone, Reflect)]
    enum Command {
        Write,
        Save(String),
        Load(String),
        Delete(String),
    }
    impl crate::Game for Diary {
        const NAME: &str = "diary";
        type Command = Command;
        fn new(start: &mut crate::Start) -> Result<Self> {
            let mut world = start.world();
            let lamp = world.spawn("lamp");
            world.with(lamp, crate::sprite::Shape2::circle(3.)).with(lamp, crate::world::Transform2::default());
            Ok(Self { world, pages: 0, seen: 0 })
        }
        fn step(&mut self, step: &mut crate::Step<Command>) {
            for command in step.commands {
                match command {
                    Command::Write => {
                        self.pages += 1;
                        step.keep("most", self.pages);
                    }
                    Command::Save(name) => step.save_with(name, json!({"pages": self.pages})),
                    Command::Load(name) => step.load(name),
                    Command::Delete(name) => step.delete_save(name),
                }
            }
        }
        fn world(&self) -> Option<&crate::world::World> {
            Some(&self.world)
        }
        fn world_mut(&mut self) -> Option<&mut crate::world::World> {
            Some(&mut self.world)
        }
        fn draw(&self, frame: &mut crate::Frame) {
            let all = Rect2 { position: Vec2::ZERO, size: frame.size };
            frame.rect(all, Color::hex(0xff0000ff));
        }
        fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
            use crate::Pages;
            for saved in ui.saved() {
                if !saved.picture.is_empty() {
                    ui.width(160).height(90).image(&Image::new(saved.picture.as_str(), 384, 216));
                }
                let text = format!("{} with {} {}", saved.name, saved.about["pages"], saved.fault);
                if ui.id(&saved.name).button(text).clicked() {
                    send.push(Command::Load(saved.name));
                }
            }
        }
    }
    use agentengine_canvas::Image;
    use agentengine_core::{Color, Rect2, Vec2};
    use agentengine_ui::Ui;

    #[test]
    fn a_game_is_written_beside_its_ticks_as_it_was_then() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut session = crate::session::Session::<Diary>::new(1, None, folder.path().to_owned())?;
        let mut tick = |all: Vec<Command>| {
            all.into_iter().for_each(|command| session.send(command));
            session.step();
            session.state.game.pages
        };
        assert_eq!(tick(vec![Command::Write, Command::Save("one".into())]), 1);
        // The game goes on while the file is written, and whoever loads it at once has all of it.
        assert_eq!(tick(vec![Command::Write]), 2);
        assert_eq!(tick(vec![Command::Write, Command::Load("one".into())]), 1);
        assert_eq!(tick(vec![Command::Write, Command::Save("two".into()), Command::Load("two".into())]), 2);
        let file = std::fs::read(folder.path().join(".x/saves/two.json"))?;
        let text: Value = serde_json::from_slice(&file).unwrap();
        assert_eq!((&text["state"], &text["about"]["pages"]), (&session.state.game.to_save(), &json!(2)));
        // One that cannot be written is told, soon or to whoever asks for the log.
        std::fs::create_dir(folder.path().join(".x/saves/two.tmp"))?;
        session.send(Command::Save("two".into()));
        session.step();
        session.look_at_saves(true);
        let told = session.log(session.tick);
        assert!(
            told.iter().any(|(_, event)| event["level"] == "error" && event.to_string().contains("disk")),
            "{told:?}"
        );
        Ok(())
    }

    /// Otherwise a click at a place hits something else.
    #[test]
    fn a_page_is_laid_out_without_a_graphics_card_as_with_one() -> Result<()> {
        use crate::host::Host;
        let pages = |card: fn(&mut Host<Diary>)| -> Result<[String; 3]> {
            let folder = tempfile::tempdir()?;
            let mut host = Host::new(crate::session::Session::new(1, None, folder.path().to_owned())?);
            card(&mut host);
            host.session.send(Command::Save("one".into()));
            host.step();
            let saves = host.session.saves.clone();
            let mut page = || -> Result<String> {
                saves.borrow_mut().looked = None;
                let page = host.other("ui", &json!({})).unwrap()?;
                // The name of a picture has the time in it.
                let words = page.as_str().unwrap_or_default().split_whitespace();
                Ok(words.filter(|word| !word.contains("saved:")).collect::<Vec<_>>().join(" "))
            };
            let (first, again) = (page()?, page()?);
            // Somebody has changed the file.
            std::fs::write(folder.path().join(".x/saves/one.json"), r#"{"about": {"pages": 7}, "state": {}}"#)?;
            Ok([first, again, page()?])
        };
        let (with, without) = (pages(Host::warm)?, pages(Host::without_card)?);
        assert_eq!(without, with);
        assert!(with[0] == with[1] && with[0].contains("image") && with[2].contains("one with 7"), "{with:?}");
        Ok(())
    }

    #[test]
    fn a_player_goes_on_where_they_have_saved() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut play = crate::Play::<Diary>::in_folder(folder.path(), 1, None)?;
        // A picture first, so that there is a graphics card for the small one.
        play.shot(folder.path().join("made/for/it/a.png"))?;
        play.send(Command::Write).send(Command::Save("one".into())).step(1).send(Command::Write).step(1);
        assert!(play.ui()?.contains("one with 1"), "{}", play.ui()?);
        play.click("one")?.step(1);
        assert_eq!((play.game().pages, play.kept::<u32>("most")?), (1, Some(2)));
        // The picture shows the scene, and nothing that the game draws over it.
        let file = folder.path().join("b.png");
        play.shot(&file)?;
        let shown = crate::picture::Pixels::read_png(&file)?;
        let at = |x: u32, y: u32| shown.rgba[((y * shown.width + x) * 4) as usize..][..3].to_vec();
        let (inside, beside) = (at(104, 69), at(640, 600));
        assert_eq!(beside, [255, 0, 0]);
        assert!(inside.iter().all(|part| *part > 200), "{inside:?}");
        play.send(Command::Delete("one".into())).step(1);
        assert!(!play.ui()?.contains("one with"));
        Ok(())
    }
}
