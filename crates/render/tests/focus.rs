//! A lens that is sharp at one distance: discs of light, what is before the focus, and what one can see through.
use agentengine_core::{Color, Result, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Glass, Grade, Unshaded, cuboid},
    *,
};

const NEUTRAL: Range = Range::Scene { tone: Tone::Neutral, exposure: 0. };
const SIZE: [u32; 2] = [320, 180];
/// Half of the height that is seen one metre away.
const HALF: f64 = 0.25;

struct Stage {
    gpu: Gpu,
    scene: Scene,
    renderer: Renderer,
    size: [u32; 2],
    range: Range,
    projection: Projection,
}
impl Stage {
    fn new(size: [u32; 2], samples: u32) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size, samples, shadow_size: 64, ..Default::default() };
        let renderer = Renderer::new(&gpu, "no folder", quality)?;
        let fov_y = 2. * HALF.atan().to_degrees();
        let projection = Projection::Perspective { fov_y };
        Ok(Self { gpu, scene: Scene::new(), renderer, size, range: NEUTRAL, projection })
    }
    /// A square that shines with this light, so many metres in front of the camera. Its place and its width are parts of
    /// half the height of the picture.
    fn lamp(&mut self, [x, y]: [f64; 2], wide: f64, distance: f64, light: [f32; 3]) -> Result<NodeId> {
        let albedo = Color::new(light[0], light[1], light[2], 1.).linear_to_srgb();
        let high = HALF * distance;
        let side = (wide * high) as f32;
        let material = Material::new(Unshaded { albedo });
        let id = self.scene.add(Node::from(cuboid(Vec3::new(side, side, 1e-3))?).material(material));
        self.scene[id].transform.origin = Vec3::new((x * high) as f32, (y * high) as f32, -distance as f32);
        Ok(id)
    }
    fn draw(&mut self, focus: Option<Focus>, exposure: f32) -> Result<Vec<u8>> {
        let mut view = View { projection: self.projection, ..Default::default() };
        view.environment = Environment {
            lens: Some(Material::new(Grade { exposure, ..Default::default() })),
            range: self.range,
            focus,
            ..Default::default()
        };
        let mut graph = Graph::new(&self.gpu, 0)?;
        self.renderer.draw(&self.gpu, &mut graph, &self.scene, &view)?.0.wait(&self.gpu)?;
        self.renderer.read_back(&self.gpu)
    }
    /// The light of each pixel, from pictures with several exposures: none has room for that of a lamp and of a disc.
    fn light(&mut self, focus: Option<Focus>) -> Result<Vec<[f32; 3]>> {
        let mut all = vec![[0f32; 3]; (self.size[0] * self.size[1]) as usize];
        for stops in [-6., -3., 0., 3., 6.] {
            let picture = self.draw(focus, stops)?;
            for (light, seen) in all.iter_mut().zip(picture.chunks_exact(4)) {
                // Below this the curve is a straight line.
                if seen[..3].iter().all(|v| *v < 220) {
                    let [r, g, b] = [0, 1, 2].map(|i| f64::from(seen[i]) / 255.);
                    let color = Color::rgb(r, g, b).srgb_to_linear();
                    *light = [color.r, color.g, color.b].map(|v| v / 2f32.powf(stops));
                }
            }
        }
        Ok(all)
    }
    fn at<T: Copy>(&self, light: &[T], x: u32, y: u32) -> T {
        light[(y * self.size[0] + x) as usize]
    }
}
/// A lens whose discs of what is endlessly far away have this radius, in parts of the height of the picture.
fn lens(distance: f64, radius: f64) -> Option<Focus> {
    let opening = radius * 4. * HALF * distance;
    Some(Focus { distance: distance as f32, opening: opening as f32, part: 1. })
}
fn sum(light: &[[f32; 3]]) -> f32 {
    light.iter().map(|one| one[0]).sum()
}

