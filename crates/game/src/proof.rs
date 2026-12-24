//! Does a window show what `shot` says? With the argument `--proof FOLDER`, which only tests know, a window compares
//! what it has just handed to the system with a picture for an agent, in several sizes. Then it ends.
use crate::picture::Pixels;
use agentengine_core::{Fault, Result};
use agentengine_platform::Window;
use agentengine_reflect::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::window::Fullscreen;

/// What happens to the window before each look.
const STEPS: [(&str, Wish); 7] = [
    ("opened", Wish::Nothing),
    ("larger", Wish::Points(1400., 800.)),
    ("odd", Wish::Pixels(701, 433)),
    ("narrow", Wish::Pixels(300, 640)),
    ("whole-screen", Wish::Whole(true)),
    ("window-again", Wish::Whole(false)),
    ("as-before", Wish::Points(1280., 720.)),
];
/// The size has to stay the same for so long. The system moves a window to the whole screen in steps.
const REST: Duration = Duration::from_millis(250);
const PATIENCE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy)]
enum Wish {
    Nothing,
    Points(f64, f64),
    Pixels(u32, u32),
    Whole(bool),
}

pub struct Proof {
    folder: PathBuf,
    step: usize,
    asked: Option<Instant>,
    /// The size of the last picture, and since when.
    size: ([u32; 2], Instant),
    looks: Vec<Value>,
    pub ok: bool,
}

impl Proof {
    pub fn new(folder: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&folder)?;
        Ok(Self { folder, step: 0, asked: None, size: ([0; 2], Instant::now()), looks: Vec::new(), ok: true })
    }

    /// Before each picture. `false` after the last look, which prints everything as one line of JSON.
    pub fn goes_on(&mut self, window: &Window) -> Result<bool> {
        let Some((name, wish)) = STEPS.get(self.step) else {
            println!("{}", json!({"ok": self.ok, "scale": window.scale_factor(), "looks": self.looks}));
            return Ok(false);
        };
        match self.asked {
            None => {
                match *wish {
                    Wish::Nothing => {}
                    Wish::Points(x, y) => drop(window.request_inner_size(LogicalSize::new(x, y))),
                    Wish::Pixels(x, y) => drop(window.request_inner_size(PhysicalSize::new(x, y))),
                    Wish::Whole(whole) => window.set_fullscreen(whole.then_some(Fullscreen::Borderless(None))),
                }
                self.asked = Some(Instant::now());
                self.size.1 = Instant::now();
            }
            Some(asked) if asked.elapsed() > PATIENCE => {
                return Err(Fault::new(format!("the window was never seen in the state `{name}`"))
                    .fix("do not cover it, and let the screen be awake and unlocked"));
            }
            Some(_) => {}
        }
        Ok(true)
    }

    /// A picture of this size is about to be shown. `true` if it is the one to compare.
    pub fn wants(&mut self, size: [u32; 2]) -> bool {
        if self.size.0 != size {
            self.size = (size, Instant::now());
        }
        self.size.1.elapsed() > REST
    }

    /// `shown` is from the window, and `told` is what an agent gets.
    pub fn compare(&mut self, window: &Window, shown: &Pixels, told: &Pixels) -> Result<()> {
        let name = STEPS[self.step].0;
        let pairs = shown.rgba.chunks_exact(4).zip(told.rgba.chunks_exact(4));
        let far = pairs.map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0));
        let (most, other) = far.fold((0, 0), |(most, other), far| (far.max(most), other + usize::from(far > 0)));
        let inner = <[u32; 2]>::from(window.inner_size());
        let sizes = [shown.width, shown.height] == inner && [told.width, told.height] == inner;
        self.ok &= sizes && most == 0;
        for (picture, from) in [(shown, "window"), (told, "shot")] {
            picture.write_png(self.folder.join(format!("{name}-{from}.png")))?;
        }
        self.looks.push(json!({
            "at": name,
            "window": inner,
            "picture": [shown.width, shown.height],
            "shot": [told.width, told.height],
            "other_pixels": other,
            "largest_difference": most,
        }));
        (self.step, self.asked) = (self.step + 1, None);
        Ok(())
    }
}
