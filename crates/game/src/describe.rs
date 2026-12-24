//! The types of a game as text, for somebody who has not read its code.
use crate::base::Base;
use crate::game::Game;
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Reflect, Shape, Shapes, TypeKind, TypeShape, Value, closest, json};
use agentengine_world::Types;
use std::fmt::Write;

const SHEETS: &str = "\
What is in an image: `assets/hero.toml` beside `assets/hero.png`. Without this file the whole image is frame 0.

    grid = { size = [16, 16] }                              # Frames are numbered row by row from the upper left.
    clips.run = { frames = \"0-5\", fps = 12, events = { 2 = \"step\" } }
    tags.solid = \"8-15\"                                     # Tiles that stop a body.
    terrains.grass = { kind = \"nine\", tiles = \"16-24\" }     # A tilemap says \"grass\", its neighbours choose the tile.

An entity shows it with `sprite = { image = \"hero.png\" }` and `sprite_animation = { clip = \"run\" }`.
";
const EFFECTS: &str = "\
Particles: `assets/effects/dust.toml` is the effect `dust` of an `emitter` and of `step.effect`.

    duration = 0.2
    [emitters.puff]
    burst = 12
    lifetime = [0.3, 0.6]                                 # A range: each particle has its own.
    speed = [1, 3]
    size = [[0, 0.2], [1, 0]]                             # A curve: from birth (0) to death (1).
    color = { any = [\"#ffd080\", \"#ff9040\"] }

`describe assets` lists those of the engine, and `describe fire` shows the file of one, to copy and change.
";

/// How a file is written: an example, and every key.
fn file<T: Reflect>(example: &str) -> String {
    let mut shapes = Shapes::default();
    T::describe(&mut shapes);
    format!("{example}\n{}", plain(&shapes.text()))
}

/// Everything, or what has to do with `about`: a type, a component, a command or a field.
pub fn describe<G: Game>(base: &Base, about: &str) -> Result<String> {
    let types = &*base.types;
    match about {
        "scenes" => return Ok(agentengine_scene::describe(types)),
        "assets" => return Ok(crate::stock::all(&base.library)),
        "sheets" => return Ok(file::<agentengine_sprite::Sheet>(SHEETS)),
        "effects" => return Ok(file::<agentengine_particles::Effect>(EFFECTS)),
        "keys" => return Ok(crate::controls::describe()),
        "code" => return Ok(include_str!("../../../docs/Interface.md").to_owned()),
        _ => {}
    }
    let mut shapes = Shapes::default();
    let command = G::Command::describe(&mut shapes);
    let commands = shapes.types().count();
    let state = G::describe(&mut shapes);
    let parts = types.shapes(&mut shapes);
    // What the engine brings is only named, to keep this short.
    let mut engine = Types::default();
    crate::look::types(&mut engine);
    let mut known = Shapes::default();
    let engine = engine.shapes(&mut known);
    let is_known = |shape: &TypeShape| known.get(&shape.name).is_some();
    // One block for each type, in the same order.
    let text = plain(&shapes.text());
    let blocks: Vec<(&TypeShape, &str)> = shapes.types().zip(text.trim_end().split("\n\n")).collect();
    let mut out = String::new();
    if about.is_empty() || about == "commands" {
        let _ = writeln!(out, "# {}: commands\n", G::NAME);
        let examples = examples(&command, &shapes);
        if examples.is_empty() {
            out.push_str("There are none. Press keys instead, see the verb `controls`.\n");
        } else {
            out.push_str("`send` takes one of these:\n\n");
            examples.iter().for_each(|example| {
                let _ = writeln!(out, "    {example}");
            });
        }
        blocks[..commands].iter().for_each(|(_, block)| {
            let _ = writeln!(out, "\n{block}");
        });
        if !about.is_empty() {
            return Ok(out);
        }
        let _ = writeln!(out, "\n# State, and what it is made of\n");
        out.push_str("`state` and `set` take paths into it, such as `world/player/transform/position/y`.\n");
        blocks[commands..].iter().filter(|(shape, _)| !is_known(shape)).for_each(|(_, block)| {
            let _ = writeln!(out, "\n{block}");
        });
        let names = |of_engine: bool| {
            let names: Vec<&str> = parts.keys().copied().filter(|n| engine.contains_key(n) == of_engine).collect();
            names.join(", ")
        };
        let _ = writeln!(out, "\n# Components of the entities\n");
        if parts.len() > engine.len() {
            let _ = writeln!(out, "Of the game: {}", names(false));
        }
        let _ = writeln!(out, "Of the engine: {}", names(true));
        out.push_str("`describe material` tells of one.\n");
        let scenes = base.names::<G>();
        if !scenes.is_empty() {
            let _ = writeln!(out, "\n# Scenes\n\n{}", scenes.join(", "));
        }
        out.push_str(
            "\n`describe scenes`: how scene files are written. `describe assets`: the names of sounds, effects, models,\n\
             tiles and textures. `describe sheets`: files of images with frames and tiles. `describe effects`: of particles.\n\
             `describe keys`: the names of keys.\n",
        );
        let _ = writeln!(
            out,
            "\n# What the code can call\n\n{}\n`describe Step` lists the fields and functions of one, in this case. `describe code` shows the calls that most games\n\
             need, in one program.",
            crate::api::NAMES
        );
        return Ok(out);
    }
    let same = |name: &str| name.eq_ignore_ascii_case(about) || name.replace('_', "").eq_ignore_ascii_case(about);
    let mut wanted: Vec<&str> = Vec::new();
    let named = |shape: &Shape| if let Shape::Named(name) = shape { Some(name.clone()) } else { None };
    let of_part = parts.iter().find(|(name, _)| same(name)).and_then(|(_, shape)| named(shape));
    let root = if same("state") { named(&state) } else { None };
    // `Step` is a type of the code, and `step` can be a field of something.
    let in_code = crate::api::one(about, true).is_some();
    for (shape, _) in &blocks {
        let fields: Vec<&str> = match &shape.kind {
            TypeKind::Struct { fields, .. } => fields.iter().map(|f| f.name).collect(),
            TypeKind::Enum { variants } => variants.iter().map(|v| v.name).collect(),
        };
        let own = same(&shape.name) || [&of_part, &root].into_iter().flatten().any(|name| *name == shape.name);
        if own || !in_code && fields.iter().any(|name| same(name)) {
            wanted.push(&shape.name);
        }
    }
    let mut code = crate::api::one(about, wanted.is_empty()).map(|text| plain(&text));
    // An effect can have the name of a command.
    let asset = crate::stock::one(&base.library, about);
    if wanted.is_empty() {
        if let Some(found) = asset.or(code.map(Ok)) {
            return found;
        }
        let names = blocks.iter().map(|(shape, _)| shape.name.as_str()).chain(parts.keys().copied());
        let names = names.chain(crate::api::NAMES.split(", "));
        return Err(Fault::new(format!("there is no type, component or field `{about}`")).fix(closest(about, names)));
    }
    // The component before other types of this name.
    wanted.sort_by_key(|name| of_part.as_deref() != Some(*name));
    // And what these refer to.
    let mut next = 0;
    while let Some(name) = wanted.get(next) {
        next += 1;
        if let Some((shape, _)) = blocks.iter().find(|(shape, _)| shape.name == *name) {
            let mut more = Vec::new();
            each_field(shape, &mut |field| refers(field, &mut more));
            for name in more {
                if let Some((shape, _)) = blocks.iter().find(|(shape, _)| shape.name == name)
                    && !wanted.contains(&shape.name.as_str())
                {
                    wanted.push(&shape.name);
                }
            }
        }
    }
    for name in wanted {
        if let Some((_, block)) = blocks.iter().find(|(shape, _)| shape.name == name) {
            let _ = writeln!(out, "{}{block}", if out.is_empty() { "" } else { "\n" });
        }
        // Before the types that it refers to, which can be many.
        if let Some(code) = code.take() {
            let _ = write!(out, "\n{code}");
        }
    }
    if let Some(Ok(asset)) = asset {
        let _ = write!(out, "\n{asset}");
    }
    Ok(out)
}

/// Without the links of the documentation, "see [`Sky`](crate::Sky)" becomes "see `Sky`", and without the lines of its
/// examples that only the compiler needs.
fn plain(text: &str) -> String {
    let mut example = false;
    let shown = |line: &&str| {
        let comment = line.trim_start().strip_prefix("//").unwrap_or_default();
        let comment = comment.strip_prefix('/').unwrap_or(comment).trim_start();
        example ^= comment.starts_with("```");
        !(example && comment.starts_with("# "))
    };
    let text = text.split_inclusive('\n').filter(shown).collect::<String>().replace("[`crate::", "[`");
    let mut out = String::with_capacity(text.len());
    let mut rest = &*text;
    while let Some(start) = rest.find("[`") {
        out.push_str(&rest[..start]);
        let link = &rest[start + 1..];
        let Some(end) = link.find("`]") else {
            out.push_str(&rest[start..]);
            return out;
        };
        out.push_str(&link[..=end]);
        rest = &link[end + 2..];
        // The address of a function has parentheses itself.
        let mut open = 0_usize;
        let end = rest.starts_with('(').then(|| {
            rest.find(|c| {
                open = (open + usize::from(c == '(')).saturating_sub(usize::from(c == ')'));
                open == 0
            })
        });
        if let Some(end) = end.flatten() {
            rest = &rest[end + 1..];
        }
    }
    out + rest
}

fn each_field(shape: &TypeShape, visit: &mut dyn FnMut(&Shape)) {
    match &shape.kind {
        TypeKind::Struct { fields, .. } => fields.iter().for_each(|f| visit(&f.shape)),
        TypeKind::Enum { variants } => variants.iter().flat_map(|v| &v.fields).for_each(|f| visit(&f.shape)),
    }
}

fn refers(shape: &Shape, names: &mut Vec<String>) {
    match shape {
        Shape::Named(name) => names.push(name.clone()),
        Shape::List(item) | Shape::Array(item, _) | Shape::Map(item) | Shape::Optional(item) => refers(item, names),
        Shape::Tuple(items) => items.iter().for_each(|item| refers(item, names)),
        Shape::Record(_, fields) => fields.iter().for_each(|(_, item)| refers(item, names)),
        _ => {}
    }
}

/// One of every kind of command, as JSON.
pub fn examples(command: &Shape, shapes: &Shapes) -> Vec<Value> {
    let named = if let Shape::Named(name) = command { shapes.get(name) } else { None };
    match named.map(|shape| &shape.kind) {
        Some(TypeKind::Enum { variants }) => variants
            .iter()
            .map(|v| {
                let field = |f: &agentengine_reflect::FieldShape| {
                    f.default.clone().filter(|v| !v.is_null()).unwrap_or_else(|| example(&f.shape, shapes, 0))
                };
                let inner = match (&v.fields[..], v.bare, v.list) {
                    ([], ..) => return v.name.into(),
                    ([only], true, _) => field(only),
                    (fields, _, true) => fields.iter().map(field).collect(),
                    (fields, ..) => fields.iter().map(|f| (f.name.to_owned(), field(f))).collect(),
                };
                json!({v.name: inner})
            })
            .collect(),
        Some(TypeKind::Struct { .. }) => vec![example(command, shapes, 0)],
        // `()`
        None if matches!(command, Shape::Any) => Vec::new(),
        None => vec![example(command, shapes, 0)],
    }
}

fn example(shape: &Shape, shapes: &Shapes, depth: usize) -> Value {
    match shape {
        Shape::Any | Shape::Optional(_) => Value::Null,
        Shape::Bool => true.into(),
        Shape::Whole(_) => 1.into(),
        Shape::Number => 1.0.into(),
        Shape::Text => "text".into(),
        // An entity by its name, or a file.
        Shape::Handle(what) => (*what).into(),
        Shape::Vector("Color", _) => "#ff8800".into(),
        Shape::Vector("Quat", _) => json!([0, 90, 0]),
        Shape::Vector(_, n) => (0..*n).map(|i| Value::from(u32::from(i == 0))).collect(),
        Shape::Record(_, fields) => {
            fields.iter().map(|(name, item)| ((*name).to_owned(), example(item, shapes, depth + 1))).collect()
        }
        Shape::List(item) => json!([example(item, shapes, depth + 1)]),
        Shape::Array(item, n) => (0..*n).map(|_| example(item, shapes, depth + 1)).collect(),
        Shape::Map(item) => json!({"name": example(item, shapes, depth + 1)}),
        Shape::Tuple(items) => items.iter().map(|item| example(item, shapes, depth + 1)).collect(),
        Shape::Named(_) if depth > 4 => "...".into(),
        Shape::Named(name) => match shapes.get(name).map(|shape| &shape.kind) {
            Some(TypeKind::Struct { list, fields }) => {
                let field = |f: &agentengine_reflect::FieldShape| {
                    f.default.clone().unwrap_or_else(|| example(&f.shape, shapes, depth + 1))
                };
                if *list {
                    fields.iter().map(field).collect()
                } else {
                    fields.iter().map(|f| (f.name.to_owned(), field(f))).collect()
                }
            }
            Some(TypeKind::Enum { .. }) => {
                examples(&Shape::Named(name.clone()), shapes).into_iter().next().unwrap_or_default()
            }
            None => Value::Null,
        },
    }
}

#[test]
fn text_has_no_links() {
    assert_eq!(plain("see [`Sky`](crate::Sky) and [`Light`], [1, 2]"), "see `Sky` and `Light`, [1, 2]");
    assert_eq!(plain("open [`Sky"), "open [`Sky");
}
