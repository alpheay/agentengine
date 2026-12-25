//! Images with what is in them, by path. Loaded when somebody asks for the first time.
use crate::file::{File, beside, together};
use crate::sheet::{Contents, Frame, FrameInfo, Sheet, Timeline};
use crate::text::Lettering;
use crate::{Image, Parallax, Sprite, Tilemap, aseprite};
use agentengine_core::{Color, Fault, Result};
use agentengine_reflect::Problem;
use agentengine_world::World;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

/// Where images and the text files beside them come from. A closure that gives images is enough:
/// `Art::new(|path: &str| read_image(path))`.
pub trait Source: Send + Sync {
    fn image(&self, path: &str) -> Result<Image>;
    /// `None` when there is no such file.
    fn text(&self, _path: &str) -> Result<Option<String>> {
        Ok(None)
    }
}
impl<F: Fn(&str) -> Result<Image> + Send + Sync> Source for F {
    fn image(&self, path: &str) -> Result<Image> {
        self(path)
    }
}

/// An image with its frames, clips and tiles.
#[derive(Clone, Debug)]
pub struct Picture {
    pub path: String,
    pub image: Image,
    /// Of the same size.
    pub normals: Option<Image>,
    pub sheet: Sheet,
    pub pixels_per_unit: f32,
    pub(crate) contents: Contents,
    /// Another one for every picture that was ever made, so a renderer sees a change.
    pub(crate) id: u32,
}

impl Picture {
    fn new(
        path: &str,
        image: Image,
        sheet: Sheet,
        frames: Vec<FrameInfo>,
        per_unit: f32,
    ) -> Result<Self, Vec<Problem>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let contents = Contents::new(&sheet, [image.width, image.height], frames)?;
        let pixels_per_unit = if sheet.pixels_per_unit > 0. { sheet.pixels_per_unit } else { per_unit };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Ok(Self { path: path.to_owned(), image, normals: None, sheet, pixels_per_unit, contents, id })
    }
    pub fn frames(&self) -> &[FrameInfo] {
        &self.contents.frames
    }
    /// The number of a frame. `None` if the picture does not have it.
    pub fn number(&self, frame: &Frame) -> Option<u32> {
        self.contents.number(frame)
    }
    pub fn clip(&self, name: &str) -> Option<&Timeline> {
        self.contents.clips.get(name)
    }
    pub fn clips(&self) -> impl Iterator<Item = &str> {
        self.contents.clips.keys().map(String::as_str)
    }
    pub fn is_tagged(&self, tile: u32, tag: &str) -> bool {
        self.contents.is_tagged(tile, tag)
    }
}

/// What is shown in place of a picture that is missing.
pub(crate) fn board() -> Arc<Picture> {
    static BOARD: std::sync::OnceLock<Arc<Picture>> = std::sync::OnceLock::new();
    let board = || {
        let image =
            Image::from_fn(16, 16, |x, y| if (x / 4 + y / 4) % 2 == 0 { Color::rgb(1., 0., 1.) } else { Color::BLACK });
        let made = Picture::new("missing picture", image, Sheet::default(), Vec::new(), 16.);
        Arc::new(made.expect("a sheet without entries fits every image"))
    };
    BOARD.get_or_init(board).clone()
}

/// All pictures of a game, and its fonts. Share it: every method takes `&self`.
///
/// A sprite names an image such as `hero.png`. Beside it can be a file of the same name that says
/// what is in the image: `hero.toml`, a [`Sheet`], or `hero.json`, an export of Aseprite.
///
/// What is asked for the first time is loaded then. So a result never depends on what was loaded
/// before, but call [`load_world`](Self::load_world) while the player waits anyway.
pub struct Art {
    source: Option<Box<dyn Source>>,
    pixels_per_unit: f32,
    held: RwLock<Held>,
    letters: Mutex<Lettering>,
}

#[derive(Default)]
struct Held {
    pictures: BTreeMap<String, Arc<Picture>>,
    /// Those that could not be loaded. They are not tried again by themselves.
    faults: BTreeMap<String, Fault>,
    /// What a tile set of another program says of an image. A sheet beside the image adds to it.
    bases: BTreeMap<String, Sheet>,
}

impl Default for Art {
    /// Without files. Everything is given with [`insert`](Self::insert).
    fn default() -> Self {
        let letters = Mutex::new(Lettering::default());
        Self { source: None, pixels_per_unit: 16., held: RwLock::default(), letters }
    }
}

