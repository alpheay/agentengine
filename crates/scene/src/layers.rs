//! All tables that have a say in one entity.
use crate::Scenes;
use crate::file::{File, Kind, Node, short};
use crate::place::copies;
use agentengine_reflect::fits;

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
    let steps: Vec<&str> = entity.split('.').filter(|step| !step.is_empty()).collect();
    let mut lists = vec![false; steps.len()];
    let found = search(scenes, path, &steps, &mut Lists { lists: &mut lists, all: false });
    // A table that speaks of a whole list counts only where there is one.
    if !lists.contains(&true) {
        found
    } else {
        search(scenes, path, &steps, &mut Lists { lists: &mut lists, all: true })
    }
}

/// For each step of a name, whether a list has made what it names.
struct Lists<'l> {
    lists: &'l mut [bool],
    /// They are known, so that tables count which speak of all.
    all: bool,
}

fn search<'a>(scenes: &'a Scenes, path: &str, steps: &[&str], lists: &mut Lists<'_>) -> Vec<Layer<'a>> {
    let mut found = Vec::new();
    match Kind::of(path) {
        Some(Kind::Scene) => {
            for file in scene_files(scenes, path) {
                if let Some(entities) = file.root.get("entities").filter(|_| !steps.is_empty()) {
                    among(scenes, file, entities, steps, 0, lists, &mut found);
                }
            }
        }
        Some(Kind::Prefab) => {
            if let Some(file) = scenes.files.get(path) {
                body(scenes, Layer { file, node: &file.root, copy: None }, steps, 0, lists, &mut found);
            }
        }
        _ => {}
    }
    found
}

/// The scenes that a name in `include` stands for. A `*` is any text without a `/`, so `props/*` is one folder and none of
/// those inside of it. They come in the order of their names, whatever the order in a file system. Whoever says
/// `props/*` in `props/all` does not mean itself.
pub(crate) fn included<'a>(scenes: &'a Scenes, file: &File, name: &'a str) -> Vec<&'a str> {
    if !name.contains('*') {
        return vec![name];
    }
    let is_meant = |known: &str| {
        known != short(&file.path)
            && known.split('/').count() == name.split('/').count()
            && name.split('/').zip(known.split('/')).all(|(pattern, part)| fits(pattern, part))
    };
    let mut found: Vec<&str> = scenes.scenes().filter(|known| !name.contains("**") && is_meant(known)).collect();
    // The paths of the files have another order: `a-b.toml` is before `a.toml`.
    found.sort_unstable();
    found
}

/// A scene and what it includes, the last word first.
pub(crate) fn scene_files<'a>(scenes: &'a Scenes, path: &str) -> Vec<&'a File> {
    fn collect<'a>(scenes: &'a Scenes, path: &str, above: &mut Vec<String>, files: &mut Vec<&'a File>) {
        let is_known = above.iter().any(|known| known == path) || files.iter().any(|known| known.path == path);
        let Some(file) = scenes.files.get(path).filter(|_| !is_known) else { return };
        above.push(path.to_owned());
        let include = file.root.get("include");
        let names = include.and_then(Node::list).unwrap_or_default().iter().filter_map(Node::text);
        let names = include.and_then(Node::text).into_iter().chain(names);
        for name in names.flat_map(|name| included(scenes, file, name)) {
            collect(scenes, &Kind::Scene.path(name), above, files);
        }
        above.pop();
        files.push(file);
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

/// Whether the table of an entity can speak of all of a list that another file makes: `[parts.shutter]` for `shutter-1`,
/// `shutter-2` and so on. It says neither what they are nor where.
pub(crate) fn means_all(node: &Node) -> bool {
    let places = crate::look::PLACES.into_iter();
    node.table().is_some_and(|table| !table.is_empty())
        && ["prefab", "at"].into_iter().chain(places).all(|key| node.get(key).is_none())
}

/// More prefabs inside each other than this are a circle, which the builder tells of.
const DEEPEST: usize = 64;

fn among<'a>(
    scenes: &'a Scenes,
    file: &'a File,
    table: &'a Node,
    steps: &[&str],
    depth: usize,
    lists: &mut Lists<'_>,
    found: &mut Vec<Layer<'a>>,
) {
    let Some((name, rest)) = steps.split_first() else { return };
    if let Some(node) = table.get(name).filter(|node| !makes_copies(node)) {
        body(scenes, Layer { file, node, copy: None }, rest, depth, lists, found);
    }
    if let Some((base, index)) = copy_number(name) {
        let makes_it = |node: &&Node| makes_copies(node) && node.get("at").is_some_and(|at| index < copies(at));
        let step = lists.lists.len() - steps.len();
        let list = table.get(base).filter(makes_it);
        lists.lists[step] |= list.is_some();
        let all = table.get(base).filter(|node| lists.all && lists.lists[step] && means_all(node));
        if let Some(node) = list.or(all) {
            body(scenes, Layer { file, node, copy: Some(index) }, rest, depth, lists, found);
        }
    }
}

fn body<'a>(
    scenes: &'a Scenes,
    layer: Layer<'a>,
    rest: &[&str],
    depth: usize,
    lists: &mut Lists<'_>,
    found: &mut Vec<Layer<'a>>,
) {
    if depth > DEEPEST {
        return;
    }
    if rest.is_empty() {
        found.push(layer);
    } else if let Some(parts) = layer.node.get("parts") {
        among(scenes, layer.file, parts, rest, depth + 1, lists, found);
    }
    let base = layer.node.get("prefab").or_else(|| layer.node.get("extends")).and_then(Node::text);
    if let Some(file) = base.and_then(|name| scenes.files.get(&Kind::Prefab.path(name))) {
        body(scenes, Layer { file, node: &file.root, copy: None }, rest, depth + 1, lists, found);
    }
}
