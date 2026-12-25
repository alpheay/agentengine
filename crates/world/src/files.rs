//! Files of a kind that the program has made up itself: things, talks, tasks.
use crate::{Types, World};
use agentengine_core::{Fault, table};
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, Value, closest};
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::sync::{Arc, PoisonError, RwLock};

/// All files of one folder, by name: `world.files::<Item>().get("sword")`. It is a map in the order of the names. Who
/// holds it goes on with the same values when a file changes.
pub struct Files<T>(Arc<BTreeMap<String, T>>);

impl<T> Clone for Files<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T> Default for Files<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}
impl<T> Deref for Files<T> {
    type Target = BTreeMap<String, T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T> Files<T> {
    /// The same as `get`, with a fault that names the closest one.
    pub fn find(&self, name: &str) -> Result<&T, Fault> {
        self.get(name).ok_or_else(|| {
            Fault::new(format!("there is no file for `{name}`")).fix(closest(name, self.keys().map(String::as_str)))
        })
    }
}

type Held = Arc<dyn Any + Send + Sync>;
/// Makes the new ones out of name, path and text of each, and of what was there before.
type Read = Arc<dyn Fn(&Held, &[[String; 3]]) -> (Held, Vec<Fault>) + Send + Sync>;

/// One kind of files. All copies share what was read, so every world of a game sees a change.
#[derive(Clone)]
pub(crate) struct Shelf {
    id: TypeId,
    held: Arc<RwLock<Held>>,
    names: Arc<RwLock<BTreeSet<String>>>,
    read: Read,
    ending: &'static str,
    about: About,
    check: Option<fn(&World) -> Vec<Fault>>,
    scenes: bool,
}

/// What an agent is told about a kind of files.
#[derive(Clone, Copy)]
enum About {
    Shape(fn(&mut Shapes) -> Shape),
    Text(&'static str),
}

/// What a TOML file says, or all that is wrong in it, each with its line.
pub fn read_file<T: Reflect>(path: &str, text: &str) -> Result<T, Vec<Fault>> {
    let value: Value = table::parse(path, text)?;
    let mut reader = Reader::strict();
    let made = T::from_value(&value, &mut reader);
    let mut problems = table::Problems::default();
    for problem in reader.take_problems() {
        // A key that does not exist is in the file all the same, and leads to the line.
        let at = problem.path.split('/').map(str::to_owned).chain(problem.key).filter(|key| !key.is_empty());
        problems.at(at.collect::<Vec<_>>().join("."), problem.cause, problem.fix);
    }
    let faults = problems.faults(path, text);
    match made {
        Some(made) if faults.is_empty() => Ok(made),
        _ if faults.is_empty() => Err(vec![Fault::new("the file cannot be read").at(path, 0)]),
        _ => Err(faults),
    }
}

fn read<T: Clone + Send + Sync + 'static>(
    before: &Held,
    texts: &[[String; 3]],
    read: impl Fn(&str, &str) -> Result<T, Vec<Fault>>,
) -> (Held, Vec<Fault>) {
    let before = before.downcast_ref::<BTreeMap<String, T>>();
    let (mut all, mut faults) = (BTreeMap::new(), Vec::new());
    for [name, path, text] in texts {
        match read(path, text) {
            Ok(made) => drop(all.insert(name.clone(), made)),
            Err(wrong) => {
                faults.extend(wrong);
                // As it was before the mistake.
                all.extend(before.and_then(|all| all.get(name)).map(|old| (name.clone(), old.clone())));
            }
        }
    }
    (Arc::new(all), faults)
}

impl Types {
    /// A kind of files of the game's own: every `assets/<folder>/*.toml` is one `T`, by the name of the file. The game
    /// reads them before the first state is made and again when one changes, tells what is wrong in them, and has them
    /// at [`World::files`]. They are no part of the state, so a recording needs the files that it was made with.
    ///
    /// Panics if another type has this folder.
    pub fn files<T: Reflect + Clone + Send + Sync + 'static>(&mut self, folder: &'static str) -> &mut Self {
        self.shelve::<T>(folder, "toml", About::Shape(T::describe), read_file::<T>)
    }
    /// The same for texts that are no TOML, such as talks or maps: every `assets/<folder>/*.<ending>` is one `T`, which
    /// `read` makes out of its path and its text. `about` tells how such a file is written, and `agentengine describe
    /// <folder>` shows it. A build for players has files that end with `txt`, `csv`, `json` or `toml`.
    ///
    /// ```
    /// # use agentengine_core::Fault;
    /// # use agentengine_world::Types;
    /// #[derive(Clone)]
    /// struct Poem(Vec<String>);
    ///
    /// fn read(path: &str, text: &str) -> Result<Poem, Vec<Fault>> {
    ///     let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    ///     if lines.is_empty() { Err(vec![Fault::new("this poem says nothing").at(path, 1)]) } else { Ok(Poem(lines)) }
    /// }
    /// Types::new().texts::<Poem>("poems", "txt", "Each line is one of the poem.", read);
    /// ```
    pub fn texts<T: Clone + Send + Sync + 'static>(
        &mut self,
        folder: &'static str,
        ending: &'static str,
        about: &'static str,
        read: fn(&str, &str) -> Result<T, Vec<Fault>>,
    ) -> &mut Self {
        self.shelve::<T>(folder, ending, About::Text(about), read)
    }
    fn shelve<T: Clone + Send + Sync + 'static>(
        &mut self,
        folder: &'static str,
        ending: &'static str,
        about: About,
        one: fn(&str, &str) -> Result<T, Vec<Fault>>,
    ) -> &mut Self {
        let id = TypeId::of::<T>();
        let new = || Shelf {
            id,
            held: Arc::new(RwLock::new(Arc::new(BTreeMap::<String, T>::new()))),
            names: Arc::default(),
            read: Arc::new(move |before, texts| read::<T>(before, texts, one)),
            ending,
            about,
            check: None,
            scenes: false,
        };
        let known = self.shelves.entry(folder).or_insert_with(new);
        assert!(known.id == id, "two types want the files of `assets/{folder}`");
        self
    }
    /// Look for mistakes that no file shows alone, such as a name in one that is missing in another. It is called with an
    /// empty world whenever any of the game's own files was read, after all of them. A cause that begins with `warning: `
    /// is only told.
    pub fn check_files(&mut self, folder: &'static str, check: fn(&World) -> Vec<Fault>) -> &mut Self {
        self.shelves.get_mut(folder).into_iter().for_each(|shelf| shelf.check = Some(check));
        self
    }
    /// Each file of this folder is something to begin with, such as a level that the game builds itself: `start.scene`
    /// can have its name, and so can `--scene`, agents and the bots of `playtest`.
    pub fn scenes_in(&mut self, folder: &'static str) -> &mut Self {
        self.shelves.get_mut(folder).into_iter().for_each(|shelf| shelf.scenes = true);
        self
    }
    /// The names of all files in such folders.
    pub fn scenes(&self) -> Vec<String> {
        let named = |shelf: &Shelf| shelf.names.read().unwrap_or_else(PoisonError::into_inner).clone();
        self.shelves.values().filter(|shelf| shelf.scenes).flat_map(named).collect()
    }
    /// What all of these checks find now.
    pub fn mistakes_in_files(&self) -> Vec<Fault> {
        let checks: Vec<_> = self.shelves.values().filter_map(|shelf| shelf.check).collect();
        if checks.is_empty() {
            return Vec::new();
        }
        let world = World::with_types(self.clone());
        checks.into_iter().flat_map(|check| check(&world)).collect()
    }
    /// The folders that [`files`](Self::files) has named.
    pub fn folders(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.shelves.keys().copied()
    }
    /// How the names of the files in one of these folders end, without the dot.
    pub fn ending_of_files(&self, folder: &str) -> &'static str {
        self.shelves.get(folder).map_or("toml", |shelf| shelf.ending)
    }
    /// How a file of this folder is written: its keys, or what [`texts`](Self::texts) was told about it.
    pub fn about_files(&self, folder: &str) -> Option<String> {
        Some(match self.shelves.get(folder)?.about {
            About::Text(text) => text.to_owned(),
            About::Shape(describe) => {
                let mut shapes = Shapes::default();
                describe(&mut shapes);
                shapes.text()
            }
        })
    }
    /// Take over what is in a folder now: name, path and text of each file. What has a mistake stays as it was, and all
    /// mistakes come back.
    pub fn take_files(&self, folder: &str, texts: &[[String; 3]]) -> Vec<Fault> {
        let Some(shelf) = self.shelves.get(folder) else { return Vec::new() };
        let mut held = shelf.held.write().unwrap_or_else(PoisonError::into_inner);
        let (now, faults) = (shelf.read)(&held, texts);
        *held = now;
        *shelf.names.write().unwrap_or_else(PoisonError::into_inner) =
            texts.iter().map(|[name, ..]| name.clone()).collect();
        faults
    }
}

