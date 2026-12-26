//! Shadows of lamps from the atlas, and pictures with more lamps than an object could have.
use agentengine_core::{Basis, Color, Fault, Result, Transform3D, Vec2, Vec3};
use agentengine_gpu::{Gpu, Graph, library as source};
use agentengine_render::{
    library::{Standard, cuboid, plane, sphere},
    *,
};

const SIZE: [u32; 2] = [192, 128];

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn aim(from: Vec3, to: Vec3) -> Transform3D {
    Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP)
}
fn grey() -> Material {
    Material::new(Standard { albedo: Color::rgb(0.5, 0.5, 0.5), metallic_specular: 0., ..Default::default() })
}
fn block(size: Vec3, place: Transform3D) -> Result<Node> {
    Ok(Node::from(cuboid(size)?).material(grey()).at(place))
}
fn omni(range: f64) -> Light {
    Light { energy: 3., range, specular: 0., ..Default::default() }
}
fn spot(range: f64, shadow: bool) -> Light {
    Light { spot: Some(Spot { shadow, angle: 50., attenuation: 1. }), ..omni(range) }
}
fn dark() -> Environment {
    Environment { ambient_energy: 0., ..Default::default() }
}
fn view(from: Vec3, to: Vec3) -> View {
    View { camera: aim(from, to).into(), environment: dark(), ..Default::default() }
}

struct Stage {
    gpu: Gpu,
    graph: Graph,
    renderer: Renderer,
}
impl Stage {
    fn new() -> Result<Self> {
        Self::with("no folder")
    }
    fn with(shaders: impl AsRef<std::path::Path>) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size: SIZE, samples: 1, shadow_size: 64, ..Default::default() };
        Ok(Self { graph: Graph::new(&gpu, 0)?, renderer: Renderer::new(&gpu, shaders, quality)?, gpu })
    }
    /// Draw one picture. The numbers are how bright each pixel is.
    fn draw(&mut self, scene: &Scene, view: &View) -> Result<Vec<u8>> {
        self.renderer.draw(&self.gpu, &mut self.graph, scene, view)?.0.wait(&self.gpu)?;
        Ok(self.renderer.read_back(&self.gpu)?.chunks(4).map(|p| p[1]).collect())
    }
    fn report(&self) -> LampReport {
        self.renderer.lamps().unwrap()
    }
    fn redrawn(&self) -> u32 {
        self.report().redrawn
    }
}
/// The pixel that shows a point.
fn pixel(view: &View, p: Vec3) -> usize {
    let camera = view.camera.inverse();
    let [x, y, z] = camera.apply([f64::from(p.x), f64::from(p.y), f64::from(p.z)]);
    let Projection::Perspective { fov_y } = view.projection else { unreachable!() };
    let [w, h] = SIZE.map(f64::from);
    let scale = h / 2. / (fov_y.to_radians() / 2.).tan() / -z;
    ((h / 2. - y * scale) as usize) * SIZE[0] as usize + (w / 2. + x * scale) as usize
}
/// How many pixels differ by more than this, and by how much at most.
fn apart(a: &[u8], b: &[u8], slack: u8) -> (usize, u8) {
    let d = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (d.clone().filter(|d| *d > slack).count(), d.max().unwrap())
}
/// A floor with a box in the middle, a metre wide.
fn floor_with_box() -> Result<(Scene, NodeId)> {
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(grey()));
    let id = scene.add(block(Vec3::ONE, at(0., 0.5, 0.))?);
    Ok((scene, id))
}

