//! Materials with a name. `assets/materials/oak.toml` is what `material = "oak"` stands for, and what `like = "oak"`
//! brings to a second layer and to the ground of a terrain. The state holds the name, and only the picture asks here,
//! so that a change of the file is seen at once and everywhere.
use crate::library::{self, Library};
use crate::look::{Layer, Material, Vary};
use agentengine_assets::Texture as Stored;
use agentengine_core::{Color, Fault, table};
use agentengine_land::TerrainLook;
use agentengine_reflect::{Reader, Reflect, Value, closest};
use agentengine_world::World;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Below `assets`.
pub const FOLDER: &str = "materials";

/// All files of a game.
#[derive(Clone, Default)]
pub struct Materials {
    /// By name, without any `like`. After a mistake in its file it is as it was before.
    known: BTreeMap<String, Material>,
    faults: Vec<Fault>,
}

impl Materials {
    /// `texts` are the name, the path and what is in the file.
    pub fn read(texts: Vec<(String, String, String)>, before: &Self) -> Self {
        let mut faults = Vec::new();
        let mut files = BTreeMap::new();
        for (name, path, text) in texts {
            let path = format!("assets/{path}");
            match read(&path, &text) {
                Ok(look) => drop(files.insert(name, (path, Some(look)))),
                Err(wrong) => {
                    faults.extend(wrong);
                    files.insert(name, (path, None));
                }
            }
        }
        let mut all = Self { known: BTreeMap::new(), faults };
        for name in files.keys() {
            all.join(name, &files, before, &mut Vec::new());
        }
        all
    }

    /// Put one there, after those that it is like.
    fn join(
        &mut self,
        name: &str,
        files: &BTreeMap<String, (String, Option<Material>)>,
        before: &Self,
        above: &mut Vec<String>,
    ) {
        if self.known.contains_key(name) {
            return;
        }
        let Some((path, look)) = files.get(name) else { return };
        let Some(look) = look else {
            // One that never was right is not there, and its mistake is told.
            self.known.extend(before.known.get(name).map(|old| (name.to_owned(), old.clone())));
            return;
        };
        above.push(name.to_owned());
        for other in names(look) {
            let cause = if above.iter().any(|above| above == other) {
                let fix = "say in one of them what it is by itself";
                Fault::new(format!("materials are like each other: {} > {other}", above.join(" > "))).fix(fix)
            } else if !files.contains_key(other) {
                missing(other, files.keys())
            } else {
                self.join(other, files, before, above);
                continue;
            };
            self.faults.push(cause.at(path, 0));
        }
        above.pop();
        let whole = self.whole(look).into_owned();
        self.known.insert(name.to_owned(), whole);
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.known.keys()
    }

    /// A material with all that it takes from others.
    pub fn whole<'a>(&self, own: &'a Material) -> Cow<'a, Material> {
        if names(own).next().is_none() {
            return Cow::Borrowed(own);
        }
        let mut whole = match &own.like {
            None => own.clone(),
            Some(name) => match self.known.get(name) {
                Some(base) => own.beside(base),
                // Somebody has to see that it is not there.
                None => return Cow::Owned(Material::unshaded(Color::rgb(1., 0., 0.8))),
            },
        };
        if let Some(over) = &mut whole.over
            && let Some(name) = over.like.take()
        {
            match self.known.get(&name) {
                Some(base) => over.fill(base),
                None => over.color = Color::rgb(1., 0., 0.8),
            }
        }
        Cow::Owned(whole)
    }
}

/// Those that a material asks for itself.
fn names(look: &Material) -> impl Iterator<Item = &String> {
    look.like.iter().chain(look.over.iter().filter_map(|over| over.like.as_ref()))
}

fn missing<'a>(name: &str, known: impl Iterator<Item = &'a String>) -> Fault {
    let fix = match closest(name, known.map(String::as_str)) {
        none if none.is_empty() => {
            format!("write assets/{FOLDER}/{name}.toml, or look for a finished one: `agentengine kits {name}`")
        }
        advice => advice,
    };
    Fault::new(format!("there is no material `{name}`")).fix(fix)
}

fn read(path: &str, text: &str) -> Result<Material, Vec<Fault>> {
    let mut look: Material = library::read(path, text)?;
    // A picture is multiplied with the color, and the usual one is not quite white.
    let says_color = table::parse(path, text).is_ok_and(|value: Value| value.get("color").is_some());
    if look.texture.is_some() && look.like.is_none() && !says_color {
        look.color = Color::WHITE;
    }
    Ok(look)
}

/// What is wrong in the files, also of those that nothing shows yet.
pub fn mistakes(library: &Library) -> Vec<Fault> {
    library.materials().faults.clone()
}

