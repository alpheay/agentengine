//! Maps of the editor Tiled, saved as JSON (`.tmj`), with their tile sets (`.tsj`).
use crate::cells::MISSING_SET;
use crate::file::{At, File, beside};
use crate::sheet::{Clip, Frame, Grid, Sheet};
use crate::{Art, Form, Tile, TileLayer, Tilemap};
use agentengine_core::{Color, Fault, Result, Vec2};
use agentengine_reflect::{Map, Value};

/// What is in a map of Tiled. Places count in units of the world from the lower left corner of the map,
/// or, for one without end, from the corner between its cells 0 and -1.
#[derive(Clone, Debug, Default)]
pub struct TiledMap {
    /// Layers in the order of Tiled, from back to front. A layer with the whole number `layer` among its
    /// properties gets this layer in the world, and others get 0.
    pub tilemap: Tilemap,
    /// From all layers of objects.
    pub objects: Vec<MapObject>,
    pub background: Option<Color>,
    pub properties: Map<String, Value>,
    /// What this map has and could not be taken over.
    pub notes: Vec<String>,
}

/// A thing that somebody put into a map, for the game to understand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapObject {
    pub name: String,
    /// Its class, which older versions call type.
    pub kind: String,
    /// The name of the layer it is on.
    pub layer: String,
    /// The middle of a rectangle, a circle and a tile, and the first point of a polygon or a line.
    pub position: Vec2,
    pub degrees: f32,
    /// Around the position. `None` for a point.
    pub form: Option<Form>,
    pub tile: Option<Tile>,
    pub text: String,
    pub properties: Map<String, Value>,
}

/// Read a map of Tiled, and load the images of its tiles.
///
/// The classes of tiles and their properties that are true become tags, so a tile with the property
/// `solid` is found by `Tilemap::rects(art, "solid")`. A tile with a collision shape is `solid` too. The
/// file beside an image can add to that, for example terrains.
///
/// The `text` of the [`Source`](crate::Source) has to give the files.
pub fn load_tiled(art: &Art, path: &str) -> Result<TiledMap> {
    let xml = |path: &str| {
        let new = path.replace(".tmx", ".tmj").replace(".tsx", ".tsj");
        Fault::new("this is XML").at(path, 0).fix(format!("save it in Tiled as JSON, {new}"))
    };
    if path.ends_with(".tmx") {
        return Err(xml(path));
    }
    let text = open(art, path)?;
    let file = File { path, text: &text };
    let value = file.parse()?;
    let root = At::new(file, &value);
    if let Some(way) = root.get("orientation").filter(|way| way.value != "orthogonal") {
        return Err(way.fault(format!("a map that is {} is not supported", way.value), "make it orthogonal"));
    }
    let cell = [root.need("tilewidth")?.whole()?, root.need("tileheight")?.whole()?];
    let height = root.need("height")?.whole()?;
    if cell[0] <= 0 || cell[1] <= 0 {
        return Err(root.fault("a cell has no size", "give the map a tile size"));
    }
    let endless = root.get("infinite").is_some_and(|v| v.value == &Value::Bool(true));
    let mut reading = Reading {
        map: TiledMap::default(),
        first: Vec::new(),
        rows: if endless { 0 } else { height },
        cell,
        per_unit: art.default_pixels_per_unit(),
    };
    let per_unit = reading.per_unit;
    reading.map.tilemap.tile_size = Vec2::new(cell[0] as f32 / per_unit, cell[1] as f32 / per_unit);
    reading.map.properties = properties(&root)?;
    reading.map.background = color(&root, "backgroundcolor")?;

    for set in root.need("tilesets")?.items()? {
        let first = set.need("firstgid")?.whole()?;
        let (image, sheet) = match set.get("source") {
            None => tile_set(&set, path, &mut reading.map.notes)?,
            Some(source) => {
                let name = beside(path, source.text()?);
                if name.ends_with(".tsx") {
                    return Err(xml(&name));
                }
                let text = open(art, &name)?;
                let file = File { path: &name, text: &text };
                tile_set(&At::new(file, &file.parse()?), &name, &mut reading.map.notes)?
            }
        };
        art.load_on(&image, sheet)?;
        if reading.first.len() >= MISSING_SET.into() {
            return Err(set.fault("a map can have 255 tile sets", "put more tiles into one image"));
        }
        reading.first.push(first as u32);
        reading.map.tilemap.sets.push(image);
    }
    reading.layers(&root, true, 1.)?;
    Ok(reading.map)
}