#[test]
fn every_kind_of_lamp_casts_a_shadow() -> Result<()> {
    let mut stage = Stage::new()?;
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    let from = Vec3::new(-3., 3., 0.);
    let (hidden, open) = (Vec3::new(1.2, 0., 0.), Vec3::new(1.2, 0., 2.));
    for (light, casts) in [
        (omni(12.), Some(LampShadow::default())),
        (spot(12., false), Some(LampShadow::default())),
        (spot(12., true), None),
        (
            Light { spot: Some(Spot { shadow: false, angle: 80., attenuation: 0.3 }), ..omni(12.) },
            Some(Default::default()),
        ),
    ] {
        let (mut scene, _) = floor_with_box()?;
        let lamp = scene.add(Node { casts, ..Node::from(light).at(aim(from, Vec3::ZERO)) });
        // Two that ask for a shadow share the atlas. One alone keeps the map of its own.
        let far = scene.add(Node::from(spot(1., true)).at(aim(Vec3::new(0., 1., 4.), Vec3::new(0., 0., 4.))));
        let lit = stage.draw(&scene, &view)?;
        assert!(matches!(stage.report().lamps[0].shadow, LampMap::Atlas { .. }), "{}", stage.report());
        if let Some(spot) = &mut light_of(&mut scene, lamp).spot {
            spot.shadow = false;
        }
        scene[lamp].casts = None;
        scene[far].visible = false;
        let plain = stage.draw(&scene, &view)?;
        assert_eq!(stage.report().lamps[0].shadow, LampMap::None);
        let [a, b] = [hidden, open].map(|p| pixel(&view, p));
        assert!(plain[a] > 60 && lit[a] == 0, "{} {}", plain[a], lit[a]);
        assert!(plain[b].abs_diff(lit[b]) <= 1, "{} {}", plain[b], lit[b]);
    }
    Ok(())
}
fn light_of(scene: &mut Scene, id: NodeId) -> &mut Light {
    let Content::Light(light) = &mut scene[id].content else { unreachable!() };
    light
}

#[test]
fn a_shadow_touches_its_object_at_every_scale() -> Result<()> {
    let mut stage = Stage::new()?;
    // A cup of ten centimetres, a crate and a house.
    for size in [0.1f32, 1., 10.] {
        let mut scene = Scene::new();
        scene.add(Node::from(plane(Vec2::new(40. * size, 40. * size))?).material(grey()));
        let mut mug = block(Vec3::new(size, size, size), at(0., size / 2., 0.))?;
        mug.shadow = Shadow::On;
        scene.add(mug);
        let light = Light { attenuation: 0., ..omni(f64::from(size) * 12.) };
        scene.add(Node::from(light).at(at(-2. * size, 3. * size, 0.)).casts(LampShadow::default()));
        let view = view(Vec3::new(1.5 * size, 1.5 * size, 1.5 * size), Vec3::new(0.5 * size, 0., 0.));
        let picture = stage.draw(&scene, &view)?;
        // From two hundredths beside the box to its middle, all is dark. The sides are not.
        for step in 0..10 {
            let x = 0.52 + 0.04 * step as f32;
            let dark = picture[pixel(&view, Vec3::new(x * size, 0., 0.))];
            assert!(dark < 8, "a gap of {x} at size {size}: {dark}");
        }
        let open = picture[pixel(&view, Vec3::new(0.7 * size, 0., 0.75 * size))];
        assert!(open > 60, "{open} at size {size}");
    }
    Ok(())
}

#[test]
fn nothing_shades_itself() -> Result<()> {
    let mut stage = Stage::new()?;
    for scale in [0.05f32, 1., 20.] {
        for (tilt, casts) in [(0., 1.), (0.8, 1.), (1.3, 1.), (1.5, 1.), (1.3, 6.)] {
            let mut scene = Scene::new();
            let turn = Basis::from_axis_angle(Vec3::RIGHT, tilt);
            let place = Transform3D { basis: turn, ..Transform3D::IDENTITY };
            scene.add(Node::from(plane(Vec2::new(6. * scale, 6. * scale))?).material(grey()).at(place));
            let mut light = if casts > 1. { omni(9.) } else { spot(9., false) };
            (light.range, light.attenuation) = (9. * f64::from(scale), 0.);
            let lamp = scene.add(Node::from(light).at(aim(Vec3::new(0., 4. * scale, 0.1 * scale), Vec3::ZERO)));
            let view = view(turn * Vec3::new(0., 3. * scale, 4. * scale), Vec3::ZERO);
            let plain = stage.draw(&scene, &view)?;
            scene[lamp].casts = Some(LampShadow::default());
            let shaded = stage.draw(&scene, &view)?;
            assert!(stage.redrawn() > 0 && plain.iter().any(|p| *p > 8));
            assert!(apart(&plain, &shaded, 1).0 == 0, "scale {scale}, tilt {tilt}: {:?}", apart(&plain, &shaded, 1));
        }
    }
    Ok(())
}