/// Names that do not exist, and mistakes in the files of those that do, for somebody who takes no picture.
pub fn problems(world: &World, library: &Library) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut told = BTreeSet::new();
    let mut look = |entity, part: &str, name: &String| {
        let all = library.materials();
        if !all.known.contains_key(name) && told.insert(name.clone()) {
            let broken = all.faults.iter().filter(|fault| fault.file.ends_with(&format!("/{name}.toml")));
            let broken: Vec<_> = broken.cloned().collect();
            if broken.is_empty() {
                let fault = missing(name, all.names());
                faults.push(Fault { cause: format!("`{}`/{part}: {}", world.label(entity), fault.cause), ..fault });
            }
            faults.extend(broken);
        }
    };
    for (entity, own) in world.all::<Material>() {
        names(own).for_each(|name| look(entity, "material", name));
    }
    for (entity, own) in world.all::<TerrainLook>() {
        for layer in [&own.ground, &own.path, &own.shore, &own.cliff, &own.peak] {
            layer.like.iter().for_each(|name| look(entity, "terrain_look", name));
        }
    }
    faults
}

/// Beside a name the usual value of a field says nothing. Tell it to whoever has written one.
fn hollow(
    like: Option<&String>,
    value: &Value,
    made: &dyn Reflect,
    usual: &dyn Reflect,
    own: &[&str],
    out: &mut Reader,
) {
    let (Some(name), Some(said), true) = (like, value.as_object(), out.is_strict()) else { return };
    let (made, usual) = (made.to_value(), usual.to_value());
    for key in said.keys().filter(|key| *key != "like" && !own.contains(&key.as_str())) {
        if let Some(own) = made.get(key).filter(|own| usual.get(key) == Some(own)) {
            let cause = format!("`{key}` is {own} as usual, which says nothing beside `like`, so `{name}` decides");
            let near = if own.is_number() { ", or write a number that is a little different" } else { "" };
            let fix = format!("leave it out, change it in assets/{FOLDER}/{name}.toml{near}");
            out.within(key, |out| out.problem(cause, fix));
        }
    }
}

impl Material {
    /// This one, with everything from `base` that is as usual here.
    fn beside(&self, base: &Self) -> Self {
        let usual = Self::default();
        let mut whole = base.clone();
        macro_rules! take {
            ($($field:ident)+) => {{
                // A new field that is not in the list is an error here.
                let Self { like: _, $($field),+ } = self;
                $(if *$field != usual.$field {
                    whole.$field.clone_from($field);
                })+
            }};
        }
        take! {
            color metallic roughness emission energy finish texture normal tile shadow normal_strength orm
            emission_texture height mapping vary flow over wet bend cut
        }
        whole
    }
    /// See [`hollow`].
    pub(crate) fn told(&self, value: &Value, reader: &mut Reader) {
        hollow(self.like.as_ref(), value, self, &Self::default(), &[], reader);
    }
}

impl Layer {
    /// Take from a material what is as usual here.
    fn fill(&mut self, base: &Material) {
        let usual = Self::default();
        macro_rules! take {
            ($($field:ident)+) => {$(
                if self.$field == usual.$field {
                    self.$field.clone_from(&base.$field);
                }
            )+};
        }
        take! { color texture normal tile roughness }
    }
    pub(crate) fn told(&self, value: &Value, reader: &mut Reader) {
        let own = ["by", "amount", "soft", "size", "mask"];
        hollow(self.like.as_ref(), value, self, &Self::default(), &own, reader);
    }
}

/// What a terrain is made of, with the pictures of the materials that its layers name.
pub fn of_terrain(look: &TerrainLook, library: &Library) -> TerrainLook {
    let mut look = look.clone();
    for layer in [&mut look.ground, &mut look.path, &mut look.shore, &mut look.cliff, &mut look.peak] {
        let Some(name) = &layer.like else { continue };
        let named = Material { like: Some(name.clone()), ..Material::default() };
        let base = library.materials().whole(&named).into_owned();
        let color = layer.color.unwrap_or(base.color);
        // Its lighter and darker places are the two colors of a terrain.
        let second = if base.vary == Vary::None { color } else { color.darkened(0.12) };
        layer.color = Some(color);
        layer.second = layer.second.or(Some(second));
        layer.texture = layer.texture.take().or(base.texture);
        layer.normal = layer.normal.take().or(base.normal);
        layer.size = layer.size.or(Some(base.tile));
        layer.roughness = layer.roughness.or(Some(base.roughness));
    }
    look
}

/// The color that a picture has from far away.
pub fn mean(file: &str, library: &Library) -> Color {
    let Ok((_, stored)) = library.find::<Stored>(file) else { return Color::WHITE };
    let texels = stored.rgba(0, stored.levels - 1);
    let texels = texels.as_chunks::<4>().0;
    let part =
        |k: usize| texels.iter().map(|texel| f64::from(texel[k])).sum::<f64>() / 255. / texels.len().max(1) as f64;
    Color::rgb(part(0), part(1), part(2))
}
