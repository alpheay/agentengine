//! The files below `assets`, and what the engine makes by itself.
use agentengine_assets::{Assets, Format, Model, Root, Sound, Texture as Stored, Watcher, cook};
use agentengine_core::{Fault, Result};
use agentengine_render::{Format as Pixel, Pixels, Texture, TextureKind};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Opened when somebody asks for the first file, so a game without files does not wait for it.
pub struct Library {
    root: PathBuf,
    state: State,
    watcher: Option<Watcher>,
    textures: HashMap<String, Option<Texture>>,
    /// To tell once.
    pub faults: Vec<Fault>,
    /// Goes up when a file has changed.
    pub version: u32,
}

enum State {
    Closed,
    Open(Assets),
    Absent,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self { root, state: State::Closed, watcher: None, textures: HashMap::new(), faults: Vec::new(), version: 0 }
    }

    /// Files are cooked into `.x/assets`, or come from `assets.pack` beside a program for players.
    pub fn assets(&mut self) -> Option<&Assets> {
        if let State::Closed = self.state {
            self.state = match self.open() {
                Ok(Some(assets)) => State::Open(assets),
                Ok(None) => State::Absent,
                Err(fault) => {
                    self.faults.push(fault);
                    State::Absent
                }
            };
        }
        match &self.state {
            State::Open(assets) => Some(assets),
            _ => None,
        }
    }

    fn open(&mut self) -> Result<Option<Assets>> {
        if cfg!(feature = "packaged") {
            return pack();
        }
        let folder = self.root.join("assets");
        if !folder.is_dir() {
            return Ok(None);
        }
        let (out, roots) = (self.root.join(".x/assets"), vec![Root::new("", folder)]);
        std::fs::create_dir_all(&out)?;
        self.faults.extend(cook(&roots, &out)?.faults);
        let assets = Assets::open(&out)?;
        match Watcher::start(assets.clone(), roots, out, &self.root, Vec::new()) {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(fault) => self.faults.push(fault),
        }
        Ok(Some(assets))
    }

    /// Take over changed files. Call it once per picture.
    pub fn poll(&mut self) {
        let Some(watcher) = &self.watcher else { return };
        for change in watcher.poll() {
            self.faults.extend(change.faults);
            self.textures.clear();
            self.version += 1;
        }
    }
    /// Look at everything again.
    pub fn reload(&mut self) {
        (self.state, self.watcher) = (State::Closed, None);
        self.textures.clear();
        self.version += 1;
    }

    fn missing(&self, file: &str) -> Fault {
        Fault::new("there is no such file")
            .at(format!("assets/{file}"), 0)
            .fix(format!("put it into {}", self.root.join("assets").display()))
    }

    pub fn model(&mut self, file: &str) -> Option<Arc<Model>> {
        let found = match self.assets() {
            Some(assets) => assets.get::<Model>(file),
            None => Err(self.missing(file)),
        };
        found.map_err(|fault| self.faults.push(fault)).ok()
    }

    pub fn sound(&mut self, file: &str) -> Result<Arc<Sound>> {
        match self.assets() {
            Some(assets) => assets.get::<Sound>(file),
            None => Err(self.missing(file)),
        }
    }

    /// `checker`, `grid`, `dots` or a file. A missing one is white.
    pub fn texture(&mut self, file: &str) -> Texture {
        if let Some(known) = self.textures.get(file) {
            return known.clone().unwrap_or(Texture::White);
        }
        let made = match own(file) {
            Some(texture) => texture,
            None => match self.assets() {
                Some(assets) => assets.get::<Stored>(file).and_then(|stored| convert(file, &stored)),
                None => Err(self.missing(file)),
            },
        };
        let made = made.map_err(|fault| self.faults.push(fault)).ok();
        self.textures.insert(file.into(), made.clone());
        made.unwrap_or(Texture::White)
    }
}

/// `assets.pack` beside the program. It is opened once, for the scenes and for everything else.
pub fn pack() -> Result<Option<Assets>> {
    static PACK: OnceLock<Result<Option<Assets>>> = OnceLock::new();
    let open = || {
        let exe = std::env::current_exe()?;
        let pack = exe.parent().map(|folder| folder.join("assets.pack")).filter(|pack| pack.is_file());
        pack.map(Assets::open).transpose()
    };
    PACK.get_or_init(open).clone()
}

fn convert(file: &str, stored: &Stored) -> Result<Texture> {
    if stored.format != Format::Rgba8 || stored.layers != 1 {
        return Err(Fault::new("only a single picture without block compression can be a texture here")
            .at(format!("assets/{file}"), 0)
            .fix("change its recipe, or leave it out"));
    }
    let pixels = Pixels {
        size: [stored.width, stored.height, 1],
        kind: TextureKind::D2,
        format: Pixel::Rgba8,
        bytes: stored.data().to_vec(),
    };
    Texture::mipmapped(pixels, stored.levels)
}

/// Patterns that show size and motion without a file. They are bright, because the color of the material is
/// multiplied with them.
fn own(name: &str) -> Option<Result<Texture>> {
    const SIDE: usize = 256;
    let shade: fn(f64, f64) -> f64 = match name {
        "checker" => |x, y| if (x < 0.5) == (y < 0.5) { 1. } else { 0.82 },
        "grid" => |x, y| {
            let edge = |v: f64, n: f64, width: f64| {
                let cell = (v * n).fract();
                cell.min(1. - cell) / n < width
            };
            if edge(x, 1., 0.008) || edge(y, 1., 0.008) {
                0.7
            } else if edge(x, 4., 0.003) || edge(y, 4., 0.003) {
                0.88
            } else {
                1.
            }
        },
        "dots" => |x, y| if (x - 0.5).hypot(y - 0.5) < 0.12 { 0.7 } else { 1. },
        _ => return None,
    };
    let mut level: Vec<f64> = (0..SIDE * SIDE)
        .map(|i| {
            // Four samples make the edges smooth.
            let at = |v: usize, o: f64| (v as f64 + o) / SIDE as f64;
            let (x, y) = (i % SIDE, i / SIDE);
            [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .iter()
                .map(|(a, b)| shade(at(x, *a), at(y, *b)) * 0.25)
                .sum()
        })
        .collect();
    let (mut bytes, mut side, mut levels) = (Vec::new(), SIDE, 0);
    loop {
        for v in &level {
            let v = (v * 255.).round() as u8;
            bytes.extend([v, v, v, 255]);
        }
        levels += 1;
        if side == 1 {
            break;
        }
        side /= 2;
        level = (0..side * side)
            .map(|i| {
                let (x, y) = (2 * (i % side), 2 * (i / side));
                let row = side * 2;
                (level[y * row + x] + level[y * row + x + 1] + level[(y + 1) * row + x] + level[(y + 1) * row + x + 1])
                    * 0.25
            })
            .collect();
    }
    let size = [SIDE as u32, SIDE as u32, 1];
    Some(Texture::mipmapped(Pixels { size, kind: TextureKind::D2, format: Pixel::Rgba8, bytes }, levels))
}

#[test]
fn a_missing_file_is_told_and_the_patterns_need_none() {
    let folder = tempfile::tempdir().unwrap();
    let mut library = Library::new(folder.path().to_owned());
    for name in ["checker", "grid", "dots"] {
        assert_eq!(library.texture(name).size(), [256, 256]);
    }
    assert!(library.faults.is_empty());
    assert!(matches!(library.texture("wood.png"), Texture::White));
    library.texture("wood.png");
    assert_eq!(library.faults.len(), 1);
    assert_eq!(library.faults[0].file, "assets/wood.png");
}
