//! What can be in a file, for agents and for tools.
use crate::Origin;
use crate::build::{PREFAB_WORDS, SCENE_WORDS, WORDS};
use crate::place;
use agentengine_reflect::{Component, Map, Shape, Shapes, Value, json};
use agentengine_world::Types;
use std::fmt::Write;

const GRAMMAR: &str = r##"# scenes/level.toml is the scene `level`. prefabs/hero.toml is the prefab `hero`.
# Every key is optional, apart from those of a component without a default.

A scene file:
    include = ["lights", "props/*"]  # Other scenes whose entities are part of this one. `*`: all in that folder.
    needs = ["player"]               # Entities that the program or another scene makes first.
    remove = ["crate-2"]             # Copies, or entities of an included scene, that are not wanted.
    floor = -50                      # `check` warns of entities below this height.
    values = { tall = 3 }            # Written as "$tall" where a value is expected.
    [entities.crate]                 # An entity called `crate`: see below.

An entity:
    prefab = "crate"                 # Everything of this prefab, changed by the lines below.
    parent = "ship"                  # It moves with this entity, and goes with it.
    at = [0, 1, 0]                   # The position. A list or pattern of them makes copies: crate-1, crate-2.
    remove = ["health", "target.who", "parts.lid"]   # A component, an optional value or a part of the prefab.
    health = { now = 50 }            # A component. If the prefab has it, only these fields change.
    parts.lid = { prefab = "lid" }   # An entity inside of this one, called `crate.lid`.
    parts.lid.health.now = 5         # The same changes one that the prefab brings, or all of its list: lid-1, lid-2.

A prefab file has the lines of one entity at its top, without `prefab`, `parent` and `at`, and also:
    extends = "box"                  # Everything of this prefab, changed by this file.
    spawned = true                   # The program uses it, so `check` does not call it unused.
    needs, values                    # As in a scene.

The name of an entity is looked for inside of the entity that says it, then around it. `.` is the
entity itself, `..` the one around it, and "/crate" begins at the top. values.toml has values for all files.

Patterns for `at`:
"##;

/// Everything that can be in a scene or prefab file, as short text: the words, the patterns for
/// `at` and all components with their fields, limits and defaults.
pub fn describe(types: &Types) -> String {
    let mut patterns = Shapes::default();
    place::describe(&mut patterns);
    let mut out = GRAMMAR.to_owned();
    out += &patterns.text();
    out += "\nComponents:\n";
    let mut shapes = Shapes::default();
    let makers: Vec<&str> = types.makers().collect();
    for (name, shape) in components(types, &mut shapes) {
        // Those can be changed as `parts.NAME`, like what a prefab brings.
        let more = if makers.contains(&name) { ", which brings parts" } else { "" };
        let _ = writeln!(out, "{name}: {}{more}", kind(&shape));
    }
    let _ = writeln!(out, "\n{}", shapes.text().trim_end());
    // As a comment in TOML, which has no null either.
    let line = |line: &str| match line.trim_start().strip_prefix("// ") {
        Some(text) => format!("{}# {text}\n", &line[..line.len() - line.trim_start().len()]),
        None => line.replace(" or null", " (optional)") + "\n",
    };
    out.lines().map(line).collect()
}

/// Those that a file can have.
fn components(types: &Types, shapes: &mut Shapes) -> Vec<(&'static str, Shape)> {
    let names = types.names().filter(|name| *name != Origin::NAME);
    names.filter_map(|name| Some((name, types.shape(name, shapes)?))).collect()
}

fn kind(shape: &Shape) -> String {
    match shape {
        Shape::Named(name) => name.clone(),
        // A component that is only one value.
        Shape::Whole(kind) | Shape::Vector(kind, _) | Shape::Handle(kind) | Shape::Record(kind, _) => (*kind).into(),
        Shape::Number => "number".into(),
        Shape::Text => "text".into(),
        Shape::Bool => "bool".into(),
        Shape::Optional(inner) => format!("{} (optional)", kind(inner)),
        Shape::List(inner) | Shape::Array(inner, _) => format!("[{}, ...]", kind(inner)),
        Shape::Map(inner) => format!("{{ key = {}, ... }}", kind(inner)),
        Shape::Tuple(items) => format!("[{}]", items.iter().map(kind).collect::<Vec<_>>().join(", ")),
        Shape::Either(items) => items.iter().map(kind).collect::<Vec<_>>().join(" or "),
        Shape::Any => "any".into(),
    }
}

