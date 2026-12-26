//! A room without a mistake, and the same room with one of each.
use super::*;
use crate::{Camera, Light, Material, Mesh, Mood, Sky, Start, Step};
use agentengine_animation::Animator;
use agentengine_reflect::Reflect;
use agentengine_sprite::Shape2;
use agentengine_world::{Entity, Transform, Transform2, World};
use std::path::Path;

#[derive(Clone, Reflect)]
struct Hall {
    world: World,
}
impl Game for Hall {
    const NAME: &str = "hall";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.world() })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
}

fn hall(root: &Path) -> Host<Hall> {
    Host::new(crate::session::Session::new(1, None, root.into()).unwrap())
}
fn put(world: &mut World, name: &str, mesh: Mesh, material: Material, place: Transform) -> Entity {
    let one = world.spawn(name);
    world.with(one, mesh).with(one, material).with(one, place);
    one
}
fn color(hex: u32) -> Color {
    let part = |shift: u32| f64::from(hex >> shift & 255) / 255.;
    Color::rgb(part(16), part(8), part(0))
}
fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::at(Vec3::new(x, y, z))
}

/// Everything that could be taken for a mistake and is none.
fn furnish(world: &mut World) {
    let (sky, eye) = (world.spawn("sky"), world.spawn("eye"));
    world.with(sky, Sky::new(Mood::Day));
    world.with(eye, Camera::default()).with(eye, at(0., 2.2, 6.).look_at(Vec3::new(0., 0.8, 0.)));
    put(world, "floor", Mesh::plane(20., 20.), Material::color(color(0x8a7f70)).rough(0.9), at(0., 0., 0.));
    // Its lower side lies in the plane of the floor, and nobody sees that.
    put(world, "crate", Mesh::cube(1.), Material::color(color(0x9c6b3f)).rough(0.7), at(-2.4, 0.5, 0.));
    put(world, "ball", Mesh::ball(0.5), Material::metal(color(0xf0c060)), at(-1., 0.5, 0.4));
    put(world, "ramp", Mesh::wedge(1., 1., 1.), Material::color(color(0x3f7a9c)).rough(0.4), at(2.6, 0.5, -0.4));
    put(world, "ring", Mesh::torus(0.45, 0.14), Material::glowing(color(0x66e0ff), 3.), at(1.4, 1.8, -1.));
    put(world, "night", Mesh::cube(0.5), Material::unshaded(Color::BLACK), at(1.4, 0.25, 1.));
    put(world, "window", Mesh::cuboid(1.2, 1.2, 0.05), Material::glass(color(0xc0e0e0)), at(-2.4, 0.8, 1.2));
    let lamp = world.spawn("lamp");
    world.with(lamp, Light::lamp(color(0xffd0a0), 3., 5.)).with(lamp, at(0., 2.5, 1.));
    let one = world.spawn("person");
    world.with(one, Animator::with_graph("mannequin", "person")).with(one, at(0.6, 0., 0.));
}

/// What is told of a room when `change` was made to it.
fn told(pass: Pass, change: impl FnOnce(&mut World)) -> Vec<Finding> {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    furnish(world);
    change(world);
    host.passes(&Shot::new([320, 180]), &[pass]).unwrap().findings
}

#[test]
fn a_good_room_has_no_mistake_in_any_pass() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    furnish(&mut host.session.state.game.world);
    let shot = Shot::new([320, 180]);
    let plain = host.take(&shot).unwrap();
    let one = host.passes(&shot, &[Pass::Beauty]).unwrap();
    assert_eq!(one.pictures[0].mismatches(&plain).unwrap(), 0);
    let all = host.passes(&shot, &Pass::ALL).unwrap();
    assert!(all.findings.is_empty(), "{:#?}", all.findings);
    assert_eq!(all.pictures.len(), 10);
    assert!(all.notes.iter().all(|note| !note.contains("surface_exit")), "{:?}", all.notes);
    // Each shows something else, and the next picture is as before.
    for (i, a) in all.pictures.iter().enumerate() {
        for b in &all.pictures[i + 1..] {
            assert!(a.mismatches(b).unwrap() > 1000);
        }
    }
    assert_eq!(host.take(&shot).unwrap().mismatches(&plain).unwrap(), 0);
}

