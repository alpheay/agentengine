//! Turning source files into cooked assets.
//!
//! The output folder holds `manifest.json`, one file per distinct content in
//! `blobs/`, and `state.json`, which only this computer uses to skip work. An
//! asset is cooked again when its files, its settings or the cooker change.
use crate::manifest::{Entry, Kind, Manifest};
use crate::model::Model;
use crate::recipe::{self, Compress, ModelSettings, RecipeFile, SoundSettings, TextureSettings};
use crate::sources::{self, Source, Stamps, hash, stamp};
use crate::texture::Texture;
use crate::{cube, font, gltf, levels, numbers, sound, store, text, texture};
use agentengine_core::{Fault, Result, jobs};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A folder of sources. Later roots replace files of the same name in earlier
/// ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    /// Put before the path of every asset, for example `mods/`, or empty.
    pub prefix: String,
    pub folder: PathBuf,
}

impl Root {
    pub fn new(prefix: impl Into<String>, folder: impl Into<PathBuf>) -> Self {
        Self { prefix: prefix.into(), folder: folder.into() }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    /// Paths of the assets that were made again.
    pub cooked: Vec<String>,
    pub unchanged: usize,
    pub removed: Vec<String>,
    /// What went wrong. An asset at fault keeps its last good version.
    pub faults: Vec<Fault>,
    /// Size of all blobs of the manifest.
    pub bytes: u64,
}

/// What this computer remembers between two runs.
#[derive(Default, Serialize, Deserialize)]
struct State {
    /// Hash of each file by its full path.
    files: Stamps,
    done: BTreeMap<String, Done>,
}

/// What an asset was made from and what came out. An entry of the manifest with
/// another blob comes from a run that ended before it could write its state.
#[derive(Serialize, Deserialize)]
struct Done {
    /// The hash of all that went into it.
    inputs: String,
    blob: String,
}

enum Recipe {
    Texture(TextureSettings),
    /// Images and their settings, on a sheet or in layers.
    Sheet {
        atlas: bool,
        settings: Vec<TextureSettings>,
    },
    Sound(SoundSettings),
    Model(ModelSettings),
    Font,
    Numbers,
    /// A grey picture as numbers from 0 to 1.
    Heights,
    /// A table of colors as numbers.
    Cube,
    Text,
}

struct Job<'a> {
    path: String,
    recipe: Recipe,
    files: Vec<&'a Source>,
    /// Why it cannot be cooked at all.
    faults: Vec<Fault>,
}

struct Made {
    entry: Entry,
    inputs: String,
    /// Made just now, not taken from the last run.
    fresh: bool,
    /// The images inside a model, if it was made just now.
    inside: Vec<(String, Entry)>,
}

