use crate::Material;
use agentengine_core::{Aabb, Color, Fault, Result, Vec2, Vec3, Vec4};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureKind {
    #[default]
    D2,
    Array,
    D3,
    Cube,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    R8,
    Rg8,
    Rgba8,
    Srgb8,
    R32Float,
    Rg32Float,
    Rgba16Float,
    Rgba32Float,
    /// These three keep 4 x 4 texels in a block of 16 bytes, see `agentengine_assets::decode`.
    Bc3,
    Bc5,
    Bc7,
}
impl Format {
    /// The side of a block of texels.
    pub(crate) fn block(self) -> u32 {
        if matches!(self, Self::Bc3 | Self::Bc5 | Self::Bc7) { 4 } else { 1 }
    }
    /// Of a texel, or of a block of them.
    pub fn bytes(self) -> usize {
        match self {
            Self::Bc3 | Self::Bc5 | Self::Bc7 => 16,
            Self::R8 => 1,
            Self::Rg8 => 2,
            Self::Rgba16Float | Self::Rg32Float => 8,
            Self::Rgba32Float => 16,
            _ => 4,
        }
    }
}
#[derive(Debug)]
pub struct Pixels {
    pub size: [u32; 3],
    pub kind: TextureKind,
    pub format: Format,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug)]
