#![doc = include_str!("../README.md")]
mod build;
mod file;
mod layers;
mod links;
mod look;
mod place;
mod put;
mod reload;
mod schema;
mod spawn;
mod text;
mod write;

pub use agentengine_reflect::Change;
pub use look::{Source, summary};
pub use put::{Home, Put, Reach};
pub use reload::Edits;
pub use schema::{describe, schema};
pub use spawn::{Changes, Loaded, Origin, adopt, loaded, unload, unload_one};
pub use text::{line_of_text, notes_of_text, put_text, read_text};
pub use write::Written;

use agentengine_core::{Fault, Result};
use agentengine_reflect::closest;
use agentengine_sim::StateHash;
use agentengine_world::{Later, Transform, Transform2, Types};
use build::{Builder, PREFAB_WORDS, Template, WORDS};
use file::{File, Kind, VALUES, short};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// How the cause of a warning begins.
pub(crate) const WARNING: &str = "warning: ";

/// Whether a scene loads in spite of this.
pub fn is_warning(fault: &Fault) -> bool {
    fault.cause.starts_with(WARNING)
}

/// The components that scenes need: `transform`, `transform2` and `origin`.
pub fn types(types: &mut Types) {
    types.add::<Transform>().add::<Transform2>().add::<Origin>();
}

/// All scenes and prefabs of a game. It does not change: [`reload`](Self::reload) puts a new one
/// in its place.
pub struct Scenes {
    folder: Option<PathBuf>,
    /// By path below the folder, with `/` on every computer.
    files: BTreeMap<String, Arc<File>>,
    /// The names in all templates. Shared with the scenes after a reload, so that both can be compared.
    later: Arc<Later>,
    /// What was needed so far. It only saves time.
    built: Mutex<BTreeMap<String, Ready>>,
}

#[derive(Clone)]
struct Ready {
    template: Arc<Template>,
    /// Nothing is wrong with it, nor with what it uses.
    clean: bool,
}

impl Clone for Scenes {
    fn clone(&self) -> Self {
        Self {
            folder: self.folder.clone(),
            files: self.files.clone(),
            later: self.later.clone(),
            built: Mutex::new(self.cache().clone()),
        }
    }
}

impl Scenes {
    /// Read `scenes/*.toml`, `prefabs/*.toml` and `values.toml` below a folder, with the folders
    /// inside of them. A mistake in a file is no fault here: see [`check`](Self::check).
    pub fn open(folder: impl AsRef<Path>) -> Result<Self> {
        let folder = folder.as_ref();
        let texts = read_folder(folder)?;
        let mut scenes = Self::with_files(BTreeMap::new());
        scenes = scenes.with(texts.into_iter().map(|(path, text)| (path, Some(text))));
        scenes.folder = Some(folder.to_owned());
        Ok(scenes)
    }

    /// From paths such as `scenes/level.toml` and what is in them, for packed games and tests.
    /// Files that are neither scenes nor prefabs are left out.
    pub fn from_texts<P: Into<String>, T: Into<String>>(texts: impl IntoIterator<Item = (P, T)>) -> Self {
        let texts = texts.into_iter().map(|(path, text)| (path.into(), Some(Ok(text.into()))));
        Self::with_files(BTreeMap::new()).with(texts)
    }

    fn with_files(files: BTreeMap<String, Arc<File>>) -> Self {
        Self { folder: None, files, later: Arc::default(), built: Mutex::default() }
    }

