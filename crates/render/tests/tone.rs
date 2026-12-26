//! Scenes that are drawn as light, and the curves that make a picture of it.
use agentengine_core::{Color, Result, Transform3D, Vec3, Vec4};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::{
    library::{Glass, Grade, Standard, Unshaded, cuboid},
    *,
};
use std::path::PathBuf;

/// A solid surface of a game: what falls on it bends towards white, without a tone too.
params! {struct Paint("soft") {
    unshaded: bool = false, normal_scale: f32 = 1., alone: bool = true,
    tint: Vec4 = Vec4::new(1., 1., 1., 0.), surface: Vec4 = Vec4::new(0., 1., 0., 0.),
    albedo_texture: Texture = white, normal_texture: Texture = white, metal_texture: Texture = white,
}}

const SIZE: usize = 32;
const NEUTRAL: Range = Range::Scene { tone: Tone::Neutral, exposure: 0. };
const AGX: Range = Range::Scene { tone: Tone::Agx, exposure: 0. };

struct Stage {
    gpu: Gpu,
    renderer: Renderer,
}
impl Stage {
    fn new(shaders: &str, samples: u32) -> Result<Self> {
        let gpu = Gpu::headless()?;
        let quality = Quality { size: [SIZE as u32; 2], samples, shadow_size: 64, ..Default::default() };
        let renderer = Renderer::new(&gpu, shaders, quality)?;
        Ok(Self { gpu, renderer })
    }
    fn draw(&mut self, scene: &Scene, environment: &Environment) -> Result<Vec<u8>> {
        let mut view = View { environment: environment.clone(), ..Default::default() };
        view.camera.origin = [0., 0., 2.];
        self.renderer.draw(&self.gpu, &mut Graph::new(&self.gpu, 0)?, scene, &view)?.0.wait(&self.gpu)?;
        self.renderer.read_back(&self.gpu)
    }
    /// The middle of a picture that this material fills.
    fn color(&mut self, material: Material, environment: &Environment) -> Result<[i32; 3]> {
        let mut scene = Scene::new();
        scene.add(Node::from(cuboid(Vec3::new(9., 9., 0.1))?).material(material));
        Ok(middle(&self.draw(&scene, environment)?))
    }
}
fn middle(picture: &[u8]) -> [i32; 3] {
    let at = (SIZE * SIZE / 2 + SIZE / 2) * 4;
    [0, 1, 2].map(|i| i32::from(picture[at + i]))
}
fn within(range: Range) -> Environment {
    Environment { range, ..Default::default() }
}
/// It shines with this light. The colors of a material are written in sRGB.
fn glowing(r: f32, g: f32, b: f32, strength: f32) -> Material {
    Material::new(Unshaded { albedo: Color::new(r * strength, g * strength, b * strength, 1.).linear_to_srgb() })
}

/// What a shop sells has to have its own color in the picture. No part of these is above 231, where the curve begins.
/// Materials read their colors with a formula that makes very dark ones up to 4 darker, in both ranges.
#[test]
fn neutral_keeps_the_color_of_a_product_under_white_light() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    let mut lit = Environment { ambient_energy: 0., ..within(NEUTRAL) };
    // It shines from where the camera is.
    lit.sun = Some(Directional::default());
    for written in ["#c8102e", "#1d428a", "#00843d", "#e6b800", "#808080", "#202020", "#e6e6e6"] {
        let albedo = Color::from_string(written, Color::WHITE);
        let wanted = [albedo.r, albedo.g, albedo.b].map(|v| (v * 255.).round() as i32);
        for (material, environment) in [
            (Material::new(Unshaded { albedo }), &within(NEUTRAL)),
            (Material::new(Standard { albedo, metallic_specular: 0., ..Default::default() }), &lit),
        ] {
            let shown = stage.color(material, environment)?;
            let apart = shown.iter().zip(wanted).map(|(a, b)| (a - b).abs()).max();
            assert!(apart <= Some(4), "{written}: {shown:?} instead of {wanted:?}");
        }
    }
    // Nothing throws back more light than it gets, whatever a color says that has grown at the edge of a triangle.
    let [white, more] = [1., 9.]
        .map(|v| stage.color(Material::new(Standard { albedo: Color::rgb(v, v, v), ..Default::default() }), &lit));
    assert_eq!(white?, more?);
    Ok(())
}

/// The angle on the wheel of colors, and how far from white.
fn wheel([r, g, b]: [i32; 3]) -> (f32, f32) {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    let angle = (3f32.sqrt() * (g - b)).atan2(2. * r - g - b).to_degrees();
    let most = r.max(g).max(b);
    (angle, (most - r.min(g).min(b)) / most)
}

