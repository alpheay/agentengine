//! The files below `assets`, and what the engine makes by itself. The state and the pictures share it.
use crate::figures::Figures;
use crate::materials::Materials;
use crate::textures::{convert, own};
use agentengine_animation as animation;
use agentengine_assets::{Asset, Assets, Kind, Model, Numbers, Root, Sound, Text, Texture as Stored, Watcher, cook};
use agentengine_core::{Fault, Result};
use agentengine_reflect::closest;
use agentengine_render::Texture;
use agentengine_sprite::{Art, Image, Source, Text2};
use agentengine_world::World;
use std::cell::{Cell, Ref, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// A handle: all copies are the same shelf.
#[derive(Clone)]
pub struct Library(Rc<Shelf>);

struct Shelf {
    stock: Arc<Stock>,
    textures: RefCell<HashMap<String, Option<Texture>>>,
    /// To tell once.
    faults: RefCell<Vec<Fault>>,
    /// Goes up when a file has changed.
    version: Cell<u32>,
    art: RefCell<Option<Arc<Art>>>,
    fonts: RefCell<BTreeSet<String>>,
    /// The pictures of saved games, which are no assets.
    saved: RefCell<BTreeMap<String, crate::saves::Shown>>,
    /// What a name of a sound stands for, as long as no file changes.
    takes: RefCell<HashMap<String, Rc<[String]>>>,
    figures: RefCell<Option<Figures>>,
    /// The models that the physics has, and the version of the files at that time.
    #[cfg(feature = "physics")]
    given: RefCell<BTreeMap<String, u32>>,
    looked: Cell<Instant>,
    /// How many states were begun with it.
    began: Cell<u32>,
    /// Land that was made, and the pictures of heights behind it.
    land: RefCell<agentengine_land::Store>,
    heights: RefCell<BTreeMap<String, crate::ground::Heights>>,
    luts: RefCell<BTreeMap<String, Lut>>,
    /// The materials with a name, and the version of the files that they were read from.
    materials: RefCell<(Option<u32>, Rc<Materials>)>,
}

/// A table of colors and how many it has along a side. Nothing after a fault.
pub type Lut = Option<(Texture, f32)>;

const OFTEN: Duration = Duration::from_millis(100);

/// The files themselves. Sheets are read from any thread.
struct Stock {
    root: PathBuf,
    open: Mutex<(State, Option<Watcher>)>,
    /// What somebody has asked for, by kind and name, with the content that it got. The watcher itself only knows
    /// what is held, and nothing here holds the file once it is converted.
    used: Mutex<BTreeMap<(String, String), (Kind, Option<String>)>>,
    faults: Mutex<Vec<Fault>>,
    /// Texts that somebody tries out, in place of the files at these paths.
    drafts: Mutex<BTreeMap<String, String>>,
}

/// Opened when somebody asks for the first file, so a game without files does not wait for it.
enum State {
    Closed,
    Open(Assets),
    Absent,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stock {
    /// Files are cooked into `.x/assets`, or come from `assets.pack` beside a program for players.
    fn assets(&self) -> Option<Assets> {
        let mut open = lock(&self.open);
        if let State::Closed = open.0 {
            open.0 = match self.open(&mut open.1) {
                Ok(Some(assets)) => State::Open(assets),
                Ok(None) => State::Absent,
                Err(fault) => {
                    lock(&self.faults).push(fault);
                    State::Absent
                }
            };
        }
        match &open.0 {
            State::Open(assets) => Some(assets.clone()),
            _ => None,
        }
    }
    fn open(&self, watcher: &mut Option<Watcher>) -> Result<Option<Assets>> {
        if cfg!(feature = "packaged") {
            return pack();
        }
        let folder = self.root.join("assets");
        if !folder.is_dir() {
            return Ok(None);
        }
        let (out, roots) = (self.root.join(".x/assets"), vec![Root::new("", folder)]);
        std::fs::create_dir_all(&out)?;
        let assets = match cook(&roots, &out) {
            Ok(report) => {
                lock(&self.faults).extend(report.faults);
                Assets::open(&out)?
            }
            // A mistake in `assets.toml`: what was made before it is still good, and the watcher goes on from there.
            Err(fault) => match Assets::open(&out) {
                Ok(assets) => {
                    lock(&self.faults).push(fault);
                    assets
                }
                Err(_) => return Err(fault),
            },
        };
        match Watcher::start(assets.clone(), roots, out, &self.root, Vec::new()) {
            Ok(started) => *watcher = Some(started),
            Err(fault) => lock(&self.faults).push(fault),
        }
        Ok(Some(assets))
    }
    fn missing(&self, file: &str) -> Fault {
        Fault::new("there is no such file")
            .at(format!("assets/{file}"), 0)
            .fix(format!("put it into {}", self.root.join("assets").display()))
    }

    /// An asset by its path below `assets`, by the name of its file, or by that without the ending.
    fn find<T: Asset>(&self, name: &str) -> Result<(String, Arc<T>)> {
        let assets = self.assets().ok_or_else(|| self.missing(name))?;
        let alike = alike(&assets, T::KIND, name);
        self.note(&assets, T::KIND, name, &alike);
        match &alike[..] {
            [path] => Ok((path.clone(), assets.get(path)?)),
            [] => {
                let all = assets.list(T::KIND, "");
                let advice = closest(name, all.iter().map(String::as_str));
                let fault = self.missing(name);
                Err(if advice.is_empty() { fault } else { fault.fix(advice) })
            }
            [..] => {
                let fix = format!("write the whole path of one of them: {}", alike.join(", "));
                Err(Fault::new(format!("`{name}` is the name of several files")).fix(fix))
            }
        }
    }
    fn note(&self, assets: &Assets, kind: Kind, name: &str, alike: &[String]) {
        let key = (format!("{kind:?}"), name.to_owned());
        lock(&self.used).insert(key, (kind, content(assets, alike)));
    }
    /// Whether something that was asked for is another file now, or is there at last.
    fn has_changed(&self) -> bool {
        let State::Open(assets) = &lock(&self.open).0 else { return false };
        let used = lock(&self.used);
        used.iter().any(|((_, name), (kind, old))| content(assets, &alike(assets, *kind, name)) != *old)
    }
}

/// The paths that a name can stand for.
fn alike(assets: &Assets, kind: Kind, name: &str) -> Vec<String> {
    let mut all = assets.list(kind, "");
    if all.iter().any(|path| path == name) {
        return vec![name.to_owned()];
    }
    all.retain(|path| is_named(path, name));
    all
}
fn content(assets: &Assets, alike: &[String]) -> Option<String> {
    if let [path] = alike { assets.blob(path) } else { None }
}

/// `fox`, `fox.glb`, `animals/fox` and `animals/fox.glb` stand for `models/animals/fox.glb`.
fn is_named(path: &str, name: &str) -> bool {
    let ends = |path: &str| path.strip_suffix(name).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'));
    let dot = path.rfind('.').filter(|dot| !path[*dot..].contains('/'));
    !name.is_empty() && (ends(path) || dot.is_some_and(|dot| ends(&path[..dot])))
}

/// Images for sprites, with the sheets beside them.
struct Sheets(Arc<Stock>);
impl Source for Sheets {
    fn image(&self, path: &str) -> Result<Image> {
        match self.0.find::<Stored>(path) {
            Err(_) if path == "blocks" => Ok(crate::textures::blocks()),
            found => found.and_then(|(path, stored)| crate::textures::image(&path, &stored)),
        }
    }
    fn text(&self, path: &str) -> Result<Option<String>> {
        let own = || (path == "blocks.toml").then(|| crate::textures::BLOCKS.to_owned());
        if let Some(draft) = lock(&self.0.drafts).get(path) {
            return Ok(Some(draft.clone()));
        }
        let Some(assets) = self.0.assets() else { return Ok(own()) };
        let found: Vec<String> = assets.contains(path).then(|| path.to_owned()).into_iter().collect();
        self.0.note(&assets, Kind::Text, path, &found);
        found.first().map_or_else(|| Ok(own()), |path| assets.get::<Text>(path).map(|text| Some(text.0.clone())))
    }
}

/// What a library on another thread can have in common with this one.
#[derive(Clone)]
pub struct Common {
    stock: Arc<Stock>,
    land: agentengine_land::Store,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        let stock = Stock {
            root,
            open: Mutex::new((State::Closed, None)),
            used: Mutex::default(),
            faults: Mutex::default(),
            drafts: Mutex::default(),
        };
        Self::with(Common { stock: Arc::new(stock), land: Default::default() })
    }
    pub fn common(&self) -> Common {
        Common { stock: self.0.stock.clone(), land: self.0.land.borrow().clone() }
    }
    /// The files are only opened once, and land is only made once.
    pub fn with(Common { stock, land }: Common) -> Self {
        Self(Rc::new(Shelf {
            stock,
            textures: RefCell::default(),
            faults: RefCell::default(),
            version: Cell::new(0),
            art: RefCell::default(),
            fonts: RefCell::default(),
            saved: RefCell::default(),
            takes: RefCell::default(),
            figures: RefCell::default(),
            #[cfg(feature = "physics")]
            given: RefCell::default(),
            looked: Cell::new(Instant::now()),
            began: Cell::new(0),
            land: RefCell::new(land),
            heights: RefCell::default(),
            luts: RefCell::default(),
            materials: RefCell::default(),
        }))
    }
    /// A game that starts, or that begins again in another level. The playtest asks how many there were, for everybody
    /// waits a little for a level.
    pub(crate) fn begin(&self) {
        self.0.began.set(self.began() + 1);
    }
    pub(crate) fn began(&self) -> u32 {
        self.0.began.get()
    }
    pub fn version(&self) -> u32 {
        self.0.version.get()
    }
    /// Whether the physics has got a model as it is now.
    #[cfg(feature = "physics")]
    pub fn gave(&self, model: &str) -> bool {
        self.0.given.borrow().get(model) == Some(&self.version())
    }
    #[cfg(feature = "physics")]
    pub fn give(&self, model: &str) {
        self.0.given.borrow_mut().insert(model.into(), self.version());
    }
    pub fn fault(&self, fault: Fault) {
        self.0.faults.borrow_mut().push(fault);
    }
    pub fn take_faults(&self) -> Vec<Fault> {
        let mut faults = std::mem::take(&mut *self.0.faults.borrow_mut());
        faults.append(&mut lock(&self.0.stock.faults));
        faults
    }

    /// Take over changed files. Not while a recording runs: a clip can decide what comes next.
    pub fn poll(&self) {
        if self.0.looked.get().elapsed() < OFTEN {
            return;
        }
        self.0.looked.set(Instant::now());
        let changes = lock(&self.0.stock.open).1.as_ref().map(Watcher::poll).unwrap_or_default();
        changes.into_iter().for_each(|change| self.0.faults.borrow_mut().extend(change.faults));
        if self.0.stock.has_changed() {
            self.forget();
        }
    }
    /// The effects or graphs have changed, which are not cooked.
    pub fn refresh(&self) {
        self.forget();
    }
    /// Look at everything again.
    pub fn reload(&self) {
        *lock(&self.0.stock.open) = (State::Closed, None);
        self.forget();
    }
    fn forget(&self) {
        lock(&self.0.stock.used).clear();
        self.0.textures.borrow_mut().clear();
        *self.0.art.borrow_mut() = None;
        self.0.fonts.borrow_mut().clear();
        self.0.takes.borrow_mut().clear();
        *self.0.figures.borrow_mut() = None;
        self.0.heights.borrow_mut().clear();
        self.0.luts.borrow_mut().clear();
        self.0.version.set(self.version() + 1);
    }

    pub fn model(&self, file: &str) -> Option<Arc<Model>> {
        if file == "mannequin" {
            static OWN: OnceLock<Arc<Model>> = OnceLock::new();
            return Some(OWN.get_or_init(|| Arc::new(animation::mannequin().clone())).clone());
        }
        self.0.stock.find::<Model>(file).map_err(|fault| self.fault(fault)).ok().map(|(_, model)| model)
    }
    pub fn sound(&self, file: &str) -> Result<Arc<Sound>> {
        self.0.stock.find::<Sound>(file).map(|(_, sound)| sound)
    }

    /// Whether a name stands for a file with a sound, or for several.
    pub fn is_sound(&self, name: &str) -> bool {
        let Some(assets) = self.0.stock.assets() else { return false };
        let alike = alike(&assets, Kind::Sound, name);
        self.0.stock.note(&assets, Kind::Sound, name, &alike);
        !alike.is_empty()
    }
    /// Whether a name stands for a file that is decoded while it plays.
    pub fn is_stream(&self, name: &str) -> bool {
        self.0
            .stock
            .assets()
            .is_some_and(|assets| matches!(&alike(&assets, Kind::Sound, name)[..], [path] if path.ends_with(".ogg")))
    }
    /// The files `hit-1.ogg`, `hit-2.ogg` and so on for `hit`, by their numbers. A folder in the name has to fit.
    pub fn takes(&self, name: &str) -> Rc<[String]> {
        if let Some(known) = self.0.takes.borrow().get(name) {
            return known.clone();
        }
        let mut found = Vec::new();
        if let Some(assets) = self.0.stock.assets().filter(|_| !name.is_empty() && !name.contains('.')) {
            let number = |path: &str| {
                let (stem, _) = path.rsplit_once('.')?;
                let (own, number) = stem.rsplit_once('-')?;
                let fits = own.strip_suffix(name).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'));
                number.parse::<u32>().ok().filter(|_| fits)
            };
            found = assets.list(Kind::Sound, "").into_iter().filter_map(|path| Some((number(&path)?, path))).collect();
            found.sort();
            // The files themselves are watched once somebody plays them. This one is not there yet.
            let next = format!("{name}-{}", found.last().map_or(1, |(number, _)| number + 1));
            self.0.stock.note(&assets, Kind::Sound, &next, &[]);
        }
        let found: Rc<[String]> = found.into_iter().map(|(_, path)| path).collect();
        self.0.takes.borrow_mut().insert(name.into(), found.clone());
        found
    }

    /// `checker`, `grid`, `dots` or a file. A missing one is white.
    pub fn texture(&self, file: &str) -> Texture {
        if file.starts_with(crate::saves::PREFIX) {
            let saved = self.0.saved.borrow().get(file).cloned();
            return saved
                .and_then(|shown| shown.texture().map_err(|fault| self.fault(fault)).ok())
                .unwrap_or(Texture::White);
        }
        if let Some(known) = self.0.textures.borrow().get(file) {
            return known.clone().unwrap_or(Texture::White);
        }
        let (name, dyes) = crate::dye::read(file).unwrap_or((file, Vec::new()));
        let find = || self.0.stock.find::<Stored>(name).and_then(|(path, stored)| convert(&path, &stored, &dyes));
        let made = own(name).unwrap_or_else(find);
        let made = made.map_err(|fault| self.fault(fault)).ok();
        self.0.textures.borrow_mut().insert(file.into(), made.clone());
        made.unwrap_or(Texture::White)
    }

    /// A table of colors, from a `.cube` file.
    pub fn lut(&self, file: &str) -> Lut {
        if let Some(known) = self.0.luts.borrow().get(file) {
            return known.clone();
        }
        let made = self.0.stock.find::<Numbers>(file).and_then(|(path, table)| crate::textures::lut(&path, &table));
        let made = made.map_err(|fault| self.fault(fault)).ok();
        self.0.luts.borrow_mut().insert(file.into(), made.clone());
        made
    }

    /// Why there is no such texture, if there is none. It is not remembered, for a look at files that nobody shows.
    pub(crate) fn lacks_texture(&self, file: &str) -> Option<Fault> {
        let name = crate::dye::read(file).map_or(file, |(name, _)| name);
        match own(name) {
            Some(own) => own.err(),
            None => self.0.stock.find::<Stored>(name).err(),
        }
    }

    /// The pictures of saved games that a page can show now.
    pub(crate) fn show_saved(&self, pictures: BTreeMap<String, crate::saves::Shown>) {
        *self.0.saved.borrow_mut() = pictures;
    }

    /// Those of `assets/materials`.
    pub(crate) fn materials(&self) -> Rc<Materials> {
        let mut known = self.0.materials.borrow_mut();
        if known.0 != Some(self.version()) {
            let texts = self.texts(crate::materials::FOLDER).map_err(|fault| self.fault(fault)).unwrap_or_default();
            *known = (Some(self.version()), Rc::new(Materials::read(texts, &known.1)));
        }
        known.1.clone()
    }

    /// What remembers the land of all worlds that use these files.
    pub(crate) fn land(&self) -> std::cell::RefMut<'_, agentengine_land::Store> {
        self.0.land.borrow_mut()
    }
    pub(crate) fn heights(&self) -> std::cell::RefMut<'_, BTreeMap<String, crate::ground::Heights>> {
        self.0.heights.borrow_mut()
    }

    /// The images of sprites with their sheets.
    pub fn art(&self) -> Arc<Art> {
        let mut art = self.0.art.borrow_mut();
        art.get_or_insert_with(|| Arc::new(Art::new(Sheets(self.0.stock.clone())))).clone()
    }
    /// Around the head of a model as it rests, if it has such a bone.
    pub fn head(&self, model: &str) -> Option<agentengine_core::Aabb> {
        self.0.figures.borrow().as_ref()?.head(model, self)
    }
    /// The models and graphs of animators. See [`prepare`](Self::prepare).
    pub fn figures(&self) -> Ref<'_, animation::Library> {
        if self.0.figures.borrow().is_none() {
            *self.0.figures.borrow_mut() = Some(Figures::default());
        }
        Ref::map(self.0.figures.borrow(), |figures| {
            static NONE: OnceLock<animation::Library> = OnceLock::new();
            figures.as_ref().map_or_else(|| NONE.get_or_init(animation::Library::new), |figures| &figures.library)
        })
    }

    /// The same with whatever has come into the world since the last tick, so that an answer about a figure does not
    /// depend on whether its model was seen before.
    pub fn figures_of(&self, world: &World) -> Ref<'_, animation::Library> {
        self.0.figures.borrow_mut().get_or_insert_with(Figures::default).prepare(world, self);
        self.figures()
    }

    /// Load the models, graphs and fonts that the world names.
    pub fn prepare(&self, world: &World) {
        if world.first::<animation::Animator>().is_some() {
            let mut figures = self.0.figures.borrow_mut();
            figures.get_or_insert_with(Figures::default).prepare(world, self);
        }
        for (_, text) in world.all::<Text2>().filter(|(_, text)| !text.font.is_empty()) {
            if self.0.fonts.borrow_mut().insert(text.font.clone()) {
                let found = self.0.stock.find::<agentengine_assets::Font>(&text.font);
                let added = found.and_then(|(_, font)| self.art().add_font(&text.font, font.data.clone()));
                added.unwrap_or_else(|fault| self.fault(fault));
            }
        }
    }

    pub(crate) fn find<T: Asset>(&self, name: &str) -> Result<(String, Arc<T>)> {
        self.0.stock.find(name)
    }
    /// The path that a name stands for, if it is that of one file.
    pub(crate) fn path(&self, kind: Kind, name: &str) -> Option<String> {
        let mut alike = alike(&self.0.stock.assets()?, kind, name);
        alike.pop().filter(|_| alike.is_empty())
    }
    pub(crate) fn assets(&self) -> Option<Assets> {
        self.0.stock.assets()
    }
    pub(crate) fn list(&self, kind: Kind, prefix: &str) -> Vec<String> {
        self.0.stock.assets().map(|assets| assets.list(kind, prefix)).unwrap_or_default()
    }
    /// All TOML files in a folder below `assets`: the name without folder and ending, the path, and the text. They
    /// are read directly, so that a change counts at once and a game with nothing else cooks nothing.
    pub fn texts(&self, folder: &str) -> Result<Vec<(String, String, String)>> {
        self.texts_with(folder, "toml")
    }
    /// The same for files with another ending.
    pub fn texts_with(&self, folder: &str, ending: &str) -> Result<Vec<(String, String, String)>> {
        let ending = format!(".{ending}");
        let name = |path: &str| path[folder.len() + 1..].trim_end_matches(&ending).to_owned();
        if cfg!(feature = "packaged") {
            let Some(assets) = pack()? else { return Ok(Vec::new()) };
            let all = assets.list(Kind::Text, &format!("{folder}/")).into_iter().filter(|path| path.ends_with(&ending));
            return all.map(|path| Ok((name(&path), path.clone(), assets.get::<Text>(&path)?.0.clone()))).collect();
        }
        let mut found = Vec::new();
        let assets = self.0.stock.root.join("assets");
        walk(&assets.join(folder), 8, &ending[1..], &mut |file, _| {
            let Ok(path) = file.strip_prefix(&assets) else { return };
            let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
            found.push((parts.join("/"), file.to_owned()));
        });
        found.sort();
        let drafts = lock(&self.0.stock.drafts);
        let read = |(path, file): (String, PathBuf)| {
            if let Some(draft) = drafts.get(&path) {
                return Ok((name(&path), path, draft.clone()));
            }
            let text = std::fs::read_to_string(&file).map_err(|e| Fault::from(e).at(format!("assets/{path}"), 0))?;
            Ok((name(&path), path, text))
        };
        found.into_iter().map(read).collect()
    }

    /// Use another text than the file has, until the file is written or `None` comes. [`refresh`](Self::refresh) shows it.
    pub fn draft(&self, path: &str, text: Option<String>) {
        let mut drafts = lock(&self.0.stock.drafts);
        match text {
            Some(text) => drop(drafts.insert(path.to_owned(), text)),
            None => drop(drafts.remove(path)),
        }
    }
    /// The files below `assets` that [`draft`](Self::draft) can stand for: everything in TOML that is no scene.
    pub fn drafts(&self) -> Vec<String> {
        let mut found = Vec::new();
        if cfg!(feature = "packaged") {
            return found;
        }
        let assets = self.0.stock.root.join("assets");
        let folders = [crate::effects::FOLDER, crate::figures::FOLDER, crate::sound::MUSIC, crate::ground::FOLDER];
        walk(&assets, 8, "toml", &mut |file, _| {
            let Ok(path) = file.strip_prefix(&assets) else { return };
            let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
            // Beside an image are its clips.
            let sheet = ["png", "jpg", "ktx2"].iter().any(|ending| file.with_extension(ending).is_file());
            if sheet || parts.len() > 1 && folders.contains(&&*parts[0]) {
                found.push(parts.join("/"));
            }
        });
        found.sort();
        found
    }
}

