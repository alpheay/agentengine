//! What a picture is made of, in numbers.
use agentengine_core::{Color, Result, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_render::*;

const SIZE: u32 = 33;
const CENTER: usize = (16 * SIZE + 16) as usize;

params! {struct Standard("standard"){
    albedo:Color=Color::WHITE,emission:Color=Color::BLACK,emission_energy:f32=0.,
    metallic:f32=0.,metallic_specular:f32=0.,roughness:f32=1.,normal_scale:f32=1.,
    vertex_color:bool=false,normal_enabled:bool=false,albedo_texture:Texture=white,normal_texture:Texture=white,
}}
params! {struct Unshaded("standard_unshaded"){albedo:Color=Color::WHITE,}}
params! {struct Glass("standard_glass"){albedo:Color=Color::WHITE,roughness:f32=1.,unshaded:bool=false,}}
params! {struct Mist("mist"){albedo:Color=Color::WHITE,roughness:f32=1.,unshaded:bool=false,}}
params! {struct Holes("holes"){albedo:Color=Color::WHITE,}}
params! {struct Fire("fire"){albedo:Color=Color::WHITE,}}
params! {struct Tinged("tinged"){albedo:Color=Color::WHITE,}}
params! {struct Solid("solid"){albedo:Color=Color::WHITE,}}
params! {struct Clear("soft_glass"){tint:Color=Color::WHITE,}}

/// Shaders of a game: one with holes, and one that knows nothing of `surface_exit`.
const HOLES: &str = r#"//! pass=opaque cull=none
#include "include/spatial.wgsl"
#include "include/lighting.wgsl"
struct Material { albedo: vec4f }
@group(1) @binding(0) var<storage, read> materials: array<Material>;
const FOG = false;
const DIFFUSE = DIFFUSE_LAMBERT;
const SPECULAR_LIGHT = false;
const SHADOWS = false;
struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
}
@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    return Varyings(clip_position(), DRAW, VERTEX, NORMAL);
}
@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    NORMAL = normalize(in.view_normal);
    if in.clip.x < 16.0 {
        discard;
    }
    ALBEDO = materials[MATERIAL].albedo.rgb;
    return lit();
}
"#;
const FIRE: &str = r#"//! pass=opaque
#include "include/spatial.wgsl"
struct Material { albedo: vec4f }
@group(1) @binding(0) var<storage, read> materials: array<Material>;
const FOG = false;
@vertex
fn vs(in: VertexIn) -> @builtin(position) vec4f {
    load_vertex(in);
    place_vertex();
    return clip_position();
}
@fragment
fn fs() -> @location(0) vec4f {
    return materials[MATERIAL].albedo;
}
"#;

