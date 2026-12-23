//! Opt-in on an idle Mac. Post only motion to this process, never a click.
use agentengine_core::Result;
use agentengine_platform::{App, Desktop, Input, MouseMode, WindowAttributes};
use objc2_foundation::NSPoint;
use std::{
    ffi::c_void,
    ptr,
    time::{Duration, Instant},
};
use winit::dpi::LogicalSize;

type Event = *mut c_void;
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: Event) -> Event;
    fn CGEventGetLocation(event: Event) -> NSPoint;
    fn CGEventCreateMouseEvent(source: Event, kind: u32, at: NSPoint, button: u32) -> Event;
    fn CGEventSetIntegerValueField(event: Event, field: u32, value: i64);
    fn CGEventPostToPid(pid: i32, event: Event);
    fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
    fn CGWarpMouseCursorPosition(point: NSPoint) -> i32;
    fn CFRelease(event: Event);
}

fn position() -> NSPoint {
    // SAFETY: a null source requests the current system state. Release the owned event once.
    unsafe {
        let event = CGEventCreate(ptr::null_mut());
        assert!(!event.is_null());
        let at = CGEventGetLocation(event);
        CFRelease(event);
        at
    }
}

fn motion(at: NSPoint) {
    // SAFETY: mouseMoved with kCGMouseEventDeltaX. The event is copied on post.
    unsafe {
        let outside = NSPoint::new(at.x + 8192., at.y);
        let event = CGEventCreateMouseEvent(ptr::null_mut(), 5, outside, 0);
        assert!(!event.is_null());
        CGEventSetIntegerValueField(event, 4, 8192);
        CGEventPostToPid(std::process::id() as i32, event);
        CFRelease(event);
    }
}

#[derive(Default)]
struct Capture {
    sent: Option<NSPoint>,
    moved: bool,
    lost_focus: bool,
    step: usize,
    transition: Option<Instant>,
}
impl App for Capture {
    fn ready(&mut self, d: &mut Desktop) -> Result<()> {
        d.window.focus_window();
        Ok(())
    }
    fn input(&mut self, event: Input) {
        if self.step == 5 && matches!(event, Input::Focus(false)) {
            self.lost_focus = true;
        }
        if matches!(event, Input::Move { delta, .. } if delta.x >= 8192.) {
            self.moved = true;
        }
    }
    fn draw(&mut self, d: &mut Desktop) -> Result<bool> {
        if !d.window.has_focus() || self.transition.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) {
            return Ok(true);
        }
        if let Some(at) = self.sent {
            if !self.moved {
                return Ok(true);
            }
            let after = position();
            if self.step != 4 {
                d.mouse_mode(MouseMode::Visible);
            }
            assert_eq!(at, after, "cursor escaped in step {}", self.step);
            println!("Captured 8192 points of motion at {at:?}, step {}", self.step);
            self.sent = None;
            self.step += 1;
            match self.step {
                1 => {}                               // ordinary page
                2 => d.mouse_mode(MouseMode::Hidden), // quiet photo
                3 | 4 => {
                    d.fullscreen(self.step == 3);
                    self.transition = Some(Instant::now());
                }
                5 => {
                    // Resign and return while still requesting capture.
                    d.window.set_visible(false);
                    d.window.set_visible(true);
                    d.window.focus_window();
                }
                _ => {
                    assert!(self.lost_focus, "window did not lose focus");
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        assert_eq!(d.window.fullscreen().is_some(), self.step == 3);
        d.mouse_mode(MouseMode::Captured);
        self.moved = false;
        let at = position();
        self.sent = Some(at);
        motion(at);
        Ok(true)
    }
}

pub fn run() -> Result<()> {
    let original = position();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        // SAFETY: restore a previously sampled global cursor position on timeout.
        unsafe {
            CGAssociateMouseAndMouseCursorPosition(1);
            CGWarpMouseCursorPosition(original);
        }
        std::process::exit(1);
    });
    let result = agentengine_platform::run(
        WindowAttributes::default().with_title("Pointer test").with_inner_size(LogicalSize::new(360., 240.)),
        Capture::default(),
    );
    // SAFETY: the app has released the pointer. Restore its global position.
    unsafe { CGWarpMouseCursorPosition(original) };
    result
}
