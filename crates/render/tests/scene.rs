use agentengine_core::{Basis, Color, Result, Transform3D, Vec3, Vec4};
use agentengine_render::*;
params! {pub struct Ground("ground"){
    wetness:f32=0.,tint:Color=Color::WHITE,detail:Texture=white,scars:[Vec4;2]=[Vec4::ZERO;2],
}}
params! {struct Sky("sky"){clouds:Texture=black}}
const SOURCE: &str = "//! pass=opaque shadow=own
//! variant=DRY wetness=0 tint.w=1
//! variant=WET wetness=1
//! variant=DAMP wetness=0.5
override DRY:bool=false;
override WET:bool=false;
override DAMP:bool=false;
struct Material {scars:array<vec4f,2>,tint:vec4f,wetness:f32}
@group(1) @binding(4) var<storage,read> materials:array<Material>;
@group(1) @binding(2) var detail:texture_2d<f32>;";
fn triangle() -> Result<Mesh> {
    Mesh::single(Surface {
        positions: vec![Vec3::ZERO, Vec3::UP, Vec3::RIGHT],
        material: Some(Material::new(Ground::default())),
        ..Default::default()
    })
}
#[test]
fn typed_parameters_and_variants() -> Result<()> {
    let mut shaders = Shaders::default();
    let s = shaders.register::<Ground>(SOURCE)?;
    assert!(s.state.own_shadow);
    assert_eq!(s.select(|_, _| Some(1.)).map(|v| v.name.as_str()), Some("WET"));
    assert!(s.select(|_, _| None).is_none());
    shaders.register::<Ground>(SOURCE)?;
    params! {struct Incomplete("ground"){wetness:f32=0.}}
    assert!(shaders.register::<Incomplete>(SOURCE).is_err());
    assert!(shaders.register::<Ground>(&SOURCE.replace("wetness=1", "wetness=2")).is_err());
    assert_eq!(shaders.iter().count(), 1);
    assert_eq!(shaders.get("ground").unwrap().source, SOURCE);
    for invalid in ["wrong=1", "wetness.x=1", "tint=1", "tint.xy=1", "tint.b=1", "tint.y=NaN", "wetness=1 wetness=2"] {
        assert!(Shaders::default().register::<Ground>(&SOURCE.replace("wetness=1", invalid)).is_err());
    }
    for invalid in ["override WET:i32=0;", "override WET:bool=true;", ""] {
        assert!(Shaders::default().register::<Ground>(&SOURCE.replace("override WET:bool=false;", invalid)).is_err());
    }
    assert!(
        Shaders::default()
            .register::<Ground>(&SOURCE.replace("override DRY", "//! variant=MORE wetness=2\noverride DRY"))
            .is_err()
    );
    let material = Material::new(Ground::default());
    let alias = material.clone();
    material.edit(|p: &mut Ground| p.wetness = 0.75)?;
    assert_eq!(alias.get::<Ground>().expect("ground").wetness, 0.75);
    assert!(alias.set(Sky::default()).is_err());
    assert_eq!(material.revision(), 1);
    shaders.register::<Sky>("//! pass=sky black=clouds\n@group(1) @binding(1) var clouds:texture_3d<f32>;")?;
    for (from, to) in [
        ("wetness:f32", "wetness:u32"),
        ("wetness:f32", "rain:f32"),
        ("wetness:f32", "wetness:f32,steam:f32"),
        (",wetness:f32", ""),
        ("detail:", "other:"),
        ("vec4f,2", "vec4f,3"),
        ("texture_2d<f32>", "texture_2d<i32>"),
    ] {
        assert!(Shaders::default().register::<Ground>(&SOURCE.replace(from, to)).is_err(), "{from} to {to}");
    }
    Ok(())
}
#[test]
fn a_shader_that_is_there_is_compared_and_not_read_again() -> Result<()> {
    let folder = std::env::temp_dir().join(format!("agentengine-again-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let (head, body) = SOURCE.split_once('\n').expect("a first line");
    std::fs::write(folder.join("ground.wgsl"), format!("{head}\n#include \"rest.wgsl\"\n"))?;
    let part = folder.join("rest.wgsl");
    std::fs::write(&part, body)?;
    let mut shaders = Shaders::default();
    let first = shaders.load::<Ground>(&folder)?.module.clone();
    assert!(std::sync::Arc::ptr_eq(&first, &shaders.load::<Ground>(&folder)?.module));
    params! {struct Incomplete("ground"){wetness:f32=0.}}
    let error = shaders.load::<Incomplete>(&folder).err().expect("other parameters");
    assert!(error.cause.contains("Missing parameter") && error.file.ends_with("ground.wgsl"), "{error:?}");
    std::fs::write(&part, format!("{body}\nfn more() {{}}"))?;
    let error = shaders.load::<Ground>(&folder).err().expect("another text");
    assert!(error.cause.contains("different source"), "{error:?}");
    std::fs::write(&part, format!("{body}\nfn more( {{}}"))?;
    let error = shaders.load::<Ground>(&folder).err().expect("a broken text");
    let line = body.lines().count() as u32 + 1;
    assert!(error.file.ends_with("rest.wgsl") && error.line == line, "{error:?}");
    std::fs::remove_dir_all(folder)?;
    Ok(())
}
#[test]
fn render_modes() -> Result<()> {
    for pass in ["opaque", "transparent", "sky", "shadow", "screen", "post", "compute", "canvas"] {
        ShaderState::parse(&format!("//! pass={pass}"))?;
    }
    let s = ShaderState::parse(
        "//! pass=transparent blend=mix cull=front depth=prepass vertex=skip lighting=unshaded fog=off shadows=off",
    )?;
    assert!(s.skip_vertex_transform && s.unshaded && !s.fog && !s.shadows);
    assert_eq!(s.depth, Depth::Prepass);
    for line in [
        "opaque blur=off",
        "opaqe",
        "opaque cull=bak",
        "opaque blend=ad",
        "opaque depth=rea",
        "opaque depth=read depth=write",
        "sky early=small",
    ] {
        assert!(ShaderState::parse(&format!("//! pass={line}")).is_err());
    }
    assert!(ShaderState::parse("\n//! pass=sky").is_err());
    Ok(())
}
#[test]
fn inherited_visibility_and_relative_precision() -> Result<()> {
    let mut scene = Scene::new();
    let at = |x| Transform3D::new(Basis::IDENTITY, Vec3::new(x, 0., 0.));
    let root = scene.add(Node::default().at(at(1e9)));
    scene[root].layers = 2;
    let a = scene.child(root, Node::from(triangle()?).at(at(0.25)))?;
    let b = scene.child(a, Light::default())?;
    assert_eq!(scene.parent(b), Some(a));
    assert_eq!(scene.world(b).expect("lamp").relative([1e9, 0., 0.]).origin, [0.25, 0., 0.]);
    let mut seen = vec![];
    scene.visit(1, |id, _, _| seen.push(id));
    assert_eq!(seen, [a, b]);
    scene[root].visible = false;
    scene.visit(1, |_, _, _| panic!("hidden group"));
    assert!(scene.reparent(root, Some(b)).is_err());
    scene.reparent(b, None)?;
    assert!(scene.remove(root));
    assert_eq!(scene.roots(), &[b]);
    scene.add(Node::default());
    assert!(scene.get(a).is_none() && !scene.remove(root));
    assert!(Scene::new().child(b, Node::default()).is_err());
    Ok(())
}
#[test]
fn geometry_and_edits() -> Result<()> {
    let mesh = triangle()?;
    let mut s = mesh.surfaces()[0].clone();
    s.indices = vec![1, 0, 3];
    assert!(Mesh::single(s.clone()).is_err());
    s.indices.clear();
    s.colors.push(Color::BLACK);
    assert!(Mesh::single(s).is_err());
    let mut m = MultiMesh::new(mesh.clone(), vec![Instance::default(); 4]);
    m.visible = Some(2);
    assert_eq!(m.active().len(), 2);
    let custom = Material::new(Ground::default());
    let n = Node::from(m).material(custom.clone());
    assert!(n.surface_material(&mesh, 0).is_some_and(|m| m.same(&custom)));
    let p = Part { mesh, instance: Instance::default() };
    let mut a = Assembly::new(vec![p.clone()])?;
    a.set(1, Some(p.clone()))?;
    a.set(0, None)?;
    a.set(0, Some(p))?;
    assert_eq!(a.changes_since(1), Some(&[(2, 0), (3, 0)][..]));
    assert!(a.set(Assembly::MAX, None).is_err());
    for _ in 3..Assembly::MAX - 1 {
        a.set(1, None)?;
    }
    let before = a.revision();
    a.set(1, None)?;
    a.set(1, None)?;
    assert_eq!(a.changes_since(before), Some(&[(before + 1, 1), (before + 2, 1)][..]));
    assert!(a.changes_since(0).is_none());
    a.vacate(&[false, true]);
    assert_eq!(a.slots().iter().map(Option::is_some).collect::<Vec<_>>(), [true, false]);
    assert_eq!((a.revision(), a.changes_since(3)), (0, None));
    Ok(())
}
#[test]
fn views_and_textures() -> Result<()> {
    let t = Texture::target(120, 70)?;
    assert!(t.same(&t.clone()) && !t.same(&Texture::target(120, 70)?));
    assert!(Texture::rgba8(u32::MAX, u32::MAX, vec![]).is_err());
    assert!(View::to(&Texture::BLACK).is_err());
    let mut view = View::to(&t)?;
    view.environment.sun = Some(Directional::default());
    view.environment.shadows = Some(Shadows::default());
    view.projection = Projection::Orthographic { height: 3. };
    view.check()?;
    view.near = f64::NAN;
    assert!(view.check().is_err());
    Ok(())
}