#[test]
fn normals_that_point_away_are_told() {
    // A square of 2 x 2 metres that faces the camera, with the normals of its back.
    let mut data: Vec<u8> = Vec::new();
    for points in [[[-1f32, 0., 0.], [1., 0., 0.], [1., 2., 0.], [-1., 2., 0.]], [[0., 0., -1.]; 4]] {
        data.extend(points.iter().flatten().flat_map(|number| number.to_le_bytes()));
    }
    data.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|corner| corner.to_le_bytes()));
    let text = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-1, 0, 0], "max": [1, 2, 0]},
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 48}, {"buffer": 0, "byteOffset": 48, "byteLength": 48},
            {"buffer": 0, "byteOffset": 96, "byteLength": 12}
        ],
        "buffers": [{"byteLength": data.len(), "uri": "sign.bin"}],
    });
    let root = tempfile::tempdir().unwrap();
    let models = root.path().join("assets/models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::write(models.join("sign.gltf"), text.to_string()).unwrap();
    std::fs::write(models.join("sign.bin"), data).unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    furnish(world);
    put(world, "sign", Mesh::model("sign"), Material::default(), at(0., 0., 1.5));
    let found = host.passes(&Shot::new([320, 180]), &[Pass::Normal]).unwrap().findings;
    let [one] = found.as_slice() else { panic!("{found:#?}") };
    assert_eq!((one.entity.as_str(), one.others.len()), ("sign", 0));
    assert!(one.share > 0.05 && one.what.contains("100 % of what is seen of it"), "{one}");
}

#[test]
fn a_color_that_no_surface_has_is_told() {
    let room = |lamp: f32| {
        told(Pass::Albedo, |world| {
            for (name, material, x) in [("coal", Color::BLACK, -1.2), ("snow", Color::WHITE, 1.2)] {
                put(world, name, Mesh::cube(1.), Material::color(material), at(x, 0.5, 2.));
            }
            let one = world.spawn("floodlight");
            world.with(one, Light::lamp(Color::WHITE, lamp, 8.)).with(one, at(1.2, 1.5, 4.));
        })
    };
    // White is a color as long as it has a shape.
    assert_eq!(room(0.).len(), 1);
    let found = room(12.);
    let lines: Vec<_> = found.iter().map(ToString::to_string).collect();
    assert_eq!(found.len(), 2, "{lines:#?}");
    for (name, what) in [("coal", "darker than coal (#000000"), ("snow", "brighter than snow (#ffffff")] {
        assert!(lines.iter().any(|line| line.starts_with(&format!("albedo: `{name}` is {what}"))), "{lines:#?}");
    }
}

#[test]
fn one_roughness_for_all_is_told() {
    let same = |rough: f32| {
        told(Pass::Roughness, |world| {
            let all: Vec<_> = world.all::<Material>().map(|(entity, _)| entity).collect();
            for entity in all {
                let material = world.get_mut::<Material>(entity).unwrap();
                (material.roughness, material.metallic) = (0.6, 0.);
            }
            // Its own materials are not in the hands of this test.
            let person = world.find("person").unwrap();
            world.despawn(person);
            for (i, tint) in [0x7a3030, 0x307a30, 0x30307a].into_iter().enumerate() {
                let place = at(i as f32 * 1.2 - 1.2, 0.4, 2.);
                put(world, &format!("box {i}"), Mesh::cube(0.8), Material::color(color(tint)).rough(rough), place);
            }
        })
    };
    let found = same(0.6);
    assert_eq!(found.len(), 1);
    assert!(found[0].what.contains("have the usual roughness 0.60"), "{}", found[0]);
    assert_eq!(same(0.3), []);
}

