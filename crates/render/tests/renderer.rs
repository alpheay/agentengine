use agentengine_core::{Basis, Color, Result, Transform3D, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::*;
fn renderer(gpu: &Gpu) -> Result<Renderer> {
    Renderer::new(
        gpu,
        "no folder: the engine has its own shaders",
        Quality { size: [64, 64], shadow_size: 64, ..Default::default() },
    )
}
params! {struct Standard("standard"){
    albedo:Color=Color::WHITE,emission:Color=Color::BLACK,emission_energy:f32=0.,
    metallic:f32=0.,metallic_specular:f32=0.,roughness:f32=1.,normal_scale:f32=1.,
    vertex_color:bool=false,normal_enabled:bool=false,albedo_texture:Texture=white,normal_texture:Texture=white,
}}
fn triangle(m: &Material) -> Result<Mesh> {
    Mesh::single(Surface {
        positions: vec![Vec3::new(-1., -1., -2.), Vec3::new(0., 1., -2.), Vec3::new(1., -1., -2.)],
        material: Some(m.clone()),
        ..Default::default()
    })
}
#[test]
fn prepared_surfaces_survive_until_the_view_owns_them() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut scene = Scene::new();
    let view = View::default();
    let m = Material::new(Standard::default());
    let first = triangle(&m)?;
    scene.add(first.clone());
    scene.add(MultiMesh::new(first, vec![Instance::default()]));
    scene.add(Assembly::new(vec![Part { mesh: triangle(&m)?, instance: Instance::default() }])?);
    let mut job = r.warm_view(&gpu, &scene, &view);
    let start = std::time::Instant::now();
    while !r.view_ready(&gpu, &mut job)? {
        assert!(start.elapsed().as_secs() < 30);
        std::thread::yield_now();
    }
    let ready = r.mesh_bytes();
    assert!(ready > 0);
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    drop(job);
    assert_eq!(r.mesh_bytes(), ready);
    let mut plain = renderer(&gpu)?;
    plain.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.read_back(&gpu)?, plain.read_back(&gpu)?);
    Ok(())
}

params! {struct Unshaded("standard_unshaded"){albedo:Color=Color::WHITE,}}
params! {struct Glass("standard_glass"){albedo:Color=Color::WHITE,roughness:f32=1.,unshaded:bool=false,}}
params! {struct Soft("soft"){
    unshaded:bool=false,normal_scale:f32=0.,alone:bool=true,tint:Color=Color::from([1., 1., 1., 0.]),
    surface:Color=Color::from([0., 1., 0., 0.]),
    albedo_texture:Texture=white,normal_texture:Texture=white,metal_texture:Texture=white,
}}
#[test]
fn every_surface_leaves_through_one_exit() -> Result<()> {
    let gpu = Gpu::headless()?;
    let folder = std::env::temp_dir().join(format!("agentengine-one-exit-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("include"))?;
    // A file in the folder takes the place of that of the engine. This one shows what the surface is, and no light.
    let own = agentengine_gpu::library("include/exit.wgsl").unwrap();
    let shown = own.replacen("linear_to_srgb(s.color) + linear_to_srgb(s.sun)", "s.albedo", 1);
    assert_ne!(own, shown);
    std::fs::write(folder.join("include/exit.wgsl"), shown)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut view = View::default();
    view.environment.sun = Some(Directional::default());
    view.environment.ambient_energy = 0.7;
    let color = Color::rgb(1., 0., 1.);
    for m in [
        Material::new(Standard { albedo: color, ..Default::default() }),
        Material::new(Glass { albedo: color, ..Default::default() }),
        Material::new(Glass { albedo: color, unshaded: true, ..Default::default() }),
        Material::new(Unshaded { albedo: color }),
        Material::new(Soft { tint: Color::from([1., 0., 1., 0.]), ..Default::default() }),
        Material::new(Soft { tint: Color::from([1., 0., 1., 0.]), unshaded: true, ..Default::default() }),
    ] {
        let mut r = Renderer::new(&gpu, &folder, Quality { size: [32, 32], shadow_size: 64, ..Default::default() })?;
        let mut scene = Scene::new();
        scene.add(triangle(&m)?);
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        let data = r.read_back(&gpu)?;
        let center = (16 * 32 + 16) * 4;
        assert_eq!(data[center..center + 3], [255, 0, 255], "{}", m.shader());
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn two_scenes_share_a_view_texture() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let t = Texture::target(43, 37)?;
    let mut first = View::to(&t)?;
    first.environment.background = Color::from([1., 0., 0., 1.]);
    let view = View::default();
    let empty = Scene::new();
    let mut scene = Scene::new();
    let m = Material::new(Standard { albedo_texture: t.clone(), ..Default::default() });
    scene.add(triangle(&m)?);
    r.load(&gpu, &empty, &first)?;
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    r.record(&gpu, &mut graph, &empty, &first)?;
    r.record(&gpu, &mut graph, &scene, &view)?;
    graph.submit(&gpu)?.wait(&gpu)?;
    let data = r.read_back(&gpu)?;
    let center = (32 * 64 + 32) * 4;
    assert!(data[center] > 100 && data[center + 1] < 10, "{:?}", &data[center..center + 4]);
    r.resize(31, 15);
    m.edit(|v: &mut Standard| v.emission_energy = 1.)?;
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.read_back(&gpu)?.len(), 31 * 15 * 4);
    Ok(())
}

#[test]
fn one_thousand_frames_release_geometry() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let view = View::default();
    let m = Material::new(Standard::default());
    let mut scene = Scene::new();
    let mut id = None;
    let mut peak = 0;
    for i in 0..1000 {
        if let Some(n) = id.take() {
            assert!(scene.remove(n))
        } else {
            id = Some(scene.add(triangle(&m)?));
        }
        if i == 0 {
            r.load(&gpu, &scene, &view)?;
            r.finish_loading();
        }
        let frame = r.draw(&gpu, &mut graph, &scene, &view)?.0;
        if i % 30 == 29 {
            frame.wait(&gpu)?;
        }
        let bytes = r.mesh_bytes();
        if i == 0 {
            peak = bytes;
            assert!(bytes > 0);
        }
        assert_eq!(bytes, if i % 2 == 0 { peak } else { 0 });
    }
    println!("1000 frames, live geometry bytes {peak} peak, {} after removal", r.mesh_bytes());
    Ok(())
}
#[test]
fn quality_moves_and_spotlight() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 24)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m = Material::new(Standard::default());
    let n = scene.add(MultiMesh::new(triangle(&m)?, vec![Instance::default()]));
    let lamp = scene.add(Light {
        spot: Some(Spot { shadow: true, angle: 42., attenuation: 1. }),
        range: 15.,
        ..Default::default()
    });
    for samples in [1, 4] {
        r.set_quality(Quality { size: [48, 48], samples, shadow_size: 64, ..Default::default() });
        for visible in [true, false] {
            scene[lamp].visible = visible;
            scene[n].transform.origin.x = if visible { 0. } else { 20. };
            let (f, stats) = r.draw(&gpu, &mut graph, &scene, &View::default())?;
            if let Some(t) = f.wait(&gpu)? {
                assert_eq!(t.passes.iter().any(|p| p.0 == "suit lamp"), visible)
            }
            assert_eq!(stats.visible, u64::from(visible));
            assert_eq!(stats.shadow, u64::from(visible));
            assert_eq!(r.view_allocations(), if samples == 1 { 1 } else { 2 });
        }
    }
    Ok(())
}

