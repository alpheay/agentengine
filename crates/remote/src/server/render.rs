//! What the renderer answers between two frames.
use super::port::{Inbox, Request};
use agentengine_core::{Fault, Result, Tick};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The largest side of a picture.
const LARGEST: u64 = 16_384;

/// The renderer as a client sees it. Every call happens between two frames.
pub trait RenderSide {
    /// The tick of the newest state that the renderer has.
    fn tick(&self) -> Tick;

    /// Draw the newest published state and write it as a PNG. Without a size it
    /// is the one of the window. The file is new and empty, and complete when this
    /// returns. It gets the name that the client chose afterwards.
    fn shot(&mut self, file: &mut File, size: Option<[u32; 2]>) -> Result<()>;

    /// Like [`shot`](Self::shot), from another place or with more to see.
    fn picture(&mut self, file: &mut File, picture: &Picture) -> Result<()> {
        let plain = Picture { size: picture.size, ..Picture::default() };
        if *picture != plain {
            return Err(Fault::new("this game only takes pictures as the player sees it"));
        }
        self.shot(file, picture.size)
    }

    /// Where the camera of the last [`picture`](Self::picture) stands, if it had to find a place for one.
    fn framed(&mut self) -> Value {
        Value::Null
    }

    /// One PNG with several views side by side, each with its name.
    fn sheet(&mut self, file: &mut File, views: &[String]) -> Result<()>;

    /// Read data tables and shaders again. What fails keeps its old contents
    /// and is returned.
    fn reload(&mut self) -> Vec<Fault>;

    /// How long each pass of the last frame took, in the order of the passes.
    fn frame(&self) -> Vec<(String, Duration)>;

    /// Do what the window does with an event of this kind.
    fn input(&mut self, input: Input) -> Result<()>;

    /// A verb of the game itself. `None` when there is no such verb.
    fn other(&mut self, _verb: &str, _args: &Value) -> Option<Result<Value>> {
        None
    }
}

/// What a client wants to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// Without one it is that of the window.
    pub size: Option<[u32; 2]>,
    /// The name of a view of the game, or a place to look from as JSON:
    /// `{"eye": [x, y, z], "target": [x, y, z]}`.
    pub view: Option<Value>,
    /// What is drawn on top, such as `physics` or `names`. The game knows which there are.
    pub overlays: Vec<String>,
    /// Only what is around this entity.
    pub around: Option<String>,
    /// Only this rectangle: left, top, width and height, in the pixels of a picture of that size.
    pub crop: Option<[f64; 4]>,
    /// So many times as large as in that picture. Without one a part is as large as it is useful.
    pub zoom: Option<f64>,
    /// The mean of so many pictures of the same moment, each a part of a pixel beside the others.
    pub fine: Option<u32>,
}

/// Something a player does with a keyboard or a pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// The game knows the names of its keys and refuses others.
    Key {
        name: String,
        down: bool,
    },
    Button {
        name: String,
        down: bool,
    },
    /// In the pixels of the window, from its upper left corner.
    Pointer {
        x: f64,
        y: f64,
    },
    /// In points of the mouse, to the right and down, wherever the pointer is. It turns the view of a game that has
    /// captured the mouse.
    Motion {
        x: f64,
        y: f64,
    },
    /// Lines, to the right and up.
    Wheel {
        x: f64,
        y: f64,
    },
    Text(String),
}

/// Belongs to the thread of the renderer.
pub struct RenderPort {
    inbox: Inbox,
}

impl RenderPort {
    pub(super) const VERBS: [&str; 5] = ["shot", "sheet", "reload", "frame", "input"];

    pub(super) fn new(inbox: Inbox) -> Self {
        Self { inbox }
    }

    /// Answer what clients have asked. Call it before every frame. Without a
    /// request this is one atomic load.
    #[inline]
    pub fn serve(&mut self, game: &mut impl RenderSide) {
        for _ in 0..self.inbox.len() {
            let Some(request) = self.inbox.take() else { break };
            handle(request, game);
        }
    }
}

fn handle(request: Request, game: &mut impl RenderSide) {
    let result = match request.verb.as_str() {
        "shot" => shot(&request, game),
        "sheet" => sheet(&request, game),
        "reload" => Ok(json!({"errors": game.reload()})),
        "frame" => {
            let pass = |(name, time): (String, Duration)| json!({"pass": name, "ms": time.as_secs_f64() * 1000.0});
            Ok(game.frame().into_iter().map(pass).collect())
        }
        "input" => read(&request).and_then(|input| game.input(input)).map(|()| Value::Null),
        verb => match game.other(verb, request.args()) {
            Some(result) => result,
            None => return request.unknown(),
        },
    };
    request.answer(game.tick(), result);
}

