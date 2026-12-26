//! Light that is thrown from wall to wall, and walls that it does not come through.
use agentengine_core::{Color, Result, Transform3D, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Standard, cuboid},
    *,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const SIZE: [u32; 2] = [192, 128];

fn at(x: f32, y: f32, z: f32) -> Transform3D {
    Transform3D { origin: Vec3::new(x, y, z), ..Transform3D::IDENTITY }
}
fn paint(color: Color) -> Material {
    Material::new(Standard { albedo: color, metallic_specular: 0., ..Default::default() })
}
fn white() -> Color {
    Color::rgb(0.9, 0.9, 0.9)
}
/// A box from one corner to the other.
fn block(low: [f32; 3], high: [f32; 3], color: Color) -> Result<Node> {
    let [low, high] = [low, high].map(Vec3::from);
    let place = Transform3D { origin: (low + high) * 0.5, ..Transform3D::IDENTITY };
    Ok(Node::from(cuboid(high - low)?).material(paint(color)).at(place))
}

struct Stage {
    gpu: Gpu,
    graph: Graph,
    renderer: Renderer,
}
impl Stage {
    fn new() -> Result<Self> {
        Self::with(1)
    }
    fn with(samples: u32) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size: SIZE, samples, shadow_size: 64, ..Default::default() };
        Ok(Self { graph: Graph::new(&gpu, 0)?, renderer: Renderer::new(&gpu, "no folder", quality)?, gpu })
    }
    fn draw(&mut self, scene: &Scene, view: &View) -> Result<Vec<[u8; 3]>> {
        self.renderer.draw(&self.gpu, &mut self.graph, scene, view)?.0.wait(&self.gpu)?;
        Ok(self.renderer.read_back(&self.gpu)?.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect())
    }
    fn report(&self) -> ProbeReport {
        self.renderer.probes().unwrap()
    }
}
fn most(picture: &[[u8; 3]]) -> u8 {
    picture.iter().flatten().copied().max().unwrap()
}
fn mean(picture: &[[u8; 3]]) -> f32 {
    picture.iter().flatten().map(|v| f32::from(*v)).sum::<f32>() / (picture.len() * 3) as f32
}

/// Two rooms with a thin wall between them, at x = 0. The left one is bright.
const WALL: f32 = 0.2;
struct Rooms {
    scene: Scene,
    lamp: NodeId,
    left: NodeId,
}
fn rooms(door: bool, turn: f32) -> Result<Rooms> {
    let mut scene = Scene::new();
    let basis = agentengine_core::Basis::from_axis_angle(Vec3::UP, turn.into());
    let root = scene.add(Node::default().at(Transform3D { basis, ..Transform3D::IDENTITY }));
    let (half, w) = (WALL / 2., WALL);
    let mut left = None;
    let mut wall = |low: [f32; 3], high: [f32; 3]| -> Result<()> {
        left = Some(scene.child(root, block(low, high, white())?)?);
        Ok(())
    };
    wall([-4. - w, -w, -2. - w], [4. + w, 0., 2. + w])?;
    wall([-4. - w, 3., -2. - w], [4. + w, 3. + w, 2. + w])?;
    wall([-4. - w, 0., -2. - w], [4. + w, 3., -2.])?;
    wall([-4. - w, 0., 2.], [4. + w, 3., 2. + w])?;
    wall([4., 0., -2.], [4. + w, 3., 2.])?;
    if door {
        wall([-half, 0., -2.], [half, 3., -0.5])?;
        wall([-half, 0., 0.5], [half, 3., 2.])?;
        wall([-half, 2., -0.5], [half, 3., 0.5])?;
    } else {
        wall([-half, 0., -2.], [half, 3., 2.])?;
    }
    wall([-4. - w, 0., -2.], [-4., 3., 2.])?;
    let light = Light { energy: 8., range: 12., specular: 0., ..Default::default() };
    let lamp = scene.child(root, Node::from(light).at(at(-1.5, 2.2, 0.8)).casts(LampShadow::default()))?;
    Ok(Rooms { scene, lamp, left: left.unwrap() })
}
fn probes(spacing: f32) -> Option<Arc<Probes>> {
    around(Vec3::new(8.4, 3.4, 4.4), spacing)
}
fn around(size: Vec3, spacing: f32) -> Option<Arc<Probes>> {
    let grid = ProbeGrid { center: Vec3::new(0., 1.5, 0.), size, spacing };
    Some(Arc::new(Probes { grids: vec![grid], ..Default::default() }))
}
fn view(from: [f32; 3], to: [f32; 3], turn: f32, probes: Option<Arc<Probes>>) -> View {
    let basis = agentengine_core::Basis::from_axis_angle(Vec3::UP, turn.into());
    let [from, to] = [from, to].map(|p| basis * Vec3::from(p));
    let camera = Transform3D { origin: from, ..Transform3D::IDENTITY }.looking_at(to, Vec3::UP);
    View {
        camera: camera.into(),
        environment: Environment { ambient: Color::WHITE, ambient_energy: 1., probes, ..Default::default() },
        ..Default::default()
    }
}
/// Pictures of the dark room: the thin wall, its foot, its corners and the rest.
const DARK: [([f32; 3], [f32; 3]); 5] = [
    ([3., 1.5, 0.], [0., 1.5, 0.]),
    ([1., 0.8, 0.], [0.1, 0., 0.]),
    ([1.2, 0.8, 1.], [0.1, 0., 2.]),
    ([1.2, 2.2, -1.], [0.1, 3., -2.]),
    ([0.3, 1.5, 0.], [4., 1., 0.5]),
];