impl World {
    /// The files of a kind that [`Types::files`] has named. Empty if there is no such kind.
    pub fn files<T: Send + Sync + 'static>(&self) -> Files<T> {
        let shelf = self.types().shelves.values().find(|shelf| shelf.id == TypeId::of::<T>());
        let held = shelf.map(|shelf| shelf.held.read().unwrap_or_else(PoisonError::into_inner).clone());
        held.and_then(|held| held.downcast().ok()).map(Files).unwrap_or_default()
    }
    /// The names of the files in a folder, for whoever does not know their type. `None` if the game has no such kind.
    pub fn names_of_files(&self, folder: &str) -> Option<BTreeSet<String>> {
        self.types().shelves.get(folder).map(|shelf| shelf.names.read().unwrap_or_else(PoisonError::into_inner).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Default, PartialEq, Reflect)]
    #[reflect(default)]
    struct Cake {
        slices: u32,
        icing: String,
    }

    fn file(name: &str, text: &str) -> [String; 3] {
        [name.into(), format!("assets/cakes/{name}.toml"), text.into()]
    }

    #[test]
    fn every_world_sees_a_change_and_a_mistake_keeps_the_old() {
        let mut types = Types::new();
        types.files::<Cake>("cakes").files::<Cake>("cakes");
        let world = World::with_types(types.clone());
        assert!(world.files::<Cake>().is_empty() && World::new().files::<Cake>().is_empty());
        let told = types.take_files("cakes", &[file("lemon", "slices = 8"), file("plum", "slices = 6")]);
        assert!(told.is_empty(), "{told:?}");
        let (before, copy) = (world.files::<Cake>(), world.clone());
        assert_eq!((before["lemon"].slices, before.len()), (8, 2));
        let told = types.take_files("cakes", &[file("lemon", "\nslice = 9"), file("plum", "icing = 'sugar'")]);
        assert_eq!((told[0].file.as_str(), told[0].line), ("assets/cakes/lemon.toml", 2), "{told:?}");
        assert!(told[0].fix.contains("`slices`"), "{told:?}");
        assert_eq!((copy.files::<Cake>()["lemon"].slices, &*copy.files::<Cake>()["plum"].icing), (8, "sugar"));
        assert_eq!(before["plum"].icing, "", "who holds it goes on with the same values");
        assert!(copy.files::<Cake>().find("lemmon").unwrap_err().fix.contains("`lemon`"));
        // A file that is gone is gone.
        types.take_files("cakes", &[]);
        assert!(world.files::<Cake>().is_empty());
    }

    /// Lines instead of TOML, and a mistake that shows only between two files.
    #[test]
    fn texts_are_read_by_the_game_and_checked_together() {
        #[derive(Clone)]
        struct Song(Vec<String>);
        fn read(path: &str, text: &str) -> Result<Song, Vec<Fault>> {
            let lines: Vec<String> = text.lines().map(str::to_owned).collect();
            if lines.is_empty() { Err(vec![Fault::new("silence").at(path, 1)]) } else { Ok(Song(lines)) }
        }
        fn check(world: &World) -> Vec<Fault> {
            let known = world.names_of_files("cakes").unwrap_or_default();
            let songs = world.files::<Song>();
            let missing = songs.values().flat_map(|song| &song.0).filter(|line| !known.contains(*line));
            missing.map(|line| Fault::new(format!("nobody bakes `{line}`"))).collect()
        }
        let mut types = Types::new();
        types.texts::<Song>("songs", "txt", "A cake in each line.", read).files::<Cake>("cakes");
        types.check_files("songs", check);
        assert_eq!((types.ending_of_files("songs"), types.ending_of_files("cakes")), ("txt", "toml"));
        assert_eq!(types.about_files("songs").as_deref(), Some("A cake in each line."));
        assert!(types.about_files("cakes").unwrap().contains("icing"));
        types.take_files("cakes", &[file("lemon", "slices = 8")]);
        let told = types.take_files("songs", &[file("feast", "lemon\nplum"), file("none", "")]);
        assert_eq!(told.len(), 1, "{told:?}");
        let told = types.mistakes_in_files();
        assert_eq!((told.len(), told[0].cause.as_str()), (1, "nobody bakes `plum`"));
        assert_eq!(World::with_types(types).names_of_files("tarts"), None);
    }
}
