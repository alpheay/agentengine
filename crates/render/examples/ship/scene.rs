use agentengine_core::{Basis, Vec3};
use agentengine_render::instances::*;
use std::collections::HashSet;

pub const COUNT: usize = 124_005;
fn hash(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}

// Union of a tapered keel, swept wings, engine pods and a stepped bridge.
// Rank boundary cells by relative distance so the lattice has exactly COUNT cells.
fn distance(x: f32, y: f32, z: f32) -> f32 {
    let z = z.abs();
    let taper = ((136. - x) / 110.).clamp(0.18, 1.);
    let body = (z / (15. * taper)).powi(2) + (y / (9. * taper.sqrt())).powi(2);
    let nacelle = ((x + 77.).abs() / 51.).max(((z - 24.) / 6.).powi(2) + ((y + 1.) / 6.).powi(2));
    let wing = ((x + 43. + z * 1.8).abs() / 26.).max(z / 25.).max((y + 1.).abs() / 3.);
    let bridge = ((x + 60. + y * 1.3).abs() / (31. - y * 0.8).max(3.))
        .max(z / (11. - y * 0.43).max(2.))
        .max((y - 8.).abs() / 9.);
    let fin = ((x + 101. + y * 0.5).abs() / 8.).max((z - 24.).abs() / 1.9).max((y - 8.).abs() / 9.);
    let rail = ((x - 5.).abs() / 67.).max((z - 6.).abs() / 1.6).max((y - 7.).abs() / 3.);
    body.min(wing).min(nacelle).min(bridge).min(fin).min(rail)
}