/// Bring the cooked folder `out` up to date with the sources. Waits if another
/// cook is writing to it.
///
/// Problems with single assets are in the report. The result is an error only if
/// nothing could be done at all. Not to be called from a job, since it waits for
/// jobs of its own while it holds the lock.
pub fn cook(roots: &[Root], out: &Path) -> Result<Report> {
    let blobs = out.join("blobs");
    std::fs::create_dir_all(&blobs).map_err(|e| Fault::from(e).at(blobs.display().to_string(), 0))?;
    let _lock = store::lock(out)?;
    let old = store::read_manifest(out).unwrap_or_default();
    let mut state: State = std::fs::read(out.join("state.json"))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    let mut report = Report::default();

    let (files, recipes) = gather(roots, &mut report.faults)?;
    let jobs = plan(&files, &recipes, &mut report.faults);
    let hashes = refresh_stamps(&files, &mut state.files);
    let made = jobs::map(&jobs, |job| {
        if !job.faults.is_empty() {
            return Err(job.faults.clone());
        }
        let inputs = job.inputs(|file| hashes.get(&*file.name).copied());
        let known = old.assets.get(&job.path).filter(|entry| {
            let done = state.done.get(&job.path);
            done.is_some_and(|done| done.inputs == inputs && done.blob == entry.blob)
                && store::is_intact(&blobs, &entry.blob)
                && entry
                    .uses
                    .iter()
                    .filter(|image| is_inside(image, &job.path))
                    .all(|image| old.assets.get(image).is_some_and(|image| store::is_intact(&blobs, &image.blob)))
        });
        match known {
            Some(entry) => Ok(Made { entry: entry.clone(), inputs, fresh: false, inside: Vec::new() }),
            None => job.run(&blobs).map_err(|fault| vec![fault]),
        }
    });

    let made = hold_back(&jobs, made, &old);
    let mut manifest = Manifest::default();
    state.done.clear();
    for (job, made) in jobs.iter().zip(made) {
        match made {
            Ok(Made { entry, inputs, fresh, inside }) => {
                manifest.assets.extend(inside);
                if fresh {
                    report.cooked.push(job.path.clone());
                } else {
                    report.unchanged += 1;
                }
                state.done.insert(job.path.clone(), Done { inputs, blob: entry.blob.clone() });
                manifest.assets.insert(job.path.clone(), entry);
            }
            Err(faults) => {
                report.faults.extend(faults);
                if let Some(entry) = old.assets.get(&job.path) {
                    manifest.assets.insert(job.path.clone(), entry.clone());
                }
            }
        }
    }
    // What a held-back model shows stays as long as the model does, and so do the images inside one that
    // did not change.
    let needed: Vec<String> = manifest.assets.values().flat_map(|entry| entry.uses.clone()).collect();
    for name in needed {
        if let Some(entry) = old.assets.get(&name) {
            manifest.assets.entry(name).or_insert_with(|| entry.clone());
        }
    }
    report.removed = old.assets.keys().filter(|path| !manifest.assets.contains_key(*path)).cloned().collect();
    let sizes: BTreeMap<&str, u64> = manifest.assets.values().map(|e| (e.blob.as_str(), e.bytes)).collect();
    report.bytes = sizes.values().sum();

    if manifest != old {
        store::write_manifest(out, &manifest)?;
    }
    let text = serde_json::to_vec(&state).map_err(|e| Fault::new(e.to_string()))?;
    store::replace(&out.join("state.json"), &text)?;
    sweep(out, &blobs, &manifest);
    Ok(report)
}

/// Hash the files that changed. One that cannot be read has no hash, and the
/// asset that needs it says why.
fn refresh_stamps<'a>(files: &'a [Source], known: &'a mut Stamps) -> BTreeMap<&'a str, &'a str> {
    let stamps = jobs::map(files, |file| stamp(file, known));
    *known = files
        .iter()
        .zip(stamps)
        .filter_map(|(file, stamp)| Some((file.path.to_string_lossy().into_owned(), stamp.ok()?)))
        .collect();
    files.iter().filter_map(|file| Some((&*file.name, &*known.get(&*file.path.to_string_lossy())?.hash))).collect()
}

/// A new version of a model is published only if all its images are good.
fn hold_back(jobs: &[Job], made: Vec<Result<Made, Vec<Fault>>>, old: &Manifest) -> Vec<Result<Made, Vec<Fault>>> {
    let known: BTreeSet<&str> = jobs.iter().map(|job| &*job.path).collect();
    let good: BTreeSet<&str> = jobs
        .iter()
        .zip(&made)
        .filter(|(_, made)| made.as_ref().is_ok_and(|made| made.entry.kind == Kind::Texture))
        .map(|(job, _)| &*job.path)
        .collect();
    let check = |(job, made): (&Job, Result<Made, Vec<Fault>>)| {
        let made = made?;
        let same = old.assets.get(&job.path) == Some(&made.entry);
        let faults: Vec<Fault> = made
            .entry
            .uses
            .iter()
            // The fault of an image is enough if the model itself did not change.
            .filter(|name| !good.contains(&***name) && !(same && known.contains(&***name)))
            .filter(|name| !is_inside(name, &job.path))
            .map(|name| {
                Fault::new(format!("uses {name}, which is not an image that could be cooked"))
                    .at(job.shown(), 0)
                    .fix("restore the image, or export the model again")
            })
            .collect();
        if faults.is_empty() { Ok(made) } else { Err(faults) }
    };
    jobs.iter().zip(made).map(check).collect()
}