#[test]
fn many_lamps_leave_room_for_the_near_ones() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    scene.add(triangle(&Material::new(Standard::default()))?);
    let light = Light { energy: 4., range: 6., ..Default::default() };
    let lamp = |at: Vec3| Node { transform: Transform3D::new(Basis::IDENTITY, at), ..Node::from(light) };
    // Forty lamps behind the camera, and as many in the picture that are too far to reach the triangle.
    for i in 0..40 {
        scene.add(lamp(Vec3::new(i as f32, 0., 40.)));
        scene.add(lamp(Vec3::new((i % 8) as f32 - 4., 0., -60.)));
    }
    let mut view = View::default();
    let mut center = |scene: &Scene, view: &View| -> Result<u8> {
        r.draw(&gpu, &mut graph, scene, view)?.0.wait(&gpu)?;
        Ok(r.read_back(&gpu)?[(32 * 64 + 32) * 4])
    };
    let dark = center(&scene, &view)?;
    let near = scene.add(lamp(Vec3::new(0., 0., -0.5)));
    let lit = center(&scene, &view)?;
    assert!(lit > dark + 40, "{dark} {lit}");
    // Nor does it take a change of the scene: the camera alone decides.
    view.camera.origin[2] = 200.;
    center(&scene, &view)?;
    view.camera.origin[2] = 0.;
    assert_eq!(center(&scene, &view)?, lit);
    scene.remove(near);
    assert_eq!(center(&scene, &view)?, dark);
    Ok(())
}

#[test]
fn moving_nodes_share_geometry_and_draws() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let mesh = triangle(&Material::new(Standard::default()))?;
    let nodes = (0..3000)
        .map(|i| {
            let mut node = Node::from(mesh.clone());
            node.transform.origin = Vec3::new((i % 50) as f32 * 2. - 50., (i / 50) as f32 * 2. - 60., -100.);
            scene.add(node)
        })
        .collect::<Vec<_>>();
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut ms = vec![];
    for _ in 0..40 {
        for &id in &nodes[..200] {
            scene[id].transform.origin.x += 0.001;
        }
        let start = std::time::Instant::now();
        let stats = r.record(&gpu, &mut graph, &scene, &view)?;
        ms.push(start.elapsed().as_secs_f64() * 1000.);
        assert_eq!(stats.visible, 3000);
        assert_eq!(r.rebuilds(), 1);
        assert_eq!(stats.draws, 1);
        graph.submit(&gpu)?.wait(&gpu)?;
    }
    ms.sort_by(f64::total_cmp);
    println!("3000 nodes, 200 moving, median cull and record {:.3} ms", ms[20]);
    Ok(())
}

/// Triangles are counted on the CPU, so only the picture shows whether the card moved them too.
#[test]
fn moved_nodes_are_drawn_where_they_went() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let glowing = Standard { albedo: Color::BLACK, emission: Color::WHITE, emission_energy: 1., ..Default::default() };
    let id = scene.add(triangle(&Material::new(glowing))?);
    let view = View::default();
    for (x, bright) in [(20., false), (0., true), (0.1, true)] {
        scene[id].transform.origin.x = x;
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        let middle = r.read_back(&gpu)?[(32 * 64 + 32) * 4];
        assert_eq!(middle > 200, bright, "{middle} with the triangle at {x}");
    }
    // Moved by the compute pass, not by uploading the scene again.
    assert_eq!(r.rebuilds(), 1);
    Ok(())
}

/// Godot turns the normals of a MultiMesh's copies by the plain matrix of the copy, and
/// those of a node by the inverse transpose. A squeezed face shows the difference.
#[test]
fn squeezed_copies_have_godots_normals() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let slant = Vec3::new(0., 1., 1.).normalized();
    let face = Mesh::single(Surface {
        positions: vec![Vec3::new(-1., -1., 0.), Vec3::new(0., 1., 0.), Vec3::new(1., -1., 0.)],
        normals: vec![slant; 3],
        material: Some(Material::new(Standard { metallic_specular: 0., ..Default::default() })),
        ..Default::default()
    })?;
    let squeeze = |y| Transform3D::new(Basis::from_scale(Vec3::new(1., y, 1.)), Vec3::ZERO);
    let mut view = View::default();
    view.environment.ambient_energy = 0.;
    view.environment.sun = Some(Directional { energy: 0.5, ..Default::default() });
    // The brightness grows with the part of the normal that points to the sun, along z.
    let mut center = |node: Transform3D, copy: Option<Transform3D>| -> Result<u8> {
        let mut scene = Scene::new();
        let id = match copy {
            Some(transform) => {
                scene.add(MultiMesh::new(face.clone(), vec![Instance { transform, ..Default::default() }]))
            }
            None => scene.add(face.clone()),
        };
        scene[id].transform = Transform3D::new(node.basis, Vec3::new(0., 0., -2.));
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        Ok(r.read_back(&gpu)?[(32 * 64 + 32) * 4])
    };
    let (whole, half) = (squeeze(1.), squeeze(0.5));
    let even = center(whole, None)?;
    let node = center(half, None)?;
    let copy = center(whole, Some(half))?;
    assert!(node + 10 < even && even + 10 < copy, "{node} {even} {copy}");
    // The node's own scale still counts like that of a single node.
    assert!(center(half, Some(whole))?.abs_diff(node) < 2);
    assert!(center(half, Some(half))?.abs_diff(even) < 2);
    Ok(())
}