#[test]
fn two_surfaces_in_one_plane_are_told() {
    let rug = |height: f32, tint: u32| {
        told(Pass::Depth, |world| {
            let material = Material::color(color(tint)).rough(0.9);
            put(world, "rug", Mesh::plane(2., 2.), material, at(0.5, height, 2.));
        })
    };
    let found = rug(0., 0xaa2020);
    let [one] = found.as_slice() else { panic!("{found:#?}") };
    let names = format!("{} {}", one.entity, one.what);
    assert!(names.contains("rug") && names.contains("floor") && one.share > 0.05, "{one}");
    // Above it, or of the same material, nobody sees anything.
    assert_eq!(rug(0.01, 0xaa2020), []);
    assert_eq!(rug(0., 0x8a7f70), []);
}

#[test]
fn a_lamp_behind_a_wall_is_told() {
    let room = |shadow: bool, wall: f32, is_off: bool| {
        told(Pass::Lighting, |world| {
            let sky = world.find("sky").unwrap();
            world.with(sky, Sky { sun_energy: 0., ambient: 0.1, ..Sky::new(Mood::Night) });
            put(world, "wall", Mesh::cuboid(6., 3., 0.2), Material::default(), at(0., wall, -1.5));
            let lamp = world.spawn("torch");
            world.with(lamp, Light { shadow, ..Light::lamp(Color::WHITE, 8., 8.) }).with(lamp, at(0., 1.5, -2.6));
            if is_off {
                world.with(lamp, crate::Hidden);
            }
        })
    };
    let found = room(false, 1.5, false);
    let [one] = found.as_slice() else { panic!("{found:#?}") };
    assert!(one.entity == "torch" && one.what.starts_with("shines through `wall`"), "{one}");
    assert_eq!([room(true, 1.5, false), room(false, 9., false), room(false, 1.5, true)], [vec![], vec![], vec![]]);
}

/// Glass over the sky has a short normal, what takes no light can have none, and each row of a floor that is seen from
/// the side is much farther away than the one below it.
#[test]
fn large_triangles_are_not_all_lines() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    let (sky, eye) = (world.spawn("sky"), world.spawn("eye"));
    world.with(sky, Sky::new(Mood::Day));
    world.with(eye, Camera::default()).with(eye, at(0., 1., 6.));
    put(world, "floor", Mesh::plane(20., 20.), Material::default(), at(0., 0., 0.));
    put(world, "window", Mesh::plane(3., 3.), Material::glass(Color::WHITE), {
        Transform { rotation: agentengine_core::Quat::from_axis_angle(Vec3::RIGHT, 1.57), ..at(0., 1., 2.) }
    });
    let wires = host.passes(&Shot::new([320, 180]), &[Pass::Wireframe]).unwrap();
    assert!(wires.notes.is_empty(), "{:?}", wires.notes);
    let count = 64;
    let flat = |normal: fn(usize) -> [f32; 3]| Values {
        size: [8, 8],
        distance: vec![2.; count],
        normal: (0..count).map(normal).collect(),
        triangles: vec![1; count],
        ..Values::default()
    };
    let lines = |values: Values| (0..count).filter(|i| Colors::new(&values).is_line(*i)).count();
    assert_eq!((lines(flat(|_| [0.; 3])), lines(flat(|_| [0., 0., 0.2]))), (0, 0));
    assert_eq!(lines(flat(|i| if i % 8 < 4 { [0., 0., 0.2] } else { [0., 0.2, 0.] })), 8);
}

#[test]
fn many_layers_are_told() {
    let panes = |count: u32| {
        told(Pass::Overdraw, |world| {
            for i in 0..count {
                let place = at(0., 1.5, 1. + i as f32 * 0.1);
                put(world, &format!("pane {i}"), Mesh::cuboid(4., 3., 0.02), Material::glass(Color::WHITE), place);
            }
        })
    };
    let found = panes(9);
    let [one] = found.as_slice() else { panic!("{found:#?}") };
    assert!(one.entity.starts_with("pane") && one.share > 0.1, "{one}");
    assert_eq!(panes(2), []);
}