    /// The same with other contents of some files. `None` deletes one.
    fn with(&self, texts: impl IntoIterator<Item = (String, Option<Text>)>) -> Self {
        let mut texts: BTreeMap<String, Option<Text>> =
            texts.into_iter().filter(|(path, _)| Kind::of(path).is_some()).collect();
        // Everything can use the shared values.
        if texts.contains_key(VALUES) {
            for (path, file) in self.files.iter().filter(|(_, file)| !file.is_broken) {
                texts.entry(path.clone()).or_insert_with(|| Some(Ok(file.text.clone())));
            }
        }
        let mut files = self.files.clone();
        let changed: BTreeSet<String> = texts.keys().cloned().collect();
        let values = texts.remove_entry(VALUES);
        for (path, text) in values.into_iter().chain(texts) {
            let Some(kind) = Kind::of(&path) else { continue };
            let shared = files.get(VALUES).filter(|_| kind != Kind::Values).cloned();
            let file = match text {
                Some(Ok(text)) => File::parse(&path, kind, &text, shared.as_deref()),
                Some(Err(cause)) => File::unreadable(&path, kind, cause),
                None => {
                    files.remove(&path);
                    continue;
                }
            };
            files.insert(path, Arc::new(file));
        }
        let mut built = self.cache().clone();
        // Those that say `include = ["props/*"]` can mean one that has come. What goes is in their `uses`.
        let has_new = changed.iter().any(|path| {
            Kind::of(path) == Some(Kind::Scene) && files.contains_key(path) && !self.files.contains_key(path)
        });
        // A file that is new can be what another one has missed.
        built.retain(|path, ready| {
            let is_same = ready.template.faults.is_empty() && ready.template.uses.is_disjoint(&changed);
            is_same && !(has_new && Kind::of(path) == Some(Kind::Scene))
        });
        Self { folder: self.folder.clone(), files, later: self.later.clone(), built: Mutex::new(built) }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Ready>> {
        self.built.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The names of all scenes, such as `level` or `cave/entry`.
    pub fn scenes(&self) -> impl Iterator<Item = &str> {
        self.names_of(Kind::Scene)
    }
    pub fn prefabs(&self) -> impl Iterator<Item = &str> {
        self.names_of(Kind::Prefab)
    }
    /// The names of the scenes that others include.
    pub fn included(&self) -> std::collections::BTreeSet<&str> {
        let scenes = self.files.values().filter(|file| file.kind == Kind::Scene);
        let all = scenes.flat_map(|file| layers::scene_files(self, &file.path).into_iter().map(move |own| (file, own)));
        all.filter(|(file, own)| file.path != own.path).map(|(_, own)| short(&own.path)).collect()
    }
    fn names_of(&self, kind: Kind) -> impl Iterator<Item = &str> {
        self.files.values().filter(move |file| file.kind == kind).map(|file| short(&file.path))
    }
    /// The text of a file, by a path such as `scenes/level.toml`.
    pub fn text(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(|file| file.text.as_str())
    }

    /// A number for what all files say. A recording can keep it, because it can only be played
    /// with files that mean the same. Comments and spacing do not count.
    pub fn hash(&self) -> u64 {
        let mut hash = StateHash::new();
        for (path, file) in self.files.iter().filter(|(path, _)| *path != VALUES) {
            hash.bytes(path.as_bytes());
            file.root.hash(&mut hash);
        }
        hash.finish()
    }

    /// Everything that is wrong, in all files, sorted by file and line. It needs no world, so it
    /// is what to run after every edit. [`is_warning`] tells what is only advice.
    pub fn check(&self, types: &Types) -> Vec<Fault> {
        let mut faults = Vec::new();
        for word in WORDS.iter().chain(&PREFAB_WORDS).filter(|word| types.contains(word)) {
            let cause = format!("the component `{word}` has the name of a word in scene files");
            faults.push(Fault::new(cause).fix("give it another one with `#[component(name = \"...\")]`"));
        }
        // Those with faults are made again: the types can be others now.
        self.cache().retain(|_, ready| ready.template.faults.is_empty());
        let mut templates = Vec::new();
        for file in self.files.values() {
            faults.extend(file.faults.iter().cloned());
            // A circle is only noticed in the first round through it.
            faults.extend(self.cache().get(&file.path).into_iter().flat_map(|ready| ready.template.faults.clone()));
            if !file.is_broken && file.kind != Kind::Values {
                let template = Arc::new(self.build(types, file, &[], true));
                self.cache().insert(file.path.clone(), Ready { template: template.clone(), clean: false });
                templates.push(template);
            }
        }
        // What a prefab names can be in the scene that uses it.
        let everywhere: BTreeSet<&str> =
            templates.iter().filter(|t| t.file.starts_with("scenes/")).flat_map(|t| t.names()).collect();
        for template in &templates {
            faults.extend(template.faults.iter().chain(&template.warnings).cloned());
            if let Some(file) = self.files.get(&template.file).filter(|file| file.kind == Kind::Prefab) {
                faults.extend(self.lost_names(types, file, template, &everywhere));
            }
        }
        faults.extend(self.unused(&templates));
        faults.sort_by(|a, b| (&a.file, a.line, &a.cause).cmp(&(&b.file, b.line, &b.cause)));
        faults.dedup_by(|a, b| (&a.file, a.line, &a.cause) == (&b.file, b.line, &b.cause));
        faults
    }

    /// References of a prefab that no scene can satisfy.
    fn lost_names(&self, types: &Types, file: &File, template: &Template, known: &BTreeSet<&str>) -> Vec<Fault> {
        let mut builder = Builder::new(self, types, &file.path, &[], false);
        for piece in &template.pieces {
            for link in &piece.links {
                for (_, target) in &link.targets {
                    let links::Target::Outside(name) = target else { continue };
                    if !known.contains(name.as_str()) && !template.needs.contains(name) {
                        let path = build::join_path(&[link.component, &link.path.join("/")]);
                        builder.unknown_entity(file, &piece.name, &path, name);
                    }
                }
            }
        }
        builder.out.faults
    }

    /// Whether a prefab, or one that it extends, says that the program uses it.
    fn is_spawned(&self, file: &File) -> bool {
        let mut file = Some(file);
        // As many as there are, because they can extend each other by mistake.
        for _ in 0..self.files.len() {
            let Some(own) = file else { return false };
            if let Some(spawned) = own.root.get("spawned") {
                return spawned.value() == true;
            }
            let base = own.root.get("extends").and_then(|node| node.text());
            file = base.and_then(|name| self.files.get(&format!("prefabs/{name}.toml"))).map(Arc::as_ref);
        }
        false
    }

    /// Prefabs and shared values that nothing uses.
    fn unused(&self, templates: &[Arc<Template>]) -> Vec<Fault> {
        let mut faults = Vec::new();
        // Nobody knows what a file with a mistake uses.
        if self.files.values().any(|file| file.is_broken) {
            return faults;
        }
        let mut used: BTreeSet<&str> = self.files.values().flat_map(|file| file.prefabs()).collect();
        // Those that a component has asked for stand in no file.
        for template in templates {
            used.extend(template.uses.iter().filter(|path| **path != template.file).map(|path| short(path)));
        }
        for file in self.files.values().filter(|file| file.kind == Kind::Prefab) {
            if !self.is_spawned(file) && !used.contains(short(&file.path)) {
                let cause = format!("{WARNING}no scene or prefab uses this one");
                faults.push(file.fault(0, cause, "delete it, or write `spawned = true` if the program spawns it"));
            }
        }
        if let Some(values) = self.files.get(VALUES) {
            for (name, node) in values.root.table().into_iter().flatten() {
                if !self.files.values().any(|file| file.used.contains(name)) {
                    let cause = format!("{WARNING}the value `{name}` is not used");
                    faults.push(values.fault(node.key, cause, format!("write `\"${name}\"`, or delete it")));
                }
            }
        }
        faults
    }

    fn build(&self, types: &Types, file: &Arc<File>, stack: &[String], advise: bool) -> Template {
        let builder = Builder::new(self, types, &file.path, stack, advise);
        if file.kind == Kind::Scene { builder.scene(file) } else { builder.prefab(file) }
    }

    /// The template of a file, which is made on the first use. `None` for a file with mistakes in
    /// its TOML, or none at all.
    fn template_in(&self, types: &Types, path: &str, stack: &[String]) -> Option<Arc<Template>> {
        let known = self.cache().get(path).map(|ready| ready.template.clone());
        if let Some(known) = known.filter(|t| t.faults.is_empty() || t.types == types.names().count()) {
            return Some(known);
        }
        let file = self.files.get(path).filter(|file| !file.is_broken)?;
        let template = Arc::new(self.build(types, file, stack, false));
        self.cache().insert(path.to_owned(), Ready { template: template.clone(), clean: false });
        Some(template)
    }

    /// The template of a file without any mistake, also in what it uses.
    fn template(&self, types: &Types, path: &str) -> Result<Arc<Template>> {
        if let Some(ready) = self.cache().get(path).filter(|ready| ready.clean) {
            return Ok(ready.template.clone());
        }
        let Some(file) = self.files.get(path) else {
            let kind = if path.starts_with("scenes/") { Kind::Scene } else { Kind::Prefab };
            let what = if kind == Kind::Scene { "scene" } else { "prefab" };
            let name = short(path);
            let fix = match closest(name, self.names_of(kind)) {
                advice if advice.is_empty() => format!("write {path}"),
                advice => advice,
            };
            return Err(Fault::new(format!("there is no {what} `{name}`")).fix(fix));
        };
        let mut faults = file.faults.clone();
        let template = self.template_in(types, path, &[]);
        for used in template.iter().flat_map(|template| &template.uses) {
            if used != path {
                faults.extend(self.files.get(used).into_iter().flat_map(|file| file.faults.clone()));
            }
            faults.extend(self.template_in(types, used, &[]).into_iter().flat_map(|t| t.faults.clone()));
        }
        match template {
            Some(template) if faults.is_empty() => {
                self.cache().insert(path.to_owned(), Ready { template: template.clone(), clean: true });
                Ok(template)
            }
            _ => Err(one(faults)),
        }
    }

    /// Whether a changed file belongs to these.
    pub fn owns(path: &str) -> bool {
        Kind::of(path).is_some()
    }

    /// What has changed in the folder since it was read, for [`reload`](Self::reload).
    pub fn edits(&self) -> Result<Edits> {
        let Some(folder) = &self.folder else { return Ok(Edits::default()) };
        let mut edits = Edits::default();
        let texts = read_folder(folder)?;
        for path in self.files.keys().filter(|path| !texts.iter().any(|(known, _)| known == *path)) {
            edits.0.insert(path.clone(), None);
        }
        for (path, text) in texts {
            let same = match (&text, self.files.get(&path)) {
                (Ok(text), Some(file)) => file.text == *text && !(file.is_broken && text.is_empty()),
                _ => false,
            };
            if !same {
                edits.0.insert(path, Some(text));
            }
        }
        Ok(edits)
    }
}

/// The contents of a file, or why it could not be read.
type Text = std::result::Result<String, String>;

fn read_folder(folder: &Path) -> Result<Vec<(String, Text)>> {
    let place = folder.display().to_string();
    if !folder.is_dir() {
        return Err(
            Fault::new(format!("there is no folder {place}")).fix("create it with `scenes` and `prefabs` inside")
        );
    }
    let mut found = Vec::new();
    let mut read = |path: String, file: &Path| {
        let bytes = agentengine_core::fault::retry_io(|| std::fs::read(file));
        let text = bytes.map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()));
        found.push((path, text));
    };
    let values = folder.join(VALUES);
    if values.is_file() {
        read(VALUES.into(), &values);
    }
    let mut folders = vec!["prefabs".to_owned(), "scenes".to_owned()];
    while let Some(inner) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder.join(&inner)) else { continue };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else { continue };
            let path = format!("{inner}/{name}");
            // A link to a folder could lead back to it.
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else if Kind::of(&path).is_some() && entry.path().is_file() {
                read(path, &entry.path());
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

/// All faults as one, for a function that can only give one.
pub(crate) fn one(mut faults: Vec<Fault>) -> Fault {
    let mut seen = BTreeSet::new();
    faults.retain(|fault| seen.insert(fault.to_string()));
    let mut lines = faults.iter().map(Fault::to_string);
    let Some(first) = faults.first().filter(|_| faults.len() > 1) else {
        return faults.pop().unwrap_or_else(|| Fault::new("a file has mistakes"));
    };
    lines.next();
    // The advice for the first would stand behind all of them.
    let mut cause = first.cause.clone();
    if !first.fix.is_empty() {
        cause += &format!(" (fix: {})", first.fix);
    }
    for line in lines.by_ref().take(19) {
        cause += &format!("\n{line}");
    }
    match lines.count() {
        0 => {}
        more => cause += &format!("\nand {more} more: see `check`"),
    }
    Fault::new(cause).at(&first.file, first.line)
}