/// A JSON Schema for scene and prefab files, for editors and tools. [`Scenes::check`](crate::Scenes::check)
/// knows more: whether a field is needed depends on the prefab, so the schema asks for none.
pub fn schema(types: &Types) -> Value {
    let mut shapes = Shapes::default();
    let components = components(types, &mut shapes);
    let mut definitions = Map::new();
    let mut entity = Map::new();
    for (name, shape) in &components {
        let mut one = shapes.json_schema(shape);
        if let Some(Value::Object(more)) = one.as_object_mut().and_then(|map| map.remove("$defs")) {
            definitions.extend(more);
        }
        entity.insert((*name).to_owned(), one);
    }
    definitions.values_mut().chain(entity.values_mut()).for_each(|schema| loosen(schema, true));
    let mut patterns = Shapes::default();
    place::describe(&mut patterns);
    let mut patterns = patterns.json_schema(&Shape::Any)["$defs"].take();
    loosen(&mut patterns, false);
    // A game can have a component with the same name.
    let patterns: Value = patterns.to_string().replace("#/$defs/", "#/$defs/at.").parse().unwrap_or_default();
    for (name, one) in patterns.as_object().into_iter().flatten() {
        definitions.insert(format!("at.{name}"), one.clone());
    }
    let place = json!({"type": "array", "items": {"type": ["number", "string"]}, "minItems": 2, "maxItems": 3});
    let pattern = |name: &str| json!({"$ref": format!("#/$defs/at.{name}")});
    let names = json!({"anyOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]});
    let words: Map<String, Value> = WORDS
        .iter()
        .map(|word| {
            let schema = match *word {
                "at" => json!({"anyOf": [place, {"type": "array", "items": place},
                    pattern("Grid"), pattern("Ring"), pattern("Line"), pattern("Scatter"), pattern("Letter"),
                    {"type": "string"}]}),
                "remove" => names.clone(),
                "parts" => json!({"type": "object", "additionalProperties": {"$ref": "#/$defs/entity"}}),
                _ => json!({"type": "string"}),
            };
            ((*word).to_owned(), schema)
        })
        .collect();
    let object = |properties: Map<String, Value>| json!({"type": "object", "properties": properties, "additionalProperties": false});
    let top = |word: &str| match word {
        "values" => json!({"type": "object"}),
        "floor" => json!({"type": "number"}),
        "spawned" => json!({"type": "boolean"}),
        "extends" => json!({"type": "string"}),
        "entities" | "parts" => json!({"type": "object", "additionalProperties": {"$ref": "#/$defs/entity"}}),
        _ => names.clone(),
    };
    let mut prefab = entity.clone();
    prefab.extend(PREFAB_WORDS.iter().map(|word| ((*word).to_owned(), top(word))));
    let scene: Map<String, Value> = SCENE_WORDS.iter().map(|word| ((*word).to_owned(), top(word))).collect();
    entity.extend(words);
    definitions.insert("entity".into(), object(entity));
    definitions.insert("scene".into(), object(scene));
    definitions.insert("prefab".into(), object(prefab));
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "anyOf": [{"$ref": "#/$defs/scene"}, {"$ref": "#/$defs/prefab"}],
        "$defs": definitions,
    })
}

/// `"$name"` can stand for any value, and a prefab can have the fields that are missing.
fn loosen(schema: &mut Value, based: bool) {
    match schema {
        Value::Object(map) => {
            let names = map.get("required").and_then(Value::as_array).cloned().unwrap_or_default();
            // For a variant of an enum it is the name, which has to be there.
            let is_variant = map.get("properties").and_then(Value::as_object).is_some_and(|fields| fields.len() == 1);
            if based && !is_variant {
                map.remove("required");
                if !names.is_empty() {
                    let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
                    let old = map.get("description").and_then(Value::as_str).unwrap_or_default();
                    let text = format!("{old} Needed, unless the prefab has it: {}.", names.join(", "));
                    map.insert("description".into(), text.trim().into());
                }
            }
            if let Some(Value::String(kind)) = map.get("type").filter(|kind| *kind != "string").cloned() {
                map.insert("type".into(), json!([kind, "string"]));
            }
            if let Some(Value::Array(choices)) = map.get_mut("oneOf") {
                choices.push(json!({"type": "string", "pattern": "^\\$"}));
            }
            map.values_mut().for_each(|value| loosen(value, based));
        }
        Value::Array(list) => list.iter_mut().for_each(|value| loosen(value, based)),
        _ => {}
    }
}