/// The light does not know what color a surface has, and it is as strong as the lamp says.
#[test]
fn light_comes_as_numbers_with_a_name_and_a_place() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    let (sky, eye, lamp) = (world.spawn("sky"), world.spawn("eye"), world.spawn("lamp"));
    world.with(sky, Sky { sun_energy: 0., ambient: 0., ..Sky::new(Mood::Studio) });
    world.with(eye, Camera::default()).with(eye, at(0., 4., 4.).look_at(Vec3::ZERO));
    let light = Light::lamp(Color::WHITE, 2., 6.);
    world.with(lamp, light).with(lamp, at(0., 2., 0.));
    for (name, tint, x) in [("dark", 0x101010, -1.), ("light", 0xf0f0f0, 1.)] {
        put(world, name, Mesh::plane(2., 4.), Material::color(color(tint)).rough(1.), at(x, 0., 0.));
    }
    let asked = Asked { surface: true, light: true, ..Asked::default() };
    let seen = host.values(&Shot::new([320, 180]), asked).unwrap();
    let world = &host.session.state.game.world;
    let mut names = [0, 0];
    for pixel in 0..320 * 180 {
        let Some(place) = seen.place(pixel) else { continue };
        let name = world.label(seen.entity(pixel).unwrap());
        assert_eq!(name, if place.x < 0. { "dark" } else { "light" }, "{place:?}");
        names[usize::from(name == "light")] += 1;
        assert!(place.y.abs() < 0.01, "{place:?}");
        let wanted = super::super::findings::arrives(&light, Vec3::new(0., 2., 0.) - place, Vec3::UP, Vec3::FORWARD);
        let arrived = f64::from(seen.values.light[pixel][1]);
        assert!((arrived - wanted).abs() < 0.02 + wanted * 0.03, "{arrived} instead of {wanted} at {place:?}");
    }
    assert!(names.iter().all(|count| *count > 3000), "{names:?}");
}

/// With bloom more is drawn than is wanted.
#[test]
fn a_part_with_the_light_of_lamps_beside_it_has_the_same_surfaces() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    furnish(&mut host.session.state.game.world);
    let shot = Shot { part: Some(Part { corner: [100, 60], size: [120, 80], zoom: 1. }), ..Shot::new([320, 180]) };
    let asked = Asked { surface: true, layers: true, ..Asked::default() };
    let plain = host.values(&shot, asked).unwrap();
    let world = &mut host.session.state.game.world;
    let sky = world.find("sky").unwrap();
    world.with(sky, Sky { tone: Some(crate::Tone::Agx), bloom: 1., ..Sky::new(Mood::Day) });
    let spread = host.values(&shot, asked).unwrap();
    assert_eq!(spread.values.size, [120, 80]);
    let all = [spread.values.distance.len(), spread.values.is.len(), spread.values.layers.len()];
    assert_eq!(all, [120 * 80; 3]);
    let same = |i: &usize| {
        let far = |one: &Measured| one.place(*i).unwrap_or_default();
        spread.entity(*i) == plain.entity(*i) && (far(&spread) - far(&plain)).length() < 0.02
    };
    // An edge may take the other side.
    let others = (0..120 * 80).filter(|i| !same(i)).count();
    assert!(others < 60, "{others}");
    let one = host.passes(&shot, &[Pass::Beauty]).unwrap();
    assert_eq!(one.pictures[0].mismatches(&host.take(&shot).unwrap()).unwrap(), 0);
}

#[test]
fn a_flat_game_has_only_the_picture() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    let coin = world.spawn("coin");
    world.with(coin, Shape2::circle(1.)).with(coin, Transform2::default());
    let shot = Shot::new([320, 180]);
    let all = host.passes(&shot, &Pass::ALL).unwrap();
    assert_eq!((all.pictures.len(), all.notes), (1, vec![FLAT.to_owned()]));
    let fault = host.passes(&shot, &[Pass::Depth]).err().unwrap();
    assert_eq!(fault.cause, FLAT);
}