impl Art {
    pub fn new(source: impl Source + 'static) -> Self {
        Self { source: Some(Box::new(source)), ..Self::default() }
    }
    /// How many pixels of an image are one unit of the world, where its sheet does not say it.
    /// 16 without this call.
    pub fn pixels_per_unit(mut self, pixels: f32) -> Self {
        self.pixels_per_unit = if pixels > 0. { pixels } else { 16. };
        self
    }

    pub(crate) fn default_pixels_per_unit(&self) -> f32 {
        self.pixels_per_unit
    }

    /// Add or replace a picture without a file.
    pub fn insert(&self, path: &str, image: Image, sheet: Sheet) -> Result<Arc<Picture>> {
        let normals = sheet.normals.clone();
        self.keep(path, image, sheet, Vec::new(), (!normals.is_empty()).then_some(normals), File { path, text: "" })
    }

    fn keep(
        &self,
        path: &str,
        image: Image,
        sheet: Sheet,
        frames: Vec<FrameInfo>,
        normals: Option<String>,
        about: File<'_>,
    ) -> Result<Arc<Picture>> {
        let bytes = image.width as usize * image.height as usize * 4;
        if bytes == 0 || bytes != image.rgba.len() {
            let cause = format!("{} bytes for an image of {} x {}", image.rgba.len(), image.width, image.height);
            return Err(Fault::new(cause).at(path, 0).fix("give width x height x 4 bytes, and at least one pixel"));
        }
        let size = [image.width, image.height];
        let mut picture = match Picture::new(path, image, sheet, frames, self.pixels_per_unit) {
            Ok(picture) => picture,
            Err(problems) => {
                about.all(problems)?;
                return Err(Fault::new("the sheet does not fit").at(about.path, 0));
            }
        };
        if let Some(normals) = normals {
            // One that was inserted, or a file.
            let known = self.held().pictures.get(&normals).map(|p| p.image.clone());
            let normals_image = match known {
                Some(image) => image,
                None => self.image(&normals)?,
            };
            if [normals_image.width, normals_image.height] != size {
                let [w, h] = size;
                let cause = format!("normals: {normals} is {} x {}", normals_image.width, normals_image.height);
                let fix = format!("make it as large as the image, {w} x {h}");
                return Err(Fault::new(cause).at(about.path, about.line("normals")).fix(fix));
            }
            picture.normals = Some(normals_image);
        }
        let picture = Arc::new(picture);
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        held.faults.remove(path);
        held.pictures.insert(path.to_owned(), picture.clone());
        Ok(picture)
    }

