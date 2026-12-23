use super::*;
use agentengine_gpu::Target;
use std::path::Path;

fn renderer(gpu: &Gpu) -> Result<Renderer> {
    build(gpu, HDR, Path::new("unused"))
}
fn build(gpu: &Gpu, color: TextureFormat, dir: &Path) -> Result<Renderer> {
    let (set, materials) = quads();
    Renderer::new(gpu, Formats { color, samples: 1, ..Default::default() }, &set, &materials, dir)
}
fn quads() -> (MeshSet, Materials) {
    let vertices = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]| Vertex {
        position: [x, y, 0.],
        normal: [0., 0., 1.],
        uv: [0.5; 2],
    });
    let set = MeshSet {
        vertices: vertices.to_vec(),
        indices: [0, 1, 2, 0, 2, 3].repeat(3),
        meshes: (0..3)
            .map(|i| Mesh { levels: vec![Level { indices: i * 6..i * 6 + 6, min_pixels: 0. }], blended: i == 2 })
            .collect(),
    };
    let mut params = [[0., 0., 0., 1.]; 8];
    params[1][2] = 0.25;
    params[2][3] = 0.5;
    (set, Materials { parameters: params, plates: [[255; 256]; 8] })
}
fn quad(center: [f32; 3], half: f32, mesh: u32) -> Part {
    Part {
        center,
        mesh,
        rotation: [0., 0., 0., 1.],
        scale: [half; 3],
        material: mesh,
        paint: 64 << (mesh * 8),
        damage: 0.,
        radius: 1.415 * half,
        enclosed: 0,
    }
}
fn camera() -> View {
    View::relative([0.; 3], Basis::IDENTITY, [0.; 3], Basis::IDENTITY, Vec3::new(0.6, 0., 0.8))
}
fn atlas(gpu: &Gpu) -> TextureView {
    texture(
        &gpu.device,
        "test atlas",
        Extent3d { width: 128, height: 128, depth_or_array_layers: 1 },
        TextureFormat::Depth16Unorm,
        1,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
    )
    .create_view(&Default::default())
}
fn solid<'a>(g: &'a mut Graph, t: &Target) -> RenderPass<'a> {
    g.render("solid", &[Some(t.color_attachment(Color::BLACK))], Some(t.depth_attachment(0.)))
}
fn pixel(data: &[u8], x: usize) -> [u8; 3] {
    let i = (32 * 65 + x) * 4;
    [data[i], data[i + 1], data[i + 2]]
}
fn expect(rgb: [u8; 3], expected: [u8; 3]) {
    // One sRGB code for attachment precision and backend UNORM rounding.
    assert!(rgb.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "{rgb:?} expected {expected:?}");
}