/// Whether an image is inside the file of a model and has no source of its own.
fn is_inside(image: &str, model: &str) -> bool {
    image.strip_prefix(model).is_some_and(|rest| rest.starts_with('#'))
}

/// All source files by asset path, and the recipe of each root that has one.
fn gather(roots: &[Root], faults: &mut Vec<Fault>) -> Result<(Vec<Source>, Vec<RecipeFile>)> {
    let mut files = BTreeMap::new();
    let mut recipes = Vec::new();
    for root in roots {
        for mut file in sources::scan(&root.folder)? {
            // One in a folder below counts for that folder, so that a folder can be copied with its recipe.
            if let Some(folder) =
                file.name.strip_suffix(recipe::FILE).filter(|folder| folder.is_empty() || folder.ends_with('/'))
            {
                let prefix = format!("{}{folder}", root.prefix);
                let shown = file.path.display().to_string();
                let text = String::from_utf8(file.read()?).map_err(|_| Fault::new("not UTF-8").at(&shown, 0))?;
                match RecipeFile::parse(&prefix, &shown, text) {
                    Ok(recipe) => recipes.push(recipe),
                    // Cooking without the rules would make every asset wrong.
                    Err(mut found) => {
                        let first = found.swap_remove(0);
                        faults.extend(found);
                        return Err(first);
                    }
                }
                continue;
            }
            file.name = format!("{}{}", root.prefix, file.name);
            files.insert(file.name.clone(), file);
        }
    }
    // The rule that is nearer to a file wins.
    recipes.sort_by_key(|recipe| recipe.full("").len());
    let files: Vec<Source> = files.into_values().filter(|f| !recipes.iter().any(|r| r.ignores(&f.name))).collect();
    Ok((files, recipes))
}

fn model_settings(recipes: &[RecipeFile], name: &str) -> ModelSettings {
    let mut settings = ModelSettings::default();
    recipes.iter().for_each(|r| r.adjust_model(name, &mut settings));
    settings
}

/// What the files `assets.toml` in a folder of sources ask for, for whoever explains what came out.
#[derive(Default)]
pub struct Rules(Vec<RecipeFile>);

impl Rules {
    pub fn read(folder: &Path) -> Result<Self> {
        Ok(Self(gather(&[Root::new("", folder)], &mut Vec::new())?.1))
    }

    /// What is wrong in those files. As long as something is, nothing in the folder is cooked. Without it nothing is wrong.
    pub fn mistakes(folder: &Path) -> Vec<Fault> {
        if !folder.exists() {
            return Vec::new();
        }
        let mut faults = Vec::new();
        let first = gather(&[Root::new("", folder)], &mut faults).err();
        first.into_iter().chain(faults).collect()
    }

    /// Whether the pictures inside a model are kept in blocks, if that does them no harm.
    pub fn compresses(&self, model: &str) -> bool {
        model_settings(&self.0, model).compress
    }
}

