//! An application for the Mac: a folder that looks like one file, and opens by a double click.
use super::{Plan, fresh, icon};
use agentengine_core::{Fault, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where the parts of it are.
pub struct Bundle {
    pub folder: PathBuf,
    contents: PathBuf,
}

impl Bundle {
    pub fn new(out: &Path, title: &str) -> Result<Self> {
        // A colon is a slash there, and a dot in front hides a file.
        let name: String = title.chars().map(|c| if "/:\\".contains(c) || c.is_control() { '-' } else { c }).collect();
        let folder = out.join(format!("{}.app", name.trim().trim_start_matches('.')));
        let contents = folder.join("Contents");
        for part in ["MacOS", "Resources"] {
            std::fs::create_dir_all(contents.join(part))?;
        }
        Ok(Self { folder, contents })
    }
    /// The program looks for its files here, see [`Args::folder`](crate::Args).
    pub fn files(&self) -> PathBuf {
        self.contents.join("Resources")
    }

    /// Everything but the files of the game.
    pub fn finish(&self, plan: &Plan, program: &Path) -> Result<()> {
        let name = program.file_name().unwrap_or_default();
        fresh(program, &self.contents.join("MacOS").join(name))?;
        std::fs::write(self.files().join("icon.icns"), icon::icns(&plan.icon)?)?;
        std::fs::write(self.contents.join("Info.plist"), list(plan, &name.to_string_lossy()))?;
        // The linker has signed the program for this Mac, but not what lies around it. Without a seal around all of it
        // a copy on another Mac counts as damaged.
        let seal = Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(&self.folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| {
                Fault::new(format!("codesign does not start: {e}")).fix("it is a part of macOS: look at PATH")
            })?;
        if !seal.status.success() {
            let cause = String::from_utf8_lossy(&seal.stderr).trim().to_owned();
            return Err(Fault::new(format!("codesign: {cause}")).fix(format!("remove {}", self.folder.display())));
        }
        Ok(())
    }
}

/// What the system wants to know before it starts the program.
fn list(plan: &Plan, program: &str) -> String {
    let texts = [
        ("CFBundleName", plan.title.as_str()),
        ("CFBundleDisplayName", &plan.title),
        ("CFBundleIdentifier", &plan.id),
        ("CFBundleExecutable", program),
        ("CFBundleIconFile", "icon"),
        ("CFBundleShortVersionString", &plan.version),
        ("CFBundleVersion", &plan.version),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("LSApplicationCategoryType", "public.app-category.games"),
        ("LSMinimumSystemVersion", "11.0"),
    ];
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
    );
    for (key, text) in texts {
        let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        out += &format!("\t<key>{key}</key>\n\t<string>{text}</string>\n");
    }
    // Without this it is drawn with half of the pixels and enlarged.
    out += "\t<key>NSHighResolutionCapable</key>\n\t<true/>\n";
    out += "\t<key>NSSupportsAutomaticGraphicsSwitching</key>\n\t<true/>\n</dict>\n</plist>\n";
    out
}

#[test]
fn a_bundle_has_a_name_that_a_file_can_have() {
    let folder = tempfile::tempdir().unwrap();
    let bundle = Bundle::new(folder.path(), "Cats & Dogs: 1/2").unwrap();
    assert!(bundle.folder.ends_with("Cats & Dogs- 1-2.app") && bundle.files().is_dir());
    let plan = Plan {
        title: "Cats & Dogs".into(),
        id: "local.cats".into(),
        version: "1.2.0".into(),
        icon: crate::picture::Pixels { width: 1, height: 1, rgba: vec![0; 4] },
    };
    let list = list(&plan, "cats");
    assert!(list.contains("<string>Cats &amp; Dogs</string>") && list.contains("<string>1.2.0</string>"));
}
