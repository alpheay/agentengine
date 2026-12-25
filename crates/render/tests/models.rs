//! Files of artists look as they say, still and moving.
use agentengine_animation::{Rig, mannequin};
use agentengine_assets::{Gltf, read_gltf};
use agentengine_core::{Color, Quat, Result, Transform3D, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::*;

const SIZE: u32 = 64;

fn renderer(gpu: &Gpu) -> Result<Renderer> {
    Renderer::new(gpu, "no folder", Quality { size: [SIZE; 2], shadow_size: 512, samples: 1, ..Default::default() })
}

/// From three metres before the origin, without any light but the ambient one.
fn view() -> View {
    let mut view = View::default();
    view.camera.origin = [0., 0., 3.];
    view.environment.ambient = Color::WHITE;
    view.environment.ambient_energy = 1.;
    view
}

struct Picture(Vec<u8>);
impl Picture {
    fn of(gpu: &Gpu, scene: &Scene, view: &View) -> Result<Self> {
        let mut r = renderer(gpu)?;
        r.draw(gpu, &mut Graph::new(gpu, 0)?, scene, view)?.0.wait(gpu)?;
        Ok(Self(r.read_back(gpu)?))
    }
    /// The colour at a share of the width and height.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let i = ((y * SIZE as f32) as usize * SIZE as usize + (x * SIZE as f32) as usize) * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }
    fn differs(&self, other: &Self) -> usize {
        self.0.iter().zip(&other.0).filter(|(a, b)| a.abs_diff(**b) > 8).count()
    }
}

/// An upright square of two metres that looks to +Z, with this material. Image 0 is a red texel that is there
/// and a green one that is a third there, image 1 is white.
fn square(material: &str) -> Result<Gltf> {
    square_at(material, "")
}

/// `place` is what else the node has.
fn square_at(material: &str, place: &str) -> Result<Gltf> {
    let mut data: Vec<u8> = Vec::new();
    for point in [[-1f32, -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]] {
        data.extend(point.iter().flat_map(|v| v.to_le_bytes()));
    }
    for uv in [[0f32, 1.], [1., 1.], [1., 0.], [0., 0.]] {
        data.extend(uv.iter().flat_map(|v| v.to_le_bytes()));
    }
    data.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|v| v.to_le_bytes()));
    let mut views = String::new();
    for pixels in [&[255, 0, 0, 255, 0, 255, 0, 90][..], &[255; 4]] {
        let mut file = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::from_raw(pixels.len() as u32 / 4, 1, pixels.to_vec()).unwrap();
        image.write_to(&mut file, image::ImageFormat::Png).unwrap();
        let file = file.into_inner();
        views += &format!(r#",{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, data.len(), file.len());
        data.extend(file);
    }
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0,"name":"square"{place}}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
        "materials":[{material}],
        "images":[{{"bufferView":3,"mimeType":"image/png"}},{{"bufferView":4,"mimeType":"image/png"}}],
        "textures":[{{"source":0}},{{"source":1}}],
        "buffers":[{{"uri":"a.bin","byteLength":{}}}],
        "bufferViews":[{{"buffer":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":32}},
            {{"buffer":0,"byteOffset":80,"byteLength":12}}{views}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]}},
            {{"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"}},
            {{"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}}]}}"#,
        data.len()
    );
    read_gltf("square.gltf", text.as_bytes(), |_: &str| Some(data.clone()))
}

fn looks(file: &Gltf) -> Result<Vec<Material>> {
    models::materials(&file.model, |path| {
        let (_, image) = file.images.iter().find(|(name, _)| name == path).expect("the file has the image");
        models::texture(image)
    })
}

fn shown(gpu: &Gpu, material: &str, turn: f64) -> Result<Picture> {
    let file = square(material)?;
    let mut scene = Scene::new();
    let id = scene.add(models::mesh(&file.model, &looks(&file)?)?);
    scene[id].transform.basis = Quat::from_axis_angle(Vec3::UP, turn).into();
    Picture::of(gpu, &scene, &view())
}