#[test]
fn no_light_comes_through_a_thin_wall_and_none_is_lost_before_it() -> Result<()> {
    let mut stage = Stage::new()?;
    // Rooms that stand across the grid too, and probes that lie within the wall, on it, right behind it and far from it.
    for (spacing, turn, shift) in [
        (1., 0., 0.),
        (0.6, 0., 0.),
        (0.47, 0., 0.),
        (1.7, 0., 0.),
        (1., 0., -0.1),
        (1.25, 0., 0.35),
        (2., 0., 0.0999),
        (0.7, 0.3, 0.),
        (1.05, 0.628, 0.1),
        (1.4, 0.732, 0.2),
        (0.65, 2.301, 0.),
        (1.6, 1.1, 0.),
    ] {
        let mut own = rooms(false, turn)?;
        // The probes know the lamp and the picture does not, so all light in it is theirs.
        own.scene[own.lamp].layers = 2;
        // Around the rooms is a bright sky, and the grid reaches into it.
        let grid = ProbeGrid { center: Vec3::new(shift, 1.5, 0.), size: Vec3::new(11., 5.6, 11.), spacing };
        let probes = Some(Arc::new(Probes { grids: vec![grid], ..Default::default() }));
        for (from, to) in DARK {
            let view = |from, to| View { layers: 1, ..view(from, to, turn, probes.clone()) };
            let dark = stage.draw(&own.scene, &view(from, to))?;
            let what = format!("spacing {spacing}, turned by {turn}, moved by {shift}, from {from:?} to {to:?}");
            assert_eq!(most(&dark), 0, "{what}");
            // The same place in the other room. A corner that no probe sees well would be black.
            let bright = stage.draw(&own.scene, &view([-from[0], from[1], from[2]], [-to[0], to[1], to[2]]))?;
            let lost = bright.iter().filter(|p| p[1] < 100).count();
            assert!(lost < 4, "{lost} of {} are dark: {what}", bright.len());
        }
    }
    Ok(())
}

