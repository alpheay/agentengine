//! The meshes behind the shapes of [`Mesh`](crate::Mesh).
use agentengine_core::{Result, Vec2, Vec3, Vec4};
use agentengine_render::{Lod, Mesh, Surface};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Around a circle. Divided by 2 and by 4 for what is small in the picture.
const AROUND: u32 = 48;

/// Collects triangles with coarser versions of the same corners.
#[derive(Default)]
struct Builder {
    surface: Surface,
    /// For each level the corners, and how far it is from the real shape.
    levels: [Vec<u32>; 3],
    error: [f64; 3],
    /// Texture coordinates for a metre.
    repeat: f64,
}

impl Builder {
    fn new(repeat: f64) -> Self {
        Self { repeat, ..Self::default() }
    }

    fn corner(&mut self, at: Vec3, normal: Vec3, tangent: Vec3, uv: Vec2) {
        self.surface.positions.push(at);
        self.surface.normals.push(normal);
        self.surface.tangents.push(Vec4::new(tangent.x, tangent.y, tangent.z, 1.));
        self.surface.uv.push(uv * self.repeat);
    }

    /// A net of `columns` x `rows` cells whose first corner is `first`. Seen from the front, columns go right
    /// and rows go down. A step divides the net for the coarser levels where it can.
    fn net(&mut self, first: u32, columns: u32, rows: u32) {
        for (level, step) in [1u32, 2, 4].into_iter().enumerate() {
            let step_of = |n: u32| if n.is_multiple_of(step) && n / step >= 1 { step } else { 1 };
            let (across, down) = (step_of(columns), step_of(rows));
            for row in (0..rows).step_by(down as usize) {
                for column in (0..columns).step_by(across as usize) {
                    let at = |c: u32, r: u32| first + r * (columns + 1) + c;
                    let (a, b) = (at(column, row), at(column + across, row));
                    let (c, d) = (at(column, row + down), at(column + across, row + down));
                    // The renderer takes the clockwise side of a triangle as its front.
                    self.levels[level].extend([a, b, d, a, d, c]);
                }
            }
        }
    }

    /// A flat face with corners against the clock, seen from the front, from the lower left one.
    fn face(&mut self, corners: [Vec3; 4]) {
        let first = self.surface.positions.len() as u32;
        let [a, b, c, d] = corners;
        let normal = (b - a).cross(d - a).normalized();
        let tangent = (b - a).normalized();
        let (wide, high) = ((b - a).length() as f32, (d - a).length() as f32);
        // Rows go down, so the upper corners come first.
        for (corner, uv) in [(d, (0., 0.)), (c, (wide, 0.)), (a, (0., high)), (b, (wide, high))] {
            self.corner(corner, normal, tangent, Vec2::new(uv.0, uv.1));
        }
        self.net(first, 1, 1);
    }

    fn triangle(&mut self, corners: [Vec3; 3]) {
        let first = self.surface.positions.len() as u32;
        let [a, b, c] = corners;
        let normal = (b - a).cross(c - a).normalized();
        let tangent = (b - a).normalized();
        let up = normal.cross(tangent);
        for corner in corners {
            let d = corner - a;
            self.corner(corner, normal, tangent, Vec2::new(d.dot(tangent) as f32, -d.dot(up) as f32));
        }
        self.levels.iter_mut().for_each(|list| list.extend([first, first + 2, first + 1]));
    }

