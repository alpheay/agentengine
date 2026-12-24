use crate::{Blend, Lighting};
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_reflect::{Component, Reflect};

/// A plain shape with a filling and an edge. A game without any image looks tidy with it at once.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_core::Color;
/// let ground = Shape2::rect(20., 1.).fill(Color::html("#3b5d38"));
/// let ball = Shape2::circle(0.5).fill(Color::ORANGE).edge(Color::WHITE, 0.08).layer(1);
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "shape2")]
pub struct Shape2 {
    pub form: Form,
    pub fill: Color,
    /// A line inside the border of the shape, which so keeps its size.
    pub edge: Color,
    /// In units of the world. 0 is no line.
    #[reflect(min = 0)]
    pub edge_width: f32,
    /// A higher layer is in front, from -32768 to 32767.
    pub layer: i32,
    /// Within the layer, higher is in front. Of two that are equal, a sprite is in front of a shape.
    pub order: f32,
    /// What is lower in the picture is in front, for a view from above.
    pub by_y: bool,
    pub blend: Blend,
    pub lighting: Lighting,
    pub visible: bool,
}

/// The form of a `Shape2` or an `Occluder2`, around the place of the entity. All in units of the world.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Form {
    Rect {
        size: Vec2,
        /// How round the corners are.
        #[reflect(default = 0.0, min = 0)]
        corner: f32,
    },
    Circle {
        #[reflect(min = 0)]
        radius: f32,
    },
    /// Upright: a rectangle with round ends.
    Capsule {
        /// With both ends.
        #[reflect(min = 0)]
        height: f32,
        #[reflect(min = 0)]
        radius: f32,
    },
    /// Three or more corners in order. It may be concave, but must not cross itself.
    Polygon(Vec<Vec2>),
    /// A line through all points, with round ends.
    Line {
        points: Vec<Vec2>,
        #[reflect(min = 0)]
        width: f32,
    },
}

/// Every pixel looks at all points of its shape.
pub(crate) const MOST_POINTS: usize = 1024;

impl Default for Form {
    fn default() -> Self {
        Self::Rect { size: Vec2::ONE, corner: 0. }
    }
}

impl Default for Shape2 {
    fn default() -> Self {
        Self {
            form: Form::default(),
            fill: Color::new(0.8, 0.82, 0.86, 1.),
            edge: Color::WHITE,
            edge_width: 0.,
            layer: 0,
            order: 0.,
            by_y: false,
            blend: Blend::Normal,
            lighting: Lighting::Lit,
            visible: true,
        }
    }
}

impl From<Form> for Shape2 {
    fn from(form: Form) -> Self {
        Self { form, ..Self::default() }
    }
}

impl Shape2 {
    pub fn rect(width: f32, height: f32) -> Self {
        Form::Rect { size: Vec2::new(width, height), corner: 0. }.into()
    }
    pub fn circle(radius: f32) -> Self {
        Form::Circle { radius }.into()
    }
    pub fn capsule(height: f32, radius: f32) -> Self {
        Form::Capsule { height, radius }.into()
    }
    pub fn polygon(points: impl Into<Vec<Vec2>>) -> Self {
        Form::Polygon(points.into()).into()
    }
    pub fn line(points: impl Into<Vec<Vec2>>, width: f32) -> Self {
        Form::Line { points: points.into(), width }.into()
    }
    /// Round corners. Only for a rectangle.
    pub fn corner(mut self, radius: f32) -> Self {
        if let Form::Rect { corner, .. } = &mut self.form {
            *corner = radius;
        }
        self
    }
    pub fn fill(mut self, color: Color) -> Self {
        self.fill = color;
        self
    }
    pub fn edge(mut self, color: Color, width: f32) -> Self {
        self.edge = color;
        self.edge_width = width;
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

impl Form {
    /// The smallest upright rectangle around it.
    pub fn bounds(&self) -> Rect2 {
        let centred = |size: Vec2| Rect2::new(size * -0.5, size);
        let around = |points: &[Vec2], extra: f32| {
            let mut points = points.iter();
            let first = points.next().copied().unwrap_or(Vec2::ZERO);
            points.fold(Rect2::new(first, Vec2::ZERO), |rect, p| rect.expand(*p)).grow(extra.into())
        };
        match self {
            Self::Rect { size, .. } => centred(*size),
            Self::Circle { radius } => centred(Vec2::splat(radius * 2.)),
            Self::Capsule { height, radius } => centred(Vec2::new(radius * 2., height.max(radius * 2.))),
            Self::Polygon(points) => around(points, 0.),
            Self::Line { points, width } => around(points, width * 0.5),
        }
    }

    /// Why nothing of it can be seen.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        match self {
            Self::Rect { size, .. } if size.x <= 0. || size.y <= 0. => Some("its size is 0"),
            Self::Circle { radius } | Self::Capsule { radius, .. } if *radius <= 0. => Some("its radius is 0"),
            Self::Polygon(points) if points.len() < 3 => Some("a polygon needs three corners"),
            Self::Polygon(points) | Self::Line { points, .. } if points.len() > MOST_POINTS => {
                Some("it has more than 1024 points; use several shapes")
            }
            Self::Line { points, .. } if points.is_empty() => Some("a line needs points"),
            Self::Line { width, .. } if *width <= 0. => Some("its width is 0"),
            _ => None,
        }
    }

    /// Corners against the clock, for shadows. A line has none, because it is open.
    pub(crate) fn corners(&self) -> Vec<Vec2> {
        const ROUND: usize = 20;
        let turn = |i: usize| Vec2::from_angle(i as f64 / ROUND as f64 * std::f64::consts::TAU);
        match self {
            Self::Rect { size, .. } => {
                let (x, y) = (size.x * 0.5, size.y * 0.5);
                vec![Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)]
            }
            Self::Circle { radius } => (0..ROUND).map(|i| turn(i) * f64::from(*radius)).collect(),
            Self::Capsule { height, radius } => {
                let middle = (height * 0.5 - radius).max(0.);
                let arc = |from: usize, middle: f32| {
                    (from..=from + ROUND / 2).map(move |i| turn(i) * f64::from(*radius) + Vec2::new(0., middle))
                };
                arc(0, middle).chain(arc(ROUND / 2, -middle)).collect()
            }
            Self::Polygon(points) => {
                let mut points = points.clone();
                let area: f64 = (0..points.len()).map(|i| points[i].cross(points[(i + 1) % points.len()])).sum();
                if area < 0. {
                    points.reverse();
                }
                points
            }
            Self::Line { .. } => Vec::new(),
        }
    }
}
