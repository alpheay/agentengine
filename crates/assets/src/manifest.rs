//! What a cooked folder contains.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Texture,
    Sound,
    Model,
    Font,
    Numbers,
    Text,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    /// Name of the blob: the hash of its bytes.
    pub blob: String,
    /// Size of the blob.
    pub bytes: u64,
    /// Other assets this one names, for example the images of a model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// Shaders that the materials of a model name. They are code of the renderer
    /// and not assets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shaders: Vec<String>,
}

/// Asset path to blob. The same sources give the same manifest on every
/// computer. An asset's path is the path of its source file below its root.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub assets: BTreeMap<String, Entry>,
}

impl Manifest {
    /// The known path most similar to a wrong one.
    pub(crate) fn closest(&self, path: &str) -> Option<&str> {
        let limit = path.len() / 3 + 1;
        self.assets
            .keys()
            .map(|known| (distance(known, path), known))
            .filter(|(d, _)| *d <= limit)
            .min()
            .map(|(_, known)| known.as_str())
    }
}

/// Edits needed to turn one text into the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = i;
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (diagonal + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}