#[test]
fn a_lamp_has_no_seams_between_its_faces() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut pictures = vec![];
    // The faces look along the axes of the world. So turn the world and the camera, and the
    // shadows of these posts cross other faces.
    for turn in [0., 0.6, std::f64::consts::FRAC_PI_4] {
        let turn = Basis::from_axis_angle(Vec3::UP, turn);
        let mut scene = Scene::new();
        let root = scene.add(Node::default().at(Transform3D { basis: turn, ..Transform3D::IDENTITY }));
        scene.child(root, Node::from(plane(Vec2::new(12., 12.))?).material(grey()))?;
        for i in 0..14 {
            let (sin, cos) = (i as f32 * 0.449).sin_cos();
            scene
                .child(root, block(Vec3::new(0.25, 0.8 + 0.1 * (i % 4) as f32, 0.25), at(2. * sin, 0.4, 2. * cos))?)?;
        }
        scene.child(
            root,
            Node::from(omni(9.)).at(at(0., 1.5, 0.)).casts(LampShadow { softness: 0.03, ..Default::default() }),
        )?;
        let view = view(turn * Vec3::new(0., 8., 3.), Vec3::ZERO);
        pictures.push(stage.draw(&scene, &view)?);
    }
    for other in &pictures[1..] {
        let (count, most) = apart(&pictures[0], other, 24);
        assert!(count < 60 && most < 90, "{count} pixels differ, by up to {most}");
    }
    Ok(())
}

#[test]
fn only_what_moves_is_drawn_again() -> Result<()> {
    let mut stage = Stage::new()?;
    let (mut scene, id) = floor_with_box()?;
    let casts = LampShadow::default;
    let lamps: Vec<_> =
        [-6., 6.].map(|x| scene.add(Node::from(omni(5.)).at(at(x, 2., 0.)).casts(casts()))).into_iter().collect();
    let far = scene.add(block(Vec3::ONE, at(0., 0.5, 9.))?);
    let mut view = view(Vec3::new(0., 9., 9.), Vec3::ZERO);
    stage.draw(&scene, &view)?;
    assert!(stage.redrawn() > 2);
    let same = |stage: &mut Stage, scene: &Scene, view: &View| -> Result<()> {
        // What stays in the atlas is what a new renderer would draw.
        let kept = stage.draw(scene, view)?;
        assert_eq!(stage.redrawn(), 0, "a standing scene costs nothing");
        assert_eq!(apart(&kept, &Stage::new()?.draw(scene, view)?, 0), (0, 0));
        Ok(())
    };
    same(&mut stage, &scene, &view)?;
    view.camera.origin[0] += 0.05;
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 0, "the camera alone changes no shadow");
    scene[far].transform.origin.x = 0.5;
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 0, "out of reach of both lamps");
    // The box gets into the reach of the right lamp, on its left and lower side.
    scene[id].transform.origin.x = 4.;
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 2, "{}", stage.report());
    same(&mut stage, &scene, &view)?;
    scene[lamps[0]].transform.origin.z = 0.5;
    stage.draw(&scene, &view)?;
    let report = stage.report();
    assert!(matches!(report.lamps[0].shadow, LampMap::Atlas { redrawn: 1.., .. }), "{report}");
    assert!(matches!(report.lamps[1].shadow, LampMap::Atlas { redrawn: 0, .. }), "{report}");
    light_of(&mut scene, lamps[1]).energy = 1.;
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 0, "a lamp that flickers keeps its maps");
    for change in [
        |n: &mut Node| n.visible = false,
        |n: &mut Node| n.visible = true,
        |n: &mut Node| n.shadow = Shadow::Off,
        |n: &mut Node| n.shadow = Shadow::On,
    ] {
        change(&mut scene[id]);
        stage.draw(&scene, &view)?;
        assert_eq!(stage.redrawn(), 2);
        same(&mut stage, &scene, &view)?;
    }
    scene.remove(id);
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 2);
    same(&mut stage, &scene, &view)?;
    // The zero of the shaders moves, as it does on a long way.
    view.shift = [1024., 0., -1024.];
    let moved = stage.draw(&scene, &view)?;
    view.shift = [0.; 3];
    assert!(apart(&moved, &Stage::new()?.draw(&scene, &view)?, 2).0 < 20);
    Ok(())
}

