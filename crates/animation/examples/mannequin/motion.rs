//! The clips. Feet follow the ground first, and the legs are bent to them, so nothing slides.
use agentengine_animation::{Pose, Skeleton};
use agentengine_core::math::real;
use agentengine_core::{Quat, Vec3};
use std::f64::consts::{PI, TAU};

pub struct Movement {
    pub name: &'static str,
    pub length: f32,
    /// At equal distances in time, the first and the last included.
    pub poses: Vec<Pose>,
    pub events: Vec<(f32, &'static str)>,
}

/// Keys per second.
const RATE: f32 = 30.0;

/// Where a foot is: `ball` is the joint of the toes in the space of the model.
#[derive(Clone, Copy)]
struct Step {
    /// Forward of the hips.
    ahead: f64,
    up: f64,
    /// Degrees by which the toes point up. With the heel up it is negative.
    pitch: f64,
}

/// Everything that is chosen for one moment. Angles are in degrees.
#[derive(Clone, Copy, Default)]
struct Moment {
    /// The hips: to the right, up from their rest, and forward.
    hips: [f64; 3],
    /// Of the hips: forward lean, turn to the left, and lift of the right side.
    pelvis: [f64; 3],
    /// Of the chest against the hips, in the same order.
    chest: [f64; 3],
    head: [f64; 3],
    /// For each side: forward swing, away from the body, bend of the elbow, turn about its own length.
    arms: [[f64; 4]; 2],
    feet: [Option<Step>; 2],
    /// How far apart the feet are from the middle, and how far the toes point out.
    width: f64,
    out: f64,
}

fn sin(turns: f64) -> f64 {
    real::sin(turns * TAU)
}

fn cos(turns: f64) -> f64 {
    real::cos(turns * TAU)
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Through points `(time, value)`, soft at each of them.
fn path(points: &[(f64, f64)], t: f64) -> f64 {
    let next = points.partition_point(|(at, _)| *at <= t);
    if next == 0 || next == points.len() {
        return points[next.min(points.len() - 1)].1;
    }
    let (a, b) = (points[next - 1], points[next]);
    let slope = |i: usize| {
        if i == 0 || i + 1 == points.len() {
            0.0
        } else {
            (points[i + 1].1 - points[i - 1].1) / (points[i + 1].0 - points[i - 1].0)
        }
    };
    let (size, t) = (b.0 - a.0, (t - a.0) / (b.0 - a.0));
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * a.1
        + (t3 - 2.0 * t2 + t) * size * slope(next - 1)
        + (3.0 * t2 - 2.0 * t3) * b.1
        + (t3 - t2) * size * slope(next)
}

/// How somebody goes on foot.
struct Gait {
    length: f64,
    /// Metres per second.
    speed: f64,
    /// The part of the cycle in which a foot is on the ground.
    stance: f64,
    /// Where the ball of the foot comes down, forward of the hips.
    front: f64,
    /// Pitch at the first contact and at the last.
    land: f64,
    push: f64,
    /// Of the swing: height of the ball and pitch by the part of the swing.
    lift: &'static [(f64, f64)],
    turn: &'static [(f64, f64)],
}

impl Gait {
    /// The foot at a part of its own cycle, which begins as it touches the ground.
    fn step(&self, phase: f64) -> Step {
        let phase = phase - phase.floor();
        let way = self.speed * self.length;
        let back = self.front - way * self.stance;
        if phase < self.stance {
            let part = phase / self.stance;
            let pitch =
                if part < 0.2 { self.land * (1.0 - ease(part / 0.2)) } else { self.push * ease((part - 0.5) / 0.5) };
            return Step { ahead: self.front - way * phase, up: 0.0, pitch };
        }
        let part = (phase - self.stance) / (1.0 - self.stance);
        // It leaves the ground and comes back to it with the speed of the ground.
        let slope = -way * (1.0 - self.stance);
        let (t, t2, t3) = (part, part * part, part * part * part);
        let ahead = (2.0 * t3 - 3.0 * t2 + 1.0) * back
            + (t3 - 2.0 * t2 + t) * slope
            + (3.0 * t2 - 2.0 * t3) * self.front
            + (t3 - t2) * slope;
        Step { ahead, up: path(self.lift, part), pitch: path(self.turn, part) }
    }
}

const WALK: Gait = Gait {
    length: 1.0,
    speed: 1.4,
    stance: 0.61,
    front: 0.405,
    land: 17.0,
    push: -46.0,
    lift: &[(0.0, 0.0), (0.3, 0.055), (0.6, 0.045), (1.0, 0.0)],
    turn: &[(0.0, -46.0), (0.18, -58.0), (0.55, -8.0), (0.82, 15.0), (1.0, 17.0)],
};

const RUN: Gait = Gait {
    length: 0.7,
    speed: 4.0,
    stance: 0.29,
    front: 0.34,
    land: 7.0,
    push: -58.0,
    lift: &[(0.0, 0.0), (0.16, 0.16), (0.38, 0.33), (0.62, 0.2), (0.86, 0.05), (1.0, 0.0)],
    turn: &[(0.0, -58.0), (0.18, -92.0), (0.38, -84.0), (0.66, -22.0), (0.88, 6.0), (1.0, 7.0)],
};

pub fn clips(skeleton: &Skeleton) -> Vec<Movement> {
    let body = Body::new(skeleton);
    let make = |name, length: f32, events: &[(f32, &'static str)], moment: &dyn Fn(f64) -> Moment| {
        let keys = (length * RATE).round() as usize;
        let poses = (0..=keys).map(|i| body.pose(&moment(i as f64 / keys as f64))).collect();
        Movement { name, length, poses, events: events.to_vec() }
    };
    vec![
        make("idle", 4.0, &[], &idle),
        make("walk", WALK.length as f32, &[(0.04, "footstep"), (0.54, "footstep")], &walk),
        make("run", RUN.length as f32, &[(0.02, "footstep"), (0.37, "footstep")], &run),
        make("jump", 0.9, &[(0.2, "takeoff"), (0.7, "land")], &jump),
        make("fall", 1.0, &[], &fall),
        make("wave", 1.8, &[], &wave),
    ]
}

const STAND: Step = Step { ahead: 0.11, up: 0.0, pitch: 0.0 };

fn idle(t: f64) -> Moment {
    let breath = sin(2.0 * t - 0.1);
    let shift = sin(t);
    Moment {
        hips: [0.012 * shift, -0.022 + 0.003 * breath, 0.004 * cos(t)],
        pelvis: [1.0, 1.5 * shift, 1.2 * shift],
        chest: [1.5 - 1.3 * breath, -2.0 * shift, -1.6 * shift],
        head: [-1.0 + 0.8 * breath, 5.0 * sin(t + 0.15), 0.8 * shift],
        arms: [
            [1.0 + 1.6 * breath, 9.0 + 0.8 * breath, 16.0, 8.0],
            [-1.0 + 1.6 * breath, 9.0 + 0.8 * breath, 18.0, 8.0],
        ],
        feet: [Some(STAND), Some(Step { ahead: 0.135, ..STAND })],
        width: 0.115,
        out: 9.0,
    }
}

fn walk(t: f64) -> Moment {
    // The left foot comes down at 0. In the middle of its stance the body is highest and above it.
    let over = cos(t - 0.3);
    let swing = cos(t - 0.02);
    Moment {
        hips: [-0.019 * over, -0.036 + 0.017 * cos(2.0 * (t - 0.3)), 0.008 * sin(2.0 * t)],
        pelvis: [2.5, -5.0 * swing, 2.6 * over],
        chest: [2.0, 9.5 * swing, -2.4 * over],
        head: [-3.0, -4.0 * swing, -0.6 * over],
        arms: [
            [-23.0 * swing + 3.0, 7.0, 21.0 - 10.0 * cos(t - 0.08), 6.0],
            [23.0 * swing + 3.0, 7.0, 21.0 + 10.0 * cos(t - 0.08), 6.0],
        ],
        feet: [Some(WALK.step(t)), Some(WALK.step(t + 0.5))],
        width: 0.072,
        out: 5.0,
    }
}

fn run(t: f64) -> Moment {
    let over = cos(t - 0.15);
    let swing = cos(t - 0.0);
    Moment {
        hips: [-0.012 * over, -0.055 - 0.036 * cos(2.0 * (t - 0.13)), 0.0],
        pelvis: [9.0, -8.0 * swing, 3.0 * over],
        chest: [5.0, 17.0 * swing, -3.0 * over],
        head: [-10.0, -8.0 * swing, 0.0],
        arms: [
            [-40.0 * swing - 6.0, 11.0, 88.0 - 16.0 * cos(t - 0.05), 14.0],
            [40.0 * swing - 6.0, 11.0, 88.0 + 16.0 * cos(t - 0.05), 14.0],
        ],
        feet: [Some(RUN.step(t)), Some(RUN.step(t + 0.5))],
        width: 0.05,
        out: 3.0,
    }
}

/// On the spot: the game moves the figure up and down.
fn jump(t: f64) -> Moment {
    let t = t * 0.9;
    let line = |points: &[(f64, f64)]| path(points, t);
    let crouch = line(&[(0.0, 0.0), (0.12, 1.0), (0.21, 0.0), (0.66, 0.0), (0.75, 0.75), (0.9, 0.0)]);
    let tuck = |late: f64| line(&[(0.0, 0.0), (0.2, 0.0), (0.42 + late, 1.0), (0.68, 0.0), (0.9, 0.0)]);
    let arms = line(&[(0.0, 0.0), (0.12, -48.0), (0.26, 75.0), (0.5, 55.0), (0.74, 12.0), (0.9, 0.0)]);
    let wide = line(&[(0.0, 9.0), (0.26, 20.0), (0.5, 34.0), (0.74, 22.0), (0.9, 9.0)]);
    let toes = line(&[(0.0, 0.0), (0.15, 0.0), (0.21, -48.0), (0.4, -34.0), (0.66, -14.0), (0.7, 0.0), (0.9, 0.0)]);
    let foot = |ahead: f64, high: f64, late: f64| Step {
        ahead: ahead + 0.1 * high * tuck(late),
        up: high * tuck(late) + 0.0,
        pitch: toes,
    };
    Moment {
        hips: [0.0, -0.022 - 0.2 * crouch, -0.05 * crouch],
        pelvis: [1.0 + 16.0 * crouch, 0.0, 0.0],
        chest: [1.5 + 14.0 * crouch - 4.0 * tuck(0.0), 0.0, 0.0],
        head: [-1.0 - 18.0 * crouch, 0.0, 0.0],
        arms: [[arms, wide, 18.0 + 22.0 * tuck(0.0), 8.0], [arms - 4.0, wide, 18.0 + 26.0 * tuck(0.0), 8.0]],
        feet: [Some(foot(0.11, 0.3, 0.0)), Some(foot(0.135, 0.19, 0.03))],
        width: 0.115,
        out: 9.0,
    }
}

fn fall(t: f64) -> Moment {
    let sway = sin(t);
    Moment {
        hips: [0.0, -0.02, 0.0],
        pelvis: [6.0, 2.0 * sway, 0.0],
        chest: [6.0, -3.0 * sway, 0.0],
        head: [8.0, 0.0, 0.0],
        arms: [
            [22.0 + 8.0 * sway, 58.0 + 6.0 * cos(t), 34.0, 8.0],
            [22.0 - 8.0 * sway, 58.0 - 6.0 * cos(t), 34.0, 8.0],
        ],
        feet: [
            Some(Step { ahead: 0.24 + 0.02 * sway, up: 0.2, pitch: -26.0 }),
            Some(Step { ahead: 0.0 - 0.02 * sway, up: 0.1, pitch: -44.0 }),
        ],
        width: 0.12,
        out: 8.0,
    }
}

fn wave(t: f64) -> Moment {
    let up = path(&[(0.0, 0.0), (0.22, 1.0), (0.8, 1.0), (1.0, 0.0)], t);
    let side = if (0.2..0.82).contains(&t) { sin((t - 0.2) / 0.62 * 3.0) } else { 0.0 };
    let mut moment = idle(0.0);
    let arm = &mut moment.arms[1];
    *arm = [mix(arm[0], 12.0, up), mix(arm[1], 104.0, up), mix(arm[2], 74.0 + 20.0 * side, up), mix(arm[3], -84.0, up)];
    moment.head[2] = -4.0 * up;
    moment
}

struct Body<'a> {
    skeleton: &'a Skeleton,
}

impl<'a> Body<'a> {
    fn new(skeleton: &'a Skeleton) -> Self {
        Self { skeleton }
    }

    fn bone(&self, name: &str) -> usize {
        self.skeleton.find(name).expect("a bone of the figure")
    }

    fn place(&self, name: &str) -> Vec3 {
        self.skeleton.rest.place(self.skeleton, self.bone(name)).origin
    }

    fn pose(&self, moment: &Moment) -> Pose {
        let skeleton = self.skeleton;
        let mut pose = skeleton.rest.clone();
        let turn = |axis: Vec3, degrees: f64| Quat::from_axis_angle(axis, degrees * PI / 180.0);
        // Lean forward is a turn about the axis to the left, since forward is -Z.
        let body =
            |[lean, left, lift]: [f64; 3]| turn(Vec3::UP, left) * turn(Vec3::LEFT, lean) * turn(Vec3::BACK, lift);
        let [right, up, ahead] = moment.hips;
        let hips = self.bone("hips");
        pose.bones[hips].position += Vec3::new(right as f32, up as f32, -ahead as f32);
        pose.turn_bone(skeleton, hips, body(moment.pelvis));
        for (name, part) in [("spine", 0.45), ("chest", 0.55)] {
            pose.turn_bone(skeleton, self.bone(name), body(moment.chest.map(|angle| angle * part)));
        }
        for (name, part) in [("neck", 0.4), ("head", 0.6)] {
            pose.turn_bone(skeleton, self.bone(name), body(moment.head.map(|angle| angle * part)));
        }

        for (side, end) in ["l", "r"].into_iter().enumerate() {
            // Everything is thought for the left side and mirrored for the right one.
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let [swing, away, elbow, twist] = moment.arms[side];
            let arm = self.bone(&format!("upper_arm.{end}"));
            let forearm = self.bone(&format!("forearm.{end}"));
            let hand = self.bone(&format!("hand.{end}"));
            // The chest carries the arm along, so begin with where the arm is now.
            let chest = pose.place(skeleton, self.bone("chest")).basis.get_rotation_quaternion();
            let shoulder = self.bone(&format!("shoulder.{end}"));
            let raised = ((away - 50.0) / 60.0).clamp(0.0, 1.0) * 14.0;
            pose.turn_bone(skeleton, shoulder, turn(chest * Vec3::BACK, -sign * raised));
            let way = |bone: usize, below: usize, pose: &Pose| {
                pose.place(skeleton, below).origin - pose.place(skeleton, bone).origin
            };
            let lifted = chest * turn(Vec3::RIGHT, swing) * turn(Vec3::BACK, -sign * away);
            let down = lifted * Vec3::DOWN;
            let now = way(arm, forearm, &pose);
            pose.turn_bone(skeleton, arm, Quat::from_vectors(now, down));
            // The elbow bends towards the front, which `twist` turns inwards.
            let front = lifted * (turn(Vec3::UP, -sign * twist) * Vec3::FORWARD);
            let lower = down * real::cos(elbow * PI / 180.0) + front * real::sin(elbow * PI / 180.0);
            let now = way(forearm, hand, &pose);
            pose.turn_bone(skeleton, forearm, Quat::from_vectors(now, lower));
            // The palm looks at the body.
            let flat =
                pose.place(skeleton, hand).basis.get_rotation_quaternion() * Vec3::new(-0.7 * sign as f32, 0.7, 0.0);
            let lower = lower.normalized();
            let flat = (flat - lower * flat.dot(lower)).normalized();
            let out = chest * Vec3::new(-sign as f32, 0.0, -0.35);
            let out = (out - lower * out.dot(lower)).normalized();
            let turned = Quat::from_vectors(flat, out);
            pose.turn_bone(skeleton, forearm, Quat::IDENTITY.slerp(turned, 0.35));
            pose.turn_bone(skeleton, hand, Quat::IDENTITY.slerp(turned, 0.65));

            let Some(step) = moment.feet[side] else { continue };
            let foot = self.bone(&format!("foot.{end}"));
            let toe = self.bone(&format!("toe.{end}"));
            let (ankle, ball) = (self.place(&format!("foot.{end}")), self.place(&format!("toe.{end}")));
            let heel = Vec3::new(ball.x, 0.0, 0.08);
            let sole = Vec3::new(ball.x, 0.0, ball.z);
            // With the toes up the foot turns about its heel, with the heel up about the joint of the toes,
            // which stay flat on the ground.
            let pivot = if step.pitch > 0.0 { heel } else { ball };
            let tilt = turn(Vec3::RIGHT, step.pitch);
            let out = turn(Vec3::UP, sign * moment.out);
            let to = Vec3::new((-sign * moment.width) as f32, step.up as f32, -step.ahead as f32);
            let put = |point: Vec3| to + out * (tilt * (point - pivot) + pivot - sole);
            pose.reach(skeleton, foot, put(ankle), Some(out * Vec3::new(-0.12 * sign as f32, 0.0, -1.0)));
            let now = pose.place(skeleton, foot).basis.get_rotation_quaternion();
            pose.turn_bone(skeleton, foot, out * tilt * now.inverse());
            // The toes stay on the ground as the heel goes up.
            if step.pitch < 0.0 {
                let bent = (-step.pitch).min(52.0) * if step.up > 0.0 { 1.0 - ease(step.up / 0.09) } else { 1.0 };
                pose.turn_bone(skeleton, toe, turn(out * Vec3::RIGHT, bent));
            }
        }
        pose
    }
}
