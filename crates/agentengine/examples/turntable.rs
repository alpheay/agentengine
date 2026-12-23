//! A lit scene drawn without a window: `cargo run --release -p agentengine --example turntable`.
//!
//! Writes `target/turntable.png` with four views, which is how an agent looks at its own work.
use agentengine::core::{Color, Transform3D, Vec2, Vec3};
use agentengine::gpu::{Gpu, Graph};
use agentengine::render::library::{Glass, Grade, GradientSky, Standard, cuboid, plane, sphere};
use agentengine::render::{
    Directional, Environment, Light, Material, Mesh, Node, Projection, Quality, Renderer, Scene, Shadows, View,
};
use agentengine::{Result, testkit::Image};

const SIZE: [u32; 2] = [800, 450];

fn main() -> Result<()> {
    let (scene, environment) = (stage()?, day());
    let gpu = Gpu::headless()?;
    let mut graph = Graph::new(&gpu, 0)?;
    // The engine has these shaders inside. A game gives the folder with its own.
    let quality = Quality { size: SIZE, samples: 4, shadow_size: 4096, ..Quality::default() };
    let mut renderer = Renderer::new(&gpu, "shaders", quality)?;
    let mut pictures = Vec::new();
    for quarter in 0..4 {
        let angle = f64::from(quarter) * std::f64::consts::FRAC_PI_2 + 0.6;
        let eye = Vec3::new(angle.sin() as f32 * 7.5, 3.2, angle.cos() as f32 * 7.5);
        let view = View {
            camera: Transform3D { origin: eye, ..Transform3D::IDENTITY }
                .looking_at(Vec3::new(0., 0.7, 0.), Vec3::UP)
                .into(),
            projection: Projection::Perspective { fov_y: 40. },
            environment: environment.clone(),
            ..View::default()
        };
        // Everything that this view needs, before the first picture. A game does it while it loads.
        renderer.load(&gpu, &scene, &view)?;
        renderer.draw(&gpu, &mut graph, &scene, &view)?;
        pictures.push(Image { width: SIZE[0], height: SIZE[1], rgba: renderer.read_back(&gpu)? });
    }
    std::fs::create_dir_all("target")?;
    Image::contact_sheet(&pictures, 2)?.write_png("target/turntable.png")?;
    println!("target/turntable.png");
    Ok(())
}

fn stage() -> Result<Scene> {
    let mut scene = Scene::new();
    let mut put = |mesh: Mesh, material: Material, at: Vec3| {
        scene.add(Node {
            transform: Transform3D { origin: at, ..Transform3D::IDENTITY },
            ..Node::from(mesh).material(material)
        })
    };
    let floor = Standard { albedo: Color::rgb(0.42, 0.44, 0.46), roughness: 0.9, ..Default::default() };
    put(plane(Vec2::new(2000., 2000.))?, Material::new(floor), Vec3::ZERO);
    // From rough paint to polished metal.
    let ball = sphere(0.55, 32)?;
    for i in 0..5 {
        let polish = i as f32 / 4.;
        let material = Standard {
            albedo: Color::rgb(0.9, 0.42 + 0.3 * f64::from(polish), 0.2),
            metallic: polish,
            roughness: 0.9 - 0.75 * polish,
            ..Default::default()
        };
        put(ball.clone(), Material::new(material), Vec3::new(-2.6 + 1.3 * i as f32, 0.55, 0.6));
    }
    let brick = Standard { albedo: Color::rgb(0.2, 0.36, 0.52), roughness: 0.6, ..Default::default() };
    put(cuboid(Vec3::new(4.2, 1.8, 0.5))?, Material::new(brick), Vec3::new(0., 0.9, -1.2));
    let glass = Glass { albedo: Color::new(0.6, 0.9, 1., 0.25), ..Default::default() };
    put(cuboid(Vec3::new(0.9, 1.4, 0.9))?, Material::new(glass), Vec3::new(3., 0.7, -0.9));
    scene.add(Node {
        transform: Transform3D { origin: Vec3::new(-3., 1.2, -0.4), ..Transform3D::IDENTITY },
        ..Node::from(Light { color: Color::rgb(1., 0.55, 0.25), energy: 3., range: 5., ..Default::default() })
    });
    Ok(scene)
}

fn day() -> Environment {
    let to_sun = Vec3::new(0.5, 0.75, 0.45).normalized();
    // Local +Z points to the sun.
    let pose = Transform3D::IDENTITY.looking_at(-to_sun, Vec3::UP).into();
    Environment {
        sky: Some(Material::new(GradientSky {
            sun: to_sun,
            ground: Color::rgb(0.5, 0.53, 0.56),
            ..Default::default()
        })),
        reflection: true,
        lens: Some(Material::new(Grade { contrast: 1.05, vignette: 0.2, glow: 0.3, ..Default::default() })),
        ambient: Color::rgb(0.62, 0.72, 0.85),
        ambient_energy: 0.45,
        sun: Some(Directional { pose, color: Color::rgb(1., 0.95, 0.86), energy: 1.2, ..Default::default() }),
        shadows: Some(Shadows { split: 0.6, distance: 24., normal_bias: 3., ..Default::default() }),
        ..Default::default()
    }
}