/// Where floor, walls and ceiling meet, probes see little and smooth edges ask beside the surface.
#[test]
fn seams_between_walls_are_no_dark_lines() -> Result<()> {
    let mut stage = Stage::with(4)?;
    for (spacing, turn, shift) in
        [(1., 0., Vec3::ZERO), (1.4, 0., Vec3::new(0., 0., 0.3)), (1.2, 0.9, Vec3::new(0.2, 0.1, 0.4))]
    {
        let mut own = rooms(true, turn)?;
        own.scene[own.lamp].layers = 2;
        light_of(&mut own.scene, own.lamp).energy = 0.5;
        let grid = ProbeGrid { center: Vec3::new(0., 1.5, 0.) + shift, size: Vec3::new(13., 5.6, 13.), spacing };
        let probes = Some(Arc::new(Probes { grids: vec![grid], ..Default::default() }));
        for (from, to) in DARK {
            for side in [1f32, -1.] {
                let [from, to] = [from, to].map(|[x, y, z]| [side * x, y, z]);
                let picture = stage.draw(&own.scene, &View { layers: 1, ..view(from, to, turn, probes.clone()) })?;
                let green = |x: usize, y: usize| f32::from(picture[y * SIZE[0] as usize + x][1]);
                // Much darker than what lies on both sides of it.
                let mut lost = 0;
                for (x, y) in (2..126).flat_map(|y| (2..190).map(move |x| (x, y))) {
                    let beside = green(x - 2, y).min(green(x + 2, y)).max(green(x, y - 2).min(green(x, y + 2)));
                    lost += usize::from(beside > 20. && green(x, y) < 0.5 * beside);
                }
                assert!(lost < 3, "{lost}: spacing {spacing}, turned by {turn}, from {from:?} to {to:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn light_comes_through_an_open_door() -> Result<()> {
    let mut stage = Stage::new()?;
    let (open, shut) = (rooms(true, 0.)?, rooms(false, 0.)?);
    // The floor and the wall that the lamp does not reach, as it hangs beside the way through the door.
    let view = view([1., 2.4, -1.5], [3.5, 0., 1.], 0., probes(0.8));
    let lit = stage.draw(&open.scene, &view)?;
    assert!(mean(&lit) > 8. && lit.iter().all(|p| p[1] > 1), "{}", mean(&lit));
    assert_eq!(most(&stage.draw(&shut.scene, &view)?), 0);
    assert_eq!(stage.draw(&open.scene, &view)?, lit, "after the other scene");
    Ok(())
}

#[test]
fn a_red_wall_colors_the_white_ones_beside_it() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = rooms(false, 0.)?;
    light_of(&mut own.scene, own.lamp).energy = 0.5;
    own.scene[own.left].material_override = Some(paint(Color::rgb(0.8, 0.05, 0.05)));
    // The red one is not in the picture.
    let view = view([-2.4, 1.5, -0.8], [-2.4, 1.5, -2.], 0., probes(0.8));
    let part = |picture: Vec<[u8; 3]>| {
        let [red, blue] = [0, 2].map(|i| picture.iter().map(|p| u32::from(p[i])).sum::<u32>());
        f64::from(red) / f64::from(blue)
    };
    let own_part = part(stage.draw(&own.scene, &view)?);
    let mut without = view.clone();
    without.environment.probes = None;
    let plain = part(stage.draw(&own.scene, &without)?);
    assert!((plain - 1.).abs() < 0.02 && own_part > 1.1, "{plain} {own_part}");
    Ok(())
}

#[test]
fn light_adds_up_as_it_does_in_a_closed_box() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut scene = Scene::new();
    // Everything shines and throws half of what comes back. That is 1 + 1/2 + 1/4 + .. from everywhere.
    let glow = Standard {
        albedo: Color::rgb(0.5, 0.5, 0.5).linear_to_srgb(),
        emission: Color::rgb(0.2, 0.2, 0.2).linear_to_srgb(),
        emission_energy: 1.,
        metallic_specular: 0.,
        ..Default::default()
    };
    let glow = Material::new(glow);
    for axis in 0..3 {
        for side in [-1f32, 1.] {
            let mut place = [0.; 3];
            place[axis] = side * 2.1;
            let mut size = [4.4; 3];
            size[axis] = 0.2;
            let place = Transform3D { origin: Vec3::from(place), ..Transform3D::IDENTITY };
            scene.add(Node::from(cuboid(Vec3::from(size))?).material(glow.clone()).at(place));
        }
    }
    let grid = ProbeGrid { center: Vec3::ZERO, size: Vec3::splat(4.), spacing: 1. };
    let probes = Some(Arc::new(Probes { grids: vec![grid], ..Default::default() }));
    let view = view([0., 0., 0.], [0., 0., -1.], 0., probes);
    stage.draw(&scene, &view)?;
    let report = stage.report();
    assert_eq!(report.probes.len(), 64);
    // Light is thrown four times, and the first is that of the walls themselves.
    let wanted = 0.2 * (1. + 0.5 + 0.25 + 0.125);
    for one in report.probes {
        let light = one.light.unwrap();
        assert!((light.x - wanted).abs() < 0.02 * wanted, "{light:?} at {:?}, and not {wanted}", one.at);
    }
    Ok(())
}

#[test]
fn equal_scenes_give_equal_pictures_whatever_came_before() -> Result<()> {
    let own = view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.));
    let fresh = Stage::new()?.draw(&rooms(true, 0.)?.scene, &own)?;
    let mut stage = Stage::new()?;
    let mut rooms = rooms(true, 0.)?;
    let (lamp, home) = (rooms.lamp, rooms.scene[rooms.lamp].transform);
    assert_eq!(stage.draw(&rooms.scene, &own)?, fresh);
    // A lamp that flickers and changes its color costs neither a bake nor light of its own.
    let before = (stage.report().bakes, stage.report().lit);
    for energy in [0., 3., 8.] {
        light_of(&mut rooms.scene, lamp).energy = energy;
        let now = stage.draw(&rooms.scene, &own)?;
        assert_eq!(now == fresh, energy == 8.);
    }
    assert_eq!((stage.report().bakes, stage.report().lit), before);
    // One that goes elsewhere is worked out there, and what it was before is still known.
    rooms.scene[lamp].transform.origin.x = -3.;
    assert_ne!(stage.draw(&rooms.scene, &own)?, fresh);
    assert_eq!((stage.report().bakes, stage.report().lit), (before.0, before.1 + 1));
    rooms.scene[lamp].transform = home;
    assert_eq!(stage.draw(&rooms.scene, &own)?, fresh);
    assert_eq!((stage.report().bakes, stage.report().lit), (before.0, before.1 + 1));
    // Something solid comes and goes.
    let crate_ = rooms.scene.add(block([-2., 0., -0.5], [-1., 1., 0.5], white())?);
    assert_ne!(stage.draw(&rooms.scene, &own)?, fresh);
    assert_eq!(stage.report().bakes, before.0 + 1);
    rooms.scene.remove(crate_);
    assert_eq!(stage.draw(&rooms.scene, &own)?, fresh);
    Ok(())
}
fn light_of(scene: &mut Scene, id: NodeId) -> &mut Light {
    let Content::Light(light) = &mut scene[id].content else { unreachable!() };
    light
}

