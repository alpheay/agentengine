//! The effects of the engine. They are ordinary files, and a good start for others.
macro_rules! files {
    ($($name:literal)*) => { &[$(($name, include_str!(concat!("../effects/", $name, ".toml")))),*] };
}
pub(crate) const FILES: &[(&str, &str)] = files! {
    "blood" "confetti" "dust" "exhaust" "explosion" "fire"
    "healing" "leaves" "magic" "muzzle_flash" "rain" "smoke"
    "snow" "sparks" "splash" "waterfall_mist"
};

/// The names of the effects of the engine.
pub fn names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, _)| *name)
}

/// The file of an effect of the engine, to copy and change: `source("fire")`.
pub fn source(name: &str) -> Option<&'static str> {
    FILES.iter().find(|(own, _)| *own == name).map(|(_, text)| *text)
}
