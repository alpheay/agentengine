//! What a state is made with, beside itself: the folder of the game, the components and the scene files.
use crate::game::Game;
use crate::library::Library;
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
    /// There was a folder `assets` when the scenes were read.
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
            assets: folder.join("assets").is_dir(),
        };
        base.keep::<G>();
        Ok(base)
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

    /// All mistakes and warnings in the scene files.
    pub fn check(&self) -> Vec<Fault> {
        self.scenes.check(&self.types).into_iter().map(shown).collect()
    }

    /// The names that a game can start with: those of its code, then the scene files.
    pub fn names<G: Game>(&self) -> Vec<String> {
        let mut names = G::scenes();
        for file in self.scenes.scenes() {
            if !names.iter().any(|name| name == file) {
                names.push(file.to_owned());
            }
        }
        names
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
