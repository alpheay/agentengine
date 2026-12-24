//! Loading cooked assets while the game runs.
use crate::manifest::{Entry, Kind};
use crate::store::Store;
use crate::watch::Change;
use agentengine_core::{Fault, Result};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock, Weak};

/// A type that can be loaded from a cooked file.
pub trait Asset: Sized + Send + Sync + 'static {
    const KIND: Kind;
    /// `path` is for messages only.
    fn decode(path: &str, bytes: &[u8]) -> Result<Self>;
}

/// The cooked assets of the game. Clones share everything.
///
/// An asset stays in memory as long as someone keeps its [`Handle`] or its
/// value, and is loaded once however many ask for it.
#[derive(Clone)]
pub struct Assets(Arc<Shared>);

struct Shared {
    place: PathBuf,
    store: RwLock<Arc<Store>>,
    /// Slots that are in use, by path and type. Never iterated for a result
    /// that depends on the order.
    slots: Mutex<HashMap<(String, TypeId), Weak<dyn Reload>>>,
    /// Values that are in use, by blob and type.
    values: Mutex<HashMap<(String, TypeId), Weak<dyn Any + Send + Sync>>>,
}

impl Assets {
    /// Open a cooked folder or a pack file. Everything read from it is compared
    /// with its hash.
    pub fn open(place: impl AsRef<Path>) -> Result<Self> {
        Ok(Self::new(place.as_ref(), Store::open(place.as_ref())?))
    }

    /// Open the pack of an installed game. The whole pack is checked the first
    /// time and after an update, and not again after that, which makes loading
    /// a fifth faster. `memory` is a small file in the player's folder that says
    /// which pack was checked last.
    pub fn open_pack(pack: impl AsRef<Path>, memory: impl AsRef<Path>) -> Result<Self> {
        Ok(Self::new(pack.as_ref(), Store::open_known(pack.as_ref(), memory.as_ref())?))
    }

    fn new(place: &Path, store: Store) -> Self {
        let store = RwLock::new(Arc::new(store));
        Self(Arc::new(Shared { place: place.to_owned(), store, slots: Mutex::default(), values: Mutex::default() }))
    }

    /// Start loading in the background. Dropping the handle gives it up.
    pub fn load<T: Asset>(&self, path: &str) -> Handle<T> {
        let (handle, new) = self.slot(path);
        if new {
            let (assets, slot) = (self.clone(), Arc::downgrade(&handle.0));
            // Whoever needs it first does the work: this job or `Handle::wait`.
            drop(agentengine_core::jobs::Pending::spawn(move || {
                if let Some(slot) = slot.upgrade() {
                    slot.run(&assets);
                }
            }));
        }
        handle
    }

    /// Load now and wait for it.
    pub fn get<T: Asset>(&self, path: &str) -> Result<Arc<T>> {
        self.slot(path).0.wait()
    }

    fn slot<T: Asset>(&self, path: &str) -> (Handle<T>, bool) {
        let mut slots = lock(&self.0.slots);
        let key = (path.to_owned(), TypeId::of::<T>());
        if let Some(slot) =
            slots.get(&key).and_then(Weak::upgrade).and_then(|slot| slot.any().downcast::<Slot<T>>().ok())
        {
            return (Handle(slot), false);
        }
        slots.retain(|_, slot| slot.strong_count() > 0);
        let slot = Arc::new(Slot {
            path: path.into(),
            assets: self.clone(),
            state: Mutex::new(State::new()),
            done: Condvar::new(),
        });
        slots.insert(key, Arc::downgrade(&slot) as Weak<dyn Reload>);
        (Handle(slot), true)
    }

    pub fn contains(&self, path: &str) -> bool {
        self.store().manifest.assets.contains_key(path)
    }

    /// Content identity for derived resources that outlive the decoded asset.
    pub fn blob(&self, path: &str) -> Option<String> {
        self.store().manifest.assets.get(path).map(|entry| entry.blob.clone())
    }