/// A square this far away that covers the picture.
fn wall(m: Material, distance: f32) -> Result<Mesh> {
    let corner = |x: f32, y: f32| Vec3::new(x, y, -1.) * f64::from(distance);
    Mesh::single(Surface {
        positions: vec![corner(-2., -2.), corner(-2., 2.), corner(2., 2.), corner(2., -2.)],
        normals: vec![Vec3::BACK; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: Some(m),
        ..Default::default()
    })
}

struct Studio {
    gpu: Gpu,
    graph: Graph,
    renderer: Renderer,
    passes: Passes,
    view: View,
    folder: std::path::PathBuf,
}
impl Studio {
    fn new(samples: u32) -> Result<Self> {
        let test = std::thread::current().name().unwrap_or_default().replace("::", "-");
        let folder = std::env::temp_dir().join(format!("agentengine-passes-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let ends = |with: &str| HOLES.replacen("return lit();", with, 1);
        let tinged = "var c = srgb_to_linear(lit().rgb); c += 0.1; return vec4f(linear_to_srgb(c), 1.0);";
        for (name, text) in [
            ("holes.wgsl", HOLES.to_owned()),
            ("fire.wgsl", FIRE.to_owned()),
            ("tinged.wgsl", ends(tinged)),
            ("solid.wgsl", ends("var c = vec4f(lit().rgb, 0.5); c.a = 1.0; return c;")),
        ] {
            std::fs::write(folder.join(name), text)?;
        }
        // The same glass, in a picture of half the size.
        let glass = agentengine_gpu::library("standard_glass.wgsl").unwrap();
        let mist = glass.replacen("depth=read", "depth=read size=half reads=scene", 1);
        std::fs::write(folder.join("mist.wgsl"), mist)?;
        let gpu = Gpu::headless()?;
        let quality = Quality { size: [SIZE; 2], samples, shadow_size: 64, ..Default::default() };
        let mut view = View::default();
        view.environment.ambient = Color::WHITE;
        view.environment.ambient_energy = 0.5;
        Ok(Self {
            graph: Graph::new(&gpu, 0)?,
            renderer: Renderer::new(&gpu, &folder, quality)?,
            passes: Passes::default(),
            gpu,
            view,
            folder,
        })
    }
    fn draw(&mut self, scene: &Scene) -> Result<Vec<u8>> {
        self.renderer.draw(&self.gpu, &mut self.graph, scene, &self.view)?.0.wait(&self.gpu)?;
        self.renderer.read_back(&self.gpu)
    }
    fn values(&mut self, scene: &Scene, through: bool) -> Result<Values> {
        self.draw(scene)?;
        let asked = Asked { surface: true, light: true, layers: true, triangles: true, through };
        self.passes.take(&self.gpu, &self.renderer, &self.view, asked)
    }
}
impl Drop for Studio {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}
fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
}

#[test]
fn every_kind_of_surface_tells_what_it_is() -> Result<()> {
    let mut studio = Studio::new(4)?;
    // 0.5 in a color is 0.214 in light.
    let color = Color::rgb(1., 0.5, 0.);
    let standard = || Material::new(Standard { albedo: color, roughness: 0.3, metallic: 0.25, ..Default::default() });
    let one = || wall(standard(), 4.);
    let mut plain = Scene::new();
    plain.add(one()?);
    let mut copies = Scene::new();
    copies.add(MultiMesh::new(one()?, vec![Instance::default()]));
    let mut parts = Scene::new();
    parts.add(Assembly::new(vec![Part { mesh: one()?, instance: Instance::default() }])?);
    for scene in [&plain, &copies, &parts] {
        let v = studio.values(scene, false)?;
        assert_eq!(v.is[CENTER], look::KNOWN);
        assert!(near(v.albedo[CENTER], [1., 0.214, 0.]), "{:?}", v.albedo[CENTER]);
        assert!(near(v.normal[CENTER], [0., 0., 1.]), "{:?}", v.normal[CENTER]);
        assert!(near(v.surface[CENTER], [0.3, 0.25, 1.]), "{:?}", v.surface[CENTER]);
        // White light from everywhere of 0.5, whatever the color of the surface is.
        assert!(near(v.light[CENTER], [0.5; 3]), "{:?}", v.light[CENTER]);
        assert!((v.distance[CENTER] - 4.).abs() < 1e-4 && v.layers[CENTER] == 1, "{}", v.distance[CENTER]);
        // Two triangles, and a pixel belongs to one of them.
        let mut seen = v.triangles.clone();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() == 2 && seen[0] > 0 || !Passes::has_triangles(&studio.gpu), "{seen:?}");
    }

    let mut unlit = Scene::new();
    unlit.add(wall(Material::new(Unshaded { albedo: color }), 4.)?);
    let v = studio.values(&unlit, false)?;
    assert_eq!(v.is[CENTER], look::KNOWN | look::UNLIT | look::GLOWS);
    assert_eq!(v.light[CENTER], [0.; 3]);

    // The left half has a hole in it, where the wall behind is seen. A hole is no layer.
    let mut holes = Scene::new();
    holes.add(wall(Material::new(Holes { albedo: Color::WHITE }), 3.)?);
    holes.add(one()?);
    let v = studio.values(&holes, false)?;
    let (left, right) = (CENTER - 8, CENTER + 8);
    assert_eq!((v.is[left], v.is[right]), (look::KNOWN, look::KNOWN | look::BOTH));
    assert_eq!([v.distance[left], v.distance[right]].map(f32::round), [4., 3.]);
    assert!(near(v.albedo[right], [1.; 3]) && near(v.albedo[left], [1., 0.214, 0.]));
    assert_eq!(v.layers[left], 1);

    let mut fire = Scene::new();
    fire.add(wall(Material::new(Fire { albedo: Color::WHITE }), 4.)?);
    let v = studio.values(&fire, false)?;
    assert_eq!((v.is[CENTER], v.layers[CENTER], v.silent.as_slice()), (0, 1, &["fire".to_owned()][..]));
    assert_eq!(v.distance[CENTER].round(), 4.);
    Ok(())
}

/// Who counts with the color of `lit()` would make another normal of a normal. Who only has an alpha of its own does not,
/// but nobody knows any more whether it takes light.
#[test]
fn a_shader_that_changes_the_color_is_named() -> Result<()> {
    let mut studio = Studio::new(1)?;
    let mut scene = Scene::new();
    scene.add(wall(Material::new(Tinged::default()), 4.)?);
    let (v, right) = (studio.values(&scene, false)?, CENTER + 8);
    assert_eq!((v.is[right], v.normal[right], v.silent.as_slice()), (0, [0.; 3], &["tinged".to_owned()][..]));
    let mut scene = Scene::new();
    scene.add(wall(Material::new(Solid::default()), 4.)?);
    let v = studio.values(&scene, false)?;
    assert_eq!((v.is[right], v.silent.len()), (0, 0));
    assert!(near(v.normal[right], [0., 0., 1.]) && near(v.light[right], [0.5; 3]), "{:?}", v.normal[right]);
    Ok(())
}

/// What is seen through a pane does not depend on which of the numbers is asked for.
#[test]
fn glass_hides_as_much_of_each_number() -> Result<()> {
    let mut studio = Studio::new(1)?;
    let mut scene = Scene::new();
    scene.add(wall(Material::new(Standard { albedo: Color::BLACK, ..Default::default() }), 4.)?);
    let tint = Color { a: 0.25, ..Color::rgb(0.5, 0.5, 0.5) };
    let pane = wall(Material::new(Clear { tint }), 2.)?;
    let mut surface = pane.surfaces()[0].clone();
    surface.normals = vec![Vec3::RIGHT; 4];
    scene.add(Mesh::single(surface)?);
    let v = studio.values(&scene, true)?;
    let hidden = [v.albedo[CENTER][0] / 0.214, v.normal[CENTER][0], 1. - v.surface[CENTER][0]];
    assert!(near(hidden, [hidden[0]; 3]) && (0.3..0.9).contains(&hidden[0]), "{hidden:?}");
    Ok(())
}

#[test]
fn glass_is_mixed_in_only_for_who_asks() -> Result<()> {
    let mut half = Color::WHITE;
    half.a = 0.5;
    for glass in [
        Material::new(Glass { albedo: half, ..Default::default() }),
        Material::new(Mist { albedo: half, ..Default::default() }),
    ] {
        let mut studio = Studio::new(1)?;
        let mut scene = Scene::new();
        scene.add(wall(Material::new(Standard { albedo: Color::BLACK, ..Default::default() }), 4.)?);
        scene.add(wall(glass, 2.)?);
        let (solid, through) = (studio.values(&scene, false)?, studio.values(&scene, true)?);
        assert!(near(solid.albedo[CENTER], [0.; 3]), "{:?}", solid.albedo[CENTER]);
        assert!(near(through.albedo[CENTER], [0.5; 3]), "{:?}", through.albedo[CENTER]);
        // It writes no depth, but each of them is a layer.
        assert_eq!([&solid, &through].map(|v| (v.distance[CENTER].round(), v.layers[CENTER])), [(4., 2); 2]);
    }
    Ok(())
}

/// Whoever does not ask pays nothing, and the picture is the same before and after.
#[test]
fn nothing_is_compiled_before_somebody_asks() -> Result<()> {
    let mut studio = Studio::new(4)?;
    let mut scene = Scene::new();
    scene.add(wall(Material::new(Standard { albedo: Color::rgb(0.2, 0.6, 0.9), ..Default::default() }), 4.)?);
    let first = studio.draw(&scene)?;
    let made = studio.gpu.pipelines_made();
    assert_eq!(studio.draw(&scene)?, first);
    assert_eq!(studio.gpu.pipelines_made(), made);
    studio.values(&scene, true)?;
    let asked = studio.gpu.pipelines_made();
    assert!((made + 2..=made + 3).contains(&asked), "{} more", asked - made);
    studio.values(&scene, true)?;
    assert_eq!(studio.gpu.pipelines_made(), asked);
    assert_eq!(studio.draw(&scene)?, first);
    Ok(())
}

/// `Passes` lives longer than a text of a shader, and the bindings of the next one are the same.
#[test]
fn an_edited_shader_shows_in_the_passes() -> Result<()> {
    let mut studio = Studio::new(1)?;
    let mut scene = Scene::new();
    scene.add(wall(Material::new(Holes { albedo: Color::rgb(1., 0., 0.) }), 4.)?);
    let right = CENTER + 8;
    assert_eq!(studio.values(&scene, false)?.albedo[right], [1., 0., 0.]);
    let file = studio.folder.join("holes.wgsl");
    std::fs::write(&file, HOLES.replacen("albedo.rgb", "albedo.bgr", 1))?;
    studio.renderer.reload(&studio.gpu, &scene, &studio.view)?;
    assert_eq!(studio.values(&scene, false)?.albedo[right], [0., 0., 1.]);
    Ok(())
}
