//! Light that spreads before the curve, and what belongs to the picture after it: a table of colors and grain.
use agentengine_core::{Color, Result, Vec3, Vec4};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Grade, Unshaded, cuboid},
    *,
};

const NEUTRAL: Range = Range::Scene { tone: Tone::Neutral, exposure: 0. };
/// Metres that the height of a whole picture shows.
const HEIGHT: f64 = 2.7;

struct Stage {
    gpu: Gpu,
    scene: Scene,
    renderer: Renderer,
    size: [u32; 2],
    /// What the view shows, if it is not everything.
    projection: Projection,
    background: Color,
}
impl Stage {
    fn new(size: [u32; 2]) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size, shadow_size: 64, ..Default::default() };
        let renderer = Renderer::new(&gpu, "no folder", quality)?;
        let projection = Projection::Orthographic { height: HEIGHT };
        let background = Color::rgb(0.2, 0.2, 0.2);
        Ok(Self { gpu, scene: Scene::new(), renderer, size, projection, background })
    }
    /// A square that shines with this light, so many metres wide.
    fn lamp(&mut self, at: [f32; 2], wide: f32, light: [f32; 3]) -> Result<NodeId> {
        let albedo = Color::new(light[0], light[1], light[2], 1.).linear_to_srgb();
        let lamp = Node::from(cuboid(Vec3::new(wide, wide, 0.02))?).material(Material::new(Unshaded { albedo }));
        let id = self.scene.add(lamp);
        self.scene[id].transform.origin = Vec3::new(at[0], at[1], 0.);
        Ok(id)
    }
    fn draw(&mut self, bloom: Option<Bloom>, range: Range, grade: Grade) -> Result<Vec<u8>> {
        let mut view = View { projection: self.projection, ..Default::default() };
        view.camera.origin = [0., 0., 2.];
        view.environment = Environment {
            background: self.background,
            lens: Some(Material::new(grade)),
            range,
            bloom,
            ..view.environment.clone()
        };
        let mut graph = Graph::new(&self.gpu, 0)?;
        self.renderer.draw(&self.gpu, &mut graph, &self.scene, &view)?.0.wait(&self.gpu)?;
        self.renderer.read_back(&self.gpu)
    }
    /// The light of each pixel. No picture has room for that of a lamp and that of its surroundings, so several do.
    fn light(&mut self, bloom: Option<Bloom>) -> Result<Vec<[f32; 3]>> {
        let mut all = vec![[0f32; 3]; (self.size[0] * self.size[1]) as usize];
        for stops in [-12., -9., -6., -3., 0., 2., 4.] {
            let picture = self.draw(bloom, NEUTRAL, Grade { exposure: stops, ..Default::default() })?;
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
    fn at(&self, light: &[[f32; 3]], x: u32, y: u32) -> [f32; 3] {
        light[(y * self.size[0] + x) as usize]
    }
}
fn mean(light: &[[f32; 3]]) -> [f32; 3] {
    [0, 1, 2].map(|i| light.iter().map(|one| one[i]).sum::<f32>() / light.len() as f32)
}
fn spread(strength: f32) -> Option<Bloom> {
    Some(Bloom { strength, ..Default::default() })
}

#[test]
fn light_spreads_and_none_gets_lost_or_added() -> Result<()> {
    let mut stage = Stage::new([240, 135])?;
    // In the middle, at the edge, and one that is brighter than what may spread.
    stage.lamp([0., 0.], 0.2, [20., 10., 5.])?;
    stage.lamp([2.35, 0.4], 0.3, [2., 4., 8.])?;
    stage.lamp([-1.5, -1.], 0.1, [900., 900., 900.])?;
    let plain = stage.light(None)?;
    let dark = stage.at(&plain, 120, 40)[0];
    let mut last = dark;
    for bloom in [
        Bloom { strength: 0.1, ..Default::default() },
        Bloom { strength: 0.3, ..Default::default() },
        Bloom { strength: 1., ..Default::default() },
        Bloom { strength: 0.3, halation: 1., ..Default::default() },
        Bloom { strength: 0., halation: 1., ..Default::default() },
    ] {
        let light = stage.light(Some(bloom))?;
        let apart = mean(&light).iter().zip(mean(&plain)).map(|(a, b)| (a / b - 1.).abs()).fold(0., f32::max);
        assert!(apart < 0.02, "{bloom:?}: {:?} instead of {:?}", mean(&light), mean(&plain));
        if bloom.halation == 0. {
            let beside = stage.at(&light, 120, 40)[0];
            assert!(beside > last, "{bloom:?}: {beside} after {last}");
            last = beside;
        }
    }
    Ok(())
}

/// Where the film has a red ring, and only something dark shows it.
#[test]
fn halation_is_a_red_ring_around_a_white_light() -> Result<()> {
    let mut stage = Stage::new([480, 270])?;
    stage.lamp([0., 0.], 0.3, [12.; 3])?;
    let plain = stage.light(None)?;
    let light = stage.light(Some(Bloom { strength: 0., halation: 1., part: 1. }))?;
    // The lamp ends 15 pixels from the middle.
    let [near, far] = [17, 80].map(|right| {
        let (now, before) = (stage.at(&light, 240 + right, 135), stage.at(&plain, 240 + right, 135));
        [0, 1, 2].map(|i| now[i] - before[i])
    });
    println!("{near:?} {far:?}");
    assert!(near[0] > 0.07 && near[0] > 3. * near[1] && near[1] > 3. * near[2], "{near:?}");
    assert!(far.iter().all(|v| v.abs() < 0.002), "{far:?}");
    Ok(())
}

/// Something as bright as the sun in a mirror and as small as a pixel. While the camera moves by a tenth of a pixel the
/// samples hit more or less of it, and no part of the picture may jump for that.
#[test]
fn a_spark_does_not_light_up_the_picture_from_one_moment_to_the_next() -> Result<()> {
    let mut stage = Stage::new([240, 136])?;
    let pixel = HEIGHT as f32 / 136.;
    for wide in [1., 1.5] {
        let spark = stage.lamp([0., 0.], wide * pixel, [1000.; 3])?;
        let mut around = vec![];
        for step in 0..12 {
            stage.scene[spark].transform.origin = Vec3::new(step as f32 * 0.1 * pixel, 0.03 * pixel, 0.);
            let light = stage.light(spread(0.1))?;
            around.push(stage.at(&light, 132, 68)[0]);
        }
        stage.scene.remove(spark);
        let jump = around.windows(2).map(|two| (two[1] / two[0]).ln().abs()).fold(0., f32::max);
        let most = around.iter().copied().fold(0., f32::max);
        assert!(jump < 0.15 && most < 0.07, "{wide}: {jump} from one moment to the next: {around:?}");
    }
    Ok(())
}

#[test]
fn light_spreads_equally_far_in_every_resolution_and_in_a_part() -> Result<()> {
    let bloom = Bloom { strength: 0.4, halation: 0.5, part: 1. };
    let fill = |stage: &mut Stage| -> Result<()> {
        stage.lamp([0., 0.], 0.2, [20., 14., 8.])?;
        stage.lamp([1.6, -0.7], 0.4, [3., 4., 6.])?;
        Ok(())
    };
    let mut small = Stage::new([480, 270])?;
    fill(&mut small)?;
    let usual = small.light(Some(bloom))?;
    let mut large = Stage::new([960, 540])?;
    fill(&mut large)?;
    let fine = large.light(Some(bloom))?;
    // The right half of the large one, with some of what is around it.
    let (corner, size) = ([384, 128], [576, 412]);
    let mut part = Stage::new(size)?;
    fill(&mut part)?;
    part.projection = large.projection.part([960., 540.], corner.map(f64::from), size.map(f64::from));
    let cut = part.light(Some(Bloom { part: size[1] as f32 / 540., ..bloom }))?;
    for [x, y] in [[262, 135], [280, 135], [320, 150], [380, 200], [440, 180], [470, 260]] {
        let seen = small.at(&usual, x, y);
        // The middle of four pixels is a pixel of the small one.
        let four = [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[i, j]| large.at(&fine, 2 * x + i, 2 * y + j));
        let same = [0, 1, 2].map(|i| four.iter().map(|one| one[i]).sum::<f32>() / 4.);
        let own = part.at(&cut, 2 * x - corner[0], 2 * y - corner[1]);
        for (name, a, b, most) in [("resolution", seen, same, 0.1), ("part", own, four[0], 0.06)] {
            let apart = a.iter().zip(b).map(|(a, b)| (a / b - 1.).abs()).fold(0., f32::max);
            assert!(apart < most, "{name} at {x} {y}: {a:?} and {b:?}, {apart}");
        }
    }
    Ok(())
}

#[test]
fn a_view_without_it_pays_nothing() -> Result<()> {
    let mut stage = Stage::new([64, 64])?;
    stage.lamp([0., 0.], 0.5, [4.; 3])?;
    let grade = Grade { glow: 0.5, threshold: 0.9, halo: 0.5, ..Default::default() };
    let plain = stage.draw(None, NEUTRAL, grade.clone())?;
    let made = stage.gpu.pipelines_made();
    // Without a strength, and in the range of the display, it is as if it were not there.
    assert!(plain == stage.draw(spread(0.), NEUTRAL, grade.clone())?);
    stage.draw(spread(0.5), Range::Display, grade.clone())?;
    let display = stage.gpu.pipelines_made();
    let with = stage.draw(spread(0.5), NEUTRAL, grade.clone())?;
    assert_eq!(stage.gpu.pipelines_made() - display, 3);
    // It takes the place of the glow and the halo.
    assert!(with != plain && with == stage.draw(spread(0.5), NEUTRAL, Grade { glow: 0., halo: 0., ..grade.clone() })?);
    assert!(plain == stage.draw(None, NEUTRAL, grade.clone())?, "switched off, everything is as before");
    println!("{made} pipelines before");
    for wrong in [spread(2.), spread(f32::NAN), Some(Bloom { part: 0., ..Default::default() })] {
        assert!(stage.draw(wrong, NEUTRAL, grade.clone()).unwrap_err().cause.contains("bloom"));
    }
    stage.renderer.finish_loading();
    stage.draw(spread(0.2), NEUTRAL, grade)?;
    Ok(())
}

/// A table that takes the red, green and blue of a color from these places in it. Half floats say 0 and 1.
fn table(size: u32, from: [usize; 3]) -> Result<Texture> {
    let half = |v: u32| match v {
        0 => 0u16,
        v if v == size - 1 => 0x3c00,
        _ => 0x3800,
    };
    let mut bytes = Vec::new();
    for (b, g, r) in (0..size).flat_map(|b| (0..size).flat_map(move |g| (0..size).map(move |r| (b, g, r)))) {
        let [red, green, blue] = from.map(|i| [r, g, b][i]);
        bytes.extend([red, green, blue, size - 1].map(half).into_iter().flat_map(u16::to_le_bytes));
    }
    Texture::new(Pixels { size: [size; 3], kind: TextureKind::D3, format: Format::Rgba16Float, bytes })
}

#[test]
fn a_table_gives_every_color_another_one_at_the_end() -> Result<()> {
    let mut stage = Stage::new([32, 32])?;
    stage.lamp([0., 0.], 9., [0.6, 0.2, 0.05])?;
    let middle = |picture: &[u8]| <[u8; 3]>::try_from(&picture[(16 * 32 + 16) * 4..][..3]).unwrap();
    let plain = middle(&stage.draw(None, NEUTRAL, Grade::default())?);
    for size in [2, 3] {
        // Red becomes green, green blue, and blue red.
        let grade = Grade { lut: table(size, [2, 0, 1])?, lut_size: size as f32, ..Default::default() };
        let [r, g, b] = middle(&stage.draw(None, NEUTRAL, grade.clone())?);
        let apart = [g, b, r].iter().zip(plain).map(|(a, b)| a.abs_diff(b)).max();
        assert!(apart <= Some(1), "{size}: {plain:?} became {r} {g} {b}");
        // In the range of the display nothing has it.
        let shown = stage.draw(None, Range::Display, grade)?;
        assert!(shown == stage.draw(None, Range::Display, Grade::default())?);
    }
    // For a table with a curve of its own: the light of 0.18 is 0.4136 in ACEScct, and white is 0.5548.
    for (light, wanted) in [(0.18f32, 0.4136), (1., 0.5548), (0.001, 0.0834)] {
        let mut stage = Stage::new([32, 32])?;
        stage.lamp([0., 0.], 9., [light; 3])?;
        let log = Range::Scene { tone: Tone::Log, exposure: 0. };
        let shown = middle(&stage.draw(None, log, Grade::default())?);
        assert!(shown.iter().all(|v| (f32::from(*v) - wanted * 255.).abs() < 3.), "{light}: {shown:?}");
    }
    Ok(())
}

/// Light beside a lamp covers nothing of a clear background, and has a color all the same.
#[test]
fn a_table_keeps_light_before_a_clear_background() -> Result<()> {
    let mut stage = Stage::new([64, 64])?;
    stage.background = Color::TRANSPARENT;
    stage.lamp([0., 0.], 0.5, [16., 8., 4.])?;
    for (bloom, halo) in [(spread(0.5), 0.), (None, 1.)] {
        let grade = Grade { halo, ..Default::default() };
        let plain = stage.draw(bloom, NEUTRAL, grade.clone())?;
        let same = Grade { lut: table(2, [0, 1, 2])?, lut_size: 2., ..grade };
        let shown = stage.draw(bloom, NEUTRAL, same)?;
        let beside = (32 * 64 + 44) * 4;
        assert!(plain[beside] > 20 && plain[beside + 3] == 0, "{:?}", &plain[beside..beside + 4]);
        let apart = shown.iter().zip(&plain).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(apart <= Some(2), "{apart:?}: {:?} and {:?}", &plain[beside..beside + 4], &shown[beside..beside + 4]);
    }
    Ok(())
}

#[test]
fn grain_belongs_to_the_moment_and_to_the_place() -> Result<()> {
    let mut stage = Stage::new([64, 64])?;
    stage.lamp([0., 0.], 9., [0.18; 3])?;
    let grain = |tick: f32, part: Vec4| Grade { grain: 0.5, tick, part, ..Default::default() };
    let all = Vec4::new(0., 0., 1., 1.);
    let plain = stage.draw(None, NEUTRAL, Grade::default())?;
    let first = stage.draw(None, NEUTRAL, grain(7., all))?;
    assert!(first == stage.draw(None, NEUTRAL, grain(7., all))? && first != stage.draw(None, NEUTRAL, grain(8., all))?);
    let apart: Vec<f32> = first.iter().zip(&plain).step_by(4).map(|(a, b)| f32::from(*a) - f32::from(*b)).collect();
    let mean = apart.iter().sum::<f32>() / apart.len() as f32;
    let wide = (apart.iter().map(|v| v * v).sum::<f32>() / apart.len() as f32).sqrt();
    assert!(mean.abs() < 1. && (4. ..20.).contains(&wide), "{mean} {wide}");
    // The lower right quarter of a picture that is twice as large, whose upper left quarter was this.
    let quarter = stage.draw(None, NEUTRAL, grain(7., Vec4::new(0.25, 0.25, 0.5, 0.5)))?;
    let place = |x: usize, y: usize| (y * 64 + x) * 4;
    for (x, y) in [(0, 0), (5, 9), (31, 31)] {
        assert_eq!(quarter[place(x, y)], first[place(x + 32, y + 32)], "{x} {y}");
    }
    Ok(())
}