/// As many pixels as the lens says get as much light as the lamp has.
#[test]
fn a_lamp_far_away_becomes_a_disc_with_all_of_its_light() -> Result<()> {
    for samples in [1, 4] {
        let mut stage = Stage::new([640, 360], samples)?;
        stage.lamp([0., 0.], 0.025, 1000., [20., 10., 5.])?;
        let plain = stage.light(None)?;
        // 10.8 pixels.
        let light = stage.light(lens(2., 0.03))?;
        let [before, after] = [&plain, &light].map(|light| sum(light));
        assert!((after / before - 1.).abs() < 0.05, "{samples}: {after} instead of {before}");
        let [middle, inside, outside] = [0, 6, 17].map(|right| stage.at(&light, 320 + right, 180)[0]);
        // The lamp is 4.5 pixels wide, so its disc is soft at the edge.
        assert!((inside / middle - 1.).abs() < 0.2 && outside < 0.03 * middle, "{middle} {inside} {outside}");
        let level = before / (std::f32::consts::PI * 10.8 * 10.8);
        assert!((middle / level - 1.).abs() < 0.3, "{samples}: {middle} instead of {level}");
    }
    Ok(())
}

#[test]
fn a_disc_is_equally_large_in_every_resolution_and_in_a_part() -> Result<()> {
    /// The part of the light within so many parts of the height around the middle.
    fn within(stage: &Stage, light: &[[f32; 3]], radius: f32, rows: f32) -> f32 {
        let [w, h] = stage.size;
        let near = |i: usize| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let [x, y] = [x as f32 + 0.5 - w as f32 * 0.5, y as f32 + 0.5 - h as f32 * 0.5];
            (x * x + y * y).sqrt() < radius * rows
        };
        light.iter().enumerate().filter(|(i, _)| near(*i)).map(|(_, one)| one[0]).sum::<f32>() / sum(light)
    }
    let mut all = vec![];
    for (size, part) in [([320, 180], 1.), ([1280, 720], 1.), ([320, 180], 0.25)] {
        let mut stage = Stage::new(size, 4)?;
        stage.lamp([0., 0.], 0.05, 1000., [20.; 3])?;
        if part < 1. {
            let corner = [480., 270.];
            stage.projection = stage.projection.part([1280., 720.], corner, [320., 180.]);
        }
        let light = stage.light(Some(Focus { part, ..lens(2., 0.03).unwrap() }))?;
        let rows = size[1] as f32 / part;
        all.push([0.01, 0.02, 0.03, 0.04].map(|radius| within(&stage, &light, radius, rows)));
    }
    for other in &all[1..] {
        assert!(all[0].iter().zip(other).all(|(a, b)| (a - b).abs() < 0.12), "{all:?}");
    }
    Ok(())
}

/// Something sharp before a bright wall: neither gets a rim, and the wall is as bright up to the edge.
#[test]
fn what_is_sharp_has_no_halo() -> Result<()> {
    for range in [NEUTRAL, Range::Display] {
        for [front, back] in [[0.02, 0.6], [0.6, 0.02], [8., 0.02]] {
            let mut stage = Stage::new(SIZE, 4)?;
            stage.range = range;
            stage.lamp([0., 0.], 9., 1000., [back; 3])?;
            stage.lamp([0., 0.], 0.5, 2., [front; 3])?;
            let plain = stage.draw(None, 0.)?;
            let sharp = stage.draw(lens(2., 0.035), 0.)?;
            let apart = plain.iter().zip(&sharp).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(apart <= 5, "{range:?}, {front} before {back}: {apart}");
        }
    }
    Ok(())
}

/// A post close to the camera covers half of what is behind its outline, and less and less further out.
#[test]
fn what_is_near_spreads_beyond_its_outline() -> Result<()> {
    let mut stage = Stage::new(SIZE, 4)?;
    stage.lamp([0., 0.], 9., 2., [0., 0.5, 0.])?;
    // From 115 to 205.
    stage.lamp([0., 0.], 1., 0.5, [0.5, 0., 0.])?;
    // The post is 4 times as near as the focus, so its discs have 3 times the size of those far away: 5.4 pixels.
    let light = stage.light(lens(2., 0.01))?;
    let row: Vec<_> = (196..216).map(|x| stage.at(&light, x, 90)).collect();
    assert!(row.windows(2).all(|two| two[1][0] < two[0][0] + 0.02), "it only gets less: {row:?}");
    let edge = stage.at(&light, 204, 90);
    assert!((0.15..0.35).contains(&edge[0]) && (0.15..0.35).contains(&edge[1]), "{edge:?}");
    // What the one does not cover the other fills.
    assert!(row.iter().all(|one| (one[0] + one[1] - 0.5).abs() < 0.04), "{row:?}");
    assert!(stage.at(&light, 212, 90)[0] < 0.02 && stage.at(&light, 160, 90)[1] < 0.02, "{row:?}");
    Ok(())
}