#[test]
fn agx_turns_strong_light_white_and_keeps_its_hue() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    for (name, r, g, b) in [("red", 1., 0.02, 0.02), ("green", 0.02, 1., 0.02), ("blue", 0.02, 0.02, 1.)] {
        let mut shown = vec![];
        for strength in [0.5, 1., 2., 4., 8., 16.] {
            shown.push(stage.color(glowing(r, g, b, strength), &within(AGX))?);
        }
        let (hue, pale): (Vec<_>, Vec<_>) = shown.iter().map(|color| wheel(*color)).unzip();
        assert!(pale.is_sorted_by(|a, b| a > b) && pale[5] < 0.35, "{name}: {shown:?} {pale:?}");
        let turned = hue.iter().map(|h| ((h - hue[0] + 540.) % 360. - 180.).abs()).fold(0., f32::max);
        assert!(turned < 12., "{name}: {shown:?} {hue:?}");
        // Each step is brighter, so nothing has reached an end.
        assert!(shown.is_sorted_by_key(|c| c.iter().sum::<i32>()), "{name}: {shown:?}");
    }
    // Without a curve the light only gets stuck.
    let stuck = [4., 16.].map(|s| stage.color(glowing(1., 0.02, 0.02, s), &Environment::default()));
    let [a, b] = stuck;
    assert!((a?[0] - b?[0]).abs() <= 20);
    Ok(())
}

#[test]
fn an_exposure_is_only_more_light() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    for tone in [Tone::Agx, Tone::Neutral] {
        let brighter = stage.color(glowing(0.4, 0.2, 0.1, 1.), &within(Range::Scene { tone, exposure: 2. }))?;
        let stronger = stage.color(glowing(0.4, 0.2, 0.1, 4.), &within(Range::Scene { tone, exposure: 0. }))?;
        assert!(brighter.iter().zip(stronger).all(|(a, b)| (a - b).abs() <= 2), "{brighter:?} {stronger:?}");
    }
    let fault = stage.draw(&Scene::new(), &within(Range::Scene { tone: Tone::Agx, exposure: 99. })).unwrap_err();
    assert!(fault.to_string().contains("exposure"), "{fault}");
    Ok(())
}

/// A target of light holds the sum of what falls on a thing and what it shines itself. A lamp has to glow as it does
/// without a tone, and white paint in the sun as little.
#[test]
fn a_lamp_glows_with_a_tone_as_it_does_without() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    let black = Material::new(Unshaded { albedo: Color::BLACK });
    // The glow on a dark spot before a wide lamp, and the halo beside a small one.
    for (name, size, beside, lens) in [
        ("glow", 9., 0, Grade { glow: 1., threshold: 0.92, ..Default::default() }),
        ("halo", 0.4, 6, Grade { halo: 1., ..Default::default() }),
    ] {
        let mut scene = Scene::new();
        let id = scene.add(cuboid(Vec3::new(size, size, 0.1))?);
        let spot = cuboid(Vec3::new(0.12, 0.12, 0.1))?;
        scene.add(
            Node::from(spot).material(black.clone()).at(Transform3D::IDENTITY.translated(Vec3::new(0.05, -0.05, 0.1))),
        );
        let mut both = |material: Material, light| -> Result<[i32; 2]> {
            scene[id].material_override = Some(material);
            let mut shown = [0; 2];
            for (shown, range) in shown.iter_mut().zip([Range::Display, NEUTRAL]) {
                let mut environment = Environment { ambient_energy: light, halo: lens.halo > 0., ..within(range) };
                (environment.ambient, environment.background) = (Color::WHITE, Color::BLACK);
                environment.lens = Some(Material::new(lens.clone()));
                *shown = i32::from(stage.draw(&scene, &environment)?[(SIZE / 2 * SIZE + SIZE / 2 + beside) * 4]);
            }
            Ok(shown)
        };
        for lamp in [glowing(1., 1., 1., 2.), glowing(1., 0.8, 0.5, 2.), glowing(1., 1., 1., 16.)] {
            let [display, light] = both(lamp, 1.)?;
            assert!(display > 10 && light >= display - 2, "{name}: {display} and {light}");
        }
        let [display, light] = both(glowing(1., 1., 1., 1.5), 1.)?;
        assert!(light * 2 > display, "{name}: {display} and {light}");
        for sun in [1., 1.2] {
            let [display, light] = both(Material::new(Paint::default()), sun)?;
            assert!((light - display).abs() <= 5, "{name} in a light of {sun}: {display} and {light}");
        }
    }
    Ok(())
}

