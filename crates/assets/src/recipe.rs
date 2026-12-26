//! `assets.toml`: how the files of a source folder become assets.
use crate::pattern;
use agentengine_core::table::{self, Problems};
use agentengine_core::{Fault, Result};
use serde::{Deserialize, Serialize};

pub(crate) const FILE: &str = "assets.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Recipe {
    /// Files that are not assets.
    pub ignore: Vec<String>,
    pub texture: Vec<TextureRule>,
    pub sound: Vec<SoundRule>,
    pub model: Vec<ModelRule>,
    pub array: Vec<ArrayRule>,
    pub atlas: Vec<AtlasRule>,
}

type Patterns = Vec<String>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TextureRule {
    files: Patterns,
    mipmaps: Option<bool>,
    alpha_border: Option<bool>,
    scale: Option<f32>,
    compress: Option<Compress>,
}

/// A quarter of the memory, for a small loss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Compress {
    #[default]
    None,
    Color,
    /// Bumps, of which only red and green are kept.
    Normal,
    /// Like `Color` if it is large and twice as wide as high, as the picture of a sky is.
    #[serde(skip_deserializing)]
    Sky,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SoundRule {
    files: Patterns,
    compress: Option<bool>,
    #[serde(rename = "loop")]
    looped: Option<[i64; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelRule {
    files: Patterns,
    lods: Option<bool>,
    compress: Option<bool>,
}

/// Images of one size, uploaded as the layers of one texture.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArrayRule {
    pub path: String,
    pub layers: Patterns,
}

/// Images of any size on one sheet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtlasRule {
    pub path: String,
    pub images: Patterns,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct TextureSettings {
    pub mipmaps: bool,
    /// Spread colour into the transparent pixels around a shape, so that
    /// filtering does not mix in whatever colour they had.
    pub alpha_border: bool,
    /// Size of a vector image relative to its own.
    pub scale: f32,
    pub compress: Compress,
}

impl Default for TextureSettings {
    fn default() -> Self {
        Self { mipmaps: true, alpha_border: true, scale: 1.0, compress: Compress::None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct SoundSettings {
    pub compress: bool,
    /// First and last frame to repeat. Negative numbers count from the end.
    pub looped: Option<[i64; 2]>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self { compress: true, looped: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub(crate) struct ModelSettings {
    /// Whether it gets coarser levels. Without an answer only a heavy one does.
    pub lods: Option<bool>,
    /// Keep the images inside it in blocks, if they are large and their sides allow it.
    pub compress: bool,
}

/// A recipe with the text it came from, for the lines in faults.
pub(crate) struct RecipeFile {
    pub recipe: Recipe,
    /// Added to the names of the files below the recipe's folder.
    prefix: String,
    file: String,
    text: String,
}

impl RecipeFile {
    pub fn parse(prefix: &str, file: &str, text: String) -> Result<Self, Vec<Fault>> {
        Ok(Self { recipe: table::parse(file, &text)?, prefix: prefix.into(), file: file.into(), text })
    }

    fn covers(&self, patterns: &Patterns, name: &str) -> bool {
        name.strip_prefix(&*self.prefix).is_some_and(|name| patterns.iter().any(|p| pattern::matches(p, name)))
    }

    pub fn ignores(&self, name: &str) -> bool {
        name.strip_prefix(&*self.prefix)
            .is_some_and(|name| self.recipe.ignore.iter().any(|p| pattern::matches(p, name)))
    }

    pub fn adjust_texture(&self, name: &str, settings: &mut TextureSettings) {
        for rule in self.recipe.texture.iter().filter(|r| self.covers(&r.files, name)) {
            settings.mipmaps = rule.mipmaps.unwrap_or(settings.mipmaps);
            settings.alpha_border = rule.alpha_border.unwrap_or(settings.alpha_border);
            settings.scale = rule.scale.unwrap_or(settings.scale);
            settings.compress = rule.compress.unwrap_or(settings.compress);
        }
    }

    pub fn adjust_sound(&self, name: &str, settings: &mut SoundSettings) {
        for rule in self.recipe.sound.iter().filter(|r| self.covers(&r.files, name)) {
            settings.compress = rule.compress.unwrap_or(settings.compress);
            settings.looped = rule.looped.or(settings.looped);
        }
    }

    pub fn adjust_model(&self, name: &str, settings: &mut ModelSettings) {
        for rule in self.recipe.model.iter().filter(|r| self.covers(&r.files, name)) {
            settings.lods = rule.lods.or(settings.lods);
            settings.compress = rule.compress.unwrap_or(settings.compress);
        }
    }

    /// The names a list of patterns stands for, in the order of the patterns.
    pub fn select<'a>(&self, patterns: &Patterns, names: impl Iterator<Item = &'a str> + Clone) -> Vec<&'a str> {
        let mut found: Vec<&str> = Vec::new();
        for pattern in patterns {
            for name in
                names.clone().filter(|n| n.strip_prefix(&*self.prefix).is_some_and(|n| pattern::matches(pattern, n)))
            {
                if !found.contains(&name) {
                    found.push(name);
                }
            }
        }
        found
    }

    pub fn full(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }

    /// A texture or sound rule for a file that is gone does nothing. Say so.
    pub fn unused_rules(&self, names: &[&str]) -> Vec<Fault> {
        let recipe = &self.recipe;
        let textures = recipe.texture.iter().enumerate().map(|(i, rule)| (format!("texture.{i}.files"), &rule.files));
        let sounds = recipe.sound.iter().enumerate().map(|(i, rule)| (format!("sound.{i}.files"), &rule.files));
        let models = recipe.model.iter().enumerate().map(|(i, rule)| (format!("model.{i}.files"), &rule.files));
        textures.chain(sounds).chain(models).flat_map(|(key, patterns)| self.unmatched(&key, patterns, names)).collect()
    }

    /// The patterns of one list that stand for no file. `key` leads to the list.
    pub fn unmatched(&self, key: &str, patterns: &Patterns, names: &[&str]) -> Vec<Fault> {
        let mut problems = Problems::default();
        // The rule for all models, as each new game has it, may also find none so far.
        let is_for_all = |pattern: &str| key.starts_with("model.") && ["**/*.glb", "**/*.gltf"].contains(&pattern);
        for (i, pattern) in patterns.iter().enumerate().filter(|(_, pattern)| !is_for_all(pattern)) {
            let matches = |name: &&str| name.strip_prefix(&*self.prefix).is_some_and(|n| pattern::matches(pattern, n));
            if !names.iter().any(matches) {
                problems.at(format!("{key}.{i}"), format!("no file matches `{pattern}`"), "correct or remove it");
            }
        }
        problems.faults(&self.file, &self.text)
    }
}