#[test]
fn shadows_that_come_back_are_new() -> Result<()> {
    let mut stage = Stage::new()?;
    // The lamps stay in a grid when none of them has a shadow.
    stage.renderer.set_lamp_quality(LampQuality { lamps: 64, ..Default::default() });
    let (mut scene, id) = floor_with_box()?;
    let lamp = scene.add(Node::from(omni(12.)).at(at(-3., 3., 0.)).casts(LampShadow::default()));
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    stage.draw(&scene, &view)?;
    scene[lamp].casts = None;
    stage.draw(&scene, &view)?;
    assert!(stage.report().grid && stage.report().atlas == 0);
    scene.remove(id);
    stage.draw(&scene, &view)?;
    scene[lamp].casts = Some(LampShadow::default());
    let back = stage.draw(&scene, &view)?;
    assert_eq!(back, Stage::new()?.draw(&scene, &view)?);
    Ok(())
}

#[test]
fn copies_and_parts_cast_shadows_too() -> Result<()> {
    let mut stage = Stage::new()?;
    let view = view(Vec3::new(0., 7., 5.), Vec3::ZERO);
    let mut surface = cuboid(Vec3::ONE)?.surfaces()[0].clone();
    surface.material = Some(grey());
    let mesh = Mesh::single(surface)?;
    let spots = [-3f32, 0., 3.];
    let instances = spots.map(|x| Instance { transform: at(x, 0.5, 0.), ..Default::default() });
    let copies = MultiMesh::new(mesh.clone(), instances.to_vec());
    let parts = instances.map(|instance| Part { mesh: mesh.clone(), instance });
    let mut pictures = vec![];
    for content in [Node::from(copies), Node::from(Assembly::new(parts.to_vec())?)] {
        let mut scene = Scene::new();
        scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(grey()));
        let hull = scene.add(content);
        scene.add(Node::from(omni(10.)).at(at(0., 3., -2.)).casts(LampShadow::default()));
        let picture = stage.draw(&scene, &view)?;
        for x in spots {
            assert!(picture[pixel(&view, Vec3::new(x * 1.15, 0., 0.7))] < 8, "{x}");
        }
        assert!(picture[pixel(&view, Vec3::new(1.5, 0., 0.8))] > 60);
        // Take one away.
        match &mut scene[hull].content {
            Content::MultiMesh(m) => m.visible = Some(2),
            Content::Assembly(a) => a.set(2, None)?,
            _ => unreachable!(),
        }
        let fewer = stage.draw(&scene, &view)?;
        assert!(stage.redrawn() > 0);
        assert!(fewer[pixel(&view, Vec3::new(3.45, 0., 0.7))] > 40);
        pictures.push(fewer);
    }
    assert!(apart(&pictures[0], &pictures[1], 2).0 < 20);
    Ok(())
}