fn shot(request: &Request, game: &mut impl RenderSide) -> Result<Value> {
    let file = picture(request)?;
    let size = &request.args()["size"];
    let size = match size.as_array().map(Vec::as_slice) {
        None if size.is_null() => None,
        Some([width, height]) => Some([side(width)?, side(height)?]),
        _ => return Err(Fault::new(format!("a size is a list of width and height, not {size}"))),
    };
    let view = Some(&request.args()["view"]).filter(|view| !view.is_null()).cloned();
    let overlays = if request.args()["overlays"].is_null() { Vec::new() } else { request.texts("overlays")? };
    let around = &request.args()["around"];
    let around = (!around.is_null()).then(|| request.text("around").map(str::to_owned)).transpose()?;
    let zoom = (!request.args()["zoom"].is_null()).then(|| request.number("zoom")).transpose()?;
    let crop = &request.args()["crop"];
    let sides: Vec<f64> = crop.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
    let crop = match sides[..] {
        [x, y, w, h] => Some([x, y, w, h]),
        _ if crop.is_null() => None,
        _ => return Err(Fault::new(format!("`crop` is a list of left, top, width and height, not {crop}"))),
    };
    let fine = &request.args()["fine"];
    let wrong = || Fault::new(format!("`fine` is a number of pictures, not {fine}")).fix("such as 16");
    let count = || fine.as_u64().and_then(|count| u32::try_from(count).ok()).ok_or_else(wrong);
    let fine = (!fine.is_null()).then(count).transpose()?;
    let mut done = draw(&file, |new| game.picture(new, &Picture { size, view, overlays, around, crop, zoom, fine }))?;
    let framed = game.framed();
    if !framed.is_null() {
        done["frame"] = framed;
    }
    Ok(done)
}

/// Let the game write a new file and then give it the name of the old one. A
/// link with that name is replaced, and what it leads to stays as it is.
fn draw(file: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<Value> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let new = file.with_file_name(format!(".x-{}-{count}.png", std::process::id()));
    let fault = |e: std::io::Error, path: &Path| Fault::from(e).at(path.to_string_lossy(), 0);
    // Nobody else has this name.
    let mut picture = File::create_new(&new).map_err(|e| fault(e, &new))?;
    let done = write(&mut picture);
    drop(picture);
    let done = done.and_then(|()| fs::rename(&new, file).map_err(|e| fault(e, file)));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done.map(|()| json!({"file": file.to_string_lossy()}))
}

fn side(value: &Value) -> Result<u32> {
    let fits = value.as_u64().filter(|side| (1..=LARGEST).contains(side));
    let fits = fits.and_then(|side| u32::try_from(side).ok());
    fits.ok_or_else(|| Fault::new(format!("the side of a picture is a number from 1 to {LARGEST}, not {value}")))
}

fn sheet(request: &Request, game: &mut impl RenderSide) -> Result<Value> {
    let file = picture(request)?;
    let views = request.texts("views")?;
    if views.is_empty() {
        return Err(Fault::new("a sheet needs at least one view"));
    }
    draw(&file, |new| game.sheet(new, &views))
}

/// Pictures replace older ones, so the name must be one of a picture.
fn picture(request: &Request) -> Result<PathBuf> {
    let file = request.file("file")?;
    if file.extension().is_none_or(|e| !e.eq_ignore_ascii_case("png")) {
        return Err(Fault::new(format!("`{}` does not end in .png", file.display())));
    }
    Ok(file)
}

fn read(request: &Request) -> Result<Input> {
    let down = || match &request.args()["down"] {
        Value::Bool(down) => Ok(*down),
        other => Err(Fault::new(format!("`input` needs true or false as `down`, found {other}"))),
    };
    let name = || request.text("name").map(str::to_owned);
    Ok(match request.text("kind")? {
        "key" => Input::Key { name: name()?, down: down()? },
        "button" => Input::Button { name: name()?, down: down()? },
        "pointer" => Input::Pointer { x: request.number("x")?, y: request.number("y")? },
        "motion" => Input::Motion { x: request.number("x")?, y: request.number("y")? },
        "wheel" => Input::Wheel { x: request.number("x")?, y: request.number("y")? },
        "text" => Input::Text(request.text("text")?.to_owned()),
        other => {
            let fix = "use key, button, pointer, motion, wheel or text";
            return Err(Fault::new(format!("there is no input `{other}`")).fix(fix));
        }
    })
}