#[test]
fn relative_before_rounding() {
    let rotation = Basis::from_columns(Vec3::BACK, Vec3::UP, Vec3::LEFT);
    let v = View::relative([1e13 + 0.5; 3], rotation, [1e13; 3], Basis::IDENTITY, Vec3::RIGHT);
    assert_eq!(v.origin, [0.5, 0.5, -0.5]);
    assert_eq!(v.sun, [0., 0., -1.]);
}
#[test]
fn lit_edges_and_shadow() -> Result<()> {
    let gpu = Gpu::headless()?;
    let dir = std::env::temp_dir().join(format!("agentengine-ship-test-{}", std::process::id()));
    let mut r = build(&gpu, HDR, &dir)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let t = Target::new(&gpu, 65, 65, 1)?;
    let map = atlas(&gpu);
    // Blue quad just across the left plane. The second red quad is
    // completely outside. Green casts a shadow down the (3,0,4) ray.
    let mut blue = quad([-4.1, 0., -4.], 0.55, 0);
    blue.paint = 64 << 16;
    let parts = [quad([0., 0., -4.], 1.6, 0), quad([1.5, 0., -2.], 0.32, 1), blue, quad([-6., 0., -4.], 0.5, 0)];
    let mut ship = Instances::new(&gpu, &r, &parts)?;
    let mut light = camera();
    light.right = [0.8, 0., -0.6];
    light.forward = [-0.6, 0., -0.8];
    light.origin = [-4.8, 0., -6.4];
    light.sx = 0.125;
    light.sy = 0.125;
    light.split = 20.;
    light.far = 16.;
    light.near = 0.;
    light.bias = 0.01;
    for reload in [false, true] {
        if reload {
            std::fs::create_dir_all(&dir)?;
            for (file, src) in [
                ("visibility.wgsl", include_str!("../../shaders/visibility.wgsl")),
                ("surface.wgsl", include_str!("../../shaders/surface.wgsl")),
                ("frame.wgsl", include_str!("../../shaders/frame.wgsl")),
                ("cull.wgsl", include_str!("../../shaders/cull.wgsl")),
            ] {
                std::fs::write(dir.join(file), src)?;
            }
            // Change only red ambient light. Reuse the ship's original bind groups.
            std::fs::write(
                dir.join("draw.wgsl"),
                include_str!("../../shaders/draw.wgsl").replace("0.17,0.23", "0.0,0.23"),
            )?;
            r.reload(&gpu)?;
            std::fs::remove_dir_all(&dir)?;
        }
        let prepared = ship.prepare(&gpu, &r, &mut graph, &[camera(), light], &map)?;
        {
            let mut pass = graph.render(
                "shadow",
                &[],
                Some(RenderPassDepthStencilAttachment {
                    view: &map,
                    depth_ops: Some(Operations { load: LoadOp::Clear(0.), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
            );
            prepared.draw(&mut pass, 1, Set::Shadow)?;
        }
        prepared.draw(&mut solid(&mut graph, &t), 0, Set::Opaque)?;
        graph.submit(&gpu)?.wait(&gpu)?;
        let data = t.read_back(&gpu)?;
        // n·l = .8. Exponent zero gives .04 × 2/8 = .01 white specular,
        // times .8 and the direct channel, plus diffuse at 64/255.
        expect(pixel(&data, 32), if reload { [0; 3] } else { [59, 0, 0] }); // red in shadow, .17
        expect(pixel(&data, 24), if reload { [149, 26, 25] } else { [159, 26, 25] }); // lit red, .17 + .8 * 1.45
        expect(pixel(&data, 56), [28, 169, 25]); // green, .23 + .25 + .8 * 1.33
        expect(pixel(&data, 1), [28, 26, 155]); // blue, .32 + .8 * 1.18
        expect(pixel(&data, 12), [0; 3]);
        assert_eq!(ship.triangles(&gpu, 0)?, 6);
    }
    Ok(())
}
#[test]
fn shared_frame_and_updates() -> Result<()> {
    let gpu = Gpu::headless()?;
    let r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let map = atlas(&gpu);
    let left = quad([-2., 0., -4.], 0.5, 0);
    let right = quad([2., 0., -4.], 0.5, 1);
    let mut a = Instances::new(&gpu, &r, &[left])?;
    let mut b = Instances::new(&gpu, &r, &[right])?;
    let t = Target::new(&gpu, 65, 65, 1)?;
    let other = Target::new(&gpu, 65, 65, 1)?;
    let mut shifted = camera();
    shifted.origin[0] = 4.;
    {
        let one = a.prepare(&gpu, &r, &mut graph, &[camera(), shifted], &map)?;
        let two = b.prepare(&gpu, &r, &mut graph, &[camera()], &map)?;
        {
            let mut pass = solid(&mut graph, &t);
            one.draw(&mut pass, 0, Set::Opaque)?;
            two.draw(&mut pass, 0, Set::Opaque)?;
        }
        one.draw(&mut solid(&mut graph, &other), 1, Set::Opaque)?;
    }
    graph.submit(&gpu)?.wait(&gpu)?;
    let first = t.read_back(&gpu)?;
    let second = other.read_back(&gpu)?;
    expect(pixel(&first, 16), [159, 26, 25]);
    expect(pixel(&first, 48), [28, 169, 25]);
    expect(pixel(&second, 16), [0; 3]);
    expect(pixel(&second, 48), [159, 26, 25]);
    a.update(1, Some(right))?;
    a.update(0, None)?;
    a.update(2, Some(quad([0., 0., -2.], 0.5, 2)))?;
    let ready = a.prepare(&gpu, &r, &mut graph, &[camera()], &map)?;
    {
        let mut pass = solid(&mut graph, &t);
        ready.draw(&mut pass, 0, Set::Opaque)?;
        ready.draw(&mut pass, 0, Set::Blended)?;
    }
    graph.submit(&gpu)?.wait(&gpu)?;
    let changed = t.read_back(&gpu)?;
    expect(pixel(&changed, 16), [0; 3]);
    expect(pixel(&changed, 48), [28, 169, 25]);
    expect(pixel(&changed, 32), [0, 0, 99]); // linear 64/255 at half opacity
    Ok(())
}

#[test]
fn frustum_matches_full() -> Result<()> {
    let gpu = Gpu::headless()?;
    let r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let map = atlas(&gpu);
    let t = Target::new(&gpu, 65, 65, 1)?;
    let mut seed = 41u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for _ in 0..60 {
        let parts: Vec<_> = (0..300)
            .map(|i| {
                let mut p = quad([rnd() * 14. - 7., rnd() * 14. - 7., rnd() * 8. - 7.], 0.04 + rnd() * 0.35, i % 2);
                let q = agentengine_core::Quat::from_axis_angle(Vec3::UP, f64::from(rnd()));
                p.rotation = [q.x, q.y, q.z, q.w];
                p
            })
            .collect();
        let mut a = Instances::new(&gpu, &r, &parts)?;
        let mut render = |mode| -> Result<_> {
            let mut view = camera();
            view.mode = mode;
            let prepared = a.prepare(&gpu, &r, &mut graph, &[view], &map)?;
            prepared.draw(&mut solid(&mut graph, &t), 0, Set::Opaque)?;
            graph.submit(&gpu)?.wait(&gpu)?;
            t.read_back(&gpu)
        };
        assert!(render(0)? == render(1)?);
    }
    Ok(())
}

#[test]
fn gpu_compaction_and_shadow_visibility() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut set = MeshSet {
        vertices: vec![Vertex::zeroed(); 3],
        indices: [0, 1, 2].repeat(3),
        meshes: vec![Mesh {
            levels: vec![
                Level { indices: 0..9, min_pixels: 6. },
                Level { indices: 0..6, min_pixels: 3. },
                Level { indices: 0..3, min_pixels: 0. },
            ],
            blended: false,
        }],
    };
    let make = |set: &MeshSet| {
        Renderer::new(
            &gpu,
            Formats::default(),
            set,
            &Materials { parameters: [[1.; 4]; 8], plates: [[255; 256]; 8] },
            Path::new("unused"),
        )
    };
    let r = make(&set)?;
    set.meshes[0].levels[1].min_pixels = 7.;
    assert!(make(&set).is_err());
    let parts =
        [quad([0., 0., -10.], 1., 0), quad([0., 0., 10.], 1., 0), Part { enclosed: 1, ..quad([0., 0., -8.], 1., 0) }];
    let mut ship = Instances::new(&gpu, &r, &parts)?;
    let map = atlas(&gpu);
    let mut graph = Graph::new(&gpu, 1)?;
    for (mode, expected) in [[9, 9], [6, 9], [2, 3], [1, 2]].into_iter().enumerate() {
        let view = View { mode: mode as u32, focal: 16., ..camera() };
        let light = View { split: 20., focal: 2., ..view };
        let middle = View { split: 40., focal: 3., ..view };
        ship.prepare(&gpu, &r, &mut graph, &[view, light, middle], &map)?;
        graph.submit(&gpu)?.wait(&gpu)?;
        assert_eq!([ship.triangles(&gpu, 0)?, ship.triangles(&gpu, 1)?], expected);
        assert_eq!(ship.triangles(&gpu, 2)?, [9, 9, 6, 4][mode]);
    }
    Ok(())
}

#[test]
fn encoded_screen_in_two_graphs() -> Result<()> {
    let gpu = Gpu::headless()?;
    let format = TextureFormat::Rgb10a2Unorm;
    let r = build(&gpu, format, Path::new("unused"))?;
    let mut ship = Instances::new(&gpu, &r, &[quad([-2., 0., -4.], 0.5, 0)])?;
    let map = atlas(&gpu);
    let record = |ship: &mut Instances, offset| -> Result<_> {
        let mut graph = Graph::new(&gpu, 0)?;
        let mut view = camera();
        view.origin[0] = offset;
        let ready = ship.prepare(&gpu, &r, &mut graph, &[view], &map)?;
        let size = Extent3d { width: 65, height: 65, depth_or_array_layers: 1 };
        let screen =
            graph.transient(&gpu, size, format, 1, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC)?;
        let t = Target::new(&gpu, 65, 65, 1)?;
        {
            let color = RenderPassColorAttachment {
                view: &screen,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
            };
            let mut pass = graph.render("screen", &[Some(color)], Some(t.depth_attachment(0.)));
            ready.draw(&mut pass, 0, Set::Opaque)?;
        }
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut src = screen.texture().as_image_copy();
        src.origin = Origin3d { x: 16, y: 32, z: 0 };
        graph.encoder.copy_texture_to_buffer(
            src,
            TexelCopyBufferInfo { buffer: &read, layout: Default::default() },
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        Ok((graph, read))
    };
    let (mut first, left) = record(&mut ship, 0.)?;
    let (mut second, right) = record(&mut ship, 4.)?;
    let a = first.submit(&gpu)?;
    let b = second.submit(&gpu)?;
    let red = |buf: &Buffer, f: agentengine_gpu::Frame| -> Result<u32> {
        Ok(bytemuck::pod_read_unaligned::<u32>(&gpu.map_read(buf, f.index)?) & 1023)
    };
    assert!(red(&left, a)?.abs_diff(639) <= 4);
    assert_eq!(red(&right, b)?, 0);
    Ok(())
}

// Metal can run both entry points. The wide one must never be dispatched on WARP.
#[cfg(target_os = "macos")]
#[test]
fn both_tile_widths_keep_the_same_ordered_slots() -> Result<()> {
    let gpu = Gpu::headless()?;
    let (set, materials) = quads();
    let map = atlas(&gpu);
    // Cross several tile boundaries with holes, a partial tile and glass at tied depths.
    let parts: Vec<_> = (0..1031)
        .map(|i| {
            let x = if i % 7 == 0 { 100. } else { 0. };
            quad([x, 0., -4. - (i % 5) as f32], 0.25, i % 3)
        })
        .collect();
    let select = |entry| -> Result<Vec<Vec<u32>>> {
        let r = Renderer::with_cull(&gpu, Formats::default(), &set, &materials, Path::new("unused"), entry)?;
        let mut ship = Instances::new(&gpu, &r, &parts)?;
        let mut graph = Graph::new(&gpu, 0)?;
        ship.prepare(&gpu, &r, &mut graph, &[camera()], &map)?;
        let slot = &ship.slots[0];
        let offset = slot.indirect.size();
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("visible slots"),
            size: offset + slot.visible.size(),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        graph.encoder.copy_buffer_to_buffer(&slot.indirect, 0, &read, 0, offset);
        graph.encoder.copy_buffer_to_buffer(&slot.visible, 0, &read, offset, slot.visible.size());
        let data = gpu.map_read(&read, graph.submit(&gpu)?.index)?;
        let (commands, visible) = data.split_at(offset as usize);
        let ids: &[u32] = bytemuck::cast_slice(visible);
        Ok(bytemuck::cast_slice::<_, Draw>(commands)
            .iter()
            .map(|d| ids[d.start as usize..(d.start + d.count) as usize].to_vec())
            .collect())
    };
    let narrow = select("cull")?;
    let wide = select("cull_metal")?;
    let mut expected = vec![vec![]; 3];
    for (id, part) in parts.iter().enumerate() {
        if part.center[0] == 0. {
            expected[part.mesh as usize].push(id as u32);
        }
    }
    expected[2].sort_by_key(|id| std::cmp::Reverse(id % 5));
    assert_eq!(narrow, expected);
    assert_eq!(wide, expected);
    Ok(())
}

#[test]
fn growth_survives_an_abandoned_frame_and_a_second_camera() -> Result<()> {
    let gpu = Gpu::headless()?;
    let r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let map = atlas(&gpu);
    let parts = (0..300)
        .map(|i| quad([((i % 20) as f32 - 10.) * 0.35, ((i / 20) as f32 - 7.) * 0.35, -4.], 0.14, i % 2))
        .collect::<Vec<_>>();
    let mut ship = Instances::new(&gpu, &r, &parts[..1])?;
    for (i, &p) in parts.iter().enumerate() {
        ship.update(i, Some(p))?;
    }
    ship.prepare(&gpu, &r, &mut graph, &[camera()], &map)?;
    graph.begin(&gpu);
    for i in 10..300 {
        ship.update(i, None)?;
    }
    let views = [camera(), camera()];
    ship.prepare(&gpu, &r, &mut graph, &views, &map)?;
    graph.submit(&gpu)?.wait(&gpu)?;
    for (i, &p) in parts.iter().enumerate().skip(10) {
        ship.update(i, Some(p))?;
    }
    for _ in 0..1000 {
        ship.update(0, Some(parts[0]))?;
    }
    assert_eq!(ship.edits.len(), 291);
    let a = Target::new(&gpu, 65, 65, 1)?;
    let b = Target::new(&gpu, 65, 65, 1)?;
    let prepared = ship.prepare(&gpu, &r, &mut graph, &views, &map)?;
    prepared.draw(&mut solid(&mut graph, &a), 0, Set::Opaque)?;
    prepared.draw(&mut solid(&mut graph, &b), 1, Set::Opaque)?;
    graph.submit(&gpu)?.wait(&gpu)?;
    assert_eq!(ship.triangles(&gpu, 0)?, 600);
    let first = a.read_back(&gpu)?;
    assert!(first.chunks_exact(4).filter(|p| p[0] != 0 || p[1] != 0).count() > 800);
    assert_eq!(first, b.read_back(&gpu)?);
    Ok(())
}

#[test]
fn equal_depth_and_glass_have_a_stable_order() -> Result<()> {
    let gpu = Gpu::headless()?;
    let r = renderer(&gpu)?;
    let map = atlas(&gpu);
    let mut graph = Graph::new(&gpu, 0)?;
    let t = Target::new(&gpu, 65, 65, 1)?;
    let mut parts = vec![quad([-1., 0., -4.], 0.75, 0); 512];
    for (i, p) in parts.iter_mut().enumerate() {
        if i >= 256 {
            *p = quad([1., 0., if i % 2 == 0 { -4. } else { -5. }], 1., 2)
        }
        p.paint = if i % 2 == 0 { 255 } else { 255 << 16 };
    }
    let mut ship = Instances::new(&gpu, &r, &parts)?;
    let mut reference = None;
    for _ in 0..10 {
        let prepared = ship.prepare(&gpu, &r, &mut graph, &[camera()], &map)?;
        {
            let mut pass = solid(&mut graph, &t);
            prepared.draw(&mut pass, 0, Set::Opaque)?;
            prepared.draw(&mut pass, 0, Set::Blended)?;
        }
        graph.submit(&gpu)?.wait(&gpu)?;
        let data = t.read_back(&gpu)?;
        assert!(pixel(&data, 40)[0] > 250 && pixel(&data, 40)[2] < 5);
        assert_eq!(&data, reference.get_or_insert_with(|| data.clone()));
    }
    Ok(())
}

#[test]
fn shadow_receivers_choose_their_atlas_slice() -> Result<()> {
    let gpu = Gpu::headless()?;
    let r = renderer(&gpu)?;
    let mut graph = Graph::new(&gpu, 0)?;
    let map = atlas(&gpu);
    let t = Target::new(&gpu, 65, 65, 1)?;
    let mut ship = Instances::new(&gpu, &r, &[quad([0., 0., -4.], 1., 0)])?;
    // Clear the left half to zero and draw the right half with an occluder.
    // Use the same light projection for both halves.
    let mut light = camera();
    light.split = 3.;
    light.far = 10.;
    light.atlas = [0., 0., 0.5, 1.];
    let mut far = light;
    far.split = 9.;
    far.atlas[0] = 0.5;
    let mut blocker = Instances::new(&gpu, &r, &[quad([0., 0., -2.], 1., 0)])?;
    for (split, expected) in [(3., [59, 0, 0]), (5., [159, 26, 25])] {
        light.split = split;
        let ready = blocker.prepare(&gpu, &r, &mut graph, &[far], &map)?;
        {
            let mut pass = graph.render(
                "atlas",
                &[],
                Some(RenderPassDepthStencilAttachment {
                    view: &map,
                    depth_ops: Some(Operations { load: LoadOp::Clear(0.), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
            );
            pass.set_viewport(64., 0., 64., 128., 0., 1.);
            ready.draw(&mut pass, 0, Set::Shadow)?;
        }
        ship.prepare(&gpu, &r, &mut graph, &[camera(), light, far], &map)?.draw(
            &mut solid(&mut graph, &t),
            0,
            Set::Opaque,
        )?;
        graph.submit(&gpu)?.wait(&gpu)?;
        expect(pixel(&t.read_back(&gpu)?, 32), expected);
    }
    Ok(())
}