pub fn ship() -> Vec<Part> {
    let mut cells: Vec<(f32, [i32; 3])> = Vec::new();
    for x in -128..128 {
        for y in -14..25 {
            for z in -38..=38 {
                let d = distance(x as f32, y as f32, z as f32);
                if d < 1.6 {
                    cells.push((d, [x, y, z]));
                }
            }
        }
    }
    cells.select_nth_unstable_by(COUNT, |a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    cells.truncate(COUNT);
    let occupied: HashSet<_> = cells.iter().map(|c| c.1).collect();
    cells.sort_unstable_by_key(|c| c.1);
    assert_eq!(cells.last().expect("cells").1[0] - cells[0].1[0] + 1, 256);
    cells
        .into_iter()
        .enumerate()
        .map(|(i, (_, [x, y, z]))| {
            // Keep the entire one-cell shell, including diagonal contacts.
            // Bevels can protrude beyond an axis-aligned face.
            let enclosed =
                (-1..=1).all(|dx| (-1..=1).all(|dy| (-1..=1).all(|dz| occupied.contains(&[x + dx, y + dy, z + dz]))));
            let h = hash(i as u32);
            let mesh = match h % 100 {
                0..=2 => 52 + h / 100 % 8,
                3..=16 => 36 + h / 100 % 16,
                _ => h / 100 % 36,
            };
            let band = (x + 128) % 32;
            let engine = x == -128 && ((z.abs() - 24).pow(2) + (y + 1).pow(2) < 19 || z * z + y * y < 33);
            let window = y == 14 && z.abs() < 9 && x < -35 && x % 4 != 0;
            let (paint, material) = if engine || window {
                ([12, 163, 254], 7)
            } else if (5..9).contains(&band) || z.abs() == 6 && y > 7 {
                ([221, 55, 10], 4)
            } else if band == 4 || band == 9 || y.abs() < 3 || z.abs() > 18 && x < -100 {
                ([15, 22, 33], 5)
            } else if y < 0 || z.abs() > 20 {
                ([44, 60, 76], 6)
            } else {
                ([149, 160, 170], h % 4)
            };
            let coat = paint.map(|v| (v as f32 * (0.8 + 0.2 * (h % 256) as f32 / 255.)) as u8);
            Part {
                center: [2. * x as f32 + 1., 2. * y as f32, 2. * z as f32],
                mesh,
                rotation: if h & 1 == 0 { [0., 0., 0., 1.] } else { [0., 1., 0., 0.] },
                scale: [1.; 3],
                material,
                paint: u32::from_le_bytes([coat[0], coat[1], coat[2], 255]),
                damage: ((h >> 8) % 80) as f32 / 255.,
                radius: 1.9,
                enclosed: enclosed as u32,
            }
        })
        .collect()
}

pub fn materials() -> Materials {
    let parameters =
        std::array::from_fn(|i| [0.32 + 0.06 * i as f32, 16. + 8. * i as f32, if i == 7 { 2. } else { 0. }, 0.]);
    let plates = std::array::from_fn(|layer| {
        std::array::from_fn(|i| {
            let x = i % 16;
            let y = i / 16;
            if x == 0 || x == 15 || y == 0 || y == 15 {
                158
            } else if (x == 2 || x == 13) && (y == 2 || y == 13) {
                85
            } else if layer == 5 && y % 3 == 0 {
                92
            } else {
                255
            }
        })
    });
    Materials { parameters, plates }
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.map(|x| x / len)
}
fn cross([a, b, c]: [f32; 3], [x, y, z]: [f32; 3]) -> [f32; 3] {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}
pub fn camera(cockpit: bool, mode: u32) -> View {
    let (eye, aim, focal) =
        if cockpit { ([-68., 24., 0.], [9., 3., 0.], 970.) } else { ([-375., 238., 312.], [-67., 0., 0.], 1760.) };
    let mut v = View::relative([0.; 3], Basis::IDENTITY, eye, Basis::IDENTITY, Vec3::UP);
    v.forward = unit(std::array::from_fn(|i| (aim[i] - eye[i]) as f32));
    v.right = unit(cross(v.forward, [0., 1., 0.]));
    v.up = cross(v.right, v.forward);
    v.sx = focal / 960.;
    v.sy = focal / 540.;
    v.focal = focal;
    v.mode = mode;
    v.sun = unit([-0.45, 0.85, 0.32]);
    v
}

// Indexed square panels with raised ribs and a sealed base at all LODs.
pub fn meshes() -> MeshSet {
    let mut set = MeshSet { vertices: Vec::new(), indices: Vec::new(), meshes: Vec::new() };
    for m in 0..60 {
        let fine = match m {
            0..=17 => 2,
            18..=35 => 3,
            36..=44 => 4,
            45..=51 => 5,
            _ => 6 + (m - 52) * 5 / 7,
        };
        let ranges = [(fine, true), (2, false), (1, false)].map(|(n, detail)| {
            let first = set.indices.len() as u32;
            let height = 0.025 + m as f32 * 0.0012;
            for axis in 0..3 {
                for sign in [-1., 1.] {
                    let start = set.vertices.len() as u32;
                    let p = |x: f32, y: f32| {
                        let mut out = [0.; 3];
                        let bump = (1. - x.abs()).max(0.) * (1. - y.abs()).max(0.);
                        out[axis] = sign * (1. + height * (bump * 6.).min(1.));
                        out[(axis + 1) % 3] = x;
                        out[(axis + 2) % 3] = sign * y;
                        out
                    };
                    for y in 0..=n {
                        for x in 0..=n {
                            let u = x as f32 / n as f32;
                            let v = y as f32 / n as f32;
                            let (a, b) = (2. * u - 1., 2. * v - 1.);
                            let delta = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] - b[i]);
                            let normal = unit(cross(
                                delta(p(a + 0.08, b), p(a - 0.08, b)),
                                delta(p(a, b + 0.08), p(a, b - 0.08)),
                            ));
                            set.vertices.push(Vertex { position: p(a, b), normal, uv: [u, v] });
                            if x < n && y < n {
                                let i = start + y * (n + 1) + x;
                                let j = i + n + 1;
                                set.indices.extend([i, i + 1, j, j, i + 1, j + 1]);
                            }
                        }
                    }
                }
            }
            if detail {
                // Extra fasteners on fine panels, each splitting a triangle into three.
                let studs = match n {
                    2 => 1,
                    11 => 24,
                    _ => 0,
                };
                for i in 0..studs {
                    let k = first as usize + i * 3;
                    let [a, b, c] = [set.indices[k], set.indices[k + 1], set.indices[k + 2]];
                    let [u, v, w] = [a, b, c].map(|j| set.vertices[j as usize]);
                    let tip = Vertex {
                        position: std::array::from_fn(|j| {
                            (u.position[j] + v.position[j] + w.position[j]) / 3. + 0.025 * u.normal[j]
                        }),
                        normal: u.normal,
                        uv: std::array::from_fn(|j| (u.uv[j] + v.uv[j] + w.uv[j]) / 3.),
                    };
                    let t = set.vertices.len() as u32;
                    set.vertices.push(tip);
                    set.indices[k + 2] = t;
                    set.indices.extend([b, c, t, c, a, t]);
                }
            }
            first..set.indices.len() as u32
        });
        set.meshes.push(Mesh {
            blended: false,
            levels: ranges
                .into_iter()
                .zip([35., 9., 0.])
                .map(|(indices, min_pixels)| Level { indices, min_pixels })
                .collect(),
        });
    }
    set
}

/// Width and height of the two shadow maps together.
pub const SIZE: u32 = 4096;
/// The camera with its two shadow cascades. The ship stands at the origin.
pub fn with_splits(v: View) -> [View; 3] {
    let eye = v.origin.map(|x| -f64::from(x));
    let forward = Vec3::from(v.forward);
    let sun = Vec3::from(v.sun);
    let x = Vec3::UP.cross(sun).normalized();
    let light = Basis::from_columns(x, sun.cross(x), sun);
    let limit = 1600.;
    // Cover the full camera frustum from the eye to each split. A reversed
    // depth orthographic map fits each half of the shared square atlas.
    let cascade = |i: usize, split: f32| {
        let r = split * (0.25 + 1. / v.sx.powi(2) + 1. / v.sy.powi(2)).sqrt();
        let origin = std::array::from_fn(|j| eye[j] + f64::from(forward[j] * split * 0.5 + sun[j] * (r + 20.)));
        let mut l = View::relative([0.; 3], Basis::IDENTITY, origin, light, sun);
        l.near = 0.;
        l.far = 2. * r + 20.;
        l.sx = 1. / r;
        l.sy = 1. / r;
        l.split = split;
        l.atlas = [0., i as f32 * 0.5, 1., 0.5];
        l.focal = SIZE as f32 / (4. * r);
        l.bias = 0.00018;
        l.normal_bias = 0.7 / l.focal;
        l
    };
    [v, cascade(0, 0.26 * limit), cascade(1, limit)]
}
