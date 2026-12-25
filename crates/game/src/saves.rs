//! The saved games of a player: the files, what a page wants to know about them, and a small picture of each.
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reflect, Value, serde_json};
use agentengine_render::{Format, Pixels, Texture, TextureKind};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Pixels of the picture of a saved game.
pub(crate) const PICTURE: [u32; 2] = [384, 216];
/// Pictures of saved games have names that begin so, and belong to no file below `assets`.
pub(crate) const PREFIX: &str = "saved:";
/// How often a page looks whether somebody has changed the folder.
const OFTEN: Duration = Duration::from_secs(1);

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

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |time| time.as_secs_f64())
}

/// Where the files go.
#[derive(Clone)]
enum Place {
    Folder(PathBuf),
    /// For tests, which must not see each other's, and for looks into the future.
    Memory(BTreeMap<String, Arc<Vec<u8>>>),
}

/// How a file was when it was read: its time and its length.
type Stamp = (Option<SystemTime>, u64);

#[derive(Clone)]
struct Known {
    stamp: Stamp,
    saved: Saved,
}

/// A picture in memory or in a file, read when somebody wants to see it.
#[derive(Clone, Debug)]
pub(crate) enum Shown {
    File(PathBuf),
    Pixels(Arc<crate::picture::Pixels>),
}

impl Shown {
    pub fn texture(&self) -> Result<Texture> {
        let read;
        let picture = match self {
            Self::Pixels(pixels) => &**pixels,
            Self::File(file) => {
                read = crate::picture::Pixels::read_png(file)?;
                &read
            }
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
        Self { place, known: BTreeMap::new(), pictures: BTreeMap::new(), looked: None }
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

    pub fn write(&mut self, name: &str, bytes: Vec<u8>) -> Result<()> {
        let saved = read(&plain(name), &bytes);
        let mut stamp = (None, bytes.len() as u64);
        match &mut self.place {
            Place::Memory(all) => drop(all.insert(plain(name), Arc::new(bytes))),
            Place::Folder(folder) => {
                let file = Self::file(folder, name);
                std::fs::create_dir_all(&*folder)?;
                // A crash while writing leaves the old one.
                let new = file.with_extension("tmp");
                std::fs::write(&new, bytes).and_then(|()| std::fs::rename(&new, &file)).map_err(|e| {
                    Fault::from(e).at(file.display().to_string(), 0).fix("check the disk and its permissions")
                })?;
                // That of the game before it.
                drop(std::fs::remove_file(file.with_extension("png")));
                stamp = stamp_of(&file);
            }
        }
        self.pictures.remove(&plain(name));
        self.known.insert(plain(name), Known { stamp, saved });
        Ok(())
    }
    /// Beside the file of that name.
    pub fn write_picture(&mut self, name: &str, picture: crate::picture::Pixels) -> Result<()> {
        let name = plain(name);
        let Some(known) = self.known.get_mut(&name) else { return Ok(()) };
        let shown = match &self.place {
            Place::Memory(_) => Shown::Pixels(Arc::new(picture)),
            Place::Folder(folder) => {
                let file = Self::file(folder, &name).with_extension("png");
                picture.write_png(&file)?;
                Shown::File(file)
            }
        };
        known.saved.picture = picture_of(&known.saved);
        self.pictures.insert(name, shown);
        Ok(())
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        match &self.place {
            Place::Memory(all) => all.get(&plain(name)).map(|bytes| bytes.to_vec()),
            Place::Folder(folder) => std::fs::read(Self::file(folder, name)).ok(),
        }
    }
    pub fn delete(&mut self, name: &str) -> Result<()> {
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
        if self.looked.is_none_or(|looked| looked.elapsed() > OFTEN && looked <= Instant::now()) {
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
            known.saved.picture = String::new();
            if picture.is_file() {
                known.saved.picture = picture_of(&known.saved);
                self.pictures.insert(name.clone(), Shown::File(picture));
            }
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
pub(crate) fn head(about: &Value) -> String {
    let about = if about.is_null() { String::new() } else { format!(",\"about\":{about}") };
    format!(",\"when\":{:.3}{about}", now())
}

/// A name of a save cannot leave its folder.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::json;

    fn bytes(level: &str) -> Vec<u8> {
        format!("{{\"game\":\"a\"{},\"state\":{{\"x\":1}}}}", head(&json!({"level": level}))).into_bytes()
    }

    #[test]
    fn a_page_sees_what_lies_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let mut saves = Saves::folder(folder.path().join("saves"));
        assert!(saves.list().is_empty());
        saves.write("auto", bytes("cellar")).unwrap();
        let picture = crate::picture::Pixels { width: 2, height: 1, rgba: vec![255; 8] };
        saves.write_picture("auto", picture).unwrap();
        std::fs::write(folder.path().join("saves/player.profile.json"), "{}").unwrap();
        std::fs::write(folder.path().join("saves/2.json"), "{\"game\":\"a\",\"sta").unwrap();
        // Another run of the program.
        let mut saves = Saves::folder(folder.path().join("saves"));
        let all = saves.list();
        assert_eq!((all.len(), all[0].name.as_str(), &all[0].about["level"]), (2, "auto", &json!("cellar")));
        assert!(all[0].ago < 60. && all[0].fault.is_empty() && all[1].fault.contains("damaged"), "{all:?}");
        assert_eq!(saves.pictures().into_keys().collect::<Vec<_>>(), [all[0].picture.clone()]);
        assert!(all[1].picture.is_empty());
        // The picture belongs to the file, and goes with it.
        saves.write("auto", bytes("roof")).unwrap();
        assert!(saves.list()[0].picture.is_empty() && !folder.path().join("saves/auto.png").exists());
        saves.fail("auto", "too old");
        assert_eq!(saves.list()[0].fault, "too old");
        saves.delete("auto").unwrap();
        saves.delete("2").unwrap();
        assert!(saves.list().is_empty() && saves.read("auto").is_none());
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