/// Its color is written in sRGB, and the energy counts in light.
#[test]
fn the_energy_of_an_emission_is_light() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    let environment = within(Range::Scene { tone: Tone::Agx, exposure: -3. });
    for energy in [1., 4., 16.] {
        let emission = Color::new(1., 0.6, 0.2, 1.).linear_to_srgb();
        let own = Standard { albedo: Color::BLACK, emission, emission_energy: energy, ..Default::default() };
        let shown = stage.color(Material::new(own), &environment)?;
        let wanted = stage.color(glowing(1., 0.6, 0.2, energy), &environment)?;
        assert!(shown.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 2), "{energy}: {shown:?} for {wanted:?}");
    }
    Ok(())
}

/// Something endless in one pixel would otherwise go everywhere with the glow.
#[test]
fn light_without_an_end_stays_where_it_is() -> Result<()> {
    let mut scene = Scene::new();
    let id = scene.add(cuboid(Vec3::ONE * 0.3)?);
    let mut environment = within(AGX);
    environment.halo = true;
    environment.lens = Some(Material::new(Grade { glow: 0.5, halo: 0.5, ..Default::default() }));
    for samples in [1, 4] {
        let mut stage = Stage::new("no folder", samples)?;
        let mut pictures = vec![];
        for strength in [1e6, f32::INFINITY, f32::NAN] {
            scene[id].material_override = Some(glowing(1., 1., 1., strength));
            pictures.push(stage.draw(&scene, &environment)?);
        }
        assert!(middle(&pictures[0])[0] > 250);
        assert!(pictures[0] == pictures[1], "endless is as much as there can be");
        assert!(pictures[2].chunks(4).all(|p| p[3] == 255) && middle(&pictures[2])[0] < 10, "no number is no light");
    }
    Ok(())
}

#[test]
fn a_clear_background_stays_clear() -> Result<()> {
    let mut stage = Stage::new("no folder", 4)?;
    let mut scene = Scene::new();
    let pane = scene.add(Node::from(cuboid(Vec3::new(1., 9., 0.1))?).at(Transform3D::IDENTITY));
    let mut environment = within(NEUTRAL);
    environment.background = Color::from([0.; 4]);
    for (material, low, high) in [
        (glowing(1., 0.2, 0.1, 3.), 255, 255),
        (
            Material::new(Glass { albedo: Color::new(0.2, 0.4, 0.8, 0.5), unshaded: true, ..Default::default() }),
            90,
            200,
        ),
    ] {
        scene[pane].material_override = Some(material);
        let picture = stage.draw(&scene, &environment)?;
        let alpha = |x: usize| picture[(SIZE * SIZE / 2 + x) * 4 + 3];
        assert_eq!(alpha(0), 0);
        assert!((low..=high).contains(&alpha(SIZE / 2)), "{}", alpha(SIZE / 2));
        assert!(picture.chunks(4).all(|p| p[..3].iter().all(|v| *v <= p[3])), "colors are multiplied with their alpha");
    }
    Ok(())
}

params! {struct Loud("loud"){pad:f32=0.}}
params! {struct Quiet("quiet"){pad:f32=0.}}
params! {struct Raw("raw"){pad:f32=0.}}
params! {struct Frost("frost"){pad:f32=0.}}
params! {struct Tinged("tinged"){pad:f32=0.}}
params! {struct TingedLight("tinged_light"){pad:f32=0.}}

