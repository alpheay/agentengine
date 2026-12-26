//! One still picture out of many, each seen a part of a pixel beside the others. So edges, leaves and what mirrors have as
//! many samples as somebody has time for.
use crate::picture::Pixels;
use agentengine_core::{Fault, Result};

/// More change nothing that 8 bits can show.
const MOST: u32 = 64;

/// Where in its pixel each picture looks. Any number of them is spread evenly, and their middle is that of the pixel.
fn shifts(count: u32) -> Vec<[f64; 2]> {
    // The sequence R2 of Martin Roberts.
    const STEPS: [f64; 2] = [0.754_877_666_246_692_7, 0.569_840_290_998_053_2];
    let all: Vec<_> = (0..count).map(|i| STEPS.map(|step| (0.5 + f64::from(i) * step).fract())).collect();
    let middle = [0, 1].map(|i| all.iter().map(|at| at[i]).sum::<f64>() / f64::from(count.max(1)));
    all.into_iter().map(|at| [at[0] - middle[0], at[1] - middle[1]]).collect()
}

/// The mean of `count` pictures as light, which an eye makes too of what is smaller than it can see. It is that of the
/// finished ones: before the curve, one sample of a lamp would still outshine all others in its pixel, and its edge would
/// keep its steps.
pub fn mean(count: u32, mut take: impl FnMut([f64; 2]) -> Result<Pixels>) -> Result<Pixels> {
    if !(1..=MOST).contains(&count) {
        return Err(
            Fault::new(format!("a picture out of {count}")).fix(format!("give `--fine` 1 to {MOST}, such as 16"))
        );
    }
    let light: Vec<f32> = (0..=255u8).map(|v| decode(f32::from(v) / 255.)).collect();
    let mut sums: Vec<f32> = Vec::new();
    let mut last = None;
    for shift in shifts(count) {
        let picture = take(shift)?;
        sums.resize(picture.rgba.len(), 0.);
        sums.iter_mut().zip(&picture.rgba).for_each(|(sum, v)| *sum += light[usize::from(*v)]);
        last = Some(picture);
    }
    let mut picture = last.ok_or_else(|| Fault::new("no picture"))?;
    for (v, sum) in picture.rgba.iter_mut().zip(&sums) {
        *v = (encode(sum / count as f32) * 255.).round() as u8;
    }
    Ok(picture)
}

fn decode(v: f32) -> f32 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn encode(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}

#[test]
fn the_mean_is_that_of_the_light() {
    let picture = |v: u8| Pixels { width: 1, height: 1, rgba: vec![v, 255 - v, 0, 255] };
    // Equal ones stay what they are, however many there are.
    for v in 0..=255 {
        assert_eq!(mean(7, |_| Ok(picture(v))).unwrap().rgba, picture(v).rgba);
    }
    // Half of the light is not half of the number.
    let mut next = [0, 255].into_iter();
    assert_eq!(mean(2, |_| Ok(picture(next.next().unwrap()))).unwrap().rgba, [188, 188, 0, 255]);
    assert_eq!(shifts(1), [[0.; 2]]);
    let all = shifts(16);
    // Each quarter of the pixel has its share.
    for (right, down) in [(false, false), (false, true), (true, false), (true, true)] {
        let own = all.iter().filter(|at| (at[0] > 0.) == right && (at[1] > 0.) == down).count();
        assert!((3..=5).contains(&own), "{own} of 16: {all:?}");
    }
    assert!(all.iter().flatten().all(|v| v.abs() < 0.6));
    assert!(mean(65, |_| Ok(picture(0))).unwrap_err().fix.contains("64"));
}
