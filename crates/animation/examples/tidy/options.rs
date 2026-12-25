//! What the tool is asked to do: a TOML file, and arguments with the same names.
use agentengine_animation::{Names, Times};
use agentengine_core::table::{self, Problems};
use agentengine_core::{Color, Fault};
use agentengine_reflect::{Reader, Reflect, Shapes, Value, write};
use std::collections::BTreeMap;

/// Every option can stand in the file, `height = 1.8`, or be an argument, `--height 1.8`. One entry of a table is
/// `--clips.walk Walking_A`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Options {
    /// The files to read. The first one gives the bones and the shapes, the others only clips. Their bones belong
    /// together by their names, whatever their proportions are.
    pub files: Names,
    /// The file to write.
    pub out: String,

    /// The clips to keep by their new names: `clips = { walk = "Walking_A" }`. Without any all are kept.
    pub clips: BTreeMap<String, String>,
    /// `false` leaves out all clips, for a character that plays those of another file.
    pub motion: bool,
    /// The part of a clip to keep, in seconds, by its new name: `cut = { hit = [0.1, 0.6] }`.
    pub cut: BTreeMap<String, [f64; 2]>,
    /// Clips to write backwards, by their new names: `backwards = ["run_back"]` makes one out of a run.
    pub backwards: Names,
    /// Events by the new names of the clips: `events = { chop = { hit = 0.4 } }`.
    pub events: BTreeMap<String, BTreeMap<String, Times>>,
    /// Write an event `footstep` where a foot comes down, in all clips that walk or run.
    pub footsteps: bool,
    /// How far a hand, a foot or any other bone may be from where the file had it, in millimetres.
    #[reflect(min = 0.01, max = 100)]
    pub error: f64,

    /// How high the model shall be, in metres. 0 leaves it to `scale`. Characters that share clips need the same
    /// `scale` and not the same height: take the number that is printed for the first one.
    #[reflect(min = 0)]
    pub height: f64,
    #[reflect(min = 0.000001)]
    pub scale: f64,
    /// Degrees to the left. Without it a body is turned so that it looks to -Z, as its left and right bones tell.
    pub turn: Option<f64>,
    /// Put the lowest point of the model at y = 0.
    pub ground: bool,
    /// Put the middle of the model above the origin, for a thing without bones.
    pub center: bool,

    /// `false` leaves out everything that can be seen, for a file with nothing but clips.
    pub shapes: bool,
    /// Join all meshes with the same material that move together.
    pub merge: bool,
    /// Nodes to leave out with all below them.
    pub drop: Names,
    /// Bones to keep although they bend nothing and look like helpers of the animator.
    pub keep: Names,
    /// Things that are held, each written beside `out` as a file of its own: `parts = { sword = "1H_Sword" }`. The
    /// origin of such a file is the bone that holds it, so that `attached = { bone = ".." }` puts it back.
    pub parts: BTreeMap<String, String>,
    /// Parts of a material by their colour in its picture: `colors = { skin = "#e0ac84", cloth = "#3b5a8a" }` gives
    /// each face the name of the colour that is nearest. A scene can then paint them one by one. The tool prints the
    /// colours that it finds.
    pub colors: BTreeMap<String, Color>,
    /// Faces of a thing without bones by their colour in its picture, each written beside `out` as a file of its own:
    /// `apart = { gem = ["#2f7fe0", "#21569b"] }`. A scene can then let the gem of a ring shine.
    pub apart: BTreeMap<String, Names>,
    /// Faces are seen from their front alone, whatever the file says. It is less work, a flash works on it, and it is
    /// right for whatever is closed: look at capes and leaves.
    pub one_side: bool,
    /// New names of materials: `materials = { metal = "Mat.003" }`.
    pub materials: BTreeMap<String, String>,

    /// Pictures become no larger than this, in texels.
    #[reflect(min = 1, max = 8192)]
    pub texture: u32,
    pub picture: Kind,
    /// Write the picture to this file and let the model name it, instead of having it inside:
    /// `share = "assets/textures/castle.webp"`. For many models that have one picture together, such as the parts of a
    /// level. A game loads it once then.
    pub share: String,
    /// Of JPEG pictures.
    #[reflect(min = 1, max = 100)]
    pub quality: u8,
}

/// How pictures are stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Kind {
    /// WebP without loss, or JPEG if that is much smaller and the picture has no holes.
    #[default]
    Auto,
    Webp,
    Jpeg,
    Png,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            files: Names::default(),
            out: String::new(),
            clips: BTreeMap::new(),
            motion: true,
            cut: BTreeMap::new(),
            backwards: Names::default(),
            events: BTreeMap::new(),
            footsteps: false,
            error: 1.0,
            height: 0.0,
            scale: 1.0,
            turn: None,
            ground: true,
            center: false,
            shapes: true,
            merge: true,
            drop: Names::default(),
            keep: Names::default(),
            parts: BTreeMap::new(),
            colors: BTreeMap::new(),
            apart: BTreeMap::new(),
            one_side: false,
            materials: BTreeMap::new(),
            texture: 1024,
            picture: Kind::Auto,
            share: String::new(),
            quality: 90,
        }
    }
}

impl Options {
    /// From the command line. What stands later wins.
    pub fn of(arguments: &[String]) -> Result<Self, Vec<Fault>> {
        let mut options = Self::default();
        let mut files = Vec::new();
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            if let Some(name) = argument.strip_prefix("--") {
                let value = rest.next().ok_or_else(|| vec![Fault::new(format!("--{name} needs a value"))])?;
                write(&mut options, &name.replace('.', "/"), value)
                    .map_err(|fault| vec![Fault { cause: format!("--{name}: {}", fault.cause), ..fault }])?;
            } else if argument.ends_with(".toml") {
                options = Self::read(argument)?;
            } else {
                files.push(argument.clone());
            }
        }
        if !files.is_empty() {
            options.files = Names(files);
        }
        if options.files.0.is_empty() || options.out.is_empty() {
            let fix = "write `tidy hero.glb --out assets/hero.glb`, or `tidy hero.toml` with `files` and `out`";
            return Err(vec![Fault::new("a file to read and one to write are needed").fix(fix)]);
        }
        Ok(options)
    }

    fn read(path: &str) -> Result<Self, Vec<Fault>> {
        let text = std::fs::read_to_string(path).map_err(|e| vec![Fault::from(e).at(path, 0)])?;
        let value: Value = table::parse(path, &text)?;
        let mut reader = Reader::strict();
        let options = Self::from_value(&value, &mut reader);
        let mut problems = Problems::default();
        for problem in reader.take_problems() {
            problems.at(problem.path.replace('/', "."), problem.cause, problem.fix);
        }
        let faults = problems.faults(path, &text);
        options.filter(|_| faults.is_empty()).ok_or(faults)
    }

    /// All options with their comments.
    pub fn help() -> String {
        let mut shapes = Shapes::default();
        Self::describe(&mut shapes);
        shapes.text()
    }
}
