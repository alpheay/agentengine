//! Gamepads that shake. The state knows nothing of it.
use agentengine_reflect::Reflect;

/// A shake of the gamepad, from [`Step::rumble`](crate::Step::rumble).
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Rumble {
    /// The slow motor, from 0 to 1: an engine, a hit.
    pub strong: f32,
    /// The fast one: a click, gravel.
    pub weak: f32,
    pub seconds: f64,
    pub curve: RumbleCurve,
}

/// How strong a [`Rumble`] is over its time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum RumbleCurve {
    #[default]
    Steady,
    /// Strong at first, then less and less: an explosion.
    Fade,
    /// More and more, and then nothing: something is charged.
    Rise,
    /// Four times a second: a heart, an alarm.
    Pulse,
}
impl RumbleCurve {
    /// From 0 to 1, `seconds` after the beginning.
    fn at(self, seconds: f64, whole: f64) -> f32 {
        let part = (seconds / whole.max(1e-6)).clamp(0., 1.) as f32;
        match self {
            Self::Steady => 1.,
            Self::Fade => (1. - part) * (1. - part),
            Self::Rise => part * part,
            Self::Pulse => f32::from(u8::from((seconds * 4.).fract() < 0.5)),
        }
    }
}

/// The drivers look twenty times a second. A shorter shake would sometimes be missed.
const SHORTEST: f64 = 0.06;

/// All shakes of the moment as one.
#[derive(Default)]
pub(crate) struct Shaker {
    all: Vec<(Rumble, f64)>,
}
impl Shaker {
    /// Take new ones, and let time pass. Returns the strong and the weak motor.
    pub fn go_on(&mut self, new: impl IntoIterator<Item = Rumble>, seconds: f64) -> [f32; 2] {
        self.all.iter_mut().for_each(|(_, since)| *since += seconds);
        let long = |rumble: Rumble| Rumble { seconds: rumble.seconds.max(SHORTEST), ..rumble };
        self.all.extend(new.into_iter().filter(|rumble| rumble.seconds.is_finite()).map(|new| (long(new), 0.)));
        self.all.retain(|(rumble, since)| *since < rumble.seconds);
        // Two weak ones are stronger than one, and never more than all.
        let mix = |motor: fn(&Rumble) -> f32| {
            let calm = |(rumble, since): &(Rumble, f64)| {
                let now = motor(rumble) * rumble.curve.at(*since, rumble.seconds);
                if now.is_finite() { 1. - now.clamp(0., 1.) } else { 1. }
            };
            1. - self.all.iter().map(calm).product::<f32>()
        };
        [mix(|rumble| rumble.strong), mix(|rumble| rumble.weak)]
    }
    pub fn stop(&mut self) {
        self.all.clear();
    }
}

#[test]
fn shakes_follow_their_curves_add_up_and_end() {
    let one = |strong: f32, seconds: f64, curve: RumbleCurve| Rumble { strong, weak: strong * 0.5, seconds, curve };
    let mut shaker = Shaker::default();
    assert_eq!(shaker.go_on([one(0.5, 0.2, RumbleCurve::Steady)], 0.), [0.5, 0.25]);
    assert_eq!(shaker.go_on([one(0.5, 0.1, RumbleCurve::Steady)], 0.05), [0.75, 0.4375]);
    assert_eq!(shaker.go_on([], 0.1), [0.5, 0.25], "only the first goes on");
    assert_eq!(shaker.go_on([], 0.1), [0., 0.]);
    let mut run = |curve| {
        [0., 0.25, 0.25, 0.25, 0.25].map(|dt| {
            let new = (dt == 0.).then(|| one(1., 1., curve));
            shaker.go_on(new, dt)[0]
        })
    };
    assert_eq!(run(RumbleCurve::Fade), [1., 0.5625, 0.25, 0.0625, 0.]);
    assert_eq!(run(RumbleCurve::Rise), [0., 0.0625, 0.25, 0.5625, 0.]);
    // Too short for the drivers, and nonsense.
    assert_eq!(shaker.go_on([one(1., 0.001, RumbleCurve::Steady)], 0.)[0], 1.);
    assert_eq!(shaker.go_on([one(f32::NAN, 1., RumbleCurve::Steady)], 0.05)[0], 1.);
    shaker.stop();
    assert_eq!(shaker.go_on([one(9., 1., RumbleCurve::Steady)], 0.)[0], 1.);
}