#[test]
fn standby_tiles_arrive_in_batches_and_activate_as_one() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m = Material::new(Standard::default());
    let old = scene.add(triangle(&m)?);
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let group = scene.add(Node { visible: false, ..Default::default() });
    let root = scene.add(Node { visible: false, ..Default::default() });
    scene.reparent(group, Some(root))?;
    scene[group].visible = true;
    scene.standby(Some(root));
    let mut ids = Vec::new();
    // Distinct triangles make the exact size of a packed tile predictable.
    const TRIANGLES: usize = 128;
    const BYTES: u64 = TRIANGLES as u64 * 3 * (40 + 8);
    for i in 0..32 {
        let mut tile = triangle(&m)?.surfaces()[0].clone();
        tile.positions = tile.positions.repeat(TRIANGLES);
        for (j, tri) in tile.positions.chunks_exact_mut(3).enumerate() {
            for v in tri {
                v.x = v.x * 0.025 + i as f32 / 16. - 1.;
                v.y = v.y * 0.006 + j as f32 / 64. - 1.;
            }
        }
        ids.push(scene.child(group, MultiMesh::new(Mesh::single(tile)?, vec![Instance::default()]))?);
    }
    assert!(!r.standby_ready(&scene));
    let mut bytes = r.mesh_bytes();
    let total = bytes + ids.len() as u64 * BYTES;
    for _ in 0..500 {
        let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
        frame.wait(&gpu)?;
        assert_eq!(stats.visible, 1);
        let arrived = r.mesh_bytes() - bytes;
        assert_eq!(arrived % BYTES, 0);
        assert!(arrived <= 8 * BYTES);
        bytes += arrived;
        assert_eq!(r.standby_ready(&scene), bytes == total);
        if bytes == total {
            break;
        }
    }
    assert_eq!(bytes, total);
    assert_eq!(r.rebuilds(), 1);
    scene.remove(old);
    scene.standby(None);
    scene[root].visible = true;
    let (f, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
    f.wait(&gpu)?;
    assert_eq!(scene.children(group), ids);
    assert_eq!(stats.visible, ids.len() as u64 * TRIANGLES as u64);
    let mut reference = renderer(&gpu)?;
    reference.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.read_back(&gpu)?, reference.read_back(&gpu)?);
    scene.remove(group);
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.mesh_bytes(), 0);
    Ok(())
}

#[test]
fn tile_is_replaced_only_after_upload() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m = Material::new(Standard::default());
    let id = scene.add(triangle(&m)?);
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut tile = triangle(&m)?.surfaces()[0].clone();
    tile.positions = tile.positions.repeat(8000);
    for (i, tri) in tile.positions.chunks_exact_mut(3).enumerate() {
        for v in tri {
            v.x = v.x * 0.008 + (i % 100) as f32 * 0.02 - 1.;
            v.y = v.y * 0.008 + (i / 100) as f32 * 0.02 - 0.8;
        }
    }
    scene[id].content = Content::Mesh(Mesh::single(tile)?);
    let mut times = Vec::new();
    for i in 0..500 {
        let start = std::time::Instant::now();
        let (f, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
        times.push(start.elapsed().as_secs_f64() * 1e3);
        f.wait(&gpu)?;
        if stats.visible == 8000 {
            assert_eq!(r.view_allocations(), 1);
            assert!(i > 0);
            assert!(r.mesh_bytes() >= 1_100_000);
            println!("1.15 MB tile replaced after {i} frames, max CPU {:.3} ms", times.into_iter().fold(0.0, f64::max));
            return Ok(());
        }
        assert_eq!(stats.visible, 1);
    }
    panic!("Tile never became visible")
}

