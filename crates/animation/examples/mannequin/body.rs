//! The shape: a dark, soft body with light shells on it, given by distances and turned into triangles.
use agentengine_core::Vec3;

/// Name, parent and place of each joint, in metres, each with all below it before the next, as a reader of the
/// file will count them. The figure looks along -Z, so its left side is at -X. The
/// arms are half raised, which is between all that they will do.
pub const BONES: [(&str, Option<usize>, [f32; 3]); 23] = [
    ("root", None, [0.0, 0.0, 0.0]),
    ("hips", Some(0), [0.0, 0.96, 0.0]),
    ("spine", Some(1), [0.0, 1.07, 0.005]),
    ("chest", Some(2), [0.0, 1.225, 0.01]),
    ("neck", Some(3), [0.0, 1.5, 0.02]),
    ("head", Some(4), [0.0, 1.578, 0.005]),
    ("head_top", Some(5), [0.0, 1.8, 0.005]),
    ("shoulder.l", Some(3), [-0.035, 1.445, 0.01]),
    ("upper_arm.l", Some(7), [-0.178, 1.43, 0.012]),
    ("forearm.l", Some(8), [-0.368, 1.23, 0.017]),
    ("hand.l", Some(9), [-0.545, 1.055, -0.003]),
    ("shoulder.r", Some(3), [0.035, 1.445, 0.01]),
    ("upper_arm.r", Some(11), [0.178, 1.43, 0.012]),
    ("forearm.r", Some(12), [0.368, 1.23, 0.017]),
    ("hand.r", Some(13), [0.545, 1.055, -0.003]),
    ("thigh.l", Some(1), [-0.092, 0.915, 0.0]),
    ("shin.l", Some(15), [-0.098, 0.5, -0.012]),
    ("foot.l", Some(16), [-0.102, 0.088, 0.018]),
    ("toe.l", Some(17), [-0.104, 0.022, -0.112]),
    ("thigh.r", Some(1), [0.092, 0.915, 0.0]),
    ("shin.r", Some(19), [0.098, 0.5, -0.012]),
    ("foot.r", Some(20), [0.102, 0.088, 0.018]),
    ("toe.r", Some(21), [0.104, 0.022, -0.112]),
];

pub fn bone(name: &str) -> usize {
    BONES.iter().position(|bone| bone.0 == name).expect("a bone of the figure")
}

fn at(name: &str) -> Vec3 {
    BONES[bone(name)].2.into()
}

/// Name, colour, roughness and glow. Colours are linear.
pub const MATERIALS: [(&str, [f32; 3], f32, [f32; 3]); 3] = [
    ("shell", [0.56, 0.59, 0.63], 0.42, [0.0; 3]),
    ("body", [0.03, 0.034, 0.045], 0.62, [0.0; 3]),
    ("visor", [0.25, 0.06, 0.01], 0.2, [0.75, 0.17, 0.012]),
];

pub struct Part {
    pub material: usize,
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Counter-clockwise from outside.
    pub corners: Vec<u32>,
    pub weights: Vec<[(usize, f32); 4]>,
}

/// Between a shell and what is next to it.
const GAP: f32 = 0.0015;

type Shape = Box<dyn Fn(Vec3) -> f32>;