/// What a file of these folders says, or all that is wrong in it.
pub use agentengine_world::read_file as read;

/// Every file with this ending in a folder and those below.
pub fn walk(folder: &Path, depth: usize, ending: &str, visit: &mut dyn FnMut(&Path, &std::fs::Metadata)) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, Ok(data)) = (item.path(), item.metadata()) else { continue };
        if data.is_dir() && depth > 0 {
            walk(&path, depth - 1, ending, visit);
        } else if path.extension().is_some_and(|own| own == ending) {
            visit(&path, &data);
        }
    }
}

/// `assets.pack` of a program for players. It is opened once, for the scenes and for everything else.
pub fn pack() -> Result<Option<Assets>> {
    static PACK: OnceLock<Result<Option<Assets>>> = OnceLock::new();
    let open = || {
        let pack = crate::args::beside().map(|folder| folder.join("assets.pack")).filter(|pack| pack.is_file());
        pack.map(Assets::open).transpose()
    };
    PACK.get_or_init(open).clone()
}

#[test]
fn a_missing_file_is_told_and_the_patterns_need_none() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path().to_owned());
    for name in ["checker", "grid", "dots"] {
        assert_eq!(library.texture(name).size(), [256, 256]);
    }
    assert!(library.take_faults().is_empty());
    assert!(matches!(library.texture("wood.png"), Texture::White));
    library.texture("wood.png");
    let faults = library.take_faults();
    assert_eq!((faults.len(), faults[0].file.as_str()), (1, "assets/wood.png"));
}