fn open(art: &Art, path: &str) -> Result<String> {
    let fix = "check the path, and give `Art` a `Source` whose `text` reads files";
    art.text(path)?.ok_or_else(|| Fault::new("there is no such file").at(path, 0).fix(fix))
}

fn properties(at: &At<'_>) -> Result<Map<String, Value>> {
    let Some(list) = at.get("properties") else { return Ok(Map::new()) };
    list.items()?
        .into_iter()
        .map(|item| Ok((item.need("name")?.text()?.to_owned(), item.need("value")?.value.clone())))
        .collect()
}
/// Tiled writes `#rrggbb` or `#aarrggbb`.
fn color(at: &At<'_>, key: &str) -> Result<Option<Color>> {
    let Some(at) = at.get(key) else { return Ok(None) };
    let digits = at.text()?.trim_start_matches('#');
    let number = u32::from_str_radix(digits, 16).ok().filter(|_| matches!(digits.len(), 6 | 8));
    let number = number.ok_or_else(|| at.fault("this is not a colour", "write #rrggbb"))?;
    let part = |shift: u32| (number >> shift & 255) as f32 / 255.;
    Ok(Some(Color::new(part(16), part(8), part(0), if digits.len() == 8 { part(24) } else { 1. })))
}

/// The path of the image, and what the tiles are.
fn tile_set(at: &At<'_>, path: &str, notes: &mut Vec<String>) -> Result<(String, Sheet)> {
    let image = at
        .get("image")
        .ok_or_else(|| at.fault("the tile set has an image for each tile", "make one from a single image in Tiled"))?;
    let image = beside(path, image.text()?);
    let whole = |key: &str| at.get(key).map_or(Ok(0), |v| v.whole());
    let (margin, gap) = (whole("margin")?, whole("spacing")?);
    let grid = Some(Grid { size: [whole("tilewidth")?, whole("tileheight")?], margin: [margin; 2], gap: [gap; 2] });
    let mut sheet = Sheet { grid, ..Sheet::default() };
    if at.get("wangsets").is_some_and(|sets| sets.value.as_array().is_some_and(|sets| !sets.is_empty())) {
        notes.push(format!("{path}: terrains stay as they were drawn; for new ones add them to the sheet of {image}"));
    }
    let tiles = at.get("tiles").map_or(Ok(Vec::new()), |tiles| tiles.items())?;
    for tile in tiles {
        let id = tile.need("id")?.whole()? as u32;
        let mut tags = Vec::new();
        tags.extend(["class", "type"].iter().filter_map(|key| tile.get(key)?.value.as_str().map(str::to_owned)));
        let properties = properties(&tile)?;
        tags.extend(properties.iter().filter(|(_, v)| **v == Value::Bool(true)).map(|(name, _)| name.clone()));
        let shapes = tile.get("objectgroup").and_then(|group| group.get("objects")?.value.as_array().map(Vec::len));
        if shapes.is_some_and(|count| count > 0) && !properties.contains_key("solid") {
            tags.push("solid".into());
        }
        for tag in tags.into_iter().filter(|tag| !tag.is_empty()) {
            let tiles = &mut sheet.tags.entry(tag).or_default().0;
            if !tiles.contains(&Frame::Number(id)) {
                tiles.push(Frame::Number(id));
            }
        }
        let Some(moving) = tile.get("animation") else { continue };
        let mut clip = Clip { fps: 10., ..Clip::default() };
        for step in moving.items()? {
            clip.frames.0.push(Frame::Number(step.need("tileid")?.whole()? as u32));
            clip.seconds.push((step.need("duration")?.number()? / 1000.).max(0.001) as f32);
        }
        if !clip.seconds.is_empty() {
            sheet.clips.insert(format!("tile-{id}"), clip);
            sheet.moving.insert(id, format!("tile-{id}"));
        }
    }
    Ok((image, sheet))
}

struct Reading {
    map: TiledMap,
    /// The number of the first tile of each set.
    first: Vec<u32>,
    /// The row below the last.
    rows: i32,
    cell: [i32; 2],
    per_unit: f32,
}