#[test]
fn typed_material_edits_patch_an_assembly() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m =
        Material::new(Standard { emission: Color::from([1., 0., 0., 1.]), emission_energy: 1., ..Default::default() });
    let mesh = triangle(&m)?;
    let assembly = Assembly::new(vec![Part { mesh: mesh.clone(), instance: Instance::default() }])?;
    let id = scene.add(assembly);
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut render = |scene: &Scene| -> Result<[u8; 3]> {
        r.draw(&gpu, &mut graph, scene, &view)?.0.wait(&gpu)?;
        let pixels = r.read_back(&gpu)?;
        let center = (32 * 64 + 32) * 4;
        Ok(pixels[center..center + 3].try_into().unwrap())
    };
    let red = render(&scene)?;
    m.edit(|v: &mut Standard| v.emission = Color::from([0., 1., 0., 1.]))?;
    let green = render(&scene)?;
    assert!(red[0] > green[0] && red[1] < green[1]);
    let mut instance = Instance::default();
    instance.transform.origin.x = 50.;
    scene[id].content = Content::Assembly(Assembly::new(vec![Part { mesh, instance }])?);
    assert_ne!(render(&scene)?, green);
    Ok(())
}
params! {struct Looking("looking"){albedo:Color=Color::WHITE,roughness:f32=1.,unshaded:bool=false}}
#[test]
fn view_groups_survive_changing_shader_sets() -> Result<()> {
    let gpu = Gpu::headless()?;
    // Glass that also asks for the depth of what is behind it.
    let folder = std::env::temp_dir().join(format!("agentengine-looking-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let glass = agentengine_gpu::library("standard_glass.wgsl").unwrap();
    std::fs::write(folder.join("looking.wgsl"), glass.replacen("depth=read", "depth=read reads=scene", 1))?;
    let mut r = Renderer::new(&gpu, &folder, Quality { size: [64, 64], shadow_size: 64, ..Default::default() })?;
    let mut graph = Graph::new(&gpu, 32)?;
    let mut a = Scene::new();
    a.add(triangle(&Material::new(Standard::default()))?);
    let mut b = Scene::new();
    b.add(triangle(&Material::new(Looking::default()))?);
    let plain = View::default();
    let mut clear = View::default();
    clear.environment.lens = Some(Material::new(library::Grade { glow: 1., threshold: 0., ..Default::default() }));
    for samples in [4, 1, 2, 8] {
        // The smaller color targets round up on both axes.
        for size in [[64, 64], [43, 37]] {
            r.set_quality(Quality { size, samples, shadow_size: 64, ..Default::default() });
            let mut before = None;
            for (scene, view) in [(&a, &plain), (&b, &clear), (&a, &plain)] {
                let timings = r.draw(&gpu, &mut graph, scene, view)?.0.wait(&gpu)?;
                if let Some(t) = timings {
                    for name in ["copy depth", "lens light"] {
                        assert_eq!(t.passes.iter().any(|p| p.0 == name), view.environment.lens.is_some());
                    }
                }
                if view.environment.lens.is_none() {
                    let pixels = r.read_back(&gpu)?;
                    if let Some(first) = before.replace(pixels.clone()) {
                        assert!(first == pixels)
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

params! {struct Probe("probe"){biome:i32=1,tile:Texture=white}}
#[test]
fn shader_permutations_survive_sealing_and_reload() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let temp = std::env::temp_dir().join(format!("agentengine-shader-{}", std::process::id()));
    std::fs::create_dir_all(&temp)?;
    let source = r#"
const FOG=false;
override BIOME:i32=-1;
struct Material {biome:i32}
@group(1) @binding(0) var<storage,read> materials:array<Material>;
@group(1) @binding(1) var tile:texture_2d<f32>;
struct Out {@builtin(position) clip:vec4f, @location(0) @interpolate(flat) draw:u32}
@vertex fn vs(v:VertexIn)->Out {
    load_vertex(v); place_vertex(); return Out(clip_position(),DRAW);
}
@fragment fn fs(input:Out)->@location(0) vec4f {
    let b=select(materials[MATERIAL].biome,BIOME,BIOME>=0);
    return vec4f(f32(b==1),f32(b==2),textureLoad(tile,vec2i(0),0).x,1.);
}
"#;
    std::fs::write(
        temp.join("probe.wgsl"),
        format!(
            "//! pass=opaque blend=none cull=back depth=write shadow=shared\n#include \"include/spatial.wgsl\"\n{source}"
        ),
    )?;
    let mut r = Renderer::new(&gpu, &temp, Quality { size: [64, 64], shadow_size: 64, ..Default::default() })?;
    let view = View::default();
    let mut planets = Scene::new();
    let red = Material::new(Probe::default());
    let green = Material::new(Probe { biome: 2, ..Default::default() });
    let left = planets.add(triangle(&red)?);
    planets[left].transform.origin.x = -0.72;
    let right = planets.add(triangle(&green)?);
    planets[right].transform.origin.x = 0.72;
    r.load(&gpu, &planets, &view)?;
    let mut registry = Shaders::default();
    registry.load::<Standard>(&temp)?;
    r.preload(&gpu, &registry)?;
    let count = r.pipeline_count();
    r.finish_loading();
    let mut other = Scene::new();
    let mesh = triangle(&Material::new(Standard::default()))?;
    other.add(mesh.clone());
    r.reload(&gpu, &other, &view)?;
    let far = planets.add(mesh);
    planets[far].transform.origin.x = 20.;
    r.draw(&gpu, &mut graph, &planets, &view)?.0.wait(&gpu)?;
    let pixels = r.read_back(&gpu)?;
    let l = (32 * 64 + 16) * 4;
    let g = (32 * 64 + 48) * 4;
    assert_eq!(&pixels[l..l + 3], &[255, 0, 255]);
    assert_eq!(&pixels[g..g + 3], &[0, 255, 255]);
    let tile = Texture::new(Pixels {
        size: [1, 1, 1],
        kind: TextureKind::D2,
        format: Format::R32Float,
        bytes: 0f32.to_le_bytes().to_vec(),
    })?;
    red.edit(|p: &mut Probe| {
        p.biome = 3;
        p.tile = tile;
    })?;
    r.draw(&gpu, &mut graph, &planets, &view)?.0.wait(&gpu)?;
    assert_eq!(&r.read_back(&gpu)?[l..l + 3], &[0, 0, 0]);
    assert_eq!(count, r.pipeline_count());
    let file = temp.join("probe.wgsl");
    let unsupported = std::fs::read_to_string(&file)?.replace("depth=write", "depth=prepass");
    std::fs::write(file, unsupported)?;
    assert!(r.reload(&gpu, &other, &view).unwrap_err().cause.contains("depth=prepass"));
    r.draw(&gpu, &mut graph, &planets, &view)?.0.wait(&gpu)?;
    std::fs::remove_dir_all(temp)?;
    Ok(())
}

#[test]
fn a_transparent_scene_loaded_after_the_registry_follows_the_sample_count() -> Result<()> {
    let gpu = std::sync::Arc::new(Gpu::headless()?);
    let mut registry = Shaders::default();
    registry.load::<Standard>("")?;
    let mut scene = Scene::new();
    scene.add(triangle(&Material::new(Standard::default()))?);
    let quality = |samples| Quality { size: [64, 64], shadow_size: 64, samples, ..Default::default() };
    // The pipelines of a lens are others for one sample than for several.
    for (from, to, focus) in [(1, 4, None), (1, 4, Some(Focus::default())), (4, 1, Some(Focus::default()))] {
        let mut graph = Graph::new(&gpu, 0)?;
        let mut r = renderer(&gpu)?;
        r.set_quality(quality(from));
        let mut view = View::default();
        view.environment.background = Color::hex(0);
        view.environment.focus = focus;
        let scenes = focus.iter().map(|_| (&scene, &view)).collect();
        r.preload_with(&gpu, &[Preload { shaders: &registry, quality: quality(from), scenes }])?;
        r.load(&gpu, &scene, &view)?;
        r.remember_world();
        r.finish_loading();
        let start = std::time::Instant::now();
        while r.request_samples(&gpu, to)? != to {
            assert!(start.elapsed().as_secs() < 600, "{to} samples are not ready");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        r.set_quality(quality(to));
        let made = gpu.pipelines_made();
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(gpu.pipelines_made(), made);
    }
    Ok(())
}

#[test]
fn a_preload_in_play_compiles_nothing() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut registry = Shaders::default();
    registry.load::<Standard>("")?;
    let quality = |samples| Quality { size: [64, 64], shadow_size: 64, samples, ..Default::default() };
    r.set_quality(quality(1));
    r.preload(&gpu, &registry)?;
    r.finish_loading();
    let made = gpu.pipelines_made();
    r.preload(&gpu, &registry)?;
    r.set_quality(quality(4));
    assert!(r.preload(&gpu, &registry).unwrap_err().cause.contains("Unloaded sample count"));
    assert_eq!(gpu.pipelines_made(), made);
    Ok(())
}

#[test]
fn a_scene_with_an_assembly_is_preloaded_for_a_clear_background() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut registry = Shaders::default();
    registry.load::<Standard>("")?;
    let mut scene = Scene::new();
    let part = Part { mesh: triangle(&Material::new(Standard::default()))?, instance: Instance::default() };
    scene.add(Assembly::new(vec![part])?);
    let mut view = View::default();
    view.environment.background = Color::new(0., 0., 0., 0.);
    let quality = Quality { size: [64, 64], shadow_size: 64, ..Default::default() };
    let mut r = renderer(&gpu)?;
    r.set_quality(quality);
    r.preload(&gpu, &registry)?;
    r.preload_with(&gpu, &[Preload { shaders: &registry, quality, scenes: vec![(&scene, &view)] }])?;
    r.finish_loading();
    let made = gpu.pipelines_made();
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(gpu.pipelines_made(), made);
    let mut r = renderer(&gpu)?;
    r.preload(&gpu, &registry)?;
    r.finish_loading();
    let fault = r.draw(&gpu, &mut graph, &scene, &view).map(|_| ()).unwrap_err();
    assert!(fault.fix.contains("preload_with"), "{fault}");
    Ok(())
}

#[test]
fn a_hidden_engine_is_ready_before_boarding() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut scene = Scene::new();
    let view = View::default();
    let part = Part { mesh: triangle(&Material::new(Standard::default()))?, instance: Instance::default() };
    let root = scene.add(Node::default());
    let hull = scene.child(root, Assembly::new(vec![part.clone(); 16_384])?)?;
    let engine = scene.child(root, Assembly::new(vec![part.clone(); 16])?)?;
    scene[engine].visible = false;
    let Content::Assembly(a) = &mut scene[hull].content else { unreachable!() };
    for _ in 0..Assembly::MAX - 1 {
        a.set(0, Some(part.clone()))?;
    }
    r.load(&gpu, &scene, &view)?;
    assert_eq!(r.assembly_uploads(), 16_400);
    scene[engine].visible = true;
    let Content::Assembly(a) = &mut scene[hull].content else { unreachable!() };
    a.set(0, None)?;
    a.set(1, None)?;
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.assembly_uploads(), 16_402);
    // The distant view takes away a large group, then restores some of
    // its parts in reverse order. Repeated edits write the final slot once.
    let Content::Assembly(a) = &mut scene[hull].content else { unreachable!() };
    for i in 2..16_384 {
        a.set(i, None)?;
    }
    let mut changed = part;
    changed.mesh = triangle(&Material::new(Standard::default()))?;
    for i in (0..3_000).rev() {
        a.set(i, Some(changed.clone()))?;
    }
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.assembly_uploads(), 16_402 + 16_384);
    assert_eq!(r.assembly_triangles(&gpu)?[0], 3016);
    Ok(())
}

#[test]
fn unrelated_edits_leave_the_ship_resident() -> Result<()> {
    const N: usize = 124_005;
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let view = View::default();
    let mut scene = Scene::new();
    let mat = Material::new(Standard::default());
    let mesh = triangle(&mat)?;
    let mut part = Part { mesh: mesh.clone(), instance: Instance::default() };
    part.instance.transform.origin.x = 800.;
    let mut parts = vec![part; N];
    parts[17].instance.transform.origin.x = 0.;
    let ship = scene.add(Assembly::new(parts)?);
    let multi = scene.add(MultiMesh::new(mesh.clone(), vec![Instance::default(); 64]));
    let mut two = mat.clone();
    two.next_pass = Some(std::sync::Arc::new(Material::new(Standard::default())));
    let mover = scene.add(triangle(&two)?);
    let light = scene.add(Light {
        spot: Some(Spot { shadow: true, angle: 42., attenuation: 1. }),
        range: 15.,
        ..Default::default()
    });
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    if let Content::MultiMesh(m) = &mut scene[multi].content {
        m.instances[5].transform.origin.x = 12.;
    }
    scene[mover].transform.origin.y = 0.1;
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.rebuilds(), 1);
    assert_eq!(r.assembly_triangles(&gpu)?[0], 1);
    scene[light].visible = false;
    let extra = scene.add(mesh.clone());
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.assembly_uploads(), N as u64);
    scene.remove(extra);
    scene[light].visible = true;
    let small_part = Part { mesh: triangle(&mat)?, instance: Instance::default() };
    let wreck = scene.add(Assembly::new(vec![small_part.clone(); 3])?);
    let mut check = |scene: &Scene, edits: u64, visible: u64| -> Result<()> {
        r.draw(&gpu, &mut graph, scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.assembly_uploads(), N as u64 + edits);
        assert_eq!(r.assembly_triangles(&gpu)?[0], visible);
        Ok(())
    };
    check(&scene, 3, 4)?;
    scene[wreck].visible = false;
    check(&scene, 3, 1)?;
    scene[wreck].visible = true;
    check(&scene, 3, 4)?;
    let another = scene.add(Assembly::new(vec![small_part.clone()])?);
    check(&scene, 4, 5)?;
    scene.remove(another);
    check(&scene, 4, 4)?;
    scene[wreck].lod_bias = 2.;
    scene[wreck].extra_cull_margin = 1.;
    check(&scene, 4, 4)?;
    let Content::Assembly(a) = &mut scene[wreck].content else { unreachable!() };
    a.set(3, Some(small_part.clone()))?;
    check(&scene, 5, 5)?;
    let Content::Assembly(a) = &mut scene[wreck].content else { unreachable!() };
    a.set(4, Some(small_part))?;
    check(&scene, 10, 6)?;
    // Each time the renderer takes what is left as a new assembly.
    for (slot, edits, visible) in [(0, 15, 5), (3, 20, 4)] {
        let Content::Assembly(a) = &mut scene[wreck].content else { unreachable!() };
        let mut gone = [false; 5];
        gone[slot] = true;
        a.vacate(&gone);
        check(&scene, edits, visible)?;
    }
    scene.remove(wreck);
    check(&scene, 20, 1)?;
    // The flight deck changes hundreds of lights together. Neither their
    // draw list nor the stable part slots should have to be made again.
    let before = r.rebuilds();
    let Content::Assembly(a) = &mut scene[ship].content else { unreachable!() };
    for slot in (0..512).rev() {
        let mut part = a.slots()[slot].clone().unwrap();
        part.instance.custom[0] = 0.5;
        a.set(slot, Some(part))?;
    }
    let mut edits = 20 + 512;
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    assert_eq!(r.rebuilds(), before);
    assert_eq!(r.assembly_uploads(), N as u64 + edits);
    assert_eq!(r.assembly_triangles(&gpu)?[0], 1);
    for (slot, mesh, count) in [(17, None, 0), (35, Some(triangle(&mat)?), 1), (17, Some(mesh), 2)] {
        let Content::Assembly(a) = &mut scene[ship].content else { unreachable!() };
        a.set(slot, mesh.map(|mesh| Part { mesh, instance: Instance::default() }))?;
        edits += 1;
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.assembly_triangles(&gpu)?[0], count);
        assert_eq!(r.assembly_uploads(), N as u64 + edits);
        assert_eq!(r.view_allocations(), 1);
    }
    Ok(())
}