#[test]
fn a_name_stands_for_all_its_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let wav = |file: &str| {
        let path = folder.path().join("assets").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, crate::sound::wav(8000, &[0; 80])).unwrap();
    };
    ["a/hit-1.wav", "a/hit-10.wav", "a/hit-2.wav", "a/hit.wav", "a/white-1.wav", "hit-x.wav"].into_iter().for_each(wav);
    wav("deep/b/hop-1.wav");
    let library = Library::new(folder.path().to_owned());
    assert_eq!(*library.takes("b/hop"), ["deep/b/hop-1.wav"]);
    library.0.looked.set(Instant::now() - OFTEN);
    library.poll();
    assert_eq!(library.version(), 0, "nothing has changed");
    assert_eq!(*library.takes("hit"), ["a/hit-1.wav", "a/hit-2.wav", "a/hit-10.wav"]);
    assert_eq!(library.takes("a/hit").len(), 3);
    assert!(library.takes("b/hit").is_empty() && library.takes("hit.wav").is_empty() && library.takes("it").is_empty());
}

#[test]
fn a_file_is_found_by_its_name() {
    assert!(is_named("models/fox.glb", "fox") && is_named("models/fox.glb", "fox.glb") && is_named("fox.glb", "fox"));
    assert!(!is_named("models/fox.glb", "models") && !is_named("models/red_fox.glb", "fox"));
    let deep = "sounds/board/dice.ogg";
    assert!(
        ["dice", "dice.ogg", "board/dice", "board/dice.ogg", "sounds/board/dice"]
            .iter()
            .all(|name| is_named(deep, name))
    );
    assert!(["card/dice", "oard/dice", "board", "ogg", ""].iter().all(|name| !is_named(deep, name)));
}
