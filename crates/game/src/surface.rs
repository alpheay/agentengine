//! Materials that ask for more than the shader `soft` can do: see [`Material`] and `include/rich.wgsl`.
use crate::library::Library;
use crate::look::{Finish, Layer, LayerBy, Mapping, Material, Vary};
use agentengine_core::{Color, Transform3D, Vec2, Vec3, Vec4};
use agentengine_reflect::{Component, Reflect};
use agentengine_render::{self as render, Params, Texture, Uniform, params};

params! {
    /// Of the shader `rich`.
    struct Numbers("rich") {
        mapping: u32 = 0,
        vary: u32 = 0,
        over: u32 = 0,
        pictures: u32 = 0,
        wets: bool = false,
        unshaded: bool = false,
        alone: bool = false,
        normal_strength: f32 = 1.,
        tint: Color = Color::WHITE,
        surface: Vec4 = Vec4::new(0., 1., 0., 0.),
        tile: f32 = 1.,
        wet: f32 = 0.,
        flow: Vec2 = Vec2::ZERO,
        over_color: Vec4 = Vec4::ONE,
        over_numbers: Vec4 = Vec4::ONE,
        rise: Vec4 = Vec4::ZERO,
        sway: Vec4 = Vec4::ZERO,
        painted: bool = false,
        bend: f32 = 0.,
        alpha_cut: f32 = 0.,
        albedo_texture: Texture = white,
        normal_texture: Texture = white,
        orm_texture: Texture = white,
        emission_texture: Texture = white,
        height_texture: Texture = white,
        over_texture: Texture = white,
        over_normal_texture: Texture = white,
        mask_texture: Texture = white,
    }
}

/// The same for the shaders beside it.
macro_rules! beside {
    ($($name:ident($shader:literal))+) => {$(
        #[derive(Clone, Default)]
        struct $name(Numbers);
        impl Params for $name {
            const SHADER: &'static str = $shader;
            fn fields(&self) -> Vec<(&'static str, Uniform)> {
                self.0.fields()
            }
        }
    )+};
}
beside! { Swaying("rich_sway") Cut("rich_cut") SwayingCut("rich_cut_sway") Tinted("tinted") Veil("veil") }

/// The wind in leaves and grass. It bends the mesh of its entity and moves nothing else: what stands on it or
/// collides with it stays.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sway {
    /// How far the top moves, in metres.
    #[reflect(min = 0)]
    pub amount: f32,
    /// 1 is a breeze.
    #[reflect(min = 0)]
    pub speed: f32,
    /// Where the wind blows to: degrees from north (-Z) by east (+X).
    pub toward: f32,
    /// Red paint on the mesh says how much each part moves, and not its height.
    pub paint: bool,
}

impl Default for Sway {
    fn default() -> Self {
        Self { amount: 0.08, speed: 1., toward: 60., paint: false }
    }
}

/// What a material and the wind ask for, without what belongs to each copy. Equal ones are drawn together.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rich {
    kind: Kind,
    /// Numbers that can change without a new shader, as bits.
    numbers: [u32; 23],
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Kind {
    finish: Finish,
    mapping: Mapping,
    vary: Vary,
    over: Option<LayerBy>,
    wets: bool,
    sways: bool,
    cut: bool,
    painted: bool,
    /// Color, normal, orm, emission, height, and color, normal and mask of the second layer.
    pictures: [Option<String>; 8],
}

/// How much is left of something that fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    /// From 0 to 1.
    pub part: f32,
    /// So many of its pixels are there and hide what is behind them. Otherwise all of it is mixed with that.
    pub sieve: bool,
}

impl Rich {
    /// Nothing if the plain shaders are enough. `rise` tells for a point of the mesh how high it is: 0 at the foot
    /// and 1 at the top.
    pub fn new(look: &Material, wind: Option<(&Sway, Vec4)>) -> Option<Self> {
        // What does nothing alone needs no other shader.
        let usual = Material::default();
        let pictures = look.texture.is_some() || look.normal.is_some();
        let plain = look.orm.is_none()
            && look.emission_texture.is_none()
            && look.over.is_none()
            && look.vary == Vary::None
            && look.flow == Vec2::ZERO
            && look.wet <= 0.
            && look.normal_strength == usual.normal_strength
            && (look.mapping == Mapping::Mesh || !pictures)
            && look.cut <= 0.
            && look.finish != Finish::Tinted
            && wind.is_none();
        (!plain && look.finish != Finish::Glass).then(|| Self::of(look, wind))
    }