impl Reading {
    fn layers(&mut self, at: &At<'_>, visible: bool, opacity: f32) -> Result<()> {
        for layer in at.need("layers")?.items()? {
            let name = layer.get("name").map_or(Ok(""), |name| name.text())?;
            let visible = visible && layer.get("visible").is_none_or(|v| v.value != &Value::Bool(false));
            let opacity = opacity * layer.get("opacity").map_or(Ok(1.), |v| v.number())? as f32;
            let moved = |key: &str| layer.get(key).is_some_and(|v| v.value.as_f64() != Some(0.));
            if moved("offsetx") || moved("offsety") {
                self.map.notes.push(format!("the layer `{name}` is not moved by its offset"));
            }
            match layer.need("type")?.text()? {
                "group" => self.layers(&layer, visible, opacity)?,
                "tilelayer" => self.tiles(&layer, name, visible, opacity)?,
                "objectgroup" => {
                    for object in layer.need("objects")?.items()? {
                        let object = self.object(&object, name)?;
                        self.map.objects.push(object);
                    }
                }
                other => self.map.notes.push(format!("the layer `{name}` is left out, because it is an {other}")),
            }
        }
        Ok(())
    }

    fn tiles(&mut self, at: &At<'_>, name: &str, visible: bool, opacity: f32) -> Result<()> {
        let properties = properties(at)?;
        let mut tint = color(at, "tintcolor")?.unwrap_or(Color::WHITE);
        tint.a *= opacity;
        let layer = properties.get("layer").and_then(Value::as_i64).unwrap_or(0) as i32;
        let mut made = TileLayer { name: name.to_owned(), layer, tint, visible, ..TileLayer::default() };
        let blocks = match at.get("chunks") {
            Some(chunks) => chunks.items()?,
            None => vec![at.clone()],
        };
        for block in blocks {
            let whole = |key: &str| block.get(key).map_or(Ok(0), |v| v.whole());
            let (left, top, width) = (whole("x")?, whole("y")?, block.need("width")?.whole()?.max(1));
            let data = block.need("data")?;
            for (i, id) in numbers(at, &data)?.into_iter().enumerate() {
                if let Some(tile) = self.tile(id, &data)? {
                    let (x, row) = (left + i as i32 % width, top + i as i32 / width);
                    made.cells.set([x, self.rows - 1 - row], tile);
                }
            }
        }
        self.map.tilemap.layers.push(made);
        Ok(())
    }

    /// The upper bits say how it is mirrored.
    fn tile(&self, id: u32, at: &At<'_>) -> Result<Option<Tile>> {
        let number = id & 0x0fff_ffff;
        if number == 0 {
            return Ok(None);
        }
        let set = self.first.partition_point(|first| *first <= number);
        if set == 0 || number - self.first[set - 1] > 65534 {
            return Err(at.fault(format!("no tile set has the tile {number}"), "save the map again in Tiled"));
        }
        let mut tile = Tile::new(number - self.first[set - 1]).of_set(set as u8 - 1);
        (tile.flip_x, tile.flip_y, tile.turn) = (id >> 31 != 0, id >> 30 & 1 != 0, id >> 29 & 1 != 0);
        Ok(Some(tile))
    }