#[test]
fn first_frame_keeps_preloaded_tiles_across_scenes() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let view = View::default();
    let m = Material::new(Standard::default());
    let mut tile = triangle(&m)?.surfaces()[0].clone();
    tile.positions = tile.positions.repeat(500);
    let mut a = Scene::new();
    a.add(Mesh::single(tile)?);
    let mut part = Part { mesh: triangle(&m)?, instance: Instance::default() };
    part.instance.transform.origin.x = 800.;
    a.add(Assembly::new(vec![part; 5000])?);
    let mut b = Scene::new();
    b.add(triangle(&m)?);
    r.load(&gpu, &a, &view)?;
    let bytes = r.mesh_bytes();
    r.load(&gpu, &b, &view)?;
    assert!(r.mesh_bytes() > bytes);
    r.finish_loading();
    for _ in 0..200 {
        r.draw(&gpu, &mut graph, &b, &view)?.0.wait(&gpu)?;
    }
    for (scene, n) in [(&a, 500), (&b, 1), (&a, 500)] {
        let (frame, stats) = r.draw(&gpu, &mut graph, scene, &view)?;
        frame.wait(&gpu)?;
        assert_eq!(stats.visible, n);
        assert_eq!(r.rebuilds(), 2);
        assert_eq!(r.assembly_uploads(), 5000);
    }
    r.reload(&gpu, &b, &view)?;
    let (frame, stats) = r.draw(&gpu, &mut graph, &a, &view)?;
    frame.wait(&gpu)?;
    assert_eq!(stats.visible, 500);
    assert_eq!(r.assembly_uploads(), 5000);
    drop(a);
    r.draw(&gpu, &mut graph, &b, &view)?.0.wait(&gpu)?;
    assert!(r.mesh_bytes() < bytes);
    Ok(())
}