    fn of(look: &Material, wind: Option<(&Sway, Vec4)>) -> Self {
        let none = Layer::default();
        let over = look.over.as_ref().filter(|over| over.amount > 0.);
        let layer = over.unwrap_or(&none);
        let (sway, rise) = wind.map_or((Sway::default(), Vec4::ZERO), |(sway, rise)| (*sway, rise));
        // Grass is no state of the game, so any sine will do.
        let (east, south) = f64::from(sway.toward).to_radians().sin_cos();
        let color = layer.color;
        let numbers = [
            look.tile.max(1e-3),
            look.normal_strength,
            look.flow.x,
            look.flow.y,
            look.wet,
            look.bend,
            color.r,
            color.g,
            color.b,
            layer.roughness,
            layer.tile.max(1e-3),
            layer.amount,
            layer.soft,
            layer.size.max(1e-3),
            rise.x,
            rise.y,
            rise.z,
            rise.w,
            sway.amount,
            sway.speed,
            east as f32,
            -south as f32,
            look.cut,
        ];
        // Holes lie on the UV of the mesh, so that its shadow has the same.
        let cut = look.cut > 0. && look.finish != Finish::Tinted;
        let of_layer = |file: &Option<String>| over.and(file.clone());
        Self {
            kind: Kind {
                finish: look.finish,
                mapping: if cut { Mapping::Mesh } else { look.mapping },
                vary: if cut && look.vary == Vary::Turn { Vary::Tone } else { look.vary },
                over: over.map(|over| over.by),
                wets: look.wet > 0.,
                sways: wind.is_some() && look.finish != Finish::Tinted,
                painted: sway.paint,
                cut,
                pictures: [
                    look.texture.clone(),
                    look.normal.clone(),
                    look.orm.clone(),
                    look.emission_texture.clone(),
                    look.height.clone().filter(|_| over.is_some() || look.wet > 0.),
                    of_layer(&layer.texture),
                    of_layer(&layer.normal),
                    of_layer(&layer.mask),
                ],
            },
            numbers: numbers.map(f32::to_bits),
        }
    }

    /// A material for something that fades, of which `left` can be seen, from 0 to 1. It belongs to one thing alone.
    pub fn veil(look: &Material, left: Left, library: &Library) -> render::Material {
        render::Material::new(Self::faded(look, left, library))
    }
    /// Another `left` for one of those.
    pub fn fade(material: &render::Material, look: &Material, left: Left, library: &Library) {
        let _ = material.set(Self::faded(look, left, library));
    }
    fn faded(look: &Material, left: Left, library: &Library) -> Veil {
        let [r, g, b] = light(look);
        let (tint, surface) = (Color { a: b, ..look.color }, Vec4::new(look.metallic, look.roughness, r, g));
        let sway = Vec4::new(left.part, if left.sieve { 1. } else { 0. }, 0., 0.);
        Veil(Numbers { alone: true, tint, surface, sway, ..Self::of(look, None).params(library) })
    }

    /// Whether the pictures lie on the UV of the mesh.
    pub fn needs_uv(&self) -> bool {
        self.kind.mapping == Mapping::Mesh && self.kind.pictures.iter().any(Option::is_some)
    }

    /// Whether [`update`](Self::update) can turn a material of the other into this one.
    pub fn is_like(&self, other: &Self) -> bool {
        self.kind == other.kind
    }

    pub fn material(&self, library: &Library) -> render::Material {
        let numbers = self.params(library);
        match self.kind {
            Kind { finish: Finish::Tinted, .. } => render::Material::new(Tinted(numbers)),
            Kind { sways: true, cut: true, .. } => render::Material::new(SwayingCut(numbers)),
            Kind { cut: true, .. } => render::Material::new(Cut(numbers)),
            Kind { sways: true, .. } => render::Material::new(Swaying(numbers)),
            _ => render::Material::new(numbers),
        }
    }