fn length(v: Vec3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn along(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * f64::from(t)
}

/// A round bar whose thickness changes along the way.
fn bar(p: Vec3, a: Vec3, b: Vec3, start: f32, end: f32) -> f32 {
    let way = b - a;
    let t = (dot(p - a, way) / dot(way, way)).clamp(0.0, 1.0);
    length(p - along(a, b, t)) - (start + (end - start) * t)
}

fn egg(p: Vec3, center: Vec3, size: [f32; 3]) -> f32 {
    let q = p - center;
    let near = length(Vec3::new(q.x / size[0], q.y / size[1], q.z / size[2]));
    let steep = length(Vec3::new(q.x / size[0].powi(2), q.y / size[1].powi(2), q.z / size[2].powi(2)));
    if steep < 1e-6 { -size[0].min(size[1]).min(size[2]) } else { near * (near - 1.0) / steep }
}

/// Both shapes, melted together over a distance.
fn join(a: f32, b: f32, soft: f32) -> f32 {
    let h = (soft - (a - b).abs()).max(0.0) / soft;
    a.min(b) - h * h * soft * 0.25
}

/// What is in both, with a rounded edge.
fn meet(a: f32, b: f32, soft: f32) -> f32 {
    -join(-a, -b, soft)
}

/// A bar that is cut off flat at both ends.
fn sleeve(p: Vec3, a: Vec3, b: Vec3, from: f32, to: f32, start: f32, end: f32) -> f32 {
    let way = b - a;
    let size = length(way);
    let t = dot(p - a, way) / size;
    let (low, high) = (from * size, to * size);
    let middle = length(p - along(a, b, t / size));
    let part = ((t - low) / (high - low)).clamp(0.0, 1.0);
    let tube = middle - (start + (end - start) * part);
    meet(tube, (low - t).max(t - high), 0.022)
}

const LEFT: [&str; 2] = [".l", ".r"];

/// The dark body below the shells.
fn body(p: Vec3) -> f32 {
    // Both sides are alike.
    let q = Vec3::new(-p.x.abs(), p.y, p.z);
    let trunk = join(
        egg(q, Vec3::new(0.0, 1.11, 0.008), [0.112, 0.18, 0.082]),
        join(
            egg(q, Vec3::new(0.0, 0.965, 0.006), [0.135, 0.095, 0.098]),
            egg(q, Vec3::new(0.0, 1.335, 0.012), [0.15, 0.15, 0.1]),
            0.06,
        ),
        0.05,
    );
    let neck = bar(q, at("neck") - Vec3::new(0.0, 0.05, 0.0), at("head") + Vec3::new(0.0, 0.02, 0.0), 0.056, 0.048);
    let arm = [
        bar(q, along(at("shoulder.l"), at("upper_arm.l"), 0.5), at("upper_arm.l"), 0.05, 0.052),
        bar(q, at("upper_arm.l"), at("forearm.l"), 0.05, 0.039),
        bar(q, at("forearm.l"), at("hand.l"), 0.039, 0.026),
    ];
    let leg = [
        bar(q, at("thigh.l"), at("shin.l"), 0.078, 0.054),
        bar(q, at("shin.l"), at("foot.l"), 0.052, 0.033),
        bar(q, at("foot.l"), at("toe.l") + Vec3::new(0.0, 0.012, 0.0), 0.031, 0.02),
    ];
    let arm = arm.into_iter().reduce(|a, b| join(a, b, 0.015)).unwrap_or(1.0);
    let leg = leg.into_iter().reduce(|a, b| join(a, b, 0.015)).unwrap_or(1.0);
    join(join(join(trunk, neck, 0.04), arm, 0.04), leg, 0.035)
}

/// The light shells with the bone that carries each, for the left side and the middle.
fn shells() -> Vec<(&'static str, usize, f32, Shape)> {
    let y = |y: f32| Vec3::new(0.0, y, 0.0);
    let chest: Shape = Box::new(move |p| {
        let ribs = egg(p, Vec3::new(0.0, 1.338, 0.008), [0.168, 0.16, 0.118]);
        let yoke = {
            let q = Vec3::new(p.x.abs(), p.y, p.z);
            bar(q, Vec3::new(0.0, 1.442, 0.018), Vec3::new(0.125, 1.433, 0.014), 0.066, 0.05)
        };
        let whole = join(ribs, yoke, 0.05);
        // Room for the neck, the arms and the waist.
        let neck = bar(p, y(1.475), y(1.62), 0.066, 0.072);
        let q = Vec3::new(-p.x.abs(), p.y, p.z);
        let arm = length(q - at("upper_arm.l") - Vec3::new(-0.012, -0.004, 0.0)) - 0.066;
        meet(meet(whole, -neck, 0.02), meet(-arm, 1.205 - p.y, 0.02), 0.02)
    });
    let hips: Shape = Box::new(move |p| {
        let q = Vec3::new(-p.x.abs(), p.y, p.z);
        let whole = join(
            egg(p, Vec3::new(0.0, 0.975, 0.006), [0.152, 0.1, 0.112]),
            egg(p, Vec3::new(0.0, 0.89, 0.004), [0.07, 0.07, 0.075]),
            0.05,
        );
        let leg = bar(q, at("thigh.l") + Vec3::new(-0.02, -0.01, 0.0), at("shin.l"), 0.094, 0.08);
        meet(meet(whole, -leg, 0.02), p.y - 1.035, 0.02)
    });
    let skull = |p: Vec3| {
        let skull = egg(p, Vec3::new(0.0, 1.705, 0.008), [0.08, 0.098, 0.097]);
        let jaw = egg(p, Vec3::new(0.0, 1.638, -0.022), [0.058, 0.064, 0.064]);
        join(skull, jaw, 0.045)
    };
    let head: Shape = Box::new(skull);
    // Lies on the face, a little higher than it.
    let visor: Shape = Box::new(move |p| {
        let lens = egg(p, Vec3::new(0.0, 1.694, -0.1), [0.068, 0.031, 0.07]);
        meet(skull(p) - 0.003, lens, 0.005)
    });
    let shoulder: Shape = Box::new(|p| {
        let ball = length(p - at("upper_arm.l")) - 0.064;
        let way = at("forearm.l") - at("upper_arm.l");
        let out = Vec3::new(-0.75, 0.66, 0.0);
        let down = dot(p - at("upper_arm.l"), way) / length(way);
        meet(meet(ball, 0.004 - dot(p - at("upper_arm.l"), out), 0.014), down - 0.045, 0.014)
    });
    let upper_arm: Shape = Box::new(|p| sleeve(p, at("upper_arm.l"), at("forearm.l"), 0.24, 0.84, 0.057, 0.048));
    let forearm: Shape = Box::new(|p| sleeve(p, at("forearm.l"), at("hand.l"), 0.17, 0.95, 0.05, 0.034));
    let hand: Shape = Box::new(|p| {
        // Along the hand, across it, and through its flat side.
        let way = Vec3::new(-0.7, -0.712, -0.05).normalized();
        let front = Vec3::new(0.0, 0.05, -1.0);
        let front = (front - way * f64::from(dot(front, way))).normalized();
        let flat = way.cross(front);
        let q = p - at("hand.l");
        let q = Vec3::new(dot(q, front), dot(q, way), dot(q, flat));
        let palm = egg(q, Vec3::new(0.002, 0.052, 0.0), [0.041, 0.05, 0.021]);
        let mut whole = palm;
        for (i, size) in [0.058, 0.068, 0.064, 0.05].into_iter().enumerate() {
            let across = 0.027 - 0.018 * i as f32;
            let base = Vec3::new(across, 0.082, 0.0);
            let curl = Vec3::new(across * 1.05, 0.082 + size * 0.9, 0.014);
            whole = join(whole, bar(q, base, curl, 0.0105, 0.008), 0.008);
        }
        let thumb = bar(q, Vec3::new(0.03, 0.03, 0.004), Vec3::new(0.062, 0.084, 0.014), 0.013, 0.009);
        join(whole, thumb, 0.014)
    });
    let thigh: Shape = Box::new(|p| {
        let tube = sleeve(p, at("thigh.l"), at("shin.l"), 0.1, 0.84, 0.089, 0.063);
        // The inside of the leg is flat, so that the two do not meet.
        meet(tube, p.x + 0.012, 0.02)
    });
    let shin: Shape = Box::new(|p| {
        let tube = sleeve(p, at("shin.l"), at("foot.l"), -0.1, 0.93, 0.06, 0.043);
        let calf = egg(p, Vec3::new(-0.099, 0.375, 0.022), [0.05, 0.115, 0.052]);
        let knee = egg(p, at("shin.l") + Vec3::new(0.0, -0.03, -0.03), [0.046, 0.07, 0.042]);
        // Higher at the knee than behind it, where the leg folds.
        let q = p - at("shin.l");
        let top = (q.y + 0.6 * q.z + 0.018) / 1.166;
        meet(join(join(tube, calf, 0.03), knee, 0.025), top, 0.016)
    });
    let foot: Shape = Box::new(|p| {
        let heel = egg(p, Vec3::new(-0.102, 0.038, 0.042), [0.038, 0.044, 0.046]);
        let bridge = bar(p, Vec3::new(-0.102, 0.056, 0.012), Vec3::new(-0.104, 0.028, -0.096), 0.036, 0.03);
        let wide = egg(p, Vec3::new(-0.105, 0.024, -0.085), [0.046, 0.026, 0.05]);
        let whole = join(join(heel, bridge, 0.03), wide, 0.03);
        let ankle = length(p - at("foot.l") - Vec3::new(0.0, 0.012, 0.0)) - 0.043;
        meet(meet(meet(whole, 0.004 - p.y, 0.012), -ankle, 0.01), -0.108 - p.z, 0.008)
    });
    let toe: Shape = Box::new(|p| {
        let whole = egg(p, Vec3::new(-0.105, 0.022, -0.125), [0.045, 0.025, 0.062]);
        meet(meet(whole, 0.004 - p.y, 0.012), p.z + 0.114, 0.008)
    });
    vec![
        ("chest", 0, 0.021, chest),
        ("hips", 0, 0.02, hips),
        ("head", 0, 0.01, head),
        ("head", 2, 0.007, visor),
        ("upper_arm.l", 0, 0.015, shoulder),
        ("upper_arm.l", 0, 0.017, upper_arm),
        ("forearm.l", 0, 0.016, forearm),
        ("hand.l", 0, 0.0095, hand),
        ("thigh.l", 0, 0.021, thigh),
        ("shin.l", 0, 0.018, shin),
        ("foot.l", 0, 0.014, foot),
        ("toe.l", 0, 0.013, toe),
    ]
}

/// One part for each material.
pub fn parts() -> Vec<Part> {
    let mut parts: Vec<Part> = (0..MATERIALS.len()).map(Part::empty).collect();
    let mut all: Vec<(usize, usize, f32, Shape)> = Vec::new();
    for (name, material, cell, shape) in shells() {
        if let Some(plain) = name.strip_suffix(".l") {
            let shape = std::rc::Rc::new(shape);
            let other = shape.clone();
            all.push((bone(name), material, cell, Box::new(move |p| shape(p))));
            let mirrored: Shape = Box::new(move |p| other(Vec3::new(-p.x, p.y, p.z)));
            all.push((bone(&format!("{plain}{}", LEFT[1])), material, cell, mirrored));
        } else {
            all.push((bone(name), material, cell, shape));
        }
    }
    for (bone, material, cell, shape) in &all {
        let (points, normals, corners) = surface(shape, *cell);
        parts[*material].add(points, normals, corners, |_| [(*bone, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
    }
    // The soft body ends where a shell begins. Two surfaces that cut each other at a flat angle look torn.
    let bare = |p: Vec3| {
        let own = body(p);
        if own > 0.03 { own } else { all.iter().fold(own, |own, (.., shape)| meet(own, GAP - shape(p), 0.012)) }
    };
    let (points, normals, corners) = surface(&bare, 0.0145);
    // Nobody sees what is deep below the skin.
    let hidden: Vec<bool> = points.iter().map(|p| body(*p) < -0.018).collect();
    let corners: Vec<u32> = corners
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| !face.iter().all(|c| hidden[*c as usize]))
        .flatten()
        .copied()
        .collect();
    let near: Vec<(usize, &Shape)> = all.iter().map(|(bone, .., shape)| (*bone, shape)).collect();
    parts[1].add(points, normals, corners, |p| weights(p, &near));
    parts
}

impl Part {
    fn empty(material: usize) -> Self {
        Self { material, points: Vec::new(), normals: Vec::new(), corners: Vec::new(), weights: Vec::new() }
    }

    /// Add a surface without the points that no face uses.
    fn add(
        &mut self,
        points: Vec<Vec3>,
        normals: Vec<Vec3>,
        corners: Vec<u32>,
        weights: impl Fn(Vec3) -> [(usize, f32); 4],
    ) {
        let mut places = vec![u32::MAX; points.len()];
        for corner in corners {
            let place = &mut places[corner as usize];
            if *place == u32::MAX {
                *place = self.points.len() as u32;
                self.points.push(points[corner as usize]);
                self.normals.push(normals[corner as usize]);
                self.weights.push(weights(points[corner as usize]));
            }
            self.corners.push(*place);
        }
    }
}

/// Which bones bend a point of the soft body. Next to a shell it goes with the shell, so that no gap opens.
fn weights(p: Vec3, shells: &[(usize, &Shape)]) -> [(usize, f32); 4] {
    let mut list = soft_weights(p);
    let near = |shape: &Shape| {
        let far = (shape(p) / 0.024).clamp(0.0, 1.0);
        1.0 - far * far * (3.0 - 2.0 * far)
    };
    let held: Vec<(usize, f32)> =
        shells.iter().map(|(bone, shape)| (*bone, near(shape))).filter(|s| s.1 > 0.0).collect();
    let most = held.iter().map(|(_, near)| *near).fold(0.0, f32::max);
    let sum: f32 = held.iter().map(|(_, near)| near).sum();
    for (_, weight) in &mut list {
        *weight *= 1.0 - most;
    }
    for (bone, near) in held {
        let weight = near * most / sum;
        match list.iter_mut().find(|(known, _)| *known == bone) {
            Some((_, known)) => *known += weight,
            None => list.push((bone, weight)),
        }
    }
    list.retain(|(_, weight)| *weight > 0.004);
    list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(4);
    let sum: f32 = list.iter().map(|(_, weight)| weight).sum();
    std::array::from_fn(|i| list.get(i).map_or((0, 0.0), |(bone, weight)| (*bone, weight / sum)))
}

/// The nearest bone and its neighbours, by how much farther they are.
fn soft_weights(p: Vec3) -> Vec<(usize, f32)> {
    const SOFT: f32 = 0.022;
    let children = |bone: usize| BONES.iter().enumerate().filter(move |(_, b)| b.1 == Some(bone)).map(|(i, _)| i);
    let away = |bone: usize| {
        let start: Vec3 = BONES[bone].2.into();
        let name = BONES[bone].0;
        let ends: Vec<Vec3> = match name {
            "root" | "head_top" => return f32::INFINITY,
            // The thighs and shoulders begin inside of these.
            "hips" => vec![at("spine")],
            "chest" => vec![at("neck")],
            _ => children(bone).map(|child| BONES[child].2.into()).collect(),
        };
        let nearest = ends.iter().map(|end| bar(p, start, *end, 0.0, 0.0)).fold(f32::INFINITY, f32::min);
        // The trunk is thicker than its bones.
        let thick = match name {
            "hips" => 0.09,
            "spine" | "chest" => 0.085,
            "neck" | "head" => 0.045,
            _ if name.starts_with("shoulder") => 0.045,
            _ if name.starts_with("thigh") => 0.065,
            _ => 0.04,
        };
        if ends.is_empty() { length(p - start) - thick } else { nearest - thick }
    };
    let nearest = (0..BONES.len()).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(1);
    let mut near: Vec<usize> = children(nearest).chain(BONES[nearest].1).chain([nearest]).collect();
    if BONES[nearest].0.starts_with("thigh") || BONES[nearest].0 == "spine" {
        near.push(bone("spine"));
        near.dedup();
    }
    let least = away(nearest);
    let mut list: Vec<(usize, f32)> = near
        .into_iter()
        .map(|bone| (bone, agentengine_core::math::real::expf(-(away(bone) - least) / SOFT)))
        .filter(|(_, weight)| *weight > 0.02)
        .collect();
    list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    list.dedup_by_key(|(bone, _)| *bone);
    let sum: f32 = list.iter().map(|(_, weight)| weight).sum();
    list.iter_mut().for_each(|(_, weight)| *weight /= sum);
    list
}

/// Where a shape begins, as triangles: one point in each cell of a grid through which the surface goes.
fn surface(shape: &dyn Fn(Vec3) -> f32, cell: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let low = Vec3::new(-0.76, -0.03, -0.24);
    let count = [1.52, 1.88, 0.42].map(|size: f32| (size / cell).ceil() as usize + 1);
    let place = |i: [usize; 3]| low + Vec3::new(i[0] as f32 * cell, i[1] as f32 * cell, i[2] as f32 * cell);
    let index = |i: [usize; 3]| (i[1] * count[2] + i[2]) * count[0] + i[0];
    let mut values = vec![1.0f32; count[0] * count[1] * count[2]];
    // Most of the space is far away: look at blocks first.
    const BLOCK: usize = 6;
    for by in (0..count[1]).step_by(BLOCK) {
        for bz in (0..count[2]).step_by(BLOCK) {
            for bx in (0..count[0]).step_by(BLOCK) {
                let middle = place([bx, by, bz]) + Vec3::splat(cell * BLOCK as f32 * 0.5);
                if shape(middle) > cell * BLOCK as f32 * 1.6 {
                    continue;
                }
                for y in by..(by + BLOCK).min(count[1]) {
                    for z in bz..(bz + BLOCK).min(count[2]) {
                        for x in bx..(bx + BLOCK).min(count[0]) {
                            values[index([x, y, z])] = shape(place([x, y, z]));
                        }
                    }
                }
            }
        }
    }
    let slope = |p: Vec3| {
        let e = 0.0012;
        let d = |x: f32, y: f32, z: f32| shape(p + Vec3::new(x, y, z)) - shape(p - Vec3::new(x, y, z));
        let v = Vec3::new(d(e, 0.0, 0.0), d(0.0, e, 0.0), d(0.0, 0.0, e));
        let size = length(v);
        if size > 0.0 { v * f64::from(1.0 / size) } else { Vec3::UP }
    };
    let mut cells = vec![u32::MAX; values.len()];
    let (mut points, mut normals, mut corners) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..count[1] - 1 {
        for z in 0..count[2] - 1 {
            for x in 0..count[0] - 1 {
                let corner = |k: usize| [x + (k & 1), y + (k >> 1 & 1), z + (k >> 2)];
                let own: [f32; 8] = std::array::from_fn(|k| values[index(corner(k))]);
                if own.iter().all(|v| *v < 0.0) || own.iter().all(|v| *v >= 0.0) {
                    continue;
                }
                let (mut sum, mut hits) = (Vec3::ZERO, 0);
                for a in 0..8 {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b != a && (own[a] < 0.0) != (own[b] < 0.0) {
                            sum += along(place(corner(a)), place(corner(b)), own[a] / (own[a] - own[b]));
                            hits += 1;
                        }
                    }
                }
                let mut p = sum * (1.0 / f64::from(hits));
                for _ in 0..3 {
                    // Onto the surface itself.
                    p -= slope(p) * f64::from(shape(p).clamp(-cell, cell) * 0.9);
                }
                cells[index([x, y, z])] = points.len() as u32;
                points.push(p);
                normals.push(slope(p));
            }
        }
    }
    for y in 1..count[1] - 1 {
        for z in 1..count[2] - 1 {
            for x in 1..count[0] - 1 {
                let own = values[index([x, y, z])] < 0.0;
                let steps = [
                    ([1, 0, 0], [0, 1, 0], [0, 0, 1]),
                    ([0, 1, 0], [0, 0, 1], [1, 0, 0]),
                    ([0, 0, 1], [1, 0, 0], [0, 1, 0]),
                ];
                for (ahead, u, v) in steps {
                    if own == (values[index([x + ahead[0], y + ahead[1], z + ahead[2]])] < 0.0) {
                        continue;
                    }
                    let cell = |a: usize, b: usize| {
                        cells[index([x - a * u[0] - b * v[0], y - a * u[1] - b * v[1], z - a * u[2] - b * v[2]])]
                    };
                    let mut face = [cell(0, 0), cell(1, 0), cell(1, 1), cell(0, 1)];
                    if !own {
                        face.reverse();
                    }
                    // Along the shorter way across, so that the surface has no needless creases.
                    let far = |a: usize, b: usize| length(points[face[a] as usize] - points[face[b] as usize]);
                    let order = if far(0, 2) <= far(1, 3) { [0, 1, 2, 0, 2, 3] } else { [1, 2, 3, 1, 3, 0] };
                    corners.extend(order.map(|i| face[i]));
                }
            }
        }
    }
    (points, normals, corners)
}