/// Which assets there are and which files each one needs.
fn plan<'a>(files: &'a [Source], recipes: &[RecipeFile], faults: &mut Vec<Fault>) -> Vec<Job<'a>> {
    let by_name: BTreeMap<&str, &Source> = files.iter().map(|f| (f.name.as_str(), f)).collect();
    let names: Vec<&str> = by_name.keys().copied().collect();
    let texture_settings = |name: &str| {
        let mut settings = TextureSettings::default();
        // The picture of a sky would take 45 MB of the graphics card.
        if name.starts_with("skies/") || name.contains("/skies/") {
            settings.compress = Compress::Sky;
        }
        recipes.iter().for_each(|r| r.adjust_texture(name, &mut settings));
        settings
    };
    let mut jobs = Vec::new();
    // Images on a sheet are not assets of their own.
    let mut taken = BTreeSet::new();
    for file in recipes {
        faults.extend(file.unused_rules(&names));
        let arrays = file.recipe.array.iter().enumerate();
        let arrays = arrays.map(|(i, rule)| (false, format!("array.{i}.layers"), &rule.path, &rule.layers));
        let atlases = file.recipe.atlas.iter().enumerate();
        let atlases = atlases.map(|(i, rule)| (true, format!("atlas.{i}.images"), &rule.path, &rule.images));
        for (atlas, key, path, patterns) in arrays.chain(atlases) {
            let images = file.select(patterns, names.iter().copied());
            let settings = images.iter().map(|name| texture_settings(name)).collect();
            taken.extend(images.iter().copied());
            jobs.push(Job {
                path: file.full(path),
                recipe: Recipe::Sheet { atlas, settings },
                files: images.iter().map(|n| by_name[n]).collect(),
                // Without one of its images, the others would move up.
                faults: file.unmatched(&key, patterns, &names),
            });
        }
    }
    // The data of a model usually has its name. Look inside only if it does not.
    let mut data_of: BTreeMap<&str, Vec<&Source>> = BTreeMap::new();
    for file in files.iter().filter(|f| f.name.ends_with(".gltf")) {
        let found = match by_name.get(&*file.name.replace(".gltf", ".bin")) {
            Some(data) => vec![*data],
            None => {
                let named = gltf::companions(&file.name, &file.read().unwrap_or_default());
                named.iter().filter_map(|name| by_name.get(&**name).copied()).collect()
            }
        };
        data_of.insert(&file.name, found);
    }
    let data: BTreeSet<&str> = data_of.values().flatten().map(|file| &*file.name).collect();
    for file in files.iter().filter(|f| !taken.contains(f.name.as_str())) {
        let mut inputs = vec![file];
        let recipe = match file.name.rsplit_once('.').map_or("", |(_, extension)| extension) {
            // Eight bits of a picture would be steps on a hill.
            "png" if file.name.starts_with("heights/") => Recipe::Heights,
            "png" | "webp" | "jpg" | "jpeg" | "svg" | "dds" => Recipe::Texture(texture_settings(&file.name)),
            "wav" | "ogg" | "qoa" => {
                let mut settings = SoundSettings::default();
                recipes.iter().for_each(|r| r.adjust_sound(&file.name, &mut settings));
                Recipe::Sound(settings)
            }
            "gltf" => {
                inputs.extend(data_of.remove(&*file.name).unwrap_or_default());
                Recipe::Model(model_settings(recipes, &file.name))
            }
            "glb" => Recipe::Model(model_settings(recipes, &file.name)),
            "bin" if data.contains(&*file.name) => continue,
            "ttf" | "otf" => Recipe::Font,
            "npy" => Recipe::Numbers,
            "cube" => Recipe::Cube,
            // Tables, what an editor exports for a sheet, and maps of Tiled.
            "toml" | "json" | "tmj" | "tsj" | "txt" | "csv" => Recipe::Text,
            _ => {
                faults.push(
                    Fault::new("no asset uses this file")
                        .at(file.path.display().to_string(), 0)
                        .fix("remove it, or add it to `ignore` in assets.toml"),
                );
                continue;
            }
        };
        jobs.push(Job { path: file.name.clone(), recipe, files: inputs, faults: Vec::new() });
    }
    jobs.sort_by(|a, b| a.path.cmp(&b.path));
    jobs.dedup_by(|again, first| {
        let twice = again.path == first.path;
        if twice {
            let fault = Fault::new(format!("two assets have the path {}", first.path));
            first.faults.push(fault.at(first.shown(), 0).fix("rename the array or atlas in assets.toml"));
        }
        twice
    });
    jobs
}