#[test]
fn what_moves_takes_light_and_throws_none() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = rooms(false, 0.)?;
    // It is in a layer of its own, which the probes leave out.
    let mover = own.scene.add(Node { layers: 2, ..block([-0.4, 0.6, -0.4], [0.4, 1.4, 0.4], white())? });
    own.scene[own.lamp].casts = None;
    light_of(&mut own.scene, own.lamp).range = 3.;
    let mut seen = [0.; 2];
    for (seen, x) in seen.iter_mut().zip([-3f32, 2.5]) {
        own.scene[mover].transform.origin.x = x;
        let mut view = view([x + 0.9, 1., -1.2], [x, 1., 0.], 0., probes(1.));
        let mut wanted = Probes::clone(view.environment.probes.as_ref().unwrap());
        wanted.layers = 1;
        view.environment.probes = Some(Arc::new(wanted));
        // Only the box itself.
        view.layers = 2;
        *seen = mean(&stage.draw(&own.scene, &view)?);
    }
    assert!(seen[0] > 10. && seen[1] == 0., "{seen:?}");
    assert_eq!(stage.report().bakes, 1);
    Ok(())
}

#[derive(Clone, Default)]
struct Files(Arc<Mutex<HashMap<String, Vec<u8>>>>);
impl ProbeStore for Files {
    fn load(&self, name: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn save(&self, name: &str, bytes: &[u8]) {
        self.0.lock().unwrap().insert(name.to_owned(), bytes.to_vec());
    }
}

#[test]
fn a_file_has_the_same_light_and_a_broken_one_none() -> Result<()> {
    let (files, view) = (Files::default(), view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.)));
    let mut first = Stage::new()?;
    first.renderer.keep_probes(Some(Box::new(files.clone())));
    let picture = first.draw(&rooms(true, 0.)?.scene, &view)?;
    assert_eq!((files.0.lock().unwrap().len(), first.report().bakes), (1, 1));
    // The same scene, made again in another order.
    let mut again = rooms(true, 0.)?;
    let last = again.scene.add(block([5., 0., 5.], [6., 1., 6.], white())?);
    again.scene.remove(last);
    let mut second = Stage::new()?;
    second.renderer.keep_probes(Some(Box::new(files.clone())));
    assert_eq!(second.draw(&again.scene, &view)?, picture);
    assert_eq!((second.report().bakes, second.report().seconds), (0, None));
    // A lamp that the file does not know is worked out all the same.
    let mut moved = rooms(true, 0.)?;
    moved.scene[moved.lamp].transform.origin.x = -3.;
    first.renderer.keep_probes(None);
    let wanted = first.draw(&moved.scene, &view)?;
    let mut third = Stage::new()?;
    third.renderer.keep_probes(Some(Box::new(files.clone())));
    assert_eq!(third.draw(&moved.scene, &view)?, wanted);
    assert_eq!((third.report().bakes, third.report().lit), (0, 1));
    let a_light = |bytes: &mut Vec<u8>| *bytes.iter_mut().rev().nth(20).unwrap() ^= 1;
    for change in [|bytes: &mut Vec<u8>| bytes.truncate(1000), |bytes: &mut Vec<u8>| bytes[0] = 0, a_light] {
        files.0.lock().unwrap().values_mut().for_each(change);
        let mut stage = Stage::new()?;
        stage.renderer.keep_probes(Some(Box::new(files.clone())));
        assert_eq!(stage.draw(&rooms(true, 0.)?.scene, &view)?, picture);
        assert_eq!(stage.report().bakes, 1);
    }
    Ok(())
}