    /// For a figure, which has all of it in its material.
    pub fn figure(mut self, look: &Material, library: &Library) -> render::Material {
        // Its skin moves, so that nothing but its UV stays in place.
        (self.kind.mapping, self.kind.sways) = (Mapping::Mesh, false);
        let [r, g, b] = light(look);
        let tint = if look.finish == Finish::Tinted { look.color } else { Color { a: b, ..look.color } };
        let surface = Vec4::new(look.metallic, look.roughness, r, g);
        let numbers = Numbers { alone: true, tint, surface, ..self.params(library) };
        if look.finish == Finish::Tinted {
            // There it is multiplied with the white of the figure.
            return render::Material::new(Tinted(numbers));
        }
        if self.kind.cut {
            return render::Material::new(Cut(numbers));
        }
        render::Material::new(numbers)
    }

    /// Change the numbers of a material that was made for one that [`is_like`](Self::is_like) this.
    pub fn update(&self, material: &render::Material, library: &Library) {
        let numbers = self.params(library);
        // It has the type that `material` gave it.
        let _ = match self.kind {
            Kind { finish: Finish::Tinted, .. } => material.set(Tinted(numbers)),
            Kind { sways: true, cut: true, .. } => material.set(SwayingCut(numbers)),
            Kind { cut: true, .. } => material.set(Cut(numbers)),
            Kind { sways: true, .. } => material.set(Swaying(numbers)),
            _ => material.set(numbers),
        };
    }

    fn params(&self, library: &Library) -> Numbers {
        let kind = &self.kind;
        let [color, normal, orm, light, height, over, over_normal, mask] = &kind.pictures;
        let picture = |file: &Option<String>| file.as_ref().map_or(Texture::White, |file| library.texture(file));
        // The bits of the shader.
        let there = [normal, orm, light, height, over, over_normal];
        let bits = there.iter().enumerate().map(|(i, file)| u32::from(file.is_some()) << i).sum();
        let n = self.numbers.map(f32::from_bits);
        let four = |at: usize| Vec4::new(n[at], n[at + 1], n[at + 2], n[at + 3]);
        Numbers {
            mapping: kind.mapping as u32,
            vary: kind.vary as u32,
            over: kind.over.map_or(0, |by| by as u32 + 1),
            pictures: bits,
            wets: kind.wets,
            unshaded: kind.finish == Finish::Unshaded,
            tile: n[0],
            normal_strength: n[1],
            flow: Vec2::new(n[2], n[3]),
            wet: n[4],
            bend: n[5],
            over_color: four(6),
            over_numbers: four(10),
            rise: four(14),
            sway: four(18),
            painted: kind.painted,
            alpha_cut: if kind.cut { n[22] } else { 0. },
            albedo_texture: picture(color),
            normal_texture: picture(normal),
            orm_texture: picture(orm),
            emission_texture: picture(light),
            height_texture: picture(height),
            over_texture: picture(over),
            over_normal_texture: picture(over_normal),
            mask_texture: picture(mask),
            ..Numbers::default()
        }
    }
}

/// The light that a material shines by itself, linear.
pub fn light(look: &Material) -> [f32; 3] {
    let mut color = look.emission;
    if look.emission_texture.is_some() && color.with_alpha(1.) == Color::BLACK {
        color = Color::WHITE;
    }
    let light = color.srgb_to_linear();
    [light.r, light.g, light.b].map(|v| v * look.energy)
}