impl Job<'_> {
    fn kind(&self) -> Kind {
        match self.recipe {
            Recipe::Texture(_) | Recipe::Sheet { .. } => Kind::Texture,
            Recipe::Sound(_) => Kind::Sound,
            Recipe::Model(_) => Kind::Model,
            Recipe::Font => Kind::Font,
            Recipe::Numbers | Recipe::Heights | Recipe::Cube => Kind::Numbers,
            Recipe::Text => Kind::Text,
        }
    }

    /// The file to name in a fault.
    fn shown(&self) -> String {
        self.files.first().map_or_else(|| self.path.clone(), |file| file.path.display().to_string())
    }

    /// The hash of everything the result depends on.
    fn inputs<'a>(&'a self, hash_of: impl Fn(&'a Source) -> Option<&'a str>) -> String {
        let settings = match &self.recipe {
            Recipe::Texture(settings) => format!("{settings:?}"),
            Recipe::Sheet { atlas, settings } => format!("{atlas} {settings:?}"),
            Recipe::Sound(settings) => format!("{settings:?}"),
            Recipe::Model(settings) => format!("{settings:?}"),
            _ => String::new(),
        };
        let files: Vec<_> = self.files.iter().map(|file| (&file.name, hash_of(file))).collect();
        hash(format!("{} {:?} {settings} {files:?}", *COOKER, self.kind()).as_bytes())
    }

    fn run(&self, blobs: &Path) -> Result<Made> {
        let contents = self.files.iter().map(|file| file.read()).collect::<Result<Vec<_>>>()?;
        // A file may have changed since it was stamped. What counts is what is
        // cooked now.
        let hashes: BTreeMap<&str, String> =
            self.files.iter().zip(&contents).map(|(file, bytes)| (&*file.name, hash(bytes))).collect();
        let inputs = self.inputs(|file| hashes.get(&*file.name).map(String::as_str));
        let mut entry =
            Entry { kind: self.kind(), blob: String::new(), bytes: 0, uses: Vec::new(), shaders: Vec::new() };
        let mut inside = Vec::new();
        let bytes = self
            .cook(contents, &mut entry, &mut inside)
            .map_err(|fault| if fault.file.is_empty() { Fault { file: self.shown(), ..fault } } else { fault })?;
        let keep = |bytes: Vec<u8>, entry: &mut Entry| {
            entry.blob = hash(&bytes);
            entry.bytes = bytes.len() as u64;
            if store::is_intact(blobs, &entry.blob) { Ok(()) } else { store::replace(&blobs.join(&entry.blob), &bytes) }
        };
        keep(bytes, &mut entry)?;
        let store = |(path, bytes)| {
            let mut entry =
                Entry { kind: Kind::Texture, blob: String::new(), bytes: 0, uses: Vec::new(), shaders: Vec::new() };
            keep(bytes, &mut entry)?;
            Ok((path, entry))
        };
        let inside = inside.into_iter().map(store).collect::<Result<_>>()?;
        Ok(Made { entry, inputs, fresh: true, inside })
    }

    /// The blob for the contents of the files. Notes in `entry` what it names, and puts the images inside a
    /// model into `inside`.
    fn cook(&self, contents: Vec<Vec<u8>>, entry: &mut Entry, inside: &mut Vec<(String, Vec<u8>)>) -> Result<Vec<u8>> {
        let name = &self.path;
        if let Recipe::Sheet { atlas, settings } = &self.recipe {
            let load = |((file, settings), bytes): ((&&Source, _), Vec<u8>)| -> Result<(String, Texture)> {
                let image = texture::cook(&file.name, &bytes, settings);
                Ok((file.name.clone(), image.map_err(|fault| fault.at(file.path.display().to_string(), 0))?))
            };
            let images = self.files.iter().zip(settings).zip(contents).map(load).collect::<Result<Vec<_>>>()?;
            let sheet = if *atlas { texture::atlas(images) } else { texture::stack(images) };
            return sheet.map_err(|fault| fault.at(name, 0))?.encode();
        }
        let mut contents = contents.into_iter();
        let first = contents.next().unwrap_or_default();
        match &self.recipe {
            Recipe::Texture(settings) => texture::cook(name, &first, settings)?.encode(),
            Recipe::Sound(settings) => sound::cook(name, first, settings)?.encode(),
            Recipe::Model(settings) => {
                let data: BTreeMap<&str, Vec<u8>> =
                    self.files.iter().skip(1).map(|file| &*file.name).zip(contents).collect();
                let (mut model, images) = gltf::read(name, &first, &|path| data.get(path).cloned())?;
                levels::make(&mut model, settings.lods);
                let made = jobs::map(&images, |(path, bytes)| {
                    let compress = if settings.compress { blocks_for(&model, path) } else { Compress::None };
                    let image = gltf::embedded_texture(bytes, compress)
                        .map_err(|fault| Fault { cause: format!("the image {path}: {}", fault.cause), ..fault })?;
                    Ok((path.clone(), image.encode()?))
                });
                inside.extend(made.into_iter().collect::<Result<Vec<_>>>()?);
                entry.uses = model.images().into_iter().map(str::to_owned).collect();
                let shaders = model.materials.iter().filter_map(|m| m.shader.clone());
                entry.shaders = shaders.collect::<BTreeSet<_>>().into_iter().collect();
                model.encode()
            }
            Recipe::Font => font::cook(first),
            Recipe::Numbers => numbers::cook(&first)?.encode(),
            Recipe::Heights => numbers::heights(&first)?.encode(),
            Recipe::Cube => cube::cook(&first)?.encode(),
            Recipe::Text => text::cook(first),
            Recipe::Sheet { .. } => Err(Fault::new("a sheet is made from several images")),
        }
    }
}