#[test]
fn transparent_view_keeps_eight_bits_of_alpha() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let scene = Scene::new();
    let mut view = View::to(&Texture::target(40, 32)?)?;
    view.environment.background = Color::from([0., 0., 0., 0.]);
    r.load(&gpu, &scene, &view)?;
    let lens = Material::new(library::Grade::default());
    view.environment.lens = Some(lens.clone());
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    for (alpha, post) in [(0, None), (121, None), (191, Some(lens))] {
        view.environment.lens = post;
        view.environment.background = Color::from([0., 0., 0., f32::from(alpha) / 255.]);
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.read_back(&gpu)?[3], alpha);
    }
    Ok(())
}

#[test]
fn shadow_culling_and_directional_masks_change_the_image() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let mut view = View::default();
    let mat = Material::new(Standard::default());
    let face = triangle(&mat)?;
    let mut reverse = face.surfaces()[0].clone();
    reverse.positions.reverse();
    let receiver = scene.add(face);
    scene[receiver].layers = 1;
    let back = scene.add(Mesh::single(reverse)?);
    scene[back].transform.origin.z = 1.;
    view.environment.ambient_energy = 0.;
    view.environment.sun = Some(Directional::default());
    view.environment.shadows = Some(Shadows { distance: 6., split: 0.5, normal_bias: 0., ..Default::default() });
    let mut center = |scene: &Scene, view: &View| -> Result<u8> {
        r.draw(&gpu, &mut graph, scene, view)?.0.wait(&gpu)?;
        Ok(r.read_back(&gpu)?[(32 * 64 + 32) * 4])
    };
    scene[back].shadow = Shadow::On;
    let lit = center(&scene, &view)?;
    scene[back].shadow = Shadow::DoubleSided;
    let dark = center(&scene, &view)?;
    assert!(dark + 40 < lit, "{dark} {lit}");
    // One map for the whole distance holds the same shadow.
    let mut one = view.clone();
    one.environment.shadows.as_mut().unwrap().split = 1.;
    for (shadow, expected) in [(Shadow::DoubleSided, dark), (Shadow::On, lit)] {
        scene[back].shadow = shadow;
        for y in [-0.5, -0.2, 0.] {
            one.camera.origin[1] = y;
            let found = center(&scene, &one)?;
            assert!(found.abs_diff(expected) < 4, "{found} instead of {expected} at {y}");
        }
    }
    scene[back].visible = false;
    view.environment.sun.as_mut().unwrap().layers = 2;
    assert!(center(&scene, &view)? < 20);
    view.environment.fill = Some(Directional::default());
    assert!(center(&scene, &view)? > 100);
    view.environment.fill.as_mut().unwrap().layers = 2;
    assert!(center(&scene, &view)? < 20);
    Ok(())
}

#[test]
fn only_first_opaque_surfaces_cast_and_range_has_hysteresis() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let mut view = View::default();
    view.environment.sun = Some(Directional::default());
    view.environment.shadows = Some(Shadows::default());
    let mut solid = Material::new(Standard::default());
    solid.next_pass = Some(std::sync::Arc::new(Material::new(Standard::default())));
    let glass = Material::new(library::Glass::default());
    let node =
        scene.add(Mesh::new(vec![triangle(&solid)?.surfaces()[0].clone(), triangle(&glass)?.surfaces()[0].clone()])?);
    scene[node].range = Some(Visibility { begin: 1., begin_margin: 0.25, end: 4., end_margin: 0.5 });
    for (z, visible) in [
        (0., true),
        (2.25, true),
        (2.6, false),
        (2., false),
        (1., true),
        (-1.1, true),
        (-1.4, false),
        (-0.9, false),
        (0., true),
    ] {
        view.camera.origin[2] = z;
        let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
        frame.wait(&gpu)?;
        assert_eq!(stats.visible, if visible { 3 } else { 0 }, "z {z}");
        assert_eq!(stats.shadow, if visible { 2 } else { 0 }, "z {z}");
    }
    Ok(())
}

#[test]
fn active_multimesh_transforms_set_bounds_after_edits() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let view = View::default();
    let mut scene = Scene::new();
    let mut shifted = Instance::default();
    shifted.transform.origin.x = -500.;
    let mesh = triangle(&Material::new(Standard::default()))?;
    let mut multi = MultiMesh::new(mesh, vec![shifted; 2]);
    multi.visible = Some(1);
    let id = scene.add(multi);
    scene[id].transform.origin.x = 500.;
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    for (x, visible) in [(-500., 1), (0., 0), (-500., 1)] {
        let Content::MultiMesh(m) = &mut scene[id].content else { unreachable!() };
        m.instances[0].transform.origin.x = x;
        let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
        frame.wait(&gpu)?;
        assert_eq!(stats.visible, visible);
        assert_eq!(r.rebuilds(), 1);
        assert_eq!(r.read_back(&gpu)?[(32 * 64 + 32) * 4] > 0, visible == 1);
    }
    Ok(())
}