/// Both are behind the focus. The outline of what is nearer is as soft as its own disc, on both of its sides.
#[test]
fn what_is_less_blurred_is_soft_before_what_is_more_blurred() -> Result<()> {
    let mut stage = Stage::new([1280, 720], 4)?;
    stage.lamp([0., 0.], 9., 1000., [0., 0.5, 0.])?;
    // Up to 730, with discs of 12.6 pixels, half of those behind it.
    stage.lamp([0., 0.], 0.5, 4., [0.5, 0., 0.])?;
    let light = stage.light(lens(2., 0.035))?;
    let row: Vec<_> = (700..760).map(|x| stage.at(&light, x, 360)).collect();
    assert!(row.windows(2).all(|two| (-0.01..0.09).contains(&(two[0][0] - two[1][0]))), "no step: {row:?}");
    assert!(row.iter().all(|one| (one[0] + one[1] - 0.5).abs() < 0.04), "{row:?}");
    let [inside, outside] = [22, 38].map(|i| row[i][0]);
    assert!((0.3..0.49).contains(&inside) && (0.01..0.2).contains(&outside), "{inside} {outside}");
    Ok(())
}

/// A pane that hides little is as blurred as what is behind it, and one that hides much as itself.
#[test]
fn what_one_can_see_through_has_the_depth_of_what_it_shows() -> Result<()> {
    let edge = |alpha: f32| -> Result<[i32; 2]> {
        let mut stage = Stage::new(SIZE, 4)?;
        stage.lamp([0., 0.], 0.1, 1000., [8.; 3])?;
        let glass = Glass { albedo: Color::new(0., 0., 0., alpha), unshaded: true, ..Default::default() };
        let pane = Node::from(cuboid(Vec3::new(1., 1., 0.01))?).material(Material::new(glass));
        let id = stage.scene.add(pane);
        stage.scene[id].transform.origin = Vec3::new(0.5, 0., -2.);
        let picture = stage.draw(lens(2., 0.03), 0.)?;
        // Beside the pane, and on it: just outside of the lamp, where only a blurred one has light.
        Ok([155, 170].map(|x| i32::from(stage.at(picture.as_chunks::<4>().0, x, 90)[0])))
    };
    let [clear, dense] = [edge(0.1)?, edge(0.9)?];
    assert!(clear[0] > 200 && clear[1] > 60, "the lamp spreads behind both: {clear:?}");
    assert!(dense[0] > 200 && dense[1] < 12, "nothing on the pane is blurred: {dense:?}");
    Ok(())
}

#[test]
fn nothing_is_made_for_a_view_without_a_focus() -> Result<()> {
    let mut stage = Stage::new(SIZE, 4)?;
    stage.lamp([0., 0.], 0.1, 1000., [8.; 3])?;
    let plain = stage.draw(None, 0.)?;
    let count = stage.renderer.pipeline_count();
    // An opening of 0 is a lens of its own that blurs nothing.
    let closed = stage.draw(Some(Focus { opening: 0., ..Default::default() }), 0.)?;
    assert!(plain == closed);
    stage.draw(lens(2., 0.03), 0.)?;
    assert!(stage.renderer.pipeline_count() > count);
    assert!(stage.renderer.costs().contains(&"focus".to_owned()));
    let again = stage.draw(None, 0.)?;
    assert!(plain == again && !stage.renderer.costs().contains(&"focus".to_owned()));
    // Without perspective there is no lens.
    stage.projection = Projection::Orthographic { height: 2. };
    let [flat, same] = [None, lens(2., 0.03)].map(|focus| stage.draw(focus, 0.));
    assert!(flat? == same?);

    stage.renderer.finish_loading();
    stage.draw(lens(2., 0.03), 0.)?;
    let fault = stage.draw(Some(Focus { distance: 0., ..Default::default() }), 0.).unwrap_err();
    assert!(fault.cause.contains("focus at 0 m"), "{fault}");
    let mut other = Stage::new(SIZE, 4)?;
    other.draw(None, 0.)?;
    other.renderer.finish_loading();
    let fault = other.draw(lens(2., 0.03), 0.).unwrap_err();
    assert!(fault.cause.contains("focus") && fault.fix.contains("preload_with"), "{fault}");
    Ok(())
}