#[test]
fn materials_look_as_the_file_says() -> Result<()> {
    let gpu = Gpu::headless()?;
    let (near, back) = (|a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6), std::f64::consts::PI);
    let (is_red, is_green) = (|c: [u8; 3]| c[0] > 200 && c[1] < 60, |c: [u8; 3]| c[1] > 200 && c[0] < 60);
    let nothing = Picture::of(&gpu, &Scene::new(), &view())?.at(0.5, 0.5);

    let unlit = r#""extensions":{"KHR_materials_unlit":{}}"#;
    let paint = r#""pbrMetallicRoughness":{"baseColorFactor":[1,0.2158605,0,1]}"#;
    let plain = shown(&gpu, &format!("{{{paint},{unlit}}}"), 0.)?;
    assert!(near(plain.at(0.5, 0.5), [255, 128, 0]), "{:?}", plain.at(0.5, 0.5));
    // Its back is only there for a material with two sides.
    let from_behind = shown(&gpu, &format!("{{{paint},{unlit}}}"), back)?;
    assert_eq!(from_behind.at(0.5, 0.5), nothing);
    let from_behind = shown(&gpu, &format!(r#"{{{paint},"doubleSided":true,{unlit}}}"#), back)?;
    assert_eq!(from_behind.at(0.5, 0.5), plain.at(0.5, 0.5));

    // The left half is red, the right half has no alpha.
    let image = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0}}"#;
    let cut = shown(&gpu, &format!(r#"{{{image},"alphaMode":"MASK",{unlit}}}"#), 0.)?;
    assert!(is_red(cut.at(0.39, 0.5)), "{:?}", cut.at(0.39, 0.5));
    assert_eq!(cut.at(0.61, 0.5), nothing);
    let whole = shown(&gpu, &format!("{{{image},{unlit}}}"), 0.)?;
    assert!(is_green(whole.at(0.61, 0.5)), "without a mask the alpha says nothing: {:?}", whole.at(0.61, 0.5));
    let mixed = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0},"baseColorFactor":[1,1,1,0.5]}"#;
    let mixed = shown(&gpu, &format!(r#"{{{mixed},"alphaMode":"BLEND",{unlit}}}"#), 0.)?;
    let red = mixed.at(0.39, 0.5)[0];
    assert!(red > nothing[0].saturating_add(40) && red < 250, "{red} is between {} and 255", nothing[0]);
    // Half an image to the right shows the other half.
    let moved = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0,"extensions":{"KHR_texture_transform":{"offset":[0.5,0]}}}}"#;
    let moved = shown(&gpu, &format!("{{{moved},{unlit}}}"), 0.)?;
    assert!(is_green(moved.at(0.39, 0.5)) && is_red(moved.at(0.61, 0.5)), "{:?}", moved.at(0.39, 0.5));

    // Something that glows does so without light, and an image can say where.
    let glow = r#""pbrMetallicRoughness":{"baseColorFactor":[0,0,0,1]},"emissiveFactor":[1,1,1]"#;
    let glowing = shown(&gpu, &format!(r#"{{{glow},"emissiveTexture":{{"index":0}}}}"#), 0.)?;
    let (left, right) = (glowing.at(0.39, 0.5), glowing.at(0.61, 0.5));
    assert!(is_red(left) && is_green(right), "{left:?} {right:?}");
    Ok(())
}

/// The rim of a hole goes through a pixel, and some of its samples are in the hole.
#[test]
fn the_rim_of_a_hole_is_smooth_with_the_best_smoothing() -> Result<()> {
    let gpu = Gpu::headless()?;
    let material = r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"alphaMode":"MASK",
        "extensions":{"KHR_materials_unlit":{}}}"#;
    let file = square(material)?;
    let mut scene = Scene::new();
    let id = scene.add(models::mesh(&file.model, &looks(&file)?)?);
    scene[id].transform.origin.x = 0.03;
    let row = |smoothing| -> Result<Vec<[u8; 3]>> {
        let quality = Quality { size: [SIZE; 2], shadow_size: 64, samples: 4, smoothing, ..Default::default() };
        let mut r = Renderer::new(&gpu, "no folder", quality)?;
        r.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view())?.0.wait(&gpu)?;
        let picture = Picture(r.read_back(&gpu)?);
        Ok((20..44).map(|x| picture.at((x as f32 + 0.5) / SIZE as f32, 0.5)).collect())
    };
    let (rough, smooth) = (row(Smoothing::Samples)?, row(Smoothing::Best)?);
    let sum = |color: &[u8; 3]| color.iter().map(|c| u32::from(*c)).sum::<u32>();
    // The image repeats, so the hole has a rim to both sides.
    let changed: Vec<_> = (1..23).filter(|i| rough[*i] != smooth[*i]).collect();
    assert_eq!(changed.len(), 2, "{rough:?} {smooth:?}");
    for i in changed {
        let (a, b) = (sum(&rough[i - 1]).min(sum(&rough[i + 1])), sum(&rough[i - 1]).max(sum(&rough[i + 1])));
        assert!((a + 20..b).contains(&sum(&smooth[i])), "{:?}", smooth[i]);
    }
    Ok(())
}