/// A cache can hold meshes whose nodes went away before the workers had finished them.
#[test]
fn meshes_nobody_shows_leave_room_on_the_workers() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let view = View::default();
    let paint = Material::new(Standard::default());
    let mut scene = Scene::new();
    let mover = scene.add(triangle(&paint)?);
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let sleeper = |scene: &mut Scene, mesh: &Mesh| {
        let node = scene.add(mesh.clone());
        scene[node].range = Some(Visibility::NEVER);
        node
    };
    let cache: Vec<Mesh> = (0..40).map(|_| triangle(&paint)).collect::<Result<_>>()?;
    let nodes: Vec<_> = cache.iter().map(|mesh| sleeper(&mut scene, mesh)).collect();
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    for node in nodes {
        scene.remove(node);
    }
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    let before = r.mesh_bytes();
    sleeper(&mut scene, &triangle(&paint)?);
    for i in 0..2000 {
        scene[mover].transform.origin.y = 0.001 * i as f32;
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        if r.mesh_bytes() > before {
            return Ok(());
        }
    }
    panic!("Forgotten meshes keep every place of the workers")
}

#[test]
fn draws_are_listed_again_only_for_what_is_drawn() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut view = View::default();
    view.environment.background = Color::BLACK;
    let color = |emission| {
        Material::new(Standard { albedo: Color::BLACK, emission, emission_energy: 1., ..Default::default() })
    };
    let at = |x: f32| {
        let mut copy = Instance::default();
        copy.transform.origin = Vec3::new(x, 0., -4.);
        copy
    };
    let green = triangle(&color(Color::from([0., 1., 0., 1.])))?;
    let mut scene = Scene::new();
    let copies = scene.add(MultiMesh::new(green.clone(), vec![at(-3.), at(50.)]));
    let mover = scene.add(green);
    scene[mover].transform.origin = Vec3::new(3., 0., -4.);
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut draw = |scene: &Scene| -> Result<(Vec<u8>, u64, u64)> {
        r.draw(&gpu, &mut graph, scene, &view)?.0.wait(&gpu)?;
        Ok((r.read_back(&gpu)?, r.rebuilds(), r.mesh_bytes()))
    };
    let red = |data: &[u8]| data.chunks(4).filter(|p| p[0] > 100).count();
    let (_, _, before) = draw(&scene)?;

    // A tile gets ready in its sleep while other things move.
    let tile = scene.add(triangle(&color(Color::from([1., 0., 0., 1.])))?);
    scene[tile].range = Some(Visibility::NEVER);
    let mut ready = before;
    for i in 0..2000 {
        scene[mover].transform.origin.y = 0.001 * i as f32;
        let (data, rebuilds, bytes) = draw(&scene)?;
        assert_eq!((rebuilds, red(&data)), (1, 0));
        ready = bytes;
        if ready > before {
            break;
        }
    }
    assert!(ready > before, "The mesh of a sleeping node is never made ready");

    // It is there in the very frame that shows it. Its neighbour changes in the same frame.
    scene[tile].range = None;
    let Content::MultiMesh(m) = &mut scene[copies].content else { unreachable!() };
    m.instances[1] = at(0.);
    let (data, rebuilds, bytes) = draw(&scene)?;
    assert_eq!((rebuilds, bytes), (2, ready));
    assert!(red(&data) > 50);
    let mut other = renderer(&gpu)?;
    other.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view)?.0.wait(&gpu)?;
    assert!(data == other.read_back(&gpu)?, "Copies that were kept differ from new ones");

    // A listed node falls asleep and wakes up without a new list.
    scene[tile].range = Some(Visibility::NEVER);
    let (data, rebuilds, _) = draw(&scene)?;
    assert_eq!((rebuilds, red(&data)), (2, 0));
    scene[tile].range = None;
    let (data, rebuilds, _) = draw(&scene)?;
    assert_eq!(rebuilds, 2);
    assert!(red(&data) > 50);

    // The next list leaves it out, and its mesh stays until the node goes.
    scene[tile].range = Some(Visibility::NEVER);
    scene.remove(mover);
    assert_eq!(draw(&scene)?.1, 3);
    assert_eq!(draw(&scene)?.2, ready);
    scene.remove(tile);
    draw(&scene)?;
    let (_, rebuilds, bytes) = draw(&scene)?;
    assert_eq!((rebuilds, bytes), (3, before));
    Ok(())
}

#[test]
fn device_loss_during_uniform_upload() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let scene = Scene::new();
    let view = View::default();
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    // The next frame reuses the pass. Its first checked write is the camera.
    gpu.device.destroy();
    let error = r.draw(&gpu, &mut graph, &scene, &view).err().expect("draw on lost device");
    assert_eq!(error.cause, agentengine_gpu::DEVICE_LOST);
    Ok(())
}

#[test]
fn device_loss_during_view_warmup() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    scene.add(triangle(&Material::new(Standard::default()))?);
    gpu.device.destroy();
    let mut job = r.warm_view(&gpu, &scene, &View::default());
    let start = std::time::Instant::now();
    loop {
        match r.view_ready(&gpu, &mut job) {
            Ok(false) if start.elapsed().as_secs() < 10 => std::thread::yield_now(),
            Err(error) => {
                assert_eq!(error.cause, agentengine_gpu::DEVICE_LOST);
                return Ok(());
            }
            other => panic!("expected warm-up failure, got {other:?}"),
        }
    }
}

#[test]
fn device_loss_during_tile_upload() -> Result<()> {
    lost_tile(false)
}

#[test]
fn device_loss_during_streamed_tile_upload() -> Result<()> {
    lost_tile(true)
}