/// What the command line asks for: four sides of one thing, each in two passes.
#[test]
fn a_sheet_goes_around_a_thing() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("sheet.png");
    let mut host = hall(root.path());
    furnish(&mut host.session.state.game.world);
    let mut ask = |more: Value| {
        let mut args = json!({"file": file.to_str().unwrap()});
        more.as_object().unwrap().iter().for_each(|(key, value)| args[key] = value.clone());
        host.passes_verb(&args)
    };
    let done = ask(json!({"views": ["orbit"], "around": "crate", "passes": ["normal", "albedo"]})).unwrap();
    assert_eq!(done["text"], "nothing wrong was found in normal, albedo");
    let (width, height, colors) = {
        let image = agentengine_testkit::Image::read_png(&file).unwrap();
        // The left column has the normals, and each side of the crate another one.
        let (cell, row) = (image.width / 2, image.height / 4);
        let color = |i: u32| {
            let at = ((row * i + row / 2) * image.width + cell / 2) as usize * 4;
            image.rgba[at..at + 3].to_vec()
        };
        (image.width, image.height, [0, 1, 2, 3].map(color))
    };
    assert!(width > 200 && height > 200, "{width} {height}");
    assert!((0..4).all(|i| (0..i).all(|j| colors[i] != colors[j])), "{colors:?}");
    let all = ask(json!({"passes": ["all"]})).unwrap();
    assert!(all["text"].as_str().unwrap().contains("overdraw: blue is 1 layer"), "{all}");
    let fault = ask(json!({"passes": ["normals"]})).unwrap_err();
    assert!(fault.cause.contains("no pass `normals`") && fault.fix.contains("normal"));
    // One side of it is as good as all, and a part of that is a part.
    let mut side = |view: &str, more: Value| {
        let mut args = json!({"views": [view], "passes": ["albedo"], "size": [160, 90]});
        more.as_object().unwrap().iter().for_each(|(key, value)| args[key] = value.clone());
        ask(args).map(|_| agentengine_testkit::Image::read_png(&file).unwrap())
    };
    let wanted = side("orbit:crate@90", json!({})).unwrap();
    assert_eq!([wanted.width, wanted.height], [160, 90]);
    assert!(side("orbit@90", json!({"around": "crate"})).unwrap().rgba == wanted.rgba);
    assert!(side("orbit@90", json!({"around": "crate", "zoom": 2})).unwrap().rgba != wanted.rgba);
    assert!(side("orbit@90", json!({"around": "nobody"})).unwrap_err().cause.contains("no entity `nobody`"));
    // Of several each has the size that was asked for.
    ask(json!({"passes": ["albedo", "normal"], "size": [90, 160]})).unwrap();
    let both = agentengine_testkit::Image::read_png(&file).unwrap();
    assert_eq!([both.width, both.height], [180, 160]);
}

/// A sheet takes only equal ones.
#[test]
fn parts_of_a_sheet_are_equally_large() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    furnish(&mut host.session.state.game.world);
    for cell in [[639, 359], [90, 160], [427, 240]] {
        for crop in [[600., 300., 60., 80.], [500., 0., 280., 640.], [0., 0., 1280., 720.], [0., 700., 1280., 20.]] {
            let closeup = Closeup { crop: Some(crop), ..Closeup::default() };
            let shot = host.in_cell(Shot::new(cell), &closeup, cell).unwrap();
            let (part, whole) = (shot.part.unwrap(), shot.part.unwrap().whole(shot.size));
            assert_eq!(part.size, cell, "{crop:?}");
            assert!((0..2).all(|i| part.corner[i] + cell[i] <= whole[i]), "{part:?} of {whole:?}");
        }
    }
}

/// Each pair is a mistake of its own, also when the floor is a part of both.
#[test]
fn everything_in_the_plane_of_one_floor_is_told() {
    let root = tempfile::tempdir().unwrap();
    let mut host = hall(root.path());
    let world = &mut host.session.state.game.world;
    furnish(world);
    for (name, tint, side, x) in [("rug", 0xaa2020, 2., 0.5), ("carpet", 0x2020aa, 1.4, -1.6)] {
        put(world, name, Mesh::plane(side, side), Material::color(color(tint)).rough(0.9), at(x, 0., 2.4));
    }
    let file = root.path().join("sheet.png");
    let told = host.passes_verb(&json!({"file": file.to_str().unwrap(), "passes": ["depth"]})).unwrap();
    let text = told["text"].as_str().unwrap();
    assert!(text.contains("`rug`") && text.contains("`carpet`"), "{text}");
}