pub enum Texture {
    White,
    Black,
    Image(Arc<Pixels>),
    Mipmapped(Arc<Pixels>, u32),
    Target(Arc<[u32; 2]>),
}
impl Texture {
    pub const WHITE: Self = Self::White;
    pub const BLACK: Self = Self::Black;
    pub fn target(width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Fault::new("Empty texture target"));
        }
        Ok(Self::Target(Arc::new([width, height])))
    }
    pub fn rgba8(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self> {
        Self::new(Pixels { size: [width, height, 1], kind: TextureKind::D2, format: Format::Rgba8, bytes })
    }
    pub fn new(p: Pixels) -> Result<Self> {
        Self::mipmapped(p, 1)
    }
    pub fn mipmapped(p: Pixels, levels: u32) -> Result<Self> {
        let [w, h, d] = p.size;
        let side = if p.kind == TextureKind::D3 { w.max(h).max(d) } else { w.max(h) };
        if levels == 0 || levels > 32 - side.leading_zeros() {
            return Err(Fault::new("Invalid mip count"));
        }
        let bytes = (0..levels).try_fold(0usize, |total, i| {
            let shrink = |x: u32| (x >> i).max(1);
            let block = p.format.block();
            let size = [
                shrink(w).div_ceil(block),
                shrink(h).div_ceil(block),
                if p.kind == TextureKind::D3 { shrink(d) } else { d },
            ];
            total.checked_add(size.into_iter().try_fold(p.format.bytes(), |n, k| n.checked_mul(k as usize))?)
        });
        if p.size.contains(&0)
            || bytes != Some(p.bytes.len())
            || (p.kind == TextureKind::D2 && d != 1)
            || (p.kind == TextureKind::Cube && (d != 6 || w != h))
            // A graphics card takes no half blocks at the edge of the largest level.
            || p.format.block() > 1 && (w % 4 != 0 || h % 4 != 0 || p.kind == TextureKind::D3)
        {
            return Err(Fault::new("Wrong texture dimensions or byte count"));
        }
        Ok(if levels == 1 { Self::Image(Arc::new(p)) } else { Self::Mipmapped(Arc::new(p), levels) })
    }
    pub fn size(&self) -> [u32; 2] {
        match self {
            Self::Target(size) => **size,
            Self::Image(p) | Self::Mipmapped(p, _) => [p.size[0], p.size[1]],
            _ => [1; 2],
        }
    }
    pub fn kind(&self) -> TextureKind {
        match self {
            Self::Image(p) | Self::Mipmapped(p, _) => p.kind,
            _ => TextureKind::D2,
        }
    }
    pub fn same(&self, rhs: &Self) -> bool {
        match (self, rhs) {
            (Self::Target(a), Self::Target(b)) => Arc::ptr_eq(a, b),
            (Self::Mipmapped(a, _), Self::Mipmapped(b, _)) | (Self::Image(a), Self::Image(b)) => Arc::ptr_eq(a, b),
            (Self::White, Self::White) | (Self::Black, Self::Black) => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Primitive {
    #[default]
    Triangles,
    Lines,
    Points,
    TriangleStrip,
    LineStrip,
}
#[derive(Debug, Clone)]
pub struct Lod {
    /// Switch to these indices below this many pixels per metre.
    pub pixels: f32,
    pub indices: Vec<u32>,
}
/// Empty attribute arrays select defaults. Vertex indices are local to this surface.
#[derive(Debug, Default, Clone)]
pub struct Surface {
    pub primitive: Primitive,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<Vec4>,
    pub colors: Vec<Color>,
    pub uv: Vec<Vec2>,
    pub uv2: Vec<Vec2>,
    pub custom: [Vec<Vec4>; 2],
    pub indices: Vec<u32>,
    pub lods: Vec<Lod>,
    pub material: Option<Material>,
}
impl Surface {
    fn check(&self) -> Result<()> {
        let n = self.positions.len();
        if n == 0
            || n > u32::MAX as usize
            || self.positions.iter().any(|v| !v.is_finite())
            || [
                self.normals.len(),
                self.tangents.len(),
                self.colors.len(),
                self.uv.len(),
                self.uv2.len(),
                self.custom[0].len(),
                self.custom[1].len(),
            ]
            .into_iter()
            .any(|k| k != 0 && k != n)
        {
            return Err(Fault::new("Invalid vertex count or short vertex attribute"));
        }
        let check = |indices: &[u32]| {
            let m = if indices.is_empty() { n } else { indices.len() };
            let complete = match self.primitive {
                Primitive::Triangles => m.is_multiple_of(3),
                Primitive::Lines => m.is_multiple_of(2),
                Primitive::TriangleStrip => m >= 3,
                Primitive::LineStrip => m >= 2,
                Primitive::Points => true,
            };
            if !complete || indices.iter().any(|&i| i as usize >= n) {
                return Err(Fault::new("Invalid mesh indices"));
            }
            Ok(())
        };
        check(&self.indices)?;
        let mut limit = f32::INFINITY;
        for level in &self.lods {
            if level.indices.is_empty() || !(level.pixels > 0. && level.pixels < limit) {
                return Err(Fault::new("Expected decreasing positive LOD limits"));
            }
            check(&level.indices)?;
            limit = level.pixels;
        }
        Ok(())
    }
}
#[derive(Debug)]
struct Geometry {
    surfaces: Vec<Surface>,
    bounds: Aabb,
    /// For a mesh that bends. Then the surfaces are those of its skin.
    figure: Option<crate::skin::Bent>,
}
#[derive(Debug, Clone)]
pub struct Mesh(Arc<Geometry>);
impl Mesh {
    pub fn new(surfaces: Vec<Surface>) -> Result<Self> {
        for surface in &surfaces {
            surface.check()?;
        }
        let start = surfaces.first().ok_or_else(|| Fault::new("Empty mesh"))?.positions[0];
        let bounds = surfaces.iter().flat_map(|s| &s.positions).fold(Aabb::new(start, Vec3::ZERO), |a, &p| a.expand(p));
        Ok(Self(Arc::new(Geometry { surfaces, bounds, figure: None })))
    }
    pub(crate) fn figure(figure: crate::skin::Bent) -> Self {
        Self(Arc::new(Geometry { surfaces: Vec::new(), bounds: Aabb::default(), figure: Some(figure) }))
    }
    pub(crate) fn bent(&self) -> Option<&crate::skin::Bent> {
        self.0.figure.as_ref()
    }
    pub fn single(surface: Surface) -> Result<Self> {
        Self::new(vec![surface])
    }
    pub(crate) fn key(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
    pub(crate) fn shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
    pub fn surfaces(&self) -> &[Surface] {
        self.bent().map_or(&self.0.surfaces, |bent| bent.rest.mesh.surfaces())
    }
    pub fn bounds(&self) -> Aabb {
        self.bent().map_or(self.0.bounds, |bent| bent.now().bounds)
    }
    pub fn same(&self, rhs: &Self) -> bool {
        Arc::ptr_eq(&self.0, &rhs.0)
    }
}
