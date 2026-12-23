//! GPU-independent, painter-ordered CanvasItem commands. Coordinates are logical
//! pixels. See [Canvas::clear] and [Tessellator::tessellate] for frame reuse.
mod cache;
#[doc(hidden)]
pub mod defaults;
mod geometry;
mod raster;
mod style;
mod text;

use agentengine_core::{Color, Rect2, Transform2D, Vec2};
pub use geometry::{Batch, Geometry, Tessellator, Texture, Vertex};
pub use raster::{Pixels, rasterize};
use std::{ops::Range, sync::Arc};
pub use text::{ATLAS_SIDE, Atlas, FontBook, Fonts, Glyph, GlyphBitmap, Line, TextOptions};

pub const WHITE: Color = Color::ONE;
pub const DEFAULT_FONT_SIZE: u16 = 16;
pub const HAIRLINE: f32 = -1.;

/// Asset identity and intrinsic pixel dimensions. Source rectangles are pixels.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub path: Arc<str>,
    pub size: [u32; 2],
}
impl Image {
    pub fn new(path: impl Into<Arc<str>>, width: u32, height: u32) -> Self {
        Self { path: path.into(), size: [width, height] }
    }
    fn extent(&self) -> Vec2 {
        Vec2::new(self.size[0] as f32, self.size[1] as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Font(pub u16);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleBox {
    pub fill: Color,
    pub border: Color,
    /// Left, top, right, bottom.
    pub border_width: [f32; 4],
    /// Top left clockwise.
    pub radius: [f32; 4],
    pub corner_detail: u8,
    pub anti_aliased: bool,
    pub anti_aliasing_size: f32,
    pub shadow: Color,
    pub shadow_size: f32,
    pub shadow_offset: Vec2,
}
impl Default for StyleBox {
    fn default() -> Self {
        Self {
            fill: Color::new(0.6, 0.6, 0.6, 1.),
            border: Color::new(0.8, 0.8, 0.8, 1.),
            border_width: [0.; 4],
            radius: [0.; 4],
            corner_detail: 8,
            anti_aliased: true,
            anti_aliasing_size: 1.,
            shadow: Color::new(0., 0., 0., 0.6),
            shadow_size: 0.,
            shadow_offset: Vec2::ZERO,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    Character(char),
    Line,
    Paragraph { max_lines: i32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Rect {
        rect: Rect2,
        color: Color,
        filled: bool,
        width: f32,
        antialiased: bool,
    },
    Line {
        from: Vec2,
        to: Vec2,
        color: Color,
        width: f32,
        antialiased: bool,
        dash: Option<(f32, bool)>,
    },
    Polyline {
        points: Range<usize>,
        colors: Range<usize>,
        width: f32,
        antialiased: bool,
        separate: bool,
    },
    Polygon {
        points: Range<usize>,
        colors: Range<usize>,
        uvs: Range<usize>,
        image: Option<Image>,
        primitive: bool,
    },
    Circle {
        center: Vec2,
        radius: f32,
        color: Color,
        filled: bool,
        width: f32,
        antialiased: bool,
    },
    Arc {
        center: Vec2,
        radius: f32,
        start: f64,
        end: f64,
        points: u32,
        color: Color,
        width: f32,
        antialiased: bool,
    },
    Style {
        style: StyleBox,
        rect: Rect2,
    },
    Image {
        image: Image,
        rect: Rect2,
        source: Option<Rect2>,
        tint: Color,
        transpose: bool,
        tile: bool,
        clip_uv: bool,
    },
    Mesh {
        mesh: Arc<Mesh>,
        image: Option<Image>,
        transform: Transform2D,
        tint: Color,
    },
    /// Position is the first baseline. Ranges address the owning canvas's arenas.
    Text {
        font: Font,
        position: Vec2,
        text: Range<usize>,
        align: Align,
        width: f32,
        size: u16,
        color: Color,
        outline: u16,
        mode: TextMode,
        options: TextOptions,
    },
    /// World position projected into a device-pixel offset by the renderer.
    Group {
        modulate: Color,
        anchor: Option<[f64; 3]>,
    },
    EndGroup,
    Transform(Transform2D),
    /// Absolute canvas coordinates, independent of the local transform.
    Clip(Option<Rect2>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Canvas {
    pub commands: Vec<Draw>,
    pub points: Vec<Vec2>,
    pub colors: Vec<Color>,
    pub strings: String,
    pub text_options: TextOptions,
}
fn store<T: Copy>(dst: &mut Vec<T>, src: &[T]) -> Range<usize> {
    let start = dst.len();
    dst.extend_from_slice(src);
    start..dst.len()
}
impl Canvas {
    /// Retains the capacities of all four arenas.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.points.clear();
        self.colors.clear();
        self.strings.clear();
        self.text_options = TextOptions::default();
    }
    pub fn draw_rect(&mut self, rect: Rect2, color: Color, filled: bool, width: f32, antialiased: bool) {
        self.commands.push(Draw::Rect { rect, color, filled, width, antialiased })
    }
    pub fn draw_line(&mut self, from: Vec2, to: Vec2, color: Color, width: f32, antialiased: bool) {
        self.commands.push(Draw::Line { from, to, color, width, antialiased, dash: None })
    }
    pub fn draw_dashed_line(
        &mut self,
        from: Vec2,
        to: Vec2,
        color: Color,
        width: f32,
        dash: f32,
        aligned: bool,
        antialiased: bool,
    ) {
        if dash > 0. {
            self.commands.push(Draw::Line { from, to, color, width, antialiased, dash: Some((dash, aligned)) })
        }
    }
    pub fn draw_polyline(&mut self, points: &[Vec2], color: Color, width: f32, antialiased: bool) {
        self.draw_polyline_colors(points, &[color], width, antialiased)
    }
    pub fn draw_polyline_colors(&mut self, points: &[Vec2], colors: &[Color], width: f32, antialiased: bool) {
        self.path(points, colors, width, antialiased, false)
    }
    pub fn draw_multiline(&mut self, points: &[Vec2], color: Color, width: f32, antialiased: bool) {
        self.draw_multiline_colors(points, &[color], width, antialiased)
    }
    pub fn draw_multiline_colors(&mut self, points: &[Vec2], colors: &[Color], width: f32, antialiased: bool) {
        self.path(points, colors, width, antialiased, true)
    }
    fn path(&mut self, p: &[Vec2], c: &[Color], width: f32, antialiased: bool, separate: bool) {
        self.commands.push(Draw::Polyline {
            points: store(&mut self.points, p),
            colors: store(&mut self.colors, c),
            width,
            antialiased,
            separate,
        })
    }
    pub fn draw_polygon(&mut self, p: &[Vec2], c: &[Color], uv: &[Vec2], image: Option<Image>) {
        self.polygon(p, c, uv, image, false)
    }
    pub fn draw_colored_polygon(&mut self, p: &[Vec2], c: Color, uv: &[Vec2], image: Option<Image>) {
        self.draw_polygon(p, &[c], uv, image)
    }
    pub fn draw_primitive(&mut self, p: &[Vec2], c: &[Color], uv: &[Vec2], image: Option<Image>) {
        self.polygon(p, c, uv, image, true)
    }
    fn polygon(&mut self, p: &[Vec2], c: &[Color], uv: &[Vec2], image: Option<Image>, primitive: bool) {
        self.commands.push(Draw::Polygon {
            points: store(&mut self.points, p),
            colors: store(&mut self.colors, c),
            uvs: store(&mut self.points, uv),
            image,
            primitive,
        })
    }
    pub fn draw_circle(
        &mut self,
        center: Vec2,
        radius: f32,
        color: Color,
        filled: bool,
        width: f32,
        antialiased: bool,
    ) {
        self.commands.push(Draw::Circle { center, radius, color, filled, width, antialiased })
    }
    pub fn draw_arc(
        &mut self,
        center: Vec2,
        radius: f32,
        start: f64,
        end: f64,
        points: u32,
        color: Color,
        width: f32,
        antialiased: bool,
    ) {
        self.commands.push(Draw::Arc { center, radius, start, end, points, color, width, antialiased })
    }
    pub fn draw_style_box(&mut self, style: &StyleBox, rect: Rect2) {
        self.commands.push(Draw::Style { style: *style, rect })
    }
    pub fn draw_texture(&mut self, image: &Image, position: Vec2, tint: Color) {
        self.draw_texture_rect(image, Rect2 { position, size: image.extent() }, false, tint, false)
    }
    pub fn draw_texture_rect(&mut self, image: &Image, rect: Rect2, tile: bool, tint: Color, transpose: bool) {
        self.commands.push(Draw::Image {
            image: image.clone(),
            rect,
            source: None,
            tint,
            transpose,
            tile,
            clip_uv: false,
        })
    }
    pub fn draw_texture_rect_region(
        &mut self,
        image: &Image,
        rect: Rect2,
        source: Rect2,
        tint: Color,
        transpose: bool,
        clip_uv: bool,
    ) {
        self.commands.push(Draw::Image {
            image: image.clone(),
            rect,
            source: Some(source),
            tint,
            transpose,
            tile: false,
            clip_uv,
        })
    }
    pub fn draw_mesh(&mut self, mesh: &Arc<Mesh>, image: Option<Image>, transform: Transform2D, tint: Color) {
        self.commands.push(Draw::Mesh { mesh: mesh.clone(), image, transform, tint })
    }
    pub fn draw_string(
        &mut self,
        font: Font,
        position: Vec2,
        text: &str,
        align: Align,
        width: f32,
        size: u16,
        color: Color,
    ) {
        self.label(font, position, text, align, width, size, color, 0, TextMode::Line)
    }
    pub fn draw_string_outline(
        &mut self,
        font: Font,
        position: Vec2,
        text: &str,
        align: Align,
        width: f32,
        size: u16,
        outline: u16,
        color: Color,
    ) {
        self.label(font, position, text, align, width, size, color, outline, TextMode::Line)
    }
    pub fn draw_multiline_string(
        &mut self,
        font: Font,
        position: Vec2,
        text: &str,
        align: Align,
        width: f32,
        size: u16,
        max_lines: i32,
        color: Color,
    ) {
        self.label(font, position, text, align, width, size, color, 0, TextMode::Paragraph { max_lines })
    }
    pub fn draw_char(&mut self, font: Font, position: Vec2, ch: char, size: u16, color: Color) {
        self.label(font, position, "", Align::Left, -1., size, color, 0, TextMode::Character(ch))
    }
    fn label(
        &mut self,
        font: Font,
        position: Vec2,
        value: &str,
        align: Align,
        width: f32,
        size: u16,
        color: Color,
        outline: u16,
        mode: TextMode,
    ) {
        let start = self.strings.len();
        self.strings.push_str(value);
        self.commands.push(Draw::Text {
            font,
            position,
            text: start..self.strings.len(),
            align,
            width,
            size,
            color,
            outline,
            mode,
            options: self.text_options,
        })
    }
    pub fn draw_set_transform(&mut self, origin: Vec2, rotation: f64, scale: Vec2) {
        let (s, c) = agentengine_core::math::real::sincosf(rotation as f32);
        self.draw_set_transform_matrix(Transform2D {
            x: Vec2::new(c, s) * scale.x(),
            y: Vec2::new(-s, c) * scale.y(),
            origin,
        })
    }
    pub fn draw_set_transform_matrix(&mut self, t: Transform2D) {
        self.commands.push(Draw::Transform(t))
    }
    pub fn clip(&mut self, rect: Option<Rect2>) {
        self.commands.push(Draw::Clip(rect))
    }
}

/// Window's fractional canvas_items / keep transform including letterbox bars.
pub fn canvas_transform(width: u32, height: u32) -> Transform2D {
    let (w, h) = (width as f32, height as f32);
    let aspect = 1600. / 900.;
    let size = Vec2::new(w.min(h * aspect).floor(), h.min(w / aspect).floor());
    let margin = (Vec2::new(w, h) - size) * 0.5;
    Transform2D {
        x: Vec2::new(size.x / 1600., 0.),
        y: Vec2::new(0., size.y / 900.),
        origin: Vec2::new(margin.x.round(), margin.y.round()),
    }
}

/// Values behind the ranges of a recorded command. Ranges in the local copy
/// start at zero so inserting earlier text or points never changes equality.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved<'a> {
    pub draw: Draw,
    pub text: &'a str,
    pub points: &'a [Vec2],
    pub colors: &'a [Color],
    pub uvs: &'a [Vec2],
}
impl std::fmt::Display for Resolved<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl Canvas {
    pub fn group(&mut self, modulate: Color, anchor: Option<[f64; 3]>) {
        self.commands.push(Draw::Group { modulate, anchor })
    }
    pub fn end_group(&mut self) {
        self.commands.push(Draw::EndGroup)
    }
    pub fn resolved(&self) -> impl Iterator<Item = Resolved<'_>> {
        self.commands.iter().cloned().map(|draw| {
            let mut cmd = Resolved { draw, text: "", points: &[], colors: &[], uvs: &[] };
            match &mut cmd.draw {
                Draw::Text { text, .. } => {
                    cmd.text = &self.strings[text.clone()];
                    *text = 0..cmd.text.len();
                }
                Draw::Polyline { points, colors, .. } | Draw::Polygon { points, colors, .. } => {
                    cmd.points = &self.points[points.clone()];
                    *points = 0..cmd.points.len();
                    cmd.colors = &self.colors[colors.clone()];
                    *colors = 0..cmd.colors.len();
                    if let Draw::Polygon { uvs, .. } = &mut cmd.draw {
                        cmd.uvs = &self.points[uvs.clone()];
                        *uvs = 0..cmd.uvs.len();
                    }
                }
                _ => {}
            }
            cmd
        })
    }
}