#[test]
fn a_scene_that_comes_back_from_a_file_has_its_own_light() -> Result<()> {
    let own = view([1., 2.4, -1.5], [3.5, 0., 1.], 0., probes(0.8));
    let (open, shut) = (rooms(true, 0.)?, rooms(false, 0.)?);
    let mut stage = Stage::new()?;
    stage.renderer.keep_probes(Some(Box::new(Files::default())));
    let lit = stage.draw(&open.scene, &own)?;
    let dark = stage.draw(&shut.scene, &own)?;
    assert_eq!(most(&dark), 0);
    // Both are known now, and all lamps are the same.
    assert_eq!(stage.draw(&open.scene, &own)?, lit, "the open door again");
    assert_eq!(stage.draw(&shut.scene, &own)?, dark, "the shut door again");
    assert_eq!(stage.report().bakes, 2);
    Ok(())
}

#[test]
fn a_file_has_a_lamp_only_where_it_rests() -> Result<()> {
    let (files, own) = (Files::default(), view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.)));
    let size = || files.0.lock().unwrap().values().map(Vec::len).sum::<usize>();
    let (mut stage, mut rooms) = (Stage::new()?, rooms(true, 0.)?);
    stage.renderer.keep_probes(Some(Box::new(files.clone())));
    stage.draw(&rooms.scene, &own)?;
    let (first, lit) = (size(), stage.report().lit);
    for i in 1..5u8 {
        rooms.scene[rooms.lamp].transform.origin.x = -2. - 0.3 * f32::from(i);
        stage.draw(&rooms.scene, &own)?;
        assert_eq!((size(), stage.report().lit), (first, lit + u64::from(i)));
    }
    stage.draw(&rooms.scene, &own)?;
    // Thirteen words for the lamp, and twelve for each probe.
    assert_eq!(size(), first + 4 * (13 + 12 * stage.report().probes.len()));
    Ok(())
}