    fn held(&self) -> std::sync::RwLockReadGuard<'_, Held> {
        self.held.read().unwrap_or_else(PoisonError::into_inner)
    }
    fn image(&self, path: &str) -> Result<Image> {
        let Some(source) = &self.source else {
            let held = self.held();
            let fix = agentengine_reflect::closest(path, held.pictures.keys().map(String::as_str));
            return Err(Fault::new("there is no such picture").at(path, 0).fix(fix));
        };
        source.image(path).map_err(|fault| if fault.file.is_empty() { fault.at(path, 0) } else { fault })
    }
    /// A text file beside the images. `None` when there is none.
    pub fn text(&self, path: &str) -> Result<Option<String>> {
        self.source.as_ref().map_or(Ok(None), |source| source.text(path))
    }

    /// The picture at a path, loaded now if it was not before.
    pub fn load(&self, path: &str) -> Result<Arc<Picture>> {
        {
            let held = self.held();
            if let Some(picture) = held.pictures.get(path) {
                return Ok(picture.clone());
            }
            if let Some(fault) = held.faults.get(path) {
                return Err(fault.clone());
            }
        }
        if path.is_empty() {
            return Err(Fault::new("no image is named").fix("write one, such as `sprite.image = \"hero.webp\"`"));
        }
        self.reload(path)
    }

    /// Read an image and its sheet again. After a fault the last good one stays. Call it with the path
    /// of the image also when its sheet or its normals have changed.
    pub fn reload(&self, path: &str) -> Result<Arc<Picture>> {
        self.read(path).inspect_err(|fault| {
            let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
            held.faults.insert(path.to_owned(), fault.clone());
        })
    }

    /// Load a picture whose tiles another file describes.
    pub(crate) fn load_on(&self, path: &str, base: Sheet) -> Result<Arc<Picture>> {
        self.held.write().unwrap_or_else(PoisonError::into_inner).bases.insert(path.to_owned(), base);
        self.reload(path)
    }

    fn read(&self, path: &str) -> Result<Arc<Picture>> {
        let base = self.held().bases.get(path).cloned();
        let inserted =
            if self.source.is_none() { self.held().pictures.get(path).map(|p| p.image.clone()) } else { None };
        let image = inserted.map_or_else(|| self.image(path), Ok)?;
        let stem = path.rfind('.').filter(|dot| !path[*dot..].contains('/')).map_or(path, |dot| &path[..dot]);
        let (toml, json) = (format!("{stem}.toml"), format!("{stem}.json"));
        if let Some(text) = self.text(&toml)? {
            let mut sheet = Sheet::read(&toml, &text)?;
            if let Some(base) = base {
                sheet = sheet.on(base);
            }
            let about = File { path: &toml, text: &text };
            let mut frames = Vec::new();
            if !sheet.export.is_empty() {
                let export = beside(path, &sheet.export);
                let missing = || Fault::new(format!("export: there is no {export}")).at(&toml, about.line("export"));
                let (exported, cut) = aseprite::read(&export, &self.text(&export)?.ok_or_else(missing)?)?;
                for (name, clip) in exported.clips {
                    sheet.clips.entry(name).or_insert(clip);
                }
                frames = cut;
            }
            let normals = (!sheet.normals.is_empty()).then(|| beside(path, &sheet.normals));
            return self.keep(path, image, sheet, frames, normals, about);
        }
        if base.is_none()
            && let Some(text) = self.text(&json)?
        {
            let (sheet, frames) = aseprite::read(&json, &text)?;
            return self.keep(path, image, sheet, frames, None, File { path: &json, text: &text });
        }
        self.keep(path, image, base.unwrap_or_default(), Vec::new(), None, File { path, text: "" })
    }

    /// Like [`load`](Self::load), but a picture that cannot be loaded is a pink and black board that
    /// nobody overlooks. [`problems`](Self::problems) tells why.
    pub fn get(&self, path: &str) -> Arc<Picture> {
        self.load(path).unwrap_or_else(|_| board())
    }
    /// Whether this is what the art has for its path now.
    pub(crate) fn has(&self, picture: &Picture) -> bool {
        self.held().pictures.get(&picture.path).is_some_and(|now| now.id == picture.id)
    }
    pub(crate) fn all(&self) -> Vec<Arc<Picture>> {
        self.held().pictures.values().cloned().collect()
    }

    /// Load everything that a world shows. One fault tells all that is missing.
    pub fn load_world(&self, world: &World) -> Result<()> {
        let mut paths = std::collections::BTreeSet::new();
        paths.extend(world.all::<Sprite>().map(|(_, sprite)| sprite.image.as_str()));
        paths.extend(world.all::<Tilemap>().flat_map(|(_, map)| map.sets.iter().map(String::as_str)));
        // Without a sprite nothing is repeated, and nobody would see why.
        let alone = |(entity, _): (_, &Parallax)| {
            let shows = world.has::<Sprite>(entity)
                || world.has::<Tilemap>(entity)
                || world.has::<crate::Shape2>(entity)
                || world.has::<crate::Text2>(entity);
            (!shows).then(|| {
                Fault::new(format!("`{}` has a parallax but nothing to show", world.label(entity)))
                    .fix("give it a sprite, shape2, tilemap or text2 too")
            })
        };
        let mut faults: Vec<Fault> = paths.into_iter().filter_map(|path| self.load(path).err()).collect();
        faults.extend(world.all::<Parallax>().filter_map(alone));
        together(faults)
    }

    /// Why pictures could not be loaded.
    pub fn problems(&self) -> Vec<Fault> {
        self.held().faults.values().cloned().collect()
    }
    /// The paths of all pictures that are loaded.
    pub fn paths(&self) -> Vec<String> {
        self.held().pictures.keys().cloned().collect()
    }

    /// Add a font from the bytes of a TTF or OTF file, for [`Text2::font`](crate::Text2).
    pub fn add_font(&self, name: &str, bytes: impl Into<Arc<[u8]>>) -> Result<()> {
        self.letters().add(name, bytes.into())
    }
    pub(crate) fn letters(&self) -> MutexGuard<'_, Lettering> {
        self.letters.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The picture that was asked for last, because neighbours mostly have the same.
#[derive(Default)]
pub(crate) struct Recent {
    /// In use together, so rarely more than some.
    known: Vec<Arc<Picture>>,
    names: Vec<String>,
    last: usize,
}
impl Recent {
    pub fn get(&mut self, art: &Art, path: &str) -> &Arc<Picture> {
        if self.names.get(self.last).is_none_or(|name| name != path) {
            self.last = self.names.iter().position(|name| name == path).unwrap_or_else(|| {
                self.names.push(path.to_owned());
                self.known.push(art.get(path));
                self.names.len() - 1
            });
        }
        &self.known[self.last]
    }
    pub fn pictures(self) -> Vec<Arc<Picture>> {
        self.known
    }
}