/// How high a point of a mesh is within a box, if `place` puts the mesh there: 0 at the foot, 1 at the top. As the
/// numbers of a plane.
pub fn rise(place: Transform3D, foot: f64, height: f64) -> Vec4 {
    let row = |v: Vec3| f64::from((place.basis * v).y) / height.max(1e-3);
    Vec4::new(
        row(Vec3::RIGHT) as f32,
        row(Vec3::UP) as f32,
        row(Vec3::BACK) as f32,
        ((f64::from(place.origin.y) - foot) / height.max(1e-3)) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use crate::picture::{Pixels, Shot};
    use crate::session::Session;
    use crate::view::Sight;
    use crate::{Game, Mesh, Mood, Sky, Start, Step, Water, WaterKind};
    use agentengine_core::{Result, Tick};
    use agentengine_world::{Entity, Transform, World};
    use std::path::Path;

    #[derive(Clone, Reflect)]
    struct Still {
        world: World,
    }
    impl Game for Still {
        const NAME: &str = "still";
        type Command = ();
        fn new(start: &mut Start) -> Result<Self> {
            Ok(Self { world: start.world() })
        }
        /// What has a number floats that far above the water.
        fn step(&mut self, step: &mut Step<()>) {
            let world = &mut self.world;
            for entity in world.having::<&Over>() {
                let (over, at) = (world.get::<Over>(entity).unwrap().0, world.global(entity).origin);
                let water = step.water(world, at).unwrap();
                world.get_mut::<Transform>(entity).unwrap().position.y = water.height as f32 + over;
            }
        }
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
    }
    #[derive(Clone, Reflect, Component)]
    struct Over(f32);

    /// Pictures of a few texels: all that a surface can have, each in halves that differ from left to right.
    fn folder() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let assets = root.path().join("assets");
        std::fs::create_dir_all(assets.join("skies")).unwrap();
        let halves = |name: &str, [width, height]: [u32; 2], left: [u8; 4], right: [u8; 4]| {
            let texel = |i: u32| if i % width < width / 2 { left } else { right };
            let rgba = (0..width * height).flat_map(texel).collect();
            Pixels { width, height, rgba }.write_png(assets.join(name)).unwrap();
        };
        halves("sides.png", [8, 8], [255, 0, 0, 255], [0, 0, 255, 255]);
        halves("holes.png", [8, 8], [0, 255, 0, 255], [0, 255, 0, 0]);
        halves("mask.png", [8, 8], [255; 4], [0, 0, 0, 255]);
        halves("orm.png", [8, 8], [255, 20, 255, 255], [255, 255, 0, 255]);
        halves("skies/halves.png", [64, 32], [230, 60, 60, 255], [60, 60, 230, 255]);
        root
    }

    fn host(root: &Path) -> Host<Still> {
        let mut host = Host::<Still>::new(Session::new(1, None, root.into()).unwrap());
        let world = &mut host.session.state.game.world;
        let sky = world.spawn("sky");
        // Plain light without a glow around what is bright.
        world.with(sky, Sky { glow: Some(0.), ..Sky::new(Mood::Studio) });
        host
    }

    /// From above, two metres to each side, with the north up.
    fn above(host: &mut Host<Still>) -> impl Fn(f32, f32) -> [u8; 3] + use<> {
        let world = &mut host.session.state.game.world;
        let eye = world.find("eye").unwrap_or_else(|| world.spawn("eye"));
        let place = Transform::at(Vec3::new(0., 20., 0.)).turned(Vec3::RIGHT, -90.);
        world.with(eye, crate::Camera::ortho(4.)).with(eye, place);
        let picture = host.take(&Shot::new([200, 200])).unwrap();
        move |x, z| {
            let at = |v: f32| (v * 50. + 100.) as usize;
            picture.rgba[(at(z) * 200 + at(x)) * 4..][..3].try_into().unwrap()
        }
    }

    fn put(host: &mut Host<Still>, mesh: Mesh, look: Material, at: Vec3) -> Entity {
        let world = &mut host.session.state.game.world;
        let one = world.spawn("one");
        world.with(one, mesh).with(one, look).with(one, Transform::at(at));
        one
    }

    #[test]
    fn a_plain_material_keeps_its_plain_shader() {
        let usual = Material { texture: Some("a.png".into()), normal: Some("b.png".into()), ..Material::default() };
        let rich = |change: fn(&mut Material)| {
            let mut look = usual.clone();
            change(&mut look);
            Rich::new(&look, None).is_some()
        };
        assert!(!rich(|_| ()));
        assert!(!rich(|look| (look.height, look.bend) = (Some("c.png".into()), 9.)), "they do nothing alone");
        assert!(!rich(|look| (look.texture, look.normal, look.mapping) = (None, None, Mapping::World)));
        assert!(!rich(|look| (look.finish, look.wet) = (Finish::Glass, 1.)));
        assert!(rich(|look| look.mapping = Mapping::World) && rich(|look| look.orm = Some("c.png".into())));
        assert!(rich(|look| look.over = Some(Layer::default())) && rich(|look| look.finish = Finish::Tinted));
        // What changes in every tick must not make a new material every time.
        let wet = |wet| Rich::new(&Material { wet, ..usual.clone() }, None).unwrap();
        assert!(wet(0.2).is_like(&wet(0.9)) && wet(0.2) != wet(0.9));
    }

    #[test]
    fn a_surface_has_what_its_material_asks_for() {
        let root = folder();
        let floor = Mesh::plane(4., 4.);
        let picture = |file: &str| Some(file.to_owned());
        let base = Material { color: Color::WHITE, texture: picture("sides.png"), tile: 4., ..Material::default() };
        let red = |[r, _, b]: [u8; 3]| r > 150 && b < 90;
        let blue = |[r, _, b]: [u8; 3]| b > 150 && r < 90;

        let mut one = host(root.path());
        // The picture starts at the origin of the world, not in the corner of the floor.
        let world = Material { mapping: Mapping::World, ..base.clone() };
        let entity = put(&mut one, floor.clone(), world.clone(), Vec3::ZERO);
        let seen = above(&mut one);
        assert!(red(seen(0.5, 0.)) && red(seen(1.5, 0.)) && blue(seen(-0.5, 0.)) && blue(seen(-1.5, 0.)));
        assert!(one.session.log(Tick(0)).is_empty(), "{:?}", one.session.log(Tick(0)));

        // Moss covers what faces up, and a mask can choose half of it.
        let layer = Layer { color: Color::rgb(0., 1., 0.), amount: 1., size: 4., ..Layer::default() };
        let mut change = |look: Material| {
            one.session.state.game.world.insert(entity, look);
            above(&mut one)
        };
        let green = |[r, g, _]: [u8; 3]| g > 150 && r < 90;
        let seen = change(Material { over: Some(layer.clone()), ..world });
        assert!(green(seen(1., 1.)) && green(seen(-1., 1.)), "{:?}", seen(1., 1.));
        let layer = Layer { by: LayerBy::Mask, mask: picture("mask.png"), amount: 0.5, ..layer };
        let seen = change(Material { over: Some(layer), ..base.clone() });
        assert!(green(seen(-1., 1.)) && blue(seen(1., 1.)), "{:?} {:?}", seen(-1., 1.), seen(1., 1.));

        // Smooth metal on the left, dull paint on the right.
        let orm = Material { texture: None, orm: picture("orm.png"), mapping: Mapping::Mesh, ..base.clone() };
        let seen = change(orm);
        assert_ne!(seen(-1., 0.), seen(1., 0.));
        let light = Material {
            texture: None,
            color: Color::BLACK,
            emission_texture: picture("sides.png"),
            energy: 0.8,
            ..base.clone()
        };
        let seen = change(light);
        assert!(red(seen(-1., 0.)) && blue(seen(1., 0.)), "{:?}", [seen(-1., 0.), seen(1., 0.)]);
        // The right half is a hole.
        let seen = change(Material { cut: 0.5, texture: picture("holes.png"), ..base.clone() });
        let (leaf, hole) = (seen(-1., 0.), seen(1., 0.));
        assert!(leaf[1] > 120 && leaf[0] < 90 && hole[0].abs_diff(hole[1]) < 30, "{leaf:?} {hole:?}");

        // Colored glass over a white floor.
        put(&mut one, floor, Material { texture: None, ..base }, Vec3::new(0., -1., 0.));
        let glass = Material { texture: None, ..Material::tinted(Color::rgb(0.1, 0.8, 0.2)) };
        one.session.state.game.world.insert(entity, glass);
        let seen = above(&mut one)(0.3, 0.4);
        assert!(seen[1] > seen[0].saturating_add(40), "{seen:?}");
    }

    /// Each of four neighbours looks at other points behind the glass, and all four show the mean of them.
    #[test]
    fn a_lamp_behind_rough_glass_has_no_dots_with_a_tone() {
        let root = folder();
        let mut host = host(root.path());
        let world = &mut host.session.state.game.world;
        let sky = world.find("sky").unwrap();
        world.with(sky, Sky { tone: Some(crate::look::Tone::Agx), ..Sky::new(Mood::Night) });
        let eye = world.spawn("eye");
        world.with(eye, crate::Camera::default()).with(eye, Transform::at(Vec3::new(0., 0., 3.)));
        let lamp = Material { emission: Color::rgb(1., 0.8, 0.5), energy: 16., ..Material::default() };
        put(&mut host, Mesh::ball(0.15), lamp, Vec3::new(0., 0., -1.));
        let glass = Material { roughness: 0.3, ..Material::tinted(Color::hex(0x46b8ff66)) };
        put(&mut host, Mesh::cuboid(1.4, 1.4, 0.12), glass, Vec3::ZERO);
        let picture = host.take(&Shot::new([400, 400])).unwrap();
        let red = |x: usize, y: usize| i32::from(picture.rgba[(y * 400 + x) * 4]);
        // A pixel that is brighter or darker than both of its neighbours is a dot.
        let mut most = 0;
        for y in 130..270 {
            for x in 130..270 {
                let [a, b] = [red(x - 1, y), red(x + 1, y)].map(|beside| red(x, y) - beside);
                most = most.max(if a.signum() == b.signum() { a.abs().min(b.abs()) } else { 0 });
            }
        }
        let range = [red(200, 200), red(135, 135)];
        assert!(range[0] > range[1] + 60 && most <= 6, "{range:?} {most}");
    }

    /// Small red boxes, one after the other a little above the waves and a little below.
    #[test]
    fn the_picture_has_the_waves_of_the_rules() {
        let root = folder();
        let mut host = host(root.path());
        let world = &mut host.session.state.game.world;
        let sheet = world.spawn("water");
        let kind = WaterKind::Choppy;
        let sea = Water { kind, waves: Some(0.6), foam: 0., clear: 0.01, flow: [1., 60.], ..Water::default() };
        world.with(sheet, sea).with(sheet, Transform::at(Vec3::ZERO));
        let mut boxes = Vec::new();
        for i in 0..36 {
            let (x, z) = ((i % 6) as f32 * 0.6 - 1.5, (i / 6) as f32 * 0.6 - 1.5);
            let over = i % 2 == i / 6 % 2;
            let one = put(&mut host, Mesh::cube(0.1), Material::unshaded(Color::rgb(1., 0., 0.)), Vec3::new(x, 0., z));
            host.session.state.game.world.insert(one, Over(if over { -0.045 } else { -0.07 }));
            boxes.push((x, z, over));
        }
        for _ in 0..90 {
            host.session.step();
        }
        let seen = above(&mut host);
        let wrong: Vec<_> = boxes.iter().filter(|(x, z, over)| (seen(*x, *z)[0] > 200) != *over).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn a_picture_is_the_sky_and_lights_what_stands_below() {
        let root = folder();
        let mut host = host(root.path());
        let ball = Material { roughness: 0.02, ..Material::metal(Color::WHITE) };
        put(&mut host, Mesh::ball(1.), ball, Vec3::ZERO);
        let world = &mut host.session.state.game.world;
        let sky = world.find("sky").unwrap();
        world.with(sky, Sky { haze: Some(0.), glow: Some(0.), ..Sky::picture("skies/halves.png") });
        // North is in the middle of the picture: its left half is the west.
        let sight = Sight::Free { eye: Vec3::new(0., 0., 5.), target: Vec3::ZERO, fov: 60. };
        let picture = host.take(&Shot { sight, ..Shot::new([300, 200]) }).unwrap();
        let at = |x: usize, y: usize| &picture.rgba[(y * 300 + x) * 4..][..3];
        let is_red = |c: &[u8]| c[0] > c[2].saturating_add(40);
        assert!(is_red(at(20, 30)) && !is_red(at(280, 30)), "{:?} {:?}", at(20, 30), at(280, 30));
        // The ball mirrors what is behind the eye: there the west is on the left too.
        assert!(is_red(at(115, 100)) && !is_red(at(185, 100)), "{:?} {:?}", at(115, 100), at(185, 100));
        assert!(host.session.log(Tick(0)).is_empty());
    }
}