#[test]
fn probes_within_something_solid_move_out_or_count_for_nothing() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = rooms(false, 0.)?;
    own.scene.add(block([1., 0., -2.], [4., 3., 2.], white())?);
    stage.draw(&own.scene, &view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(0.5)))?;
    let report = stage.report();
    let deep =
        |one: &&ProbeSeen| one.at.x > 1.8 && one.at.x < 3.4 && one.at.z.abs() < 1.4 && (one.at.y - 1.5).abs() < 0.8;
    assert!(report.probes.iter().filter(deep).count() > 8);
    assert!(report.probes.iter().filter(deep).all(|one| one.light.is_none()));
    let bright = |one: &&ProbeSeen| one.at.x < -0.3 && one.at.x > -3.9 && one.at.z.abs() < 1.9;
    assert!(report.probes.iter().filter(bright).all(|one| one.light.is_some_and(|light| light.x > 0.01)));
    Ok(())
}

#[test]
fn a_grid_that_is_too_fine_says_what_fits() -> Result<()> {
    let mut stage = Stage::new()?;
    let own = rooms(false, 0.)?;
    let fault = stage.draw(&own.scene, &view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(0.1))).unwrap_err();
    assert!(fault.cause.contains("8192") && fault.fix.contains("spacing"), "{fault}");
    Ok(())
}

/// The card takes only so many groups of work at once, and a wide spacing cuts each cell into the most parts.
#[test]
fn large_boxes_are_baked_as_they_were_promised() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut scene = Scene::new();
    scene.add(block([-20., -0.2, -20.], [20., 0., 20.], white())?);
    // The second is what the fault for a finer one says that fits.
    for (size, spacing, count) in [(Vec3::new(40., 6., 40.), 1.5, 2916), (Vec3::splat(100.), 5.3, 6859)] {
        let picture = stage.draw(&scene, &view([0., 2., 6.], [0., 0., 0.], 0., around(size, spacing)))?;
        assert_eq!(stage.report().probes.len(), count);
        assert!(picture[(SIZE[0] * (SIZE[1] - 8)) as usize][1] > 100);
    }
    Ok(())
}

#[test]
fn a_view_without_perspective_reads_the_light_where_the_surface_is() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = rooms(false, 0.)?;
    own.scene[own.lamp].layers = 2;
    // From above, without the roof. Around the rooms is a bright sky.
    let mut look = |x: f32, high: f32| {
        let mut view =
            View { layers: 1, ..view([x, high, 0.01], [x, 0., 0.], 0., around(Vec3::new(11., 5.6, 7.), 1.)) };
        (view.near, view.far) = (f64::from(high) - 2.5, f64::from(high) + 1.);
        view.projection = Projection::Orthographic { height: 2.4 };
        stage.draw(&own.scene, &view)
    };
    let (near, far) = (look(-2., 6.)?, look(-2., 60.)?);
    let apart = near.iter().zip(&far).filter(|(a, b)| a[1].abs_diff(b[1]) > 3).count();
    assert!(apart < 20 && near.iter().all(|p| p[1] > 100), "{apart} pixels are others from far away");
    for high in [6., 60.] {
        assert_eq!(most(&look(2., high)?), 0, "the dark room from {high} m above");
    }
    Ok(())
}

/// Its map has few texels for each metre there, and one can lie half beside the house.
#[test]
fn a_strong_lamp_far_away_does_not_shine_into_a_closed_house() -> Result<()> {
    let mut stage = Stage::new()?;
    for (range, place) in
        [(60., at(-42., 8., 3.)), (60., at(12.7, 12., 13.)), (30., at(-15., 9., 21.)), (12., at(0.5, 3.7, 6.9))]
    {
        // The rooms are the same as before and made anew. Only the lamp has to be worked out.
        let mut own = rooms(false, 0.)?;
        own.scene[own.lamp].layers = 2;
        own.scene[own.lamp].transform = place;
        let far = place.origin.length() as f32;
        *light_of(&mut own.scene, own.lamp) = Light { energy: 20. * far, range, specular: 0., ..Default::default() };
        for (from, to) in DARK {
            for side in [1f32, -1.] {
                let [from, to] = [from, to].map(|[x, y, z]| [side * x, y, z]);
                let mut view = View { layers: 1, ..view(from, to, 0., around(Vec3::new(11., 5.6, 7.), 1.)) };
                view.environment.ambient_energy = 0.;
                let picture = stage.draw(&own.scene, &view)?;
                assert_eq!(most(&picture), 0, "a lamp at {:?}, from {from:?} to {to:?}", place.origin);
            }
        }
    }
    assert_eq!((stage.report().bakes, stage.report().lamps), (1, 1));
    Ok(())
}