#[test]
fn a_shader_of_a_game_says_what_it_needs_for_a_tone() -> Result<()> {
    let folder: PathBuf = std::env::temp_dir().join(format!("agentengine-tone-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let own = agentengine_gpu::library("standard_unshaded.wgsl").unwrap();
    let own = own.replacen("    albedo: vec4f,", "    pad: f32,", 1);
    let ends = |with: &str| {
        let text = own.replacen("ALBEDO = materials[MATERIAL].albedo.rgb;", "ALBEDO = vec3f(0.2);", 1);
        text.replacen("return unlit();", with, 1)
    };
    std::fs::write(folder.join("loud.wgsl"), ends("return vec4f(linear_to_srgb(ALBEDO), 1.0);"))?;
    std::fs::write(folder.join("quiet.wgsl"), ends("return vec4f(light_to_scene(ALBEDO), 1.0);"))?;
    // They go on with the color of unlit(), the first in sRGB and the second in light.
    let more = "c += vec3f(0.2, 0.0, 0.0);";
    let text = format!("var c = srgb_to_linear(unlit().rgb); {more} return vec4f(linear_to_srgb(c), 1.0);");
    std::fs::write(folder.join("tinged.wgsl"), ends(&text))?;
    let text = format!("var s = unlit_surface(); var c = s.color; {more} s.color = c; return surface_exit(s);");
    std::fs::write(folder.join("tinged_light.wgsl"), ends(&text))?;
    let post = |read: &str| {
        format!(
            "//! pass=post\n#include \"include/canvas.wgsl\"\nstruct Material {{ pad: f32 }}\n@group(1) @binding(0) \
             var<storage, read> materials: array<Material>;\nfn fragment() {{ COLOR = vec4f({read}.rgb, 1.0); }}\n"
        )
    };
    std::fs::write(folder.join("raw.wgsl"), post("textureLoad(scene_color_texture, vec2i(FRAGCOORD.xy), 0)"))?;
    std::fs::write(folder.join("frost.wgsl"), post("scene_color(UV)"))?;
    let mut stage = Stage::new(&folder.to_string_lossy(), 1)?;
    let plain = stage.color(Material::new(Loud::default()), &Environment::default())?;
    assert_eq!(plain, stage.color(Material::new(Quiet::default()), &Environment::default())?);
    let shown = stage.color(Material::new(Quiet::default()), &within(NEUTRAL))?;
    assert!(shown.iter().zip(plain).all(|(a, b)| (a - b).abs() <= 2), "{shown:?} {plain:?}");
    let [plain, light] =
        [Range::Display, NEUTRAL].map(|range| stage.color(Material::new(TingedLight::default()), &within(range)));
    let (plain, light) = (plain?, light?);
    assert!(light.iter().zip(plain).all(|(a, b)| (a - b).abs() <= 2), "{light:?} {plain:?}");
    let with = |lens: Material| Environment { lens: Some(lens), ..within(NEUTRAL) };
    let through = stage.color(Material::new(Quiet::default()), &with(Material::new(Frost::default())))?;
    assert!(through.iter().zip(shown).all(|(a, b)| (a - b).abs() <= 1), "{through:?} {shown:?}");
    for (name, material, environment, fix) in [
        ("loud", Material::new(Loud::default()), within(NEUTRAL), "light_to_scene"),
        ("tinged", Material::new(Tinged::default()), within(NEUTRAL), "surface_exit"),
        ("raw", Material::new(Quiet::default()), with(Material::new(Raw::default())), "scene_color"),
    ] {
        let fault = stage.color(material, &environment).unwrap_err();
        assert!(fault.cause.contains(name) && fault.file.contains(name) && fault.fix.contains(fix), "{fault}");
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

/// The others are made for a view that asks, and go on being the same.
#[test]
fn only_a_view_with_a_tone_makes_pipelines_for_it() -> Result<()> {
    let mut stage = Stage::new("no folder", 1)?;
    let mut scene = Scene::new();
    scene.add(Node::from(cuboid(Vec3::ONE)?).material(glowing(0.3, 0.2, 0.1, 1.)));
    let before = stage.draw(&scene, &Environment::default())?;
    let made = stage.renderer.pipeline_count();
    stage.draw(&scene, &within(AGX))?;
    let more = stage.renderer.pipeline_count();
    assert!(more > made);
    stage.draw(&scene, &within(NEUTRAL))?;
    assert_eq!(stage.renderer.pipeline_count(), more, "a curve is a number");
    assert!(before == stage.draw(&scene, &Environment::default())?);
    Ok(())
}

/// In play there is no time to make any: a view that was loaded needs none, and another says what to load.
#[test]
fn a_tone_is_loaded_before_play() -> Result<()> {
    let mut scene = Scene::new();
    scene.add(Node::from(cuboid(Vec3::ONE)?).material(glowing(0.3, 0.2, 0.1, 4.)));
    let glass = Glass { albedo: Color::new(0.2, 0.4, 0.8, 0.5), ..Default::default() };
    scene.add(Node::from(cuboid(Vec3::new(9., 0.2, 1.2))?).material(Material::new(glass)));
    let with = |range| Environment {
        halo: true,
        lens: Some(Material::new(Grade { glow: 0.5, halo: 0.5, ..Default::default() })),
        ..within(range)
    };
    for loaded in [Range::Display, AGX] {
        let mut stage = Stage::new("no folder", 4)?;
        stage.draw(&scene, &with(loaded))?;
        let made = stage.renderer.pipeline_count();
        stage.renderer.finish_loading();
        stage.draw(&scene, &with(loaded))?;
        assert_eq!(stage.renderer.pipeline_count(), made);
        if loaded == Range::Display {
            let fault = stage.draw(&scene, &with(NEUTRAL)).unwrap_err();
            assert!(fault.cause.contains("range") && fault.fix.contains("tone"), "{fault}");
        } else {
            stage.draw(&scene, &with(NEUTRAL))?;
        }
    }
    Ok(())
}