    /// Turn an outline around the y axis. It goes from the top to the bottom, with the normal of each point as
    /// outward and up.
    fn turned(&mut self, outline: &[([f64; 2], [f64; 2])]) {
        let first = self.surface.positions.len() as u32;
        let widest = outline.iter().map(|(at, _)| at[0]).fold(0., f64::max);
        let mut along = 0.;
        for (i, (at, normal)) in outline.iter().enumerate() {
            if i > 0 {
                let before = outline[i - 1].0;
                along += (at[0] - before[0]).hypot(at[1] - before[1]);
            }
            for j in 0..=AROUND {
                let turn = f64::from(j) / f64::from(AROUND);
                let (sin, cos) = (turn * TAU).sin_cos();
                let place = |r: f64, y: f64| Vec3::new((sin * r) as f32, y as f32, (cos * r) as f32);
                let uv = Vec2::new((turn * TAU * widest) as f32, along as f32);
                self.corner(
                    place(at[0], at[1]),
                    place(normal[0], normal[1]),
                    place(0., 0.) + Vec3::new(cos as f32, 0., -sin as f32),
                    uv,
                );
            }
        }
        self.net(first, AROUND, outline.len() as u32 - 1);
        self.round(widest);
    }

    /// The levels are this far from a circle.
    fn round(&mut self, radius: f64) {
        for (level, n) in [1., 2., 4.].into_iter().enumerate() {
            self.error[level] = self.error[level].max(radius * (1. - (PI * n / f64::from(AROUND)).cos()));
        }
    }

    fn cap(&mut self, y: f64, radius: f64, up: bool) {
        let first = self.surface.positions.len() as u32;
        let normal = if up { Vec3::UP } else { -Vec3::UP };
        for j in 0..AROUND {
            let (sin, cos) = (f64::from(j) / f64::from(AROUND) * TAU).sin_cos();
            let at = Vec3::new((sin * radius) as f32, y as f32, (cos * radius) as f32);
            self.corner(at, normal, Vec3::RIGHT, Vec2::new(at.x, if up { at.z } else { -at.z }));
        }
        for (level, step) in [1, 2, 4].into_iter().enumerate() {
            let ring: Vec<u32> = (0..AROUND).step_by(step).map(|j| first + j).collect();
            // A fan would have long thin triangles. Cut off every second corner instead, again and again.
            let mut ring = ring;
            while ring.len() > 2 {
                let mut inner = Vec::new();
                for pair in ring.chunks(2) {
                    inner.push(pair[0]);
                }
                for i in (0..ring.len()).step_by(2) {
                    let (a, b, c) = (ring[i], ring.get(i + 1).copied(), ring[(i + 2) % ring.len()]);
                    if let Some(b) = b
                        && c != a
                    {
                        self.levels[level].extend(if up { [a, c, b] } else { [a, b, c] });
                    }
                }
                ring = inner;
            }
        }
    }

    fn finish(mut self) -> Result<Mesh> {
        let [fine, middle, coarse] = self.levels;
        self.surface.indices = fine;
        // As long as a level differs by less than this many pixels, nobody sees it.
        const SEEN: f64 = 0.6;
        let mut last = f64::INFINITY;
        for (list, error) in [(middle, self.error[1]), (coarse, self.error[2])] {
            let pixels = SEEN / error.max(1e-9);
            if error > 0. && pixels < last {
                self.surface.lods.push(Lod { pixels: pixels as f32, indices: list });
                last = pixels;
            }
        }
        Mesh::single(self.surface)
    }
}

/// `repeat` is how often a texture repeats on a metre.
pub fn cuboid(size: Vec3, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    for (right, up) in sides() {
        let out = right.cross(up);
        b.face([-right - up, right - up, right + up, up - right].map(|corner| (corner + out) * size * 0.5));
    }
    b.finish()
}

/// The right and the up of each side of a box.
fn sides() -> [(Vec3, Vec3); 6] {
    let back = Vec3::new(0., 0., 1.);
    [
        (Vec3::RIGHT, Vec3::UP),
        (-Vec3::RIGHT, Vec3::UP),
        (back, Vec3::UP),
        (-back, Vec3::UP),
        (Vec3::RIGHT, -back),
        (Vec3::RIGHT, back),
    ]
}

