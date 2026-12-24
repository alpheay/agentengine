//! All tables that have a say in one entity.
use crate::Scenes;
use crate::file::{File, Kind, Node};
use crate::place::copies;

#[derive(Clone, Copy)]
pub(crate) struct Layer<'a> {
    pub file: &'a File,
    /// The table of the entity.
    pub node: &'a Node,
    /// The number of this copy, from 0, when the table makes several.
    pub copy: Option<usize>,
}

/// From the one that has the last word down to the prefab at the bottom. `path` is a scene or a
/// prefab file, and the root of a prefab has the name `""`.
pub(crate) fn layers<'a>(scenes: &'a Scenes, path: &str, entity: &str) -> Vec<Layer<'a>> {
    let mut found = Vec::new();
    let steps: Vec<&str> = entity.split('.').filter(|step| !step.is_empty()).collect();
    match Kind::of(path) {
        Some(Kind::Scene) => {
            for file in scene_files(scenes, path) {
                if let Some(entities) = file.root.get("entities").filter(|_| !steps.is_empty()) {
                    among(scenes, file, entities, &steps, 0, &mut found);
                }
            }
        }
        Some(Kind::Prefab) => {
            if let Some(file) = scenes.files.get(path) {
                body(scenes, Layer { file, node: &file.root, copy: None }, &steps, 0, &mut found);
            }
        }
        _ => {}
    }
    found
}

/// A scene and what it includes, the last word first.
pub(crate) fn scene_files<'a>(scenes: &'a Scenes, path: &str) -> Vec<&'a File> {
    fn collect<'a>(scenes: &'a Scenes, path: &str, above: &mut Vec<String>, files: &mut Vec<&'a File>) {
        let Some(file) = scenes.files.get(path).filter(|_| !above.iter().any(|known| known == path)) else { return };
        above.push(path.to_owned());
        let include = file.root.get("include");
        let names = include.and_then(Node::list).unwrap_or_default().iter().filter_map(Node::text);
        for name in include.and_then(Node::text).into_iter().chain(names) {
            collect(scenes, &Kind::Scene.path(name), above, files);
        }
        above.pop();
        if !files.iter().any(|known| known.path == file.path) {
            files.push(file);
        }
    }
    let mut files = Vec::new();
    collect(scenes, path, &mut Vec::new(), &mut files);
    files.reverse();
    files
}

/// `crate-3` is the third copy of `crate`.
pub(crate) fn copy_number(name: &str) -> Option<(&str, usize)> {
    let (base, number) = name.rsplit_once('-')?;
    let index = number.parse::<usize>().ok()?.checked_sub(1)?;
    (!base.is_empty() && !number.starts_with(['0', '+'])).then_some((base, index))
}
pub(crate) fn is_copy_of(name: &str, base: &str) -> bool {
    copy_number(name).is_some_and(|(of, _)| of == base)
}

/// Whether the table of an entity makes several of it.
pub(crate) fn makes_copies(node: &Node) -> bool {
    let several = |at: &Node| {
        // A letter that is drawn once is one entity with its plain name.
        at.table().is_some() && (at.get("letter").is_none() || copies(at) != 1)
            || at.list().is_some_and(|l| l.is_empty() || l.iter().any(|item| item.list().is_some()))
    };
    node.get("at").is_some_and(several)
}

/// More prefabs inside each other than this are a circle, which the builder tells of.
const DEEPEST: usize = 64;

fn among<'a>(
    scenes: &'a Scenes,
    file: &'a File,
    table: &'a Node,
    steps: &[&str],
    depth: usize,
    found: &mut Vec<Layer<'a>>,
) {
    let Some((name, rest)) = steps.split_first() else { return };
    if let Some(node) = table.get(name).filter(|node| !makes_copies(node)) {
        body(scenes, Layer { file, node, copy: None }, rest, depth, found);
    }
    if let Some((base, index)) = copy_number(name) {
        let makes_it = |node: &&Node| makes_copies(node) && node.get("at").is_some_and(|at| index < copies(at));
        if let Some(node) = table.get(base).filter(makes_it) {
            body(scenes, Layer { file, node, copy: Some(index) }, rest, depth, found);
        }
    }
}

fn body<'a>(scenes: &'a Scenes, layer: Layer<'a>, rest: &[&str], depth: usize, found: &mut Vec<Layer<'a>>) {
    if depth > DEEPEST {
        return;
    }
    if rest.is_empty() {
        found.push(layer);
    } else if let Some(parts) = layer.node.get("parts") {
        among(scenes, layer.file, parts, rest, depth + 1, found);
    }
    let base = layer.node.get("prefab").or_else(|| layer.node.get("extends")).and_then(Node::text);
    if let Some(file) = base.and_then(|name| scenes.files.get(&Kind::Prefab.path(name))) {
        body(scenes, Layer { file, node: &file.root, copy: None }, rest, depth + 1, found);
    }
}