    /// Paths of all assets of a kind that start with `prefix`, sorted.
    pub fn list(&self, kind: Kind, prefix: &str) -> Vec<String> {
        let store = self.store();
        let assets = store.manifest.assets.iter();
        assets
            .filter(|(path, entry)| entry.kind == kind && path.starts_with(prefix))
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn store(&self) -> Arc<Store> {
        self.0.store.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn read<T: Asset>(&self, path: &str) -> Result<(Arc<T>, String)> {
        let store = self.store();
        let Some(entry) = store.manifest.assets.get(path) else {
            let fix = store
                .manifest
                .closest(path)
                .map_or("add the file and cook the assets again".into(), |known| format!("did you mean {known}?"));
            return Err(Fault::new("no such asset").at(path, 0).fix(fix));
        };
        if entry.kind != T::KIND {
            return Err(Fault::new(format!("is a {:?}, not a {:?}", entry.kind, T::KIND)).at(path, 0));
        }
        let value = self.value(&store, entry, path);
        value
            .map(|value| (value, entry.blob.clone()))
            .map_err(|fault| if fault.file.is_empty() { fault.at(path, 0) } else { fault })
    }

    /// The value someone still has, or a new one.
    fn value<T: Asset>(&self, store: &Store, entry: &Entry, path: &str) -> Result<Arc<T>> {
        let key = (entry.blob.clone(), TypeId::of::<T>());
        let find = |values: &HashMap<_, Weak<dyn Any + Send + Sync>>| {
            values.get(&key).and_then(Weak::upgrade).and_then(|value| value.downcast::<T>().ok())
        };
        if let Some(value) = find(&lock(&self.0.values)) {
            return Ok(value);
        }
        let value = Arc::new(T::decode(path, &store.read(entry)?)?);
        let mut values = lock(&self.0.values);
        // Another path with the same content may have been faster.
        if let Some(value) = find(&values) {
            return Ok(value);
        }
        values.retain(|_, value| value.strong_count() > 0);
        let shared: Arc<dyn Any + Send + Sync> = value.clone();
        values.insert(key, Arc::downgrade(&shared));
        Ok(value)
    }

    /// Read the manifest again and reload every asset in use that changed. A
    /// new version that cannot be loaded leaves the old one in place.
    pub fn refresh(&self) -> Result<Vec<Change>> {
        let store = Arc::new(Store::open(&self.0.place)?);
        *self.0.store.write().unwrap_or_else(PoisonError::into_inner) = store.clone();
        let mut live: Vec<Arc<dyn Reload>> = lock(&self.0.slots).values().filter_map(Weak::upgrade).collect();
        live.sort_by(|a, b| a.path().cmp(b.path()));
        let changes = agentengine_core::jobs::map(&live, |slot| {
            let blob = store.manifest.assets.get(slot.path()).map(|entry| entry.blob.as_str());
            slot.reload(blob).map(|fault| Change { path: slot.path().to_owned(), faults: fault.into_iter().collect() })
        });
        Ok(changes.into_iter().flatten().collect())
    }
}

/// An asset that is loading or loaded. Clones are the same asset.
pub struct Handle<T>(Arc<Slot<T>>);

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Asset> Handle<T> {
    /// The current version, or nothing while it is loading or if that failed.
    pub fn get(&self) -> Option<Arc<T>> {
        lock(&self.0.state).value.clone()
    }

    /// Wait until it is loaded. Loads it here if no job has begun to.
    pub fn wait(&self) -> Result<Arc<T>> {
        let slot = &self.0;
        slot.run(&slot.assets);
        let mut state = lock(&slot.state);
        while state.phase != Phase::Done {
            state = slot.done.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        match (&state.value, &state.fault) {
            (Some(value), _) => Ok(value.clone()),
            (None, fault) => Err(fault.clone().unwrap_or_else(|| Fault::new("loading stopped").at(&*slot.path, 0))),
        }
    }

    /// Why the last attempt to load it failed.
    pub fn fault(&self) -> Option<Fault> {
        lock(&self.0.state).fault.clone()
    }

    /// Grows with every new version. Compare it to know when to upload again.
    pub fn version(&self) -> u32 {
        lock(&self.0.state).version
    }

    pub fn path(&self) -> &str {
        &self.0.path
    }
}

struct Slot<T> {
    path: Box<str>,
    assets: Assets,
    state: Mutex<State<T>>,
    done: Condvar,
}

struct State<T> {
    phase: Phase,
    value: Option<Arc<T>>,
    fault: Option<Fault>,
    version: u32,
    /// The blob the value came from.
    blob: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Queued,
    Running,
    Done,
}

impl<T> State<T> {
    fn new() -> Self {
        Self { phase: Phase::Queued, value: None, fault: None, version: 0, blob: String::new() }
    }
}

impl<T: Asset> Slot<T> {
    /// Load it, unless that has already begun.
    fn run(&self, assets: &Assets) {
        {
            let mut state = lock(&self.state);
            if state.phase != Phase::Queued {
                return;
            }
            state.phase = Phase::Running;
        }
        self.attempt(assets);
    }

    fn attempt(&self, assets: &Assets) {
        // A decoder that panics must not leave others waiting for ever.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assets.read::<T>(&self.path)))
            .unwrap_or_else(|_| Err(Fault::new("the decoder stopped").at(&*self.path, 0)));
        let mut state = lock(&self.state);
        match result {
            Ok((value, blob)) => {
                (state.value, state.fault, state.blob) = (Some(value), None, blob);
                state.version += 1;
            }
            Err(fault) => state.fault = Some(fault),
        }
        state.phase = Phase::Done;
        self.done.notify_all();
    }
}

/// A slot of any type.
trait Reload: Send + Sync {
    fn path(&self) -> &str;
    fn any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
    /// Load again if `blob` is another version. The result is nothing if there
    /// is no news, and otherwise what went wrong, if anything.
    fn reload(&self, blob: Option<&str>) -> Option<Option<Fault>>;
}

impl<T: Asset> Reload for Slot<T> {
    fn path(&self) -> &str {
        &self.path
    }

    fn any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync> {
        self
    }

    fn reload(&self, blob: Option<&str>) -> Option<Option<Fault>> {
        {
            let mut state = lock(&self.state);
            // One that has not begun will read the new version anyway.
            if state.phase == Phase::Queued {
                return None;
            }
            while state.phase == Phase::Running {
                state = self.done.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
            if blob == Some(&state.blob) {
                // The version in use is right again, for example because a lost
                // file was restored.
                return state.fault.take().map(|_| None);
            }
            // `wait` returns the old version meanwhile.
        }
        let known = lock(&self.state).fault.clone();
        self.attempt(&self.assets);
        let fault = lock(&self.state).fault.clone();
        // Say the same thing only once.
        if fault.is_some() && fault == known { None } else { Some(fault) }
    }
}

/// A panic elsewhere cannot leave these states half written.
fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Codec, Model, Numbers, Sound, Texture, blob, recipe};
    use serde_json::Value;

    /// Every copy of `header` in which one number has another value.
    fn changed(header: &Value) -> Vec<Value> {
        match header {
            Value::Number(_) => [0u64, 1, 3, 1 << 31, u32::MAX.into()].map(Value::from).into(),
            Value::Array(list) => list
                .iter()
                .enumerate()
                .flat_map(|(i, item)| changed(item).into_iter().map(move |new| (i, new)))
                .map(|(i, new)| {
                    let mut list = list.clone();
                    list[i] = new;
                    list.into()
                })
                .collect(),
            Value::Object(map) => map
                .iter()
                .flat_map(|(key, item)| changed(item).into_iter().map(move |new| (key, new)))
                .map(|(key, new)| {
                    let mut map = map.clone();
                    map.insert(key.clone(), new);
                    map.into()
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Decode a cooked file with every such header and use what comes out.
    fn abuse<T: Asset>(cooked: &[u8], use_it: impl Fn(&T)) {
        let (header, data): (Value, _) = blob::unpack(cooked).unwrap();
        let headers = changed(&header);
        assert!(headers.len() > 5);
        for header in headers {
            if let Ok(value) = T::decode("", &blob::pack(&header, data.clone()).unwrap()) {
                use_it(&value);
            }
        }
    }

    #[test]
    fn a_damaged_header_never_leads_outside_the_data() {
        let image = |shade| {
            let settings = recipe::TextureSettings::default();
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(8, 4, image::Rgba([shade; 4]))
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            crate::texture::cook("a.png", &png.into_inner(), &settings).unwrap()
        };
        let sheet = crate::texture::stack(vec![("a".into(), image(1)), ("b".into(), image(2))]).unwrap();
        abuse::<Texture>(&sheet.encode().unwrap(), |texture| {
            for layer in 0..texture.layers {
                (0..texture.levels).for_each(|level| assert!(!texture.level(layer, level).is_empty()));
            }
        });

        let samples: Vec<i16> = (0..6000).collect();
        for data in [crate::qoa::encode(&samples, 2, 24000), crate::sound::tests::wave(&samples, &[])] {
            let name = if data.starts_with(b"qoaf") { "a.qoa" } else { "a.wav" };
            let settings = recipe::SoundSettings { compress: false, looped: Some([5, -5]) };
            let sound = crate::sound::cook(name, data, &settings).unwrap();
            assert_ne!(sound.codec, Codec::Vorbis);
            abuse::<Sound>(&sound.encode().unwrap(), |sound| {
                assert_eq!(sound.samples().unwrap().len(), (sound.frames * sound.channels) as usize);
            });
        }

        let (text, data) = crate::gltf::tests::triangle();
        let model = crate::gltf::tests::cook("kits/tri.gltf", text.as_bytes(), &data).unwrap();
        abuse::<Model>(&model.encode().unwrap(), |model| {
            for surface in model.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
                assert_eq!(model.points(surface).len(), surface.vertices as usize);
                assert_eq!(model.uvs(surface).len(), model.colors(surface).len());
                let _ = (model.uvs2(surface), model.directions(surface));
                model.corners(surface.first_index, surface.indices);
            }
        });

        let numbers = crate::numbers::cook(&crate::numbers::sample_file()).unwrap();
        abuse::<Numbers>(&numbers.encode().unwrap(), |numbers| {
            assert!(numbers.integers().is_some() != numbers.floats().is_some());
        });
    }
}