#[test]
fn a_sky_that_changes_costs_nothing_and_is_as_bright_as_it_says() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., around(Vec3::splat(4.), 2.));
    let mut lit = Vec::new();
    for part in [0.1, 0.2, 0.3] {
        own.environment.ambient_along = [Vec3::new(part, 0., 0.), Vec3::splat(0.3 - part), Vec3::ZERO];
        stage.draw(&Scene::new(), &own)?;
        lit.push(stage.report().lit);
        for one in stage.report().probes {
            let light = one.light.unwrap();
            assert!((light - Vec3::ONE).length() < 0.02, "{light:?}");
        }
    }
    assert!(lit.iter().all(|now| *now == lit[0]), "{lit:?}");
    Ok(())
}

#[test]
fn a_lamp_that_is_off_is_known_when_it_goes_on() -> Result<()> {
    let mut stage = Stage::new()?;
    let (files, own) = (Files::default(), view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.)));
    let fresh = stage.draw(&rooms(true, 0.)?.scene, &own)?;
    for bakes in [1, 0] {
        let (mut stage, mut rooms) = (Stage::new()?, rooms(true, 0.)?);
        stage.renderer.keep_probes(Some(Box::new(files.clone())));
        light_of(&mut rooms.scene, rooms.lamp).energy = 0.;
        stage.draw(&rooms.scene, &own)?;
        let before = stage.report();
        assert_eq!((before.lamps, before.bakes), (0, bakes));
        light_of(&mut rooms.scene, rooms.lamp).energy = 8.;
        assert_eq!(stage.draw(&rooms.scene, &own)?, fresh);
        assert_eq!((stage.report().lamps, stage.report().lit), (1, before.lit));
    }
    Ok(())
}

#[test]
fn a_view_without_probes_has_no_report_of_others() -> Result<()> {
    let mut stage = Stage::new()?;
    let (own, with) = (rooms(true, 0.)?, view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.)));
    let mut without = with.clone();
    without.environment.probes = None;
    let first = stage.draw(&own.scene, &with)?;
    // Long enough that it lets go of what it only needs for more light.
    for _ in 0..70 {
        stage.draw(&own.scene, &without)?;
        assert!(stage.renderer.probes().is_none());
    }
    assert_eq!(stage.draw(&own.scene, &with)?, first);
    assert_eq!(stage.report().bakes, 1);
    without.environment.probes = Some(Arc::new(Probes::default()));
    let fault = stage.draw(&own.scene, &without).unwrap_err();
    assert!(fault.fix.contains("ProbeGrid"), "{fault}");
    Ok(())
}

/// The shadows of a lamp begin some way from it. Without that the probes would have light that its own shadows stop.
#[test]
fn a_lamp_at_a_wall_does_not_shine_through_it() -> Result<()> {
    let mut stage = Stage::new()?;
    let mut own = rooms(false, 0.)?;
    own.scene[own.lamp].transform = at(-0.25, 1.8, 0.3);
    own.scene[own.lamp].casts = Some(LampShadow { near: 0.02, ..Default::default() });
    let mut dark = view([3., 1.5, 0.], [0., 1.5, 0.], 0., probes(1.));
    dark.environment.ambient_energy = 0.;
    assert_eq!(most(&stage.draw(&own.scene, &dark)?), 0);
    let mut bright = view([-3., 1.5, 0.], [0., 1.5, 0.], 0., probes(1.));
    bright.environment.ambient_energy = 0.;
    assert!(mean(&stage.draw(&own.scene, &bright)?) > 60.);
    Ok(())
}