fn lost_tile(stream: bool) -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let view = View::default();
    let material = Material::new(Standard::default());
    let id = scene.add(triangle(&material)?);
    r.load(&gpu, &scene, &view)?;
    let mut tile = triangle(&material)?.surfaces()[0].clone();
    if stream {
        r.finish_loading();
        tile.positions = tile.positions.repeat(8000);
    }
    scene[id].content = Content::Mesh(Mesh::single(tile)?);
    gpu.device.destroy();
    let start = std::time::Instant::now();
    loop {
        match r.load(&gpu, &scene, &view) {
            Err(error) => {
                assert_eq!(error.cause, agentengine_gpu::DEVICE_LOST);
                return Ok(());
            }
            Ok(()) => {
                assert!(stream && start.elapsed().as_secs() < 10, "missing tile upload failure");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}

/// A page shows one still picture of the world. The live view is there again when it closes.
#[test]
fn a_still_picture_leaves_the_live_view_alone() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let paint = Material::new(Standard { emission: Color::RED, emission_energy: 1., ..Default::default() });
    let mut part = Part { mesh: triangle(&paint)?, instance: Instance::default() };
    let ship = scene.add(Assembly::new(vec![part.clone(); 4])?);
    let view = View::default();
    let live = Quality { size: [48, 48], samples: 4, shadow_size: 64, ..Default::default() };
    let still = Quality { size: [32, 32], exact: true, ..live };
    r.set_quality(live);
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut draw = |scene: &Scene, quality: Quality| -> Result<_> {
        r.set_quality(quality);
        r.draw(&gpu, &mut graph, scene, &view)?.0.wait(&gpu)?;
        let mut fresh = renderer(&gpu)?;
        fresh.set_quality(quality);
        fresh.draw(&gpu, &mut graph, scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.read_back(&gpu)?, fresh.read_back(&gpu)?);
        let last = r.previous_window(scene).map(|v| v.texture().width());
        Ok((r.view_allocations(), r.assembly_uploads(), last))
    };
    assert_eq!(draw(&scene, live)?, (1, 4, Some(48)));
    // The still picture takes the ship from the live view.
    assert_eq!(draw(&scene, still)?, (2, 4, Some(48)));
    for i in 0..4 {
        // Each view catches up with what the other one has seen.
        part.instance.transform.origin.x += 0.2;
        paint.edit(|p: &mut Standard| p.emission.g += 0.2)?;
        let Content::Assembly(a) = &mut scene[ship].content else { unreachable!() };
        a.set(i, (i != 2).then(|| part.clone()))?;
        for quality in if i % 2 == 0 { [live, still] } else { [still, live] } {
            let (allocations, _, last) = draw(&scene, quality)?;
            assert_eq!((allocations, last), (2, Some(48)));
        }
    }
    // The still one goes after a second of play.
    for _ in 0..61 {
        assert_eq!(draw(&scene, live)?.0, 2);
    }
    assert_eq!(draw(&scene, still)?.0, 3);
    Ok(())
}

/// A mesh still on its way to the card leaves no hole in the picture behind a page.
#[test]
fn a_still_picture_keeps_the_last_mesh() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m = Material::new(Standard::default());
    let id = scene.add(triangle(&m)?);
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    let mut tile = triangle(&m)?.surfaces()[0].clone();
    tile.positions = tile.positions.repeat(8000);
    scene[id].content = Content::Mesh(Mesh::single(tile)?);
    r.set_quality(Quality { size: [32, 32], shadow_size: 64, exact: true, ..Default::default() });
    let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
    frame.wait(&gpu)?;
    assert_eq!((stats.visible, r.view_allocations()), (1, 2));
    Ok(())
}

/// Something that came after the live view was drawn last has its last mesh in the still view.
/// The views of a scene that is gone keep nothing on the card.
#[test]
fn a_still_picture_keeps_what_only_it_has_drawn() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let mut r = renderer(&gpu)?;
    let mut scene = Scene::new();
    let m = Material::new(Standard::default());
    let old = scene.add(triangle(&m)?);
    let view = View::default();
    r.load(&gpu, &scene, &view)?;
    r.finish_loading();
    r.set_quality(Quality { size: [32, 32], shadow_size: 64, exact: true, ..Default::default() });
    r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
    let triangles = |count| -> Result<Content> {
        let mut tile = triangle(&m)?.surfaces()[0].clone();
        tile.positions = tile.positions.repeat(count);
        Ok(Content::Mesh(Mesh::single(tile)?))
    };
    let new = scene.add(triangle(&m)?);
    scene[old].content = triangles(2)?;
    let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
    frame.wait(&gpu)?;
    assert_eq!(stats.visible, 3);
    for id in [old, new] {
        scene[id].content = triangles(8000)?;
    }
    let (frame, stats) = r.draw(&gpu, &mut graph, &scene, &view)?;
    frame.wait(&gpu)?;
    assert_eq!(stats.visible, 3);
    r.forget();
    assert!(r.mesh_bytes() > 0);
    drop(scene);
    r.forget();
    assert_eq!(r.mesh_bytes(), 0);
    Ok(())
}

fn pixels(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Vec<u8>> {
    let size = texture.size();
    let pitch = (4 * size.width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(pitch * size.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None };
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
        size,
    );
    let data = gpu.map_read(&buffer, gpu.submit(encoder)?)?;
    Ok(data.chunks_exact(pitch as usize).flat_map(|row| &row[..4 * size.width as usize]).copied().collect())
}
/// Both views of the window can wait for one submission. Neither gets the paint or the parts of
/// the other one.
#[test]
fn two_views_of_the_window_in_one_submission() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    let view = View::default();
    let live = Quality { size: [48, 48], samples: 4, shadow_size: 64, ..Default::default() };
    let still = Quality { exact: true, ..live };
    for order in [[live, still], [still, live]] {
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        let paint = Material::new(Standard { emission: Color::RED, emission_energy: 1., ..Default::default() });
        let mut part = Part { mesh: triangle(&paint)?, instance: Instance::default() };
        let ship = scene.add(Assembly::new(vec![part.clone()])?);
        r.set_quality(live);
        r.load(&gpu, &scene, &view)?;
        r.finish_loading();
        for quality in [still, live] {
            r.set_quality(quality);
            r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        }
        let mut alone = vec![];
        let mut together = vec![];
        graph.begin(&gpu);
        for quality in order {
            let mut fresh = renderer(&gpu)?;
            fresh.set_quality(quality);
            fresh.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view)?.0.wait(&gpu)?;
            alone.push(fresh.read_back(&gpu)?);
            r.set_quality(quality);
            r.record(&gpu, &mut graph, &scene, &view)?;
            together.push(r.output()?);
            part.instance.transform.origin.x += 0.5;
            paint.edit(|p: &mut Standard| p.emission = Color::GREEN)?;
            let Content::Assembly(a) = &mut scene[ship].content else { unreachable!() };
            a.set(0, Some(part.clone()))?;
        }
        graph.submit(&gpu)?.wait(&gpu)?;
        for (alone, together) in alone.iter().zip(together) {
            let same = alone
                .chunks_exact(4)
                .zip(pixels(&gpu, together.texture())?.chunks_exact(4))
                .all(|(a, b)| a[..3] == b[..3]);
            assert!(same);
        }
        assert_ne!(alone[0], alone[1]);
        // However often that happens, no more views are made.
        let made = r.view_allocations();
        for _ in 0..5 {
            for quality in order {
                r.set_quality(quality);
                r.record(&gpu, &mut graph, &scene, &view)?;
            }
            graph.submit(&gpu)?.wait(&gpu)?;
        }
        assert_eq!((made, r.view_allocations()), (3, 3));
    }
    Ok(())
}
