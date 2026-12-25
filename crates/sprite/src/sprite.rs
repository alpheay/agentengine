use crate::Frame;
use agentengine_core::{Color, Transform2D, Vec2};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, Transform2, World};

/// An image, or a frame of one, at the place of the entity.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_core::Vec2; use agentengine_world::*;
/// # let mut world = World::new();
/// let hero = world.spawn("hero");
/// world.with(hero, Transform2::at(Vec2::new(3., 0.))).with(hero, Sprite::new("hero.png").layer(2));
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sprite {
    /// The path of the image. What is in it says the file beside it, see `Sheet`.
    pub image: String,
    /// The number or the name of a frame. A `sprite_animation` sets it.
    pub frame: Frame,
    /// A part of the image in place of a frame: x, y, width and height in pixels from the upper left.
    pub region: Option<[i32; 4]>,
    /// Width and height in units of the world. 0 keeps the proportions, and `[0, 0]` is the size in
    /// pixels divided by the pixels per unit.
    #[reflect(min = 0)]
    pub size: Vec2,
    /// Multiplied with the size, around the pivot: `[1.1, 0.9]` is squashed. Unlike a scale of the entity it leaves the
    /// collider as it is.
    #[reflect(added, min = 0)]
    pub stretch: Vec2,
    /// The point of the image that is at the place of the entity, from the lower left (0) to the upper
    /// right (1). Without it the pivot of the frame, which is mostly the centre.
    pub pivot: Option<Vec2>,
    /// Multiplied with the image. Its alpha makes the sprite transparent.
    pub tint: Color,
    pub flip_x: bool,
    pub flip_y: bool,
    /// A higher layer is in front, from -32768 to 32767.
    pub layer: i32,
    /// Within the layer, higher is in front.
    pub order: f32,
    /// What is lower in the picture is in front, for a view from above. The place of the entity counts, so
    /// set the pivot to the feet. An `order` of 1 is like standing one unit lower.
    pub by_y: bool,
    pub blend: Blend,
    pub lighting: Lighting,
    pub visible: bool,
    /// Covers the image with this colour, as far as its alpha says. For a hit.
    pub flash: Color,
    /// A line of this colour around the image.
    pub outline: Color,
    /// In pixels of the image. 0 is no line.
    #[reflect(min = 0, max = 7)]
    pub outline_width: f32,
    /// How much of the image has crumbled away, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub dissolve: f32,
    /// The colour of the edge where it crumbles.
    pub dissolve_edge: Color,
}

impl Default for Sprite {
    fn default() -> Self {
        Self {
            image: String::new(),
            frame: Frame::default(),
            region: None,
            size: Vec2::ZERO,
            stretch: Vec2::ONE,
            pivot: None,
            tint: Color::WHITE,
            flip_x: false,
            flip_y: false,
            layer: 0,
            order: 0.,
            by_y: false,
            blend: Blend::Normal,
            lighting: Lighting::Lit,
            visible: true,
            flash: Color::new(1., 1., 1., 0.),
            outline: Color::WHITE,
            outline_width: 0.,
            dissolve: 0.,
            dissolve_edge: Color::new(1., 0.6, 0.1, 1.),
        }
    }
}

impl Sprite {
    pub fn new(image: impl Into<String>) -> Self {
        Self { image: image.into(), ..Self::default() }
    }
    pub fn frame(mut self, frame: impl Into<Frame>) -> Self {
        self.frame = frame.into();
        self
    }
    /// In units of the world. 0 keeps the proportions.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Vec2::new(width, height);
        self
    }
    /// From the lower left (0) to the upper right (1).
    pub fn pivot(mut self, x: f32, y: f32) -> Self {
        self.pivot = Some(Vec2::new(x, y));
        self
    }
    pub fn tint(mut self, color: Color) -> Self {
        self.tint = color;
        self
    }
    pub fn layer(mut self, layer: i32) -> Self {
        self.layer = layer;
        self
    }
    /// See the field of this name.
    pub fn by_y(mut self) -> Self {
        self.by_y = true;
        self
    }
}

/// How a picture meets what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Blend {
    /// Covers it, as far as alpha says.
    #[default]
    Normal,
    /// Adds light: for fire, sparks and lasers.
    Add,
    /// Darkens: for shadows and coloured glass.
    Multiply,
    /// Lightens without ever being too bright: for fog and beams.
    Screen,
}

/// What lamps do to a picture. Without a `light2` or an `ambient2` in the world, everything is as bright
/// as its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Lighting {
    #[default]
    Lit,
    /// Lit, but no shadow falls on it. For figures that stand upright in a view from above.
    Shadowless,
    /// Always as bright as its colours: for what glows, and for signs.
    Unlit,
}

/// Moves what the entity shows slower than the camera, so that it seems far away, and can repeat its
/// sprite without end. Works with `sprite`, `shape2`, `tilemap` and `text2`.
///
/// Its place is that at which it stands when the camera is at `[0, 0]`. So with a small `factor` it counts from the middle
/// of the picture and not from the level: a moon with `factor = [0, 0]` at `[6, 4]` is always 6 to the right of the middle
/// and 4 above it, wherever the player goes.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Parallax {
    /// 1 moves like the world, 0 stays at its place in the picture. More than 1 is before the world.
    pub factor: Vec2,
    pub repeat_x: bool,
    pub repeat_y: bool,
    /// Moves by itself, in units per second. For clouds.
    pub drift: Vec2,
}

impl Default for Parallax {
    fn default() -> Self {
        Self { factor: Vec2::new(0.5, 0.5), repeat_x: false, repeat_y: false, drift: Vec2::ZERO }
    }
}

impl Parallax {
    /// The same factor for both directions, repeated from left to right.
    pub fn far(factor: f32) -> Self {
        Self { factor: Vec2::splat(factor), repeat_x: true, ..Self::default() }
    }
}

/// Where a flat entity is in the world, with all of its parents.
pub fn global2(world: &World, entity: Entity) -> Transform2D {
    global_from(world, entity, |entity| world.get::<Transform2>(entity).copied())
}

/// The same with another source of the transforms.
pub(crate) fn global_from(world: &World, entity: Entity, own: impl Fn(Entity) -> Option<Transform2>) -> Transform2D {
    let own = |entity| match own(entity) {
        // Most entities are not turned, and a sine for each of them would be felt.
        Some(t) if t.degrees == 0. => Transform2D::new(Vec2::new(t.scale.x, 0.), Vec2::new(0., t.scale.y), t.position),
        Some(t) => t.matrix(),
        None => Transform2D::IDENTITY,
    };
    let mut place = own(entity);
    let mut above = world.parent(entity);
    while let Some(parent) = above {
        place = own(parent) * place;
        above = world.parent(parent);
    }
    place
}