/// Within the house is a light that shines out through a door. The wall around that is as bright as elsewhere.
#[test]
fn the_wall_around_a_door_has_the_light_of_outside() -> Result<()> {
    let mut stage = Stage::new()?;
    for (spacing, energy) in [(1.5, 1.), (2., 1.), (1.1, 0.1)] {
        let mut scene = Scene::new();
        // It is open towards +z, for x from -0.5 to 0.5, and the box ends where the house does.
        for (low, high) in [
            ([-3., -0.2, -2.], [3., 0., 2.]),
            ([-3., 3., -2.], [3., 3.2, 2.]),
            ([-3., 0., -2.], [3., 3., -1.8]),
            ([-3., 0., -1.8], [-2.8, 3., 1.8]),
            ([2.8, 0., -1.8], [3., 3., 1.8]),
            ([-3., 0., 1.8], [-0.5, 3., 2.]),
            ([0.5, 0., 1.8], [3., 3., 2.]),
        ] {
            scene.add(block(low, high, white())?);
        }
        let grid = ProbeGrid { center: Vec3::new(0., 1.5, 0.), size: Vec3::new(6., 3.4, 4.), spacing };
        let lit = Probes { grids: vec![grid], ..Default::default() };
        // 2.4 m of the wall, from 2 cm beside the door on.
        let mut view = view([1.42, 1.5, 6.], [1.42, 1.5, 0.], 0., Some(Arc::new(lit)));
        view.projection = Projection::Orthographic { height: 1.2 };
        view.environment.ambient_energy = energy;
        let picture = stage.draw(&scene, &view)?;
        let rows = picture.chunks(SIZE[0] as usize);
        let (low, high) = rows.flat_map(|row| &row[6..180]).fold((255, 0), |(a, b), p| (p[1].min(a), p[1].max(b)));
        assert!(low > 0 && high - low <= 3, "from {low} to {high} with {spacing} m and {energy}");
    }
    Ok(())
}

#[test]
fn a_loaded_renderer_makes_no_pipeline_for_probes_in_play() -> Result<()> {
    let own = rooms(true, 0.)?;
    let view = view([-3.5, 1.5, 0.], [0., 1.5, 0.], 0., probes(1.));
    let (mut registry, files) = (Shaders::default(), Files::default());
    registry.load::<Standard>("")?;
    // By its scene or by a list, with an empty store and from a file, and after an edit of a shader.
    for (by_scene, again) in [(true, false), (false, false), (true, true), (false, true)] {
        let Stage { gpu, mut graph, mut renderer } = Stage::new()?;
        renderer.keep_probes(Some(Box::new(files.clone())));
        if by_scene {
            renderer.load(&gpu, &own.scene, &view)?;
        } else {
            let quality = Quality { size: SIZE, samples: 1, shadow_size: 64, ..Default::default() };
            renderer
                .preload_with(&gpu, &[Preload { shaders: &registry, quality, scenes: vec![(&own.scene, &view)] }])?;
        }
        renderer.finish_loading();
        if again {
            renderer.reload(&gpu, &own.scene, &view)?;
        }
        let made = gpu.pipelines_made();
        renderer.draw(&gpu, &mut graph, &own.scene, &view)?.0.wait(&gpu)?;
        assert_eq!(renderer.probes().unwrap().bakes, u64::from(by_scene && !again));
        assert_eq!(gpu.pipelines_made(), made, "by its scene {by_scene}, again {again}");
        // Two grids have other pipelines than one.
        let grid = ProbeGrid { center: Vec3::ZERO, size: Vec3::splat(4.), spacing: 1. };
        let two = Probes { grids: vec![grid; 2], ..Default::default() };
        let mut other = view.clone();
        other.environment.probes = Some(Arc::new(two));
        let fault = renderer.draw(&gpu, &mut graph, &own.scene, &other).map(|_| ()).unwrap_err();
        assert!(fault.cause.contains("probe grids"), "{fault}");
    }
    Ok(())
}
