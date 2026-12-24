//! The files below `assets`, and what the engine makes by itself. The state and the pictures share it.
use crate::figures::Figures;
use crate::textures::{convert, own};
use agentengine_animation as animation;
use agentengine_assets::{Asset, Assets, Kind, Model, Root, Sound, Text, Texture as Stored, Watcher, cook};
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
    figures: RefCell<Option<Figures>>,
    /// The models that the physics has, and the version of the files at that time.
    #[cfg(feature = "physics")]
    given: RefCell<BTreeMap<String, u32>>,
    looked: Cell<Instant>,
}

const OFTEN: Duration = Duration::from_millis(100);

/// The files themselves. Sheets are read from any thread.
struct Stock {
    root: PathBuf,
    open: Mutex<(State, Option<Watcher>)>,
    /// What somebody has asked for, by kind and name, with the content that it got. The watcher itself only knows
    /// what is held, and nothing here holds the file once it is converted.
    used: Mutex<BTreeMap<(String, String), (Kind, Option<String>)>>,
    faults: Mutex<Vec<Fault>>,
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
        lock(&self.faults).extend(cook(&roots, &out)?.faults);
        let assets = Assets::open(&out)?;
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

/// `fox` and `fox.glb` stand for `models/fox.glb`.
fn is_named(path: &str, name: &str) -> bool {
    let file = path.rsplit_once('/').map_or(path, |(_, file)| file);
    file == name || file.rsplit_once('.').is_some_and(|(stem, _)| stem == name)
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
        let Some(assets) = self.0.assets() else { return Ok(own()) };
        let found: Vec<String> = assets.contains(path).then(|| path.to_owned()).into_iter().collect();
        self.0.note(&assets, Kind::Text, path, &found);
        found.first().map_or_else(|| Ok(own()), |path| assets.get::<Text>(path).map(|text| Some(text.0.clone())))
    }
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        let stock =
            Stock { root, open: Mutex::new((State::Closed, None)), used: Mutex::default(), faults: Mutex::default() };
        Self(Rc::new(Shelf {
            stock: Arc::new(stock),
            textures: RefCell::default(),
            faults: RefCell::default(),
            version: Cell::new(0),
            art: RefCell::default(),
            fonts: RefCell::default(),
            figures: RefCell::default(),
            #[cfg(feature = "physics")]
            given: RefCell::default(),
            looked: Cell::new(Instant::now()),
        }))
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
        *self.0.figures.borrow_mut() = None;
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

    /// `checker`, `grid`, `dots` or a file. A missing one is white.
    pub fn texture(&self, file: &str) -> Texture {
        if let Some(known) = self.0.textures.borrow().get(file) {
            return known.clone().unwrap_or(Texture::White);
        }
        let made = own(file)
            .unwrap_or_else(|| self.0.stock.find::<Stored>(file).and_then(|(path, stored)| convert(&path, &stored)));
        let made = made.map_err(|fault| self.fault(fault)).ok();
        self.0.textures.borrow_mut().insert(file.into(), made.clone());
        made.unwrap_or(Texture::White)
    }

    /// The images of sprites with their sheets.
    pub fn art(&self) -> Arc<Art> {
        let mut art = self.0.art.borrow_mut();
        art.get_or_insert_with(|| Arc::new(Art::new(Sheets(self.0.stock.clone())))).clone()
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
    pub(crate) fn list(&self, kind: Kind, prefix: &str) -> Vec<String> {
        self.0.stock.assets().map(|assets| assets.list(kind, prefix)).unwrap_or_default()
    }
    /// All TOML files in a folder below `assets`: the name without folder and ending, the path, and the text. They
    /// are read directly, so that a change counts at once and a game with nothing else cooks nothing.
    pub fn texts(&self, folder: &str) -> Result<Vec<(String, String, String)>> {
        let name = |path: &str| path[folder.len() + 1..].trim_end_matches(".toml").to_owned();
        if cfg!(feature = "packaged") {
            let Some(assets) = pack()? else { return Ok(Vec::new()) };
            let all = assets.list(Kind::Text, &format!("{folder}/")).into_iter().filter(|path| path.ends_with(".toml"));
            return all.map(|path| Ok((name(&path), path.clone(), assets.get::<Text>(&path)?.0.clone()))).collect();
        }
        let mut found = Vec::new();
        let assets = self.0.stock.root.join("assets");
        walk(&assets.join(folder), 8, &mut |file, _| {
            let Ok(path) = file.strip_prefix(&assets) else { return };
            let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
            found.push((parts.join("/"), file.to_owned()));
        });
        found.sort();
        let read = |(path, file): (String, PathBuf)| {
            let text = std::fs::read_to_string(&file).map_err(|e| Fault::from(e).at(format!("assets/{path}"), 0))?;
            Ok((name(&path), path, text))
        };
        found.into_iter().map(read).collect()
    }
}

/// Every TOML file in a folder and those below.
pub fn walk(folder: &Path, depth: usize, visit: &mut dyn FnMut(&Path, &std::fs::Metadata)) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, Ok(data)) = (item.path(), item.metadata()) else { continue };
        if data.is_dir() && depth > 0 {
            walk(&path, depth - 1, visit);
        } else if path.extension().is_some_and(|ending| ending == "toml") {
            visit(&path, &data);
        }
    }
}

/// `assets.pack` beside the program. It is opened once, for the scenes and for everything else.
pub fn pack() -> Result<Option<Assets>> {
    static PACK: OnceLock<Result<Option<Assets>>> = OnceLock::new();
    let open = || {
        let exe = std::env::current_exe()?;
        let pack = exe.parent().map(|folder| folder.join("assets.pack")).filter(|pack| pack.is_file());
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
fn a_file_is_found_by_its_name() {
    assert!(is_named("models/fox.glb", "fox") && is_named("models/fox.glb", "fox.glb") && is_named("fox.glb", "fox"));
    assert!(!is_named("models/fox.glb", "models") && !is_named("models/red_fox.glb", "fox"));
}