    fn object(&self, at: &At<'_>, layer: &str) -> Result<MapObject> {
        let number = |key: &str| at.get(key).map_or(Ok(0.), |v| v.number());
        let text = |key: &str| at.get(key).and_then(|v| v.value.as_str()).unwrap_or_default().to_owned();
        let per_unit = f64::from(self.per_unit);
        let units = |x: f64, y: f64| Vec2::new((x / per_unit) as f32, (y / per_unit) as f32);
        let bottom = f64::from(self.rows * self.cell[1]);
        let corner = units(number("x")?, bottom - number("y")?);
        let size = units(number("width")?, number("height")?);
        let has = |key: &str| at.get(key).is_some_and(|v| v.value != &Value::Bool(false));
        let points = |key: &str| -> Result<Vec<Vec2>> {
            let Some(list) = at.get(key) else { return Ok(Vec::new()) };
            list.items()?.iter().map(|p| Ok(units(p.need("x")?.number()?, -p.need("y")?.number()?))).collect()
        };
        let tile = match at.get("gid") {
            Some(id) => self.tile(id.number()? as u32, &id)?,
            None => None,
        };
        let mut middle = Vec2::ZERO;
        let form = if has("polygon") {
            Some(Form::Polygon(points("polygon")?))
        } else if has("polyline") {
            Some(Form::Line { points: points("polyline")?, width: 0.1 })
        } else if has("point") || size == Vec2::ZERO {
            None
        } else {
            // A tile stands on its corner, and everything else hangs from it.
            let up = if tile.is_some() { 0.5 } else { -0.5 };
            middle = Vec2::new(size.x * 0.5, size.y * up);
            Some(match has("ellipse") {
                true if size.x == size.y => Form::Circle { radius: size.x * 0.5 },
                true => {
                    let turn = |i: usize| Vec2::from_angle(i as f64 / 24. * std::f64::consts::TAU) * (size * 0.5);
                    Form::Polygon((0..24).map(turn).collect())
                }
                false => Form::Rect { size, corner: 0. },
            })
        };
        // Tiled turns with the clock, around the corner.
        let degrees = -number("rotation")? as f32;
        let turned = agentengine_core::Transform2D::from_rotation(f64::from(degrees).to_radians(), corner);
        let kind = if has("class") { text("class") } else { text("type") };
        Ok(MapObject {
            name: text("name"),
            kind,
            layer: layer.to_owned(),
            position: turned * middle,
            degrees,
            form,
            tile,
            text: at.get("text").and_then(|t| t.get("text")?.value.as_str().map(str::to_owned)).unwrap_or_default(),
            properties: properties(at)?,
        })
    }
}