/// What an image inside a model shows. One for bumps that is something else too keeps all of its colors.
fn blocks_for(model: &Model, path: &str) -> Compress {
    let is = |image: Option<&String>| image.is_some_and(|image| image == path);
    let bumps = model.materials.iter().any(|m| is(m.normal_map.as_ref().map(|(image, _)| image)));
    let more = model.materials.iter().any(|m| is(m.image.as_ref()))
        || model.finishes.iter().any(|f| {
            is(f.metallic_roughness_image.as_ref())
                || is(f.occlusion_image.as_ref().map(|(image, _)| image))
                || is(f.emission_image.as_ref())
        });
    if bumps && !more { Compress::Normal } else { Compress::Color }
}

/// Changes with the code that decides what a cooked file contains, so an old
/// one is never taken for a new one.
static COOKER: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let code = [
        include_str!("../Cargo.toml"),
        include_str!("blob.rs"),
        include_str!("blocks.rs"),
        include_str!("cook.rs"),
        include_str!("cube.rs"),
        include_str!("dds.rs"),
        include_str!("figure.rs"),
        include_str!("font.rs"),
        include_str!("gltf.rs"),
        include_str!("gltf/materials.rs"),
        include_str!("gltf/motion.rs"),
        include_str!("gltf/reader.rs"),
        include_str!("gltf/source.rs"),
        include_str!("gltf/surfaces.rs"),
        include_str!("levels.rs"),
        include_str!("model.rs"),
        include_str!("numbers.rs"),
        include_str!("ogg.rs"),
        include_str!("qoa.rs"),
        include_str!("sound.rs"),
        include_str!("svg.rs"),
        include_str!("text.rs"),
        include_str!("texture.rs"),
    ];
    hash(code.concat().as_bytes())
});

/// Remove blobs that nothing refers to, and what an interrupted cook left. A
/// running game may still read the ones of the last hour. Files with other names
/// are not ours. Failing to clean up is no reason to fail.
fn sweep(out: &Path, blobs: &Path, manifest: &Manifest) {
    let used: BTreeSet<&str> = manifest.assets.values().map(|e| e.blob.as_str()).collect();
    let spare = |name: &str| store::is_blob(name) && !used.contains(name);
    remove_old(blobs, |name| spare(name) || store::left_over(name).is_some_and(store::is_blob));
    remove_old(out, |name| store::left_over(name).is_some_and(|name| ["manifest.json", "state.json"].contains(&name)));
}

fn remove_old(folder: &Path, unwanted: impl Fn(&str) -> bool) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let modified = entry.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok());
        let age = modified.and_then(|time| SystemTime::now().duration_since(time).ok());
        if unwanted(&entry.file_name().to_string_lossy()) && age.is_some_and(|age| age > Duration::from_secs(3600)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