/// The largest of several copies decides how fine all of them are, and while they turn or grow it is another number in
/// every picture.
#[test]
fn copies_that_grow_become_finer_in_the_same_list() -> Result<()> {
    let mut stage = Stage::new()?;
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(grey()));
    scene.add(Node::from(omni(12.)).at(at(0., 4., 0.)).casts(LampShadow::default()));
    // A square that is a triangle from far away.
    let square = Mesh::single(Surface {
        positions: [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, z)| Vec3::new(x, 0., z)).to_vec(),
        normals: vec![Vec3::UP; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        lods: vec![Lod { pixels: 1., indices: vec![0, 1, 2] }],
        ..Default::default()
    })?;
    let copies = [-1.5, 1.5].map(|x| Instance { transform: at(x, 1., 0.), ..Default::default() });
    let copies = scene.add(Node::from(MultiMesh::new(square, copies.to_vec())).material(grey()));
    let mut check = |scene: &Scene, lists: u64, what: &str| -> Result<()> {
        let (seen, new) = (stage.draw(scene, &view)?, Stage::new()?.draw(scene, &view)?);
        assert_eq!(stage.renderer.rebuilds(), lists, "{what}");
        assert!(apart(&seen, &new, 8).0 < 20, "{what}: {:?}", apart(&seen, &new, 8));
        Ok(())
    };
    for (bias, size) in [(1e-3, 1.), (1., 1.1), (1e-3, 1.1), (1., 1.1)] {
        scene[copies].lod_bias = bias;
        let Content::MultiMesh(all) = &mut scene[copies].content else { unreachable!() };
        all.instances.iter_mut().for_each(|copy| copy.transform.basis = Basis::from_scale(Vec3::splat(size)));
        check(&scene, 1, &format!("{bias} {size}"))?;
    }
    // What the maps show is finer than what the first list had.
    scene[copies].lod_bias = 1e-3;
    scene.add(block(Vec3::ONE, at(8., 0.5, 0.))?);
    check(&scene, 2, "a new list")
}

#[test]
fn hundreds_of_lamps_light_one_floor() -> Result<()> {
    let mut stage = Stage::new()?;
    let view = view(Vec3::new(0., 14., 13.), Vec3::new(0., 0., 1.));
    // Lamps that do not overlap, so the whole picture is the brightest of its parts.
    let place = |i: usize| Vec3::new((i % 16) as f32 * 1.2 - 9., 0.3, (i / 16) as f32 * 1.2 - 9.);
    let lamp = |i: usize| {
        let light = if i.is_multiple_of(3) { spot(0.6, false) } else { omni(0.6) };
        Node::from(light).at(aim(place(i), place(i) - Vec3::UP))
    };
    let mut expected = vec![0u8; (SIZE[0] * SIZE[1]) as usize];
    for group in 0..32 {
        let mut scene = Scene::new();
        scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(grey()));
        (0..8).for_each(|i| _ = scene.add(lamp(group * 8 + i)));
        let part = stage.draw(&scene, &view)?;
        assert!(!stage.report().grid);
        expected.iter_mut().zip(part).for_each(|(e, p)| *e = p.max(*e));
    }
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(grey()));
    (0..256).for_each(|i| _ = scene.add(lamp(i)));
    stage.renderer.set_lamp_quality(LampQuality { lamps: 256, ..Default::default() });
    let all = stage.draw(&scene, &view)?;
    let report = stage.report();
    assert!(report.grid && report.dropped().count() == 0, "{report}");
    assert!(expected.iter().filter(|p| **p > 20).count() > 2000);
    assert!(apart(&expected, &all, 1).0 == 0, "{:?}", apart(&expected, &all, 1));

    // With room for fewer, those that are smallest in the picture go, and some of them are fading.
    stage.renderer.set_lamp_quality(LampQuality { lamps: 100, ..Default::default() });
    stage.draw(&scene, &view)?;
    let report = stage.report();
    assert_eq!(report.lamps.iter().filter(|l| l.light > 0.).count() + report.dropped().count(), 256);
    assert!(report.dropped().count() >= 156);
    assert!(report.lamps.iter().any(|l| l.light > 0. && l.light < 1.));
    Ok(())
}

