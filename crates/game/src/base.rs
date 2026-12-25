//! What a state is made with, beside itself: the folder of the game, the components and the scene files.
use crate::game::{Game, Settings};
use crate::library::{self, Library};
use agentengine_assets::{Kind, Text};
use agentengine_core::{Fault, Result};
use agentengine_scene::Scenes;
use agentengine_world::{Types, World};
use std::any::TypeId;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Base {
    pub folder: PathBuf,
    pub types: Arc<Types>,
    pub scenes: Arc<Scenes>,
    pub library: Library,
    /// Of the settings.
    pub title: Arc<str>,
    /// There was a folder `assets` when the scenes were read.
    assets: bool,
}

/// What bases on several threads have in common.
#[derive(Clone)]
pub(crate) struct Common {
    pub folder: PathBuf,
    types: Arc<Types>,
    scenes: Arc<Scenes>,
    library: library::Common,
    title: Arc<str>,
    assets: bool,
}

thread_local! {
    /// Of the last session on this thread, for a recording that is checked: it has nobody else to ask.
    static KNOWN: RefCell<Vec<(TypeId, Base)>> = const { RefCell::new(Vec::new()) };
}

impl Base {
    pub fn open<G: Game>(folder: &Path) -> Result<Self> {
        let mut types = Types::new();
        crate::look::types(&mut types);
        G::types(&mut types);
        let base = Self {
            folder: folder.to_owned(),
            types: Arc::new(types),
            scenes: Arc::new(read(folder)?),
            library: Library::new(folder.to_owned()),
            title: Settings::of::<G>().title.into(),
            assets: folder.join("assets").is_dir(),
        };
        // Whoever opens it asks for the mistakes with `check`.
        base.read_files();
        base.keep::<G>();
        Ok(base)
    }

    /// Take over the files of the game's own kinds, see [`Types::files`], and tell what is wrong in them.
    pub fn read_files(&self) -> Vec<Fault> {
        let mut faults = Vec::new();
        for folder in self.types.folders() {
            match self.library.texts_with(folder, self.types.ending_of_files(folder)) {
                Ok(texts) => {
                    let texts: Vec<_> =
                        texts.into_iter().map(|(name, path, text)| [name, format!("assets/{path}"), text]).collect();
                    faults.extend(self.types.take_files(folder, &texts));
                }
                Err(fault) => faults.push(fault),
            }
        }
        faults.extend(self.types.mistakes_in_files());
        faults
    }

    pub fn common(&self) -> Common {
        let Self { folder, types, scenes, library, title, assets } = self.clone();
        Common { folder, types, scenes, library: library.common(), title, assets }
    }
    pub fn with<G: Game>(common: Common) -> Self {
        let Common { folder, types, scenes, library, title, assets } = common;
        let base = Self { folder, types, scenes, library: Library::with(library), title, assets };
        base.keep::<G>();
        base
    }

    fn keep<G: Game>(&self) {
        KNOWN.with_borrow_mut(|known| {
            known.retain(|(game, _)| *game != TypeId::of::<G>());
            known.push((TypeId::of::<G>(), self.clone()));
        });
    }

    /// Without a session before, the files come from the present folder, where cargo starts tests.
    pub fn known<G: Game>() -> Result<Self> {
        let known = KNOWN.with_borrow(|known| {
            known.iter().find(|(game, _)| *game == TypeId::of::<G>()).map(|(_, base)| base.clone())
        });
        known.map_or_else(|| Self::open::<G>(&std::env::current_dir()?), Ok)
    }

    /// Read the scene files anew, for a state that is made anew.
    pub fn again<G: Game>(&self) -> Result<Self> {
        let assets = self.folder.join("assets").is_dir();
        let base = Self { scenes: Arc::new(read(&self.folder)?), assets, ..self.clone() };
        base.keep::<G>();
        Ok(base)
    }

    /// Bring what has changed in the scene files into a world that lives. After a mistake everything is as before.
    pub fn reload<G: Game>(&mut self, world: Option<&mut World>) -> Result<Vec<agentengine_scene::Change>, Vec<Fault>> {
        let one = |fault: Fault| vec![shown(fault)];
        if !self.assets {
            // Nothing in the world can come from a file.
            *self = self.again::<G>().map_err(one)?;
            return Ok(Vec::new());
        }
        let edits = self.scenes.edits().map_err(one)?;
        if edits.is_empty() {
            return Ok(Vec::new());
        }
        let mut empty = None;
        let world = world.unwrap_or_else(|| empty.insert(World::with_types((*self.types).clone())));
        let mut scenes = Scenes::clone(&self.scenes);
        let changes = scenes.reload(world, &edits).map_err(|all| all.into_iter().map(shown).collect::<Vec<_>>())?;
        self.scenes = Arc::new(scenes);
        self.keep::<G>();
        Ok(changes)
    }

    /// All mistakes and warnings in the scene files, and in those of the game's own kinds, which it reads again.
    pub fn check(&self) -> Vec<Fault> {
        let mut faults = self.read_files();
        faults.extend(self.types.taken().map(|(name, [engine, own])| {
            let cause = format!("warning: the component `{name}` is `{own}`, and no longer `{engine}`: scenes and pieces that mean the one of the engine get the other");
            Fault::new(cause).fix(format!("give yours another name: `#[component(name = \"my_{name}\")]`"))
        }));
        faults.extend(self.scenes.check(&self.types).into_iter().map(shown));
        faults
    }

    /// The names that the game takes care of itself: those of its code and of its own kinds of files.
    pub fn own_names<G: Game>(&self) -> Vec<String> {
        let mut names = G::scenes();
        for file in self.types.scenes() {
            if !names.contains(&file) {
                names.push(file);
            }
        }
        names
    }

    /// The names that a game can start with: its own, then the scene files.
    pub fn names<G: Game>(&self) -> Vec<String> {
        let mut names = self.own_names::<G>();
        for file in self.scenes.scenes() {
            if !names.iter().any(|name| name == file) {
                names.push(file.to_owned());
            }
        }
        names
    }

    /// Scenes that are a part of others.
    pub fn included(&self) -> Vec<String> {
        self.scenes.included().into_iter().map(str::to_owned).collect()
    }

    pub fn has_scene(&self, name: &str) -> bool {
        self.scenes.scenes().any(|own| own == name)
    }

    pub fn world(&self) -> World {
        World::with_types((*self.types).clone())
    }
}

/// With the path from the folder of the game, and not from `assets`.
pub(crate) fn shown(mut fault: Fault) -> Fault {
    if Scenes::owns(&fault.file) {
        fault.file.insert_str(0, "assets/");
    }
    fault
}

/// No files are no mistake: a small game has none.
fn read(folder: &Path) -> Result<Scenes> {
    if cfg!(feature = "packaged") {
        let mut texts = Vec::new();
        if let Some(assets) = crate::library::pack()? {
            for path in assets.list(Kind::Text, "") {
                let text = assets.get::<Text>(&path)?;
                texts.push((path, text.0.clone()));
            }
        }
        return Ok(Scenes::from_texts(texts));
    }
    let assets = folder.join("assets");
    if assets.is_dir() { Scenes::open(assets) } else { Ok(Scenes::from_texts::<String, String>([])) }
}
