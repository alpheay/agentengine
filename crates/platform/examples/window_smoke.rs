//! Hidden, self-closing main-thread smoke test. No render surface or audio.
use agentengine_core::{Fault, Result};
use agentengine_platform::{App, Desktop, Input, WindowAttributes, run_with_simulation};
use std::{sync::mpsc::Sender, thread, time::Duration};

#[cfg(target_os = "macos")]
#[path = "window_smoke/pointer.rs"]
mod pointer;

struct Probe {
    sender: Sender<()>,
    resized: bool,
    requested: bool,
    quit: bool,
}
impl App for Probe {
    fn ready(&mut self, d: &mut Desktop) -> Result<()> {
        if std::env::args().nth(1).as_deref() == Some("faults") {
            return Err(Fault::new("Display failed").fix("Check the driver"));
        }
        d.window.request_redraw();
        Ok(())
    }
    fn input(&mut self, event: Input) {
        match event {
            Input::Resize { scale, .. } => self.resized = scale > 0.,
            Input::Quit => {
                self.sender.send(()).expect("worker listening for quit");
                self.quit = true;
            }
            _ => {}
        }
    }
    fn draw(&mut self, _: &mut Desktop) -> Result<bool> {
        if self.quit {
            return Ok(false);
        }
        assert!(self.resized);
        if !self.requested {
            self.requested = true;
            #[cfg(target_os = "macos")]
            post_quit();
            #[cfg(not(target_os = "macos"))]
            self.input(Input::Quit);
        }
        Ok(cfg!(target_os = "macos"))
    }
}

#[cfg(target_os = "macos")]
fn post_quit() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, ns_string};
    let app = NSApplication::sharedApplication(MainThreadMarker::new().expect("main thread"));
    assert!(app.mainMenu().is_some(), "missing application menu");
    if std::env::args().nth(1).as_deref() == Some("system") {
        // Ask Launch Services to terminate this process only, as the Dock does.
        let pid = std::process::id();
        thread::spawn(move || {
            let script = format!(
                "ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}).terminate"
            );
            let status = std::process::Command::new("osascript")
                .args(["-l", "JavaScript", "-e", &script])
                .status()
                .expect("send system quit");
            assert!(status.success());
        });
        return;
    }
    // Inject only into this application's private event queue.
    let event=NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,NSPoint::new(0.,0.),NSEventModifierFlags::Command,0.,0,None,
        ns_string!("q"),ns_string!("q"),false,0x0c).expect("create Cmd+Q");
    app.postEvent_atStart(&event, false);
}

const JOINED: &str = "Window closed and worker joined";

fn main() -> Result<()> {
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("pointer") {
        return pointer::run();
    }
    #[cfg(target_os = "macos")]
    if std::env::args().len() == 1 {
        // AppKit's default termination exits with success even if no save ran.
        // Require the marker written only after run_with_simulation returns.
        for mode in ["system", "shortcut", "faults"] {
            let child = std::process::Command::new(std::env::current_exe()?).arg(mode).output()?;
            assert!(
                child.status.success() && String::from_utf8_lossy(&child.stdout).contains(JOINED),
                "{mode}: {child:?}"
            );
            println!("{mode}: {JOINED}");
        }
        return Ok(());
    }
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(1500));
        eprintln!("Window failed to close");
        std::process::exit(1);
    });
    let _profile = agentengine_platform::Profile::disposable()?;
    let main = thread::current().id();
    let faults = std::env::args().nth(1).as_deref() == Some("faults");
    let result = run_with_simulation(
        WindowAttributes::default().with_visible(false).with_active(false),
        |sender| Probe { sender, resized: false, quit: false, requested: false },
        move |commands| {
            assert_ne!(thread::current().id(), main);
            if faults {
                assert!(commands.recv().is_err());
                return Err(Fault::new("Checkpoint failed"));
            }
            commands.recv().map_err(|e| Fault::new(e.to_string()))?;
            assert!(commands.recv().is_err());
            Ok(())
        },
    );
    if faults {
        let error = result.unwrap_err();
        assert_eq!(error.cause, "Display failed");
        assert!(error.fix.contains("Check the driver") && error.fix.contains("Checkpoint failed"), "{error}");
    } else {
        result?;
    }
    println!("{JOINED}");
    Ok(())
}