#[test]
fn a_mirrored_part_shows_its_outside() -> Result<()> {
    let gpu = Gpu::headless()?;
    let plain = r#"{"extensions":{"KHR_materials_unlit":{}}}"#;
    for (scale, seen) in [("[1,1,1]", true), ("[-1,1,1]", true), ("[1,1,-1]", false), ("[-1,1,-1]", false)] {
        let file = square_at(plain, &format!(r#","scale":{scale}"#))?;
        let materials = looks(&file)?;
        let figure = models::skin(&file.model, &materials)?.figure();
        let rig = Rig::of(&file.model);
        figure.pose(&rig.show(&rig.skeleton.rest).matrices, &[])?;
        for mesh in [models::mesh(&file.model, &materials)?, figure.mesh()] {
            let mut scene = Scene::new();
            scene.add(mesh);
            let color = Picture::of(&gpu, &scene, &view())?.at(0.5, 0.5);
            assert_eq!(color[0] > 200, seen, "{scale}: {color:?}");
        }
    }
    Ok(())
}

/// They are one draw, so each step has the coarser one of all parts, and is taken when the worst of them is right.
#[test]
fn the_joined_parts_of_a_figure_keep_their_levels() -> Result<()> {
    let mut file = square("{}")?;
    // Half of the square is a level of it, and the second one is twice as large.
    let level = |edge| agentengine_assets::Lod { edge, first_index: 0, indices: 3 };
    file.model.meshes[0].surfaces[0].lods = vec![level(0.01), level(0.1)];
    let mut second = file.model.nodes[0].clone();
    second.transform.basis = agentengine_core::Basis::from_scale(Vec3::ONE * 2.);
    file.model.nodes.push(second);
    let figure = models::skin(&file.model, &looks(&file)?)?.figure();
    let mesh = figure.mesh();
    let [surface] = mesh.surfaces() else { panic!("they are joined") };
    let levels: Vec<_> = surface.lods.iter().map(|lod| (lod.pixels.round(), lod.indices.clone())).collect();
    let corners = [&surface.indices[..3], &surface.indices[6..9]].concat();
    assert_eq!(levels, [(50., corners.clone()), (5., corners)]);
    // One without levels stays as it is in each of them.
    file.model.meshes.push(file.model.meshes[0].clone());
    file.model.meshes[1].surfaces[0].lods.clear();
    file.model.nodes[1].mesh = Some(1);
    let figure = models::skin(&file.model, &looks(&file)?)?.figure();
    let levels: Vec<_> =
        figure.mesh().surfaces()[0].lods.iter().map(|lod| (lod.pixels.round(), lod.indices.len())).collect();
    assert_eq!(levels, [(100., 9), (10., 9)]);
    Ok(())
}

#[test]
fn a_surface_with_holes_has_a_shadow_with_holes() -> Result<()> {
    let gpu = Gpu::headless()?;
    let image = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"doubleSided":true"#;
    let (cut, solid) = (square(&format!(r#"{{{image},"alphaMode":"MASK"}}"#))?, square(&format!("{{{image}}}"))?);
    let wall = square("{}")?;
    let mut view = view();
    view.environment.ambient_energy = 0.1;
    // The sun shines from behind the camera, from above.
    view.environment.sun = Some(Directional {
        pose: Transform3D { basis: Quat::from_axis_angle(Vec3::RIGHT, -0.9).into(), origin: Vec3::ZERO }.into(),
        ..Default::default()
    });
    view.environment.shadows = Some(Shadows::default());
    let draw = |file: &Gltf| {
        let mut scene = Scene::new();
        scene.add(models::mesh(&wall.model, &looks(&wall)?)?);
        let id = scene.add(models::mesh(&file.model, &looks(file)?)?);
        // Out of sight, above the picture.
        scene[id].transform.origin = Vec3::new(0., 2.52, 2.);
        Picture::of(&gpu, &scene, &view)
    };
    let (cut, solid) = (draw(&cut)?, draw(&solid)?);
    let (left, right) = ([0.35, 0.5], [0.65, 0.5]);
    let light = [
        solid.at(left[0], left[1]),
        solid.at(right[0], right[1]),
        cut.at(left[0], left[1]),
        cut.at(right[0], right[1]),
    ];
    let [a, b, c, hole] = light.map(|pixel| pixel[0]);
    assert!(a.max(b).max(c) + 30 < hole, "only the hole lets light through: {light:?}");
    Ok(())
}

#[test]
fn the_mannequin_stands_like_its_mesh_and_runs() -> Result<()> {
    let gpu = Gpu::headless()?;
    let model = mannequin();
    let rig = Rig::of(model);
    let materials = models::materials(model, |path| panic!("{path} is not needed"))?;
    let mut view = view();
    view.camera.origin = [0., 0.9, 2.6];
    view.projection = Projection::Perspective { fov_y: 40. };
    view.environment.sun = Some(Directional::default());

    let mut still = Scene::new();
    still.add(models::mesh(model, &materials)?);
    let skin = models::skin(model, &materials)?;
    let figure = skin.figure();
    let mut scene = Scene::new();
    scene.add(figure.mesh());
    let rest = rig.show(&rig.skeleton.rest);
    assert_eq!((rest.matrices.len(), rest.morphs.len()), (skin.joints(), skin.targets()));
    figure.pose(&rest.matrices, &rest.morphs)?;

    let (expected, standing) = (Picture::of(&gpu, &still, &view)?, Picture::of(&gpu, &scene, &view)?);
    let nothing = Picture::of(&gpu, &Scene::new(), &view)?;
    assert!(expected.differs(&nothing) > 500, "something is to be seen");
    assert_eq!(expected.differs(&standing), 0);

    let run = rig.show(&rig.sample(rig.clip("run").expect("a clip"), 0.1));
    figure.pose(&run.matrices, &run.morphs)?;
    assert!(Picture::of(&gpu, &scene, &view)?.differs(&standing) > 200);
    Ok(())
}

#[test]
fn the_shaders_are_ready_before_the_first_model() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut shaders = Shaders::default();
    models::shaders(&mut shaders, "no folder")?;
    r.preload(&gpu, &shaders)?;
    r.finish_loading();
    let mut scene = Scene::new();
    for material in ["{}", r#"{"doubleSided":true}"#, r#"{"alphaMode":"MASK"}"#, r#"{"alphaMode":"BLEND"}"#] {
        let file = square(material)?;
        scene.add(models::mesh(&file.model, &looks(&file)?)?);
        scene.add(models::skin(&file.model, &looks(&file)?)?.figure().mesh());
    }
    r.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view())?.0.wait(&gpu)?;
    Ok(())
}
