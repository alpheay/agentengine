use crate::camera::Moment;
use crate::{Art, Overlay, Past, View2};
use agentengine_world::{Entity, World};

/// What to draw: a world through a camera, at a moment, in a picture of some size.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_world::*;
/// # let (world, art, past) = (World::new(), Art::default(), Past::default());
/// let shot = Shot::new(&world, &art, [1280, 720]).between(&past, 0.4).time(12.5);
/// for seen in inspect(&shot) {
///     println!("{seen}");
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Shot<'a> {
    pub world: &'a World,
    pub art: &'a Art,
    /// Width and height of the picture in pixels.
    pub size: [u32; 2],
    camera: Option<Entity>,
    fixed: Option<View2>,
    moment: Moment<'a>,
    shaking: f32,
    pub(crate) time: f64,
    pub(crate) overlay: Overlay,
    pub(crate) over: bool,
}

impl<'a> Shot<'a> {
    /// Through the first active camera of the world.
    pub fn new(world: &'a World, art: &'a Art, size: [u32; 2]) -> Self {
        Self {
            world,
            art,
            size,
            camera: None,
            fixed: None,
            moment: Moment::default(),
            shaking: 1.,
            time: 0.,
            overlay: Overlay::default(),
            over: false,
        }
    }
    /// Through this camera, whether it is active or not. For several views.
    pub fn camera(mut self, camera: Entity) -> Self {
        self.camera = Some(camera);
        self
    }
    /// Without a camera of the world. The view brings its own size.
    pub fn view(mut self, view: View2) -> Self {
        self.size = view.size;
        self.fixed = Some(view);
        self
    }
    /// Between two steps: a weight of 0 shows how it was in the past, 1 how it is in the world now.
    pub fn between(mut self, past: &'a Past, weight: f64) -> Self {
        self.moment = Moment((weight < 1.).then_some((past, weight)));
        self
    }
    /// How much of the shaking of the camera is seen, from 0 to 1, for a player who cannot bear it.
    pub fn shaking(mut self, share: f32) -> Self {
        self.shaking = if share.is_finite() { share.clamp(0., 1.) } else { 1. };
        self
    }
    /// Seconds in the game, for tiles that move and layers that drift. Use the time of the simulation, so that the
    /// same tick gives the same picture.
    pub fn time(mut self, seconds: f64) -> Self {
        self.time = seconds;
        self
    }
    /// Names, borders and so on, on top of the picture.
    pub fn overlay(mut self, overlay: Overlay) -> Self {
        self.overlay = overlay;
        self
    }
    /// Draw over what is in the target already, for example a 3D scene, in place of the background.
    pub fn over(mut self) -> Self {
        self.over = true;
        self
    }

    /// Where everything is in this picture.
    pub fn look(&self) -> View2 {
        self.fixed.unwrap_or_else(|| View2::at(self.world, self.camera, self.size, self.moment, self.shaking))
    }
    pub(crate) fn place(&self, entity: Entity) -> agentengine_core::Transform2D {
        self.moment.global(self.world, entity)
    }
}