#[test]
fn a_full_atlas_refuses_the_smallest_without_a_jump() -> Result<()> {
    let mut stage = Stage::new()?;
    // 64 of the smallest maps, for 40 lamps of up to six each.
    stage.renderer.set_lamp_quality(LampQuality { shadow_size: 512, ..Default::default() });
    let mut scene = Scene::new();
    scene.add(Node::from(plane(Vec2::new(60., 60.))?).material(grey()));
    let casts = LampShadow { softness: 0.05, ..Default::default() };
    for i in 0..40 {
        let (x, z) = ((i % 8) as f32 * 3. - 10.5, (i / 8) as f32 * -3.);
        scene.add(block(Vec3::new(0.3, 1.5, 0.3), at(x + 0.8, 0.75, z))?);
        scene.add(Node::from(omni(3.)).at(at(x, 1.6, z)).casts(casts));
    }
    let mut view = view(Vec3::new(0., 5., 7.), Vec3::new(0., 0., -4.));
    // The same without a shadow, where only the edges of the boxes move.
    let mut plain = Stage::new()?;
    plain.renderer.set_lamp_quality(LampQuality { lamps: 64, ..Default::default() });
    let mut before: Option<[Vec<u8>; 2]> = None;
    let (mut refused, mut changes) = (vec![], 0);
    for step in 0..100 {
        view.camera.origin[0] = f64::from(step) * 0.04;
        let shaded = stage.draw(&scene, &view)?;
        let report = stage.report();
        assert!(report.taken > 0.5 && report.refused().any(|(_, why)| why == Refusal::AtlasFull), "{report}");
        report.lamps.iter().for_each(|l| scene[l.node].casts = None);
        let now = [shaded, plain.draw(&scene, &view)?];
        report.lamps.iter().for_each(|l| scene[l.node].casts = Some(casts));
        if let Some(before) = before {
            let still = |i: &usize| before[1][*i].abs_diff(now[1][*i]) < 10;
            let jumps = (0..now[0].len()).filter(still).filter(|&i| before[0][i].abs_diff(now[0][i]) > 40).count();
            assert!(jumps < 4, "step {step}: {jumps} pixels in shadows that come or go");
        }
        before = Some(now);
        let list: Vec<_> = report.refused().map(|(id, _)| id).collect();
        changes += usize::from(!refused.is_empty() && refused != list);
        refused = list;
    }
    assert!((1..12).contains(&changes), "the choice changes with the way, but not back and forth: {changes}");
    Ok(())
}

/// The standard material with something else in place of a part of its source.
fn altered(folder: &std::path::Path, name: &str, changes: &[(&str, &str)]) -> Result<()> {
    let mut text = source("standard.wgsl").ok_or_else(|| Fault::new("No standard material"))?.to_string();
    for (from, to) in changes {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join(format!("{name}.wgsl")), text)?;
    Ok(())
}
params! {
    struct Painted("painted") { albedo: Color = Color::WHITE, albedo_texture: Texture = white, normal_texture: Texture = white }
}
params! {
    struct Swaying("swaying") { albedo: Color = Color::WHITE, albedo_texture: Texture = white, normal_texture: Texture = white }
}