pub fn rounded(size: Vec3, radius: f64, repeat: f64) -> Result<Mesh> {
    const ROUND: u32 = 4;
    let half = size.abs() * 0.5;
    let radius = radius.clamp(0., f64::from(half.x.min(half.y).min(half.z)));
    if radius <= 0. {
        return cuboid(size, repeat);
    }
    let mut b = Builder::new(repeat);
    let inner = half - Vec3::splat(radius as f32);
    // Each side goes to the middle of its round edges, where the next one begins.
    let steps: Vec<(f64, f64)> = (0..=ROUND)
        .map(|i| (-1., (f64::from(i) / f64::from(ROUND) - 1.) * PI * 0.25))
        .chain((0..=ROUND).map(|i| (1., f64::from(i) / f64::from(ROUND) * PI * 0.25)))
        .collect();
    for (right, up) in sides() {
        let out = right.cross(up);
        let first = b.surface.positions.len() as u32;
        let extent = |axis: Vec3, of: Vec3| (axis * of).length();
        let (wide, high) = (extent(right, half), extent(up, half));
        for (row_side, row_angle) in steps.iter().rev() {
            for (side, angle) in &steps {
                let normal = (right * angle.tan() + up * row_angle.tan() + out).normalized();
                let at = right * (extent(right, inner) * side)
                    + up * (extent(up, inner) * row_side)
                    + out * extent(out, inner)
                    + normal * radius;
                let uv = Vec2::new((at.dot(right) + wide) as f32, (high - at.dot(up)) as f32);
                b.corner(at, normal, right, uv);
            }
        }
        let count = steps.len() as u32 - 1;
        // The coarse levels keep the corners, or gaps would open between the sides.
        b.net(first, count, count);
    }
    let fine = b.levels[0].clone();
    b.levels = [fine.clone(), fine.clone(), fine];
    b.finish()
}

fn arc(center: f64, radius: f64, from: f64, to: f64, steps: u32) -> impl Iterator<Item = ([f64; 2], [f64; 2])> {
    (0..=steps).map(move |i| {
        let (sin, cos) = (from + (to - from) * f64::from(i) / f64::from(steps)).sin_cos();
        // Exactly zero at the poles, so that the coarse levels close there.
        let cos = if cos.abs() < 1e-9 { 0. } else { cos };
        ([cos * radius, center + sin * radius], [cos, sin])
    })
}

pub fn ball(radius: f64, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    b.turned(&arc(0., radius, FRAC_PI_2, -FRAC_PI_2, AROUND / 2).collect::<Vec<_>>());
    b.finish()
}

pub fn capsule(radius: f64, height: f64, repeat: f64) -> Result<Mesh> {
    let middle = (height * 0.5 - radius).max(0.);
    let mut outline: Vec<_> = arc(middle, radius, FRAC_PI_2, 0., AROUND / 4).collect();
    // Rows of the straight part too, or the coarse levels cannot divide the net.
    outline.extend((1..4).map(|i| ([radius, middle - middle * 0.5 * f64::from(i)], [1., 0.])));
    outline.extend(arc(-middle, radius, 0., -FRAC_PI_2, AROUND / 4));
    let mut b = Builder::new(repeat);
    b.turned(&outline);
    b.finish()
}

pub fn cylinder(radius: f64, height: f64, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    b.turned(&[([radius, height * 0.5], [1., 0.]), ([radius, -height * 0.5], [1., 0.])]);
    b.cap(height * 0.5, radius, true);
    b.cap(-height * 0.5, radius, false);
    b.finish()
}

pub fn cone(radius: f64, height: f64, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    let slope = height.hypot(radius).max(1e-9);
    let normal = [height / slope, radius / slope];
    // Rows on the way down keep the light on the tip smooth.
    let outline: Vec<_> = (0..=8)
        .map(|i| {
            let down = f64::from(i) / 8.;
            ([radius * down, height * (0.5 - down)], normal)
        })
        .collect();
    b.turned(&outline);
    b.cap(-height * 0.5, radius, false);
    b.finish()
}