/// The tiles of a layer, as a list or packed into text.
fn numbers(layer: &At<'_>, data: &At<'_>) -> Result<Vec<u32>> {
    let fix = "set the tile layer format of the map to CSV in Tiled";
    if let Some(list) = data.value.as_array() {
        let read: Option<Vec<u32>> = list.iter().map(|v| v.as_u64().and_then(|n| n.try_into().ok())).collect();
        return read.ok_or_else(|| data.fault("a tile is not a number", fix));
    }
    if let Some(packed) = layer.get("compression").filter(|c| c.value != "") {
        return Err(packed.fault(format!("the layer is compressed with {}", packed.value), fix));
    }
    let bytes = base64(data.text()?).ok_or_else(|| data.fault("this is not Base64", fix))?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
}
fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut bits, mut count, mut bytes) = (0_u32, 0, Vec::with_capacity(text.len() / 4 * 3));
    for letter in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
        let six = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, Source};
    use agentengine_core::rect2;
    use agentengine_reflect::json;
    use std::collections::BTreeMap;

    struct Files(BTreeMap<&'static str, String>);
    impl Source for Files {
        fn image(&self, _: &str) -> Result<Image> {
            Ok(Image::new(64, 32))
        }
        fn text(&self, path: &str) -> Result<Option<String>> {
            Ok(self.0.get(path).cloned())
        }
    }
    fn art(map: Value) -> Art {
        let set = json!({
            "image": "../art/ground.png", "tilewidth": 16, "tileheight": 16, "margin": 0, "spacing": 0,
            "tiles": [
                { "id": 1, "type": "ladder" },
                { "id": 2, "properties": [{ "name": "solid", "type": "bool", "value": true }] },
                { "id": 3, "objectgroup": { "objects": [{ "x": 0, "y": 0 }] } },
                { "id": 4, "animation": [{ "tileid": 4, "duration": 200 }, { "tileid": 5, "duration": 100 }] }
            ]
        });
        let map = agentengine_reflect::serde_json::to_string_pretty(&map).unwrap();
        let sheet = "tags = { ice = [6] }\n".to_owned();
        Art::new(Files([("maps/a.tmj", map), ("sets/g.tsj", set.to_string()), ("art/ground.toml", sheet)].into()))
    }

    #[test]
    fn a_map_with_everything() {
        let packed = "AQAAAAAAAAAAAAAABAAAgA=="; // 1, 0, 0, and 4 mirrored.
        let map = json!({
            "orientation": "orthogonal", "width": 2, "height": 2, "tilewidth": 16, "tileheight": 16,
            "backgroundcolor": "#204060",
            "tilesets": [{ "firstgid": 1, "source": "../sets/g.tsj" }],
            "layers": [
                { "type": "tilelayer", "name": "ground", "width": 2, "height": 2, "data": [0, 5, 3, 4] },
                { "type": "group", "name": "all", "opacity": 0.5, "layers": [
                    { "type": "tilelayer", "name": "front", "width": 2, "height": 2, "encoding": "base64",
                      "data": packed, "properties": [{ "name": "layer", "type": "int", "value": 7 }] },
                    { "type": "imagelayer", "name": "sky" }
                ] },
                { "type": "objectgroup", "name": "things", "objects": [
                    { "name": "door", "class": "exit", "x": 16, "y": 0, "width": 16, "height": 32, "rotation": 0,
                      "properties": [{ "name": "to", "type": "string", "value": "cave" }] },
                    { "name": "start", "x": 8, "y": 32, "point": true },
                    { "name": "slope", "x": 0, "y": 32, "polygon": [{ "x": 0, "y": 0 }, { "x": 16, "y": 0 }, { "x": 16, "y": -8 }] },
                    { "name": "crate", "gid": 2, "x": 0, "y": 32, "width": 16, "height": 16, "rotation": 90 }
                ] }
            ]
        });
        let art = art(map);
        let map = load_tiled(&art, "maps/a.tmj").unwrap();
        assert_eq!(map.tilemap.sets, ["art/ground.png"]);
        let tile = |layer: usize, x: i32, y: i32| map.tilemap.get(layer, [x, y]).map(|tile| tile.to_string());
        assert_eq!([tile(0, 0, 1), tile(0, 1, 1), tile(0, 0, 0)], [None, Some("4".into()), Some("2".into())]);
        assert_eq!([tile(1, 0, 1), tile(1, 1, 0)], [Some("0".into()), Some("3x".into())]);
        assert_eq!((map.tilemap.layers[1].layer, map.tilemap.layers[1].tint.a), (7, 0.5));
        assert_eq!(map.tilemap.rects(&art, "solid"), [rect2(0., 0., 2., 1.)]);
        let picture = art.get("art/ground.png");
        assert!(picture.is_tagged(1, "ladder") && picture.is_tagged(6, "ice"));
        assert_eq!(picture.contents.moving[&4], "tile-4");
        assert_eq!(picture.clip("tile-4").unwrap().ends, [f64::from(0.2_f32), f64::from(0.2_f32) + f64::from(0.1_f32)]);
        let [door, start, slope, crate_] = &map.objects[..] else { panic!("four things") };
        assert_eq!(
            (door.position, door.kind.as_str(), &door.properties["to"]),
            (Vec2::new(1.5, 1.), "exit", &json!("cave"))
        );
        assert_eq!((start.position, start.form.is_none()), (Vec2::new(0.5, 0.), true));
        assert_eq!(slope.form.as_ref().unwrap().bounds(), rect2(0., 0., 1., 0.5));
        // A quarter turn with the clock around its lower left corner.
        assert!((crate_.position - Vec2::new(0.5, -0.5)).length() < 1e-6, "{:?}", crate_.position);
        assert_eq!((crate_.tile.clone(), crate_.degrees), (Some(Tile::new(1)), -90.));
        assert_eq!(map.background, Some(Color::html("#204060")));
        assert!(map.notes[0].contains("`sky`"));
    }

    #[test]
    fn without_end_and_with_mistakes() {
        let layer = |more: Value| {
            let mut layer = json!({ "type": "tilelayer", "name": "a", "width": 16, "height": 16 });
            layer.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({
                "orientation": "orthogonal", "width": 16, "height": 16, "tilewidth": 16, "tileheight": 16, "infinite": true,
                "tilesets": [{ "firstgid": 1, "source": "../sets/g.tsj" }], "layers": [layer]
            })
        };
        let chunk = json!({ "chunks": [{ "x": -16, "y": 0, "width": 2, "height": 1, "data": [1, 2] }] });
        let map = load_tiled(&art(layer(chunk)), "maps/a.tmj").unwrap();
        assert_eq!(map.tilemap.get(0, [-15, -1]), Some(Tile::new(1)));

        let packed = json!({ "encoding": "base64", "compression": "zlib", "data": "eJw=" });
        let fault = load_tiled(&art(layer(packed)), "maps/a.tmj").unwrap_err();
        assert!(fault.line > 1 && fault.cause.contains("zlib") && fault.fix.contains("CSV"), "{fault}");
        assert!(load_tiled(&art(layer(json!({}))), "maps/b.tmx").unwrap_err().fix.contains("b.tmj"));
        assert!(load_tiled(&Art::default(), "maps/b.tmj").unwrap_err().fix.contains("Source"));
    }
}