#[test]
fn shaders_of_a_game_get_the_shadows_and_cast_them() -> Result<()> {
    let folder = std::env::temp_dir().join(format!("agentengine-lamps-{}", std::process::id()));
    let fields = "    emission: vec4f,
    emission_energy: f32,
    metallic: f32,
    metallic_specular: f32,
    roughness: f32,
    normal_scale: f32,
    vertex_color: u32,
    normal_enabled: u32,
";
    let own = "    METALLIC = 0.0;\n    ROUGHNESS = 1.0;\n}\n";
    let text = source("standard.wgsl").ok_or_else(|| Fault::new("No standard material"))?.to_string();
    let start = text.find("    if (materials[MATERIAL].vertex_color").unwrap();
    let end = start + text[start..].find("\n}\n").unwrap() + 3;
    let body = &text[start..end];
    let own = format!("    ALBEDO = base.rgb;\n{own}");
    let common = [(fields, ""), (body, own.as_str())];
    altered(&folder, "painted", &common)?;
    let sway = "    place_vertex();\n    return shadow_position();";
    let moved = "    place_vertex();\n    VERTEX += (frame.view * vec4f(3.0 * step(0.5, frame.time + INSTANCE_CUSTOM.x), 0.0, 0.0, 0.0)).xyz;\n    return shadow_position();";
    altered(&folder, "swaying", &[common[0], common[1], ("shadow=shared", "shadow=own"), (sway, moved)])?;

    let mut stage = Stage::with(&folder)?;
    let mut scene = Scene::new();
    let paint = Material::new(Painted { albedo: Color::rgb(0.5, 0.5, 0.5), ..Default::default() });
    scene.add(Node::from(plane(Vec2::new(20., 20.))?).material(paint));
    let sway = Material::new(Swaying::default());
    let mut swaying = scene.add(Node::from(cuboid(Vec3::ONE)?).material(sway.clone()).at(at(0., 0.5, 0.)));
    scene.add(Node::from(omni(12.)).at(at(0., 4., -2.)).casts(LampShadow::default()));
    let mut view = view(Vec3::new(1.5, 8., 6.), Vec3::new(1.5, 0., 0.));
    let [near, aside] = [Vec3::new(0., 0., 0.65), Vec3::new(3., 0., 0.65)].map(|p| pixel(&view, p));
    let still = stage.draw(&scene, &view)?;
    assert!(still[near] < 8 && still[aside] > 60, "{} {}", still[near], still[aside]);
    stage.draw(&scene, &view)?;
    assert_eq!(stage.redrawn(), 0, "the same time gives the same shadow");
    view.time = 1.;
    let moved = stage.draw(&scene, &view)?;
    assert!(stage.redrawn() > 0);
    assert!(moved[near] > 60 && moved[aside] < 8, "{} {}", moved[near], moved[aside]);
    stage.draw(&scene, &view)?;
    sway.edit(|s: &mut Swaying| s.albedo = Color::BLACK)?;
    stage.draw(&scene, &view)?;
    assert!(stage.redrawn() > 0, "a parameter can move the vertices");

    // The data of a part can move them too, also if the scene changes in the same picture.
    for rebuilt in [false, true] {
        scene.remove(swaying);
        let mut part = Part { mesh: cuboid(Vec3::ONE)?, instance: Instance::default() };
        let parts = Assembly::new(vec![part.clone()])?;
        let node = Node { content: Content::Assembly(parts), ..Node::default().material(sway.clone()) };
        swaying = scene.add(node.at(at(0., 0.5, 0.)));
        view.time = 0.;
        let still = stage.draw(&scene, &view)?;
        assert!(still[near] < 8 && still[aside] > 60, "{} {}", still[near], still[aside]);
        part.instance.custom[0] = 1.;
        let Content::Assembly(parts) = &mut scene[swaying].content else { unreachable!() };
        parts.set(0, Some(part))?;
        if rebuilt {
            scene.add(block(Vec3::ONE, at(-8., 0.5, -8.))?);
        }
        let moved = stage.draw(&scene, &view)?;
        assert!(moved[near] > 60 && moved[aside] < 8, "{} {} {rebuilt}", moved[near], moved[aside]);
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn lamps_that_come_in_play_compile_nothing() -> Result<()> {
    let mut stage = Stage::new()?;
    let (mut scene, _) = floor_with_box()?;
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    stage.renderer.load(&stage.gpu, &scene, &view)?;
    stage.renderer.finish_loading();
    let made = stage.gpu.pipelines_made();
    let from = aim(Vec3::new(-3., 3., 0.), Vec3::ZERO);
    let first = scene.add(Node::from(spot(12., true)).at(from));
    let alone = stage.draw(&scene, &view)?;
    assert!(matches!(stage.report().lamps[0].shadow, LampMap::Single { size: 1024 }));
    let second = scene.add(Node::from(omni(12.)).at(at(3., 3., 0.)).casts(LampShadow::default()));
    stage.draw(&scene, &view)?;
    let report = stage.report();
    assert!(report.lamps.iter().all(|l| matches!(l.shadow, LampMap::Atlas { .. })), "{report}");
    scene[first].casts = Some(LampShadow { softness: 0.05, opacity: 0.5, ..Default::default() });
    stage.draw(&scene, &view)?;
    scene[first].casts = None;
    scene[second].visible = false;
    assert_eq!(stage.draw(&scene, &view)?, alone, "the only spotlight looks as it always did");
    assert_eq!(stage.gpu.pipelines_made(), made);
    Ok(())
}

#[test]
fn an_abandoned_recording_loses_no_shadow() -> Result<()> {
    let mut stage = Stage::new()?;
    let (mut scene, id) = floor_with_box()?;
    scene.add(Node::from(omni(12.)).at(at(-3., 3., 0.)).casts(LampShadow::default()));
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    for x in [0., 1.] {
        scene[id].transform.origin.x = x;
        stage.renderer.record(&stage.gpu, &mut stage.graph, &scene, &view)?;
        assert!(stage.redrawn() > 0);
        stage.graph.begin(&stage.gpu);
        let picture = stage.draw(&scene, &view)?;
        assert_eq!(picture, Stage::new()?.draw(&scene, &view)?);
    }
    Ok(())
}

#[test]
fn the_report_names_every_lamp() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut scene = Scene::new();
    scene.add(Node::from(sphere(1., 12)?).material(grey()));
    let shadow = LampShadow::default();
    let near = scene.add(Node::from(omni(6.)).at(at(0., 3., 0.)).casts(shadow));
    let plain = scene.add(Node::from(spot(6., false)).at(at(1., 3., 0.)));
    let behind = scene.add(Node::from(omni(2.)).at(at(0., 0., 60.)).casts(shadow));
    let tiny = scene.add(Node::from(omni(0.05)).at(at(0., 0., -20.)).casts(shadow));
    let view = view(Vec3::new(0., 2., 6.), Vec3::ZERO);
    stage.draw(&scene, &view)?;
    let report = stage.report();
    assert_eq!(report.lamps.iter().map(|l| l.node).collect::<Vec<_>>(), [near, plain, behind, tiny]);
    assert!(matches!(report.lamps[0].shadow, LampMap::Atlas { faces: 6, size: 64.., waiting: 0, .. }));
    assert_eq!(report.lamps[1].shadow, LampMap::None);
    assert_eq!(report.lamps[1].angle, Some(50.));
    let refused: Vec<_> = report.refused().collect();
    assert_eq!(refused, [(behind, Refusal::OutOfPicture), (tiny, Refusal::TooSmall)]);
    assert_eq!(report.lines().len(), 3 * 72 + 28);
    assert!(report.to_string().contains("no shadow: TooSmall"), "{report}");
    // A lamp without an end has no last map.
    light_of(&mut scene, near).range = f64::INFINITY;
    assert!(stage.draw(&scene, &view).unwrap_err().fix.contains("Light::range"));
    Ok(())
}

#[test]
fn a_lamp_can_fade_to_nothing() -> Result<()> {
    let mut stage = Stage::new()?;
    let view = view(Vec3::new(0., 6., 6.), Vec3::ZERO);
    let (mut scene, _) = floor_with_box()?;
    let other = scene.add(Node::from(omni(5.)).casts(LampShadow::default()).at(at(3., 3., 0.)));
    let alone = stage.draw(&scene, &view)?;
    for (range, angle) in [(0., None), (0., Some(40.)), (8., Some(0.)), (8., Some(1e-3))] {
        for shadow in [false, true] {
            let spot = angle.map(|angle| Spot { shadow: false, angle, attenuation: 1. });
            let node = Node::from(Light { spot, ..omni(range) }).at(aim(Vec3::new(-3., 3., 0.), Vec3::ZERO));
            let lamp = scene.add(if shadow { node.casts(LampShadow::default()) } else { node });
            assert_eq!(apart(&stage.draw(&scene, &view)?, &alone, 0), (0, 0), "{range} m, {angle:?} degrees");
            let shadows = stage.report().lamps.iter().map(|l| l.shadow).collect::<Vec<_>>();
            assert!(matches!(shadows[0], LampMap::Atlas { .. }));
            assert_eq!(shadows[1], if shadow { LampMap::Refused(Refusal::OutOfPicture) } else { LampMap::None });
            scene.remove(lamp);
        }
    }
    // Numbers that cannot be meant are still named.
    for range in [-1., f64::NAN, f64::INFINITY] {
        light_of(&mut scene, other).range = range;
        assert!(stage.draw(&scene, &view).unwrap_err().fix.contains("Light::range"));
    }
    Ok(())
}