pub fn torus(radius: f64, thickness: f64, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    // From the inside over the top, so that the front is outside.
    let outline: Vec<_> =
        arc(0., thickness, PI, -PI, AROUND / 2).map(|(at, normal)| ([at[0] + radius, at[1]], normal)).collect();
    b.turned(&outline);
    b.finish()
}

pub fn plane(size: Vec2, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    let (x, z) = (size.x * 0.5, size.y * 0.5);
    b.face([Vec3::new(-x, 0., z), Vec3::new(x, 0., z), Vec3::new(x, 0., -z), Vec3::new(-x, 0., -z)]);
    b.finish()
}

/// Rises towards -Z.
pub fn wedge(size: Vec3, repeat: f64) -> Result<Mesh> {
    let mut b = Builder::new(repeat);
    let h = size * 0.5;
    let at = |x: f32, y: f32, z: f32| Vec3::new(x * h.x, y * h.y, z * h.z);
    b.face([at(-1., -1., 1.), at(1., -1., 1.), at(1., 1., -1.), at(-1., 1., -1.)]);
    b.face([at(1., -1., -1.), at(-1., -1., -1.), at(-1., 1., -1.), at(1., 1., -1.)]);
    b.face([at(-1., -1., -1.), at(1., -1., -1.), at(1., -1., 1.), at(-1., -1., 1.)]);
    b.triangle([at(1., -1., 1.), at(1., -1., -1.), at(1., 1., -1.)]);
    b.triangle([at(-1., -1., -1.), at(-1., -1., 1.), at(-1., 1., -1.)]);
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shape is closed, faces outwards on every level, and has the size that it was asked for.
    #[test]
    fn shapes_are_closed_and_face_outwards() {
        let shapes = [
            ("box", cuboid(Vec3::new(1., 2., 3.), 1.), [1., 2., 3.], 6.),
            ("rounded", rounded(Vec3::new(1., 2., 3.), 0.2, 1.), [1., 2., 3.], 5.82),
            ("ball", ball(0.5, 1.), [1., 1., 1.], 0.52),
            ("capsule", capsule(0.4, 1.8, 1.), [0.8, 1.8, 0.8], 0.77),
            ("cylinder", cylinder(0.5, 2., 1.), [1., 2., 1.], 1.57),
            ("cone", cone(0.5, 2., 1.), [1., 2., 1.], 0.52),
            ("torus", torus(1., 0.25, 1.), [2.5, 0.5, 2.5], 1.23),
            ("wedge", wedge(Vec3::new(1., 2., 3.), 1.), [1., 2., 3.], 3.),
        ];
        for (name, mesh, size, volume) in shapes {
            let mesh = mesh.unwrap();
            let bounds = mesh.bounds();
            for i in 0..3 {
                assert!((bounds.size[i] - size[i]).abs() < 0.01, "{name}: {bounds:?}");
                assert!(bounds.get_center()[i].abs() < 0.005, "{name}: {bounds:?}");
            }
            let surface = &mesh.surfaces()[0];
            for (level, indices) in
                std::iter::once(&surface.indices).chain(surface.lods.iter().map(|lod| &lod.indices)).enumerate()
            {
                // The sum over closed triangles is the volume. Clockwise fronts make it negative.
                let mut sum = 0.;
                for t in indices.chunks(3) {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| surface.positions[i as usize]);
                    sum -= a.dot(b.cross(c)) / 6.;
                    let normal = surface.normals[t[0] as usize];
                    let area = (c - a).cross(b - a);
                    assert!(
                        area.length() < 1e-9 || area.dot(normal) > 0.,
                        "{name} level {level}: a face is inside out"
                    );
                }
                // Six corners stand for a circle on the coarsest level.
                assert!(
                    (sum / volume - 1.).abs() < [0.02, 0.07, 0.22][level],
                    "{name} level {level}: volume {sum}, not {volume}"
                );
            }
        }
        assert!(ball(0.5, 1.).unwrap().surfaces()[0].lods.len() == 2);
    }
}
