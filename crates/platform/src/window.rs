use super::*;
use gilrs::{
    Axis, Button, EventType, Gilrs,
    ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
    window::{CursorGrabMode, Fullscreen, WindowId},
};

#[derive(Default, Clone, Copy, PartialEq)]
pub enum MouseMode {
    #[default]
    Visible,
    Hidden,
    Captured,
}

/// What the pointer of the player does at a window.
trait Pointer {
    fn grab(&self) -> Result<()>;
    fn center(&self) -> Result<Vec2>;
    fn free(&self) -> Result<()>;
    fn show(&self, visible: bool);
}

impl Pointer for Window {
    fn grab(&self) -> Result<()> {
        self.set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| self.set_cursor_grab(CursorGrabMode::Confined))
            .map_err(fault)
    }
    fn center(&self) -> Result<Vec2> {
        let size = self.inner_size();
        let center = winit::dpi::PhysicalPosition::new(size.width as f64 / 2., size.height as f64 / 2.);
        self.set_cursor_position(center).map_err(fault)?;
        Ok(Vec2::new(center.x as f32, center.y as f32))
    }
    fn free(&self) -> Result<()> {
        self.set_cursor_grab(CursorGrabMode::None).map_err(fault)
    }
    fn show(&self, visible: bool) {
        self.set_cursor_visible(visible);
    }
}

#[derive(Default)]
struct Mouse {
    wanted: MouseMode,
    /// What the window does now.
    actual: MouseMode,
    pending_center: Option<Vec2>,
}

impl Mouse {
    fn raw(&self, at: Vec2, x: f64, y: f64, scale: f64) -> Option<Input> {
        (self.actual == MouseMode::Captured && self.wanted == MouseMode::Captured)
            .then(|| Input::Move { at, delta: captured(x, y, scale) })
    }
    fn absolute(&self, cursor: &mut Vec2, position: Vec2) -> Option<Input> {
        if self.actual == MouseMode::Captured {
            return None;
        }
        let before = std::mem::replace(cursor, position);
        let delta = if self.wanted == MouseMode::Captured { Vec2::ZERO } else { position - before };
        Some(Input::Move { at: position, delta })
    }
    /// Bring the window to what the game wants. Without the focus the pointer is free.
    fn settle(&mut self, window: &impl Pointer, focused: bool) -> Option<Vec2> {
        let next = if focused { self.wanted } else { MouseMode::Visible };
        if next != MouseMode::Captured {
            self.pending_center = None;
        }
        if next == self.actual {
            return None;
        }
        let mut center = None;
        if next == MouseMode::Captured {
            // On macOS warping re-associates the mouse and cursor. Grab last,
            // but do not warp again on every redraw while the grab is refused.
            if self.pending_center.is_none() {
                self.pending_center = window.center().ok();
            }
            window.grab().ok()?;
            center = self.pending_center.take();
        } else if self.actual == MouseMode::Captured {
            window.free().ok()?;
        }
        window.show(next == MouseMode::Visible);
        self.actual = next;
        center
    }
}

/// A key held across a window switch can generate a synthetic press (Windows)
/// and real repeats (also macOS). Only repeat a press we actually received.
#[derive(Default)]
struct Keyboard {
    pressed: std::collections::BTreeMap<PhysicalKey, u32>,
    editing: bool,
    composing: bool,
}
impl Keyboard {
    /// None rejects the whole event, including its text and paste. KEY_NONE
    /// still permits text from a key without a binding.
    fn key(&mut self, key: PhysicalKey, down: bool, repeat: bool, synthetic: bool, focused: bool) -> Option<u32> {
        // Consume the matching AppKit scan code even for a rejected repeat.
        let code = event_key(key, down).unwrap_or(KEY_NONE);
        // AppKit gives two independent scan codes the same winit key.
        #[cfg(target_os = "macos")]
        let key = match key {
            PhysicalKey::Code(winit::keyboard::KeyCode::Backquote) if code == KEY_SECTION => {
                PhysicalKey::Code(winit::keyboard::KeyCode::IntlBackslash)
            }
            _ => key,
        };
        if !down {
            return self.pressed.remove(&key);
        }
        if !focused || synthetic || self.composing {
            return None;
        }
        if repeat {
            return self.pressed.get(&key).copied();
        }
        self.pressed.insert(key, code);
        Some(code)
    }
    fn ime(&mut self, event: Ime, mut emit: impl FnMut(Input)) -> Option<Input> {
        if !self.editing {
            return None;
        }
        let composing = matches!(&event, Ime::Preedit(text, _) if !text.is_empty());
        if composing && !self.composing {
            // AppKit can consume the key-up while a candidate is selected.
            for code in std::mem::take(&mut self.pressed).into_values() {
                if code != KEY_NONE {
                    emit(Input::Key { code, label: code, down: false, repeat: false });
                }
            }
        }
        self.composing = composing;
        match event {
            Ime::Commit(text) => Some(Input::Commit(text)),
            Ime::Preedit(text, _) => Some(Input::Preedit(text)),
            Ime::Disabled => Some(Input::Preedit(String::new())),
            Ime::Enabled => None,
        }
    }
}

pub struct Desktop {
    keyboard: Keyboard,
    pub window: Arc<Window>,
    mouse: Mouse,
    focused: bool,
    cursor: Vec2,
    modifiers: ModifiersState,
    /// The left button went down with Control, on a Mac.
    secondary: bool,
    last_click: Option<(u8, Vec2, Instant)>,
    /// How hard the gamepads shall rumble: the strong and the weak motor.
    rumble: [f32; 2],
    /// Who has made the gamepad that was used last, as a number of the USB.
    pub gamepad: Option<u16>,
}

impl Desktop {
    /// Let all gamepads rumble from now on, until told otherwise: the slow strong motor and the fast weak one, from 0
    /// to 1. The drivers hear of it twenty times a second. Without the focus of the window they rest. Nothing happens
    /// where [`can_rumble`] is false.
    pub fn rumble(&mut self, strong: f32, weak: f32) {
        self.rumble = [strong, weak].map(|motor| if motor.is_finite() { motor.clamp(0., 1.) } else { 0. });
    }
    /// Physical window coordinates of the active text field's caret.
    pub fn text_field(&mut self, caret: Option<Vec2>) {
        let caret = caret.filter(|_| self.focused);
        let editing = caret.is_some();
        if self.keyboard.editing != editing {
            self.keyboard.editing = editing;
            self.keyboard.composing = false;
            #[cfg(target_os = "macos")]
            crate::macos::editing(editing);
            self.window.set_ime_allowed(editing);
        }
        if let Some(at) = caret {
            self.window.set_ime_cursor_area(
                winit::dpi::PhysicalPosition::new(at.x, at.y),
                winit::dpi::PhysicalSize::new(1u32, 1),
            );
        }
    }
    pub fn fullscreen(&self, enabled: bool) {
        self.window.set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
    }
    /// The system can refuse, for example while another program holds the pointer. The window
    /// then asks again before every picture.
    pub fn mouse_mode(&mut self, mode: MouseMode) {
        self.mouse.wanted = mode;
        self.settle();
    }
    fn settle(&mut self) {
        if let Some(center) = self.mouse.settle(&*self.window, self.focused) {
            self.cursor = center;
        }
    }
    pub fn cursor(&self, shape: CursorIcon) {
        self.window.set_cursor(shape)
    }
    /// Seconds between two refreshes of the screen that the window is on, as far as the system tells.
    pub fn refresh(&self) -> Option<f64> {
        let rate = self.window.current_monitor()?.refresh_rate_millihertz().filter(|rate| *rate > 0)?;
        Some(1e3 / f64::from(rate))
    }
    fn resize(&self) -> Input {
        let size = self.window.inner_size();
        Input::Resize { width: size.width, height: size.height, scale: self.window.scale_factor() as f32 }
    }
    fn translate(&mut self, event: WindowEvent, mut emit: impl FnMut(Input)) {
        let at = self.cursor;
        match event {
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.keyboard.pressed.clear();
                    self.text_field(None);
                }
                self.settle();
                self.last_click = None;
                emit(Input::Focus(focused));
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => emit(self.resize()),
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                let down = event.state == ElementState::Pressed;
                let Some(code) = self.keyboard.key(event.physical_key, down, event.repeat, is_synthetic, self.focused)
                else {
                    return;
                };
                let mut label = KEY_NONE;
                if code != KEY_NONE {
                    label = key_label(code, &event.key_without_modifiers());
                    emit(Input::Key { code, label, down, repeat: event.repeat });
                }
                // The right Alt key is no Alt where it types characters. winit leaves it out of
                // the modifiers too, and says nothing of them then.
                if event.logical_key == Key::Named(NamedKey::AltGraph) {
                    emit(held(self.modifiers));
                }
                if down
                    && let Some(text) = event.text
                    && !text.chars().any(char::is_control)
                {
                    emit(Input::Text(text.to_string()));
                }
                // An empty clipboard, or one with a picture, has no text to paste.
                if down
                    && label == KEY_V
                    && pastes(self.modifiers)
                    && let Ok(text) = Clipboard::new().and_then(|mut clipboard| clipboard.text())
                {
                    emit(Input::Paste { text, repeat: event.repeat });
                }
            }
            WindowEvent::ModifiersChanged(now) => {
                self.modifiers = now.state();
                emit(held(self.modifiers));
            }
            WindowEvent::Ime(event) => {
                if let Some(input) = self.keyboard.ime(event, &mut emit) {
                    emit(input);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(input) =
                    self.mouse.absolute(&mut self.cursor, Vec2::new(position.x as f32, position.y as f32))
                {
                    emit(input);
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let button = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    MouseButton::Middle => 3,
                    MouseButton::Back => 8,
                    MouseButton::Forward => 9,
                    MouseButton::Other(n) => n.min(255) as u8,
                };
                let down = state == ElementState::Pressed;
                let button = if cfg!(target_os = "macos") {
                    mac_button(button, down, self.modifiers.control_key(), &mut self.secondary)
                } else {
                    button
                };
                emit(click(&mut self.last_click, button, down, at, Instant::now()));
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(x, y) => emit(Input::Wheel { delta: Vec2::new(x, y), at }),
                MouseScrollDelta::PixelDelta(p) => emit(Input::Pan(pan(p.x, p.y, self.window.scale_factor()))),
            },
            WindowEvent::PinchGesture { delta, .. } => emit(Input::Magnify(1. + delta as f32)),
            WindowEvent::PanGesture { delta, .. } => emit(Input::Pan(Vec2::new(delta.x, delta.y))),
            _ => {}
        }
    }
}

/// Presentation callbacks stay on the OS thread. Send commands to the simulation
/// worker and consume its snapshots here. Returning false from draw exits.
pub trait App {
    /// Fit the first window to the primary display before it appears.
    fn usable_area(&self, _attrs: &mut WindowAttributes, _bounds: (i32, i32, u32, u32)) {}
    fn ready(&mut self, desktop: &mut Desktop) -> Result<()>;
    /// Wait here for whatever the next picture has to wait for, above all until the window takes one:
    /// `get_current_texture`, and keep what it gives for [`draw`](App::draw). What the player does
    /// meanwhile still comes to [`input`](App::input) before the picture. After a wait inside of `draw`
    /// the picture would be one or two refreshes of the screen old.
    ///
    /// The system can also ask for a picture without this, for example while the player resizes the window.
    fn wait(&mut self, _desktop: &mut Desktop) -> Result<()> {
        Ok(())
    }
    fn input(&mut self, event: Input);
    fn draw(&mut self, desktop: &mut Desktop) -> Result<bool>;
}

/// AppKit can wake the loop before it hands over the events that came during a wait. They are there
/// long before this has passed.
const SETTLE: Duration = if cfg!(target_os = "macos") { Duration::from_micros(200) } else { Duration::ZERO };

/// How far the next picture is.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// The last one is done.
    Wait,
    /// The waiting is over, and what the player did meanwhile arrives until then.
    Input(Instant),
    Draw,
}

#[cfg(target_os = "macos")]
fn work_area(_scale: f64) -> Option<(i32, i32, u32, u32)> {
    let screen = objc2_app_kit::NSScreen::screens(objc2::MainThreadMarker::new()?).firstObject()?;
    let frame = screen.frame();
    let visible = screen.visibleFrame();
    let scale = _scale;
    // AppKit measures in points from the lower left. Winit positions the
    // window in pixels from the upper left of the primary monitor.
    Some((
        (visible.origin.x * scale).round() as i32,
        ((frame.size.height - visible.size.height - visible.origin.y) * scale).round() as i32,
        (visible.size.width * scale).round() as u32,
        (visible.size.height * scale).round() as u32,
    ))
}
#[cfg(windows)]
fn work_area(_scale: f64) -> Option<(i32, i32, u32, u32)> {
    use windows::Win32::{
        Foundation::RECT,
        UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW},
    };
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes exactly one RECT into this live buffer.
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(std::ptr::from_mut(&mut area).cast()), Default::default())
    }
    .ok()?;
    Some((area.left, area.top, (area.right - area.left) as u32, (area.bottom - area.top) as u32))
}
#[cfg(not(any(windows, target_os = "macos")))]
fn work_area(_scale: f64) -> Option<(i32, i32, u32, u32)> {
    None
}

/// Last resort when startup cannot write or display a report.
#[cfg(windows)]
pub fn error_dialog(title: &str, message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
    use windows::core::PCWSTR;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let (caption, text) = (wide(title), wide(message));
    // SAFETY: both NUL-terminated UTF-16 buffers outlive the synchronous call.
    // Startup may have failed before a window exists, so there is no owner.
    unsafe {
        let _ =
            MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(caption.as_ptr()), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}

struct Runner<A> {
    app: A,
    attrs: WindowAttributes,
    desktop: Option<Desktop>,
    pads: Option<Gilrs>,
    motors: Motors,
    error: Option<Fault>,
    next: Next,
}

/// Whether this system lets a program move the motors of a gamepad. macOS does not, as far as `gilrs` knows it.
pub const fn can_rumble() -> bool {
    cfg!(not(target_os = "macos"))
}

/// The strong and the weak motor of all gamepads. Each has one effect without an end, and only its strength changes.
#[derive(Default)]
struct Motors {
    effects: Option<[Effect; 2]>,
    /// The gamepads that the effects know.
    pads: Vec<gilrs::GamepadId>,
    now: [f32; 2],
}
impl Motors {
    fn turn(&mut self, pads: &mut Gilrs, wanted: [f32; 2]) {
        if wanted == self.now || !can_rumble() {
            return;
        }
        self.now = wanted;
        let able: Vec<_> = pads.gamepads().filter(|(_, pad)| pad.is_ff_supported()).map(|(id, _)| id).collect();
        if able.is_empty() {
            return;
        }
        // A gamepad that went away or cannot rumble is no mistake of the game.
        if self.effects.is_none() || self.pads != able {
            self.effects = Self::make(pads, &able).ok();
            self.pads = able;
        }
        for (effect, wanted) in self.effects.iter().flatten().zip(wanted) {
            let _ = effect.set_gain(wanted);
        }
    }
    fn make(pads: &mut Gilrs, able: &[gilrs::GamepadId]) -> Result<[Effect; 2]> {
        let mut one = |kind| {
            let effect = EffectBuilder::new()
                .add_effect(BaseEffect { kind, ..BaseEffect::default() })
                .gamepads(able)
                .gain(0.)
                .finish(pads)
                .map_err(fault)?;
            effect.play().map_err(fault)?;
            Ok::<_, Fault>(effect)
        };
        let whole = u16::MAX;
        Ok([one(BaseEffectType::Strong { magnitude: whole })?, one(BaseEffectType::Weak { magnitude: whole })?])
    }
}

/// Build presentation on the calling thread. Its sender is dropped when
/// run returns, so a worker reading commands can finish before the join.
pub fn run_with_simulation<C: Send, A: App>(
    attrs: WindowAttributes,
    presentation: impl FnOnce(std::sync::mpsc::Sender<C>) -> A,
    simulate: impl FnOnce(std::sync::mpsc::Receiver<C>) -> Result<()> + Send,
) -> Result<()> {
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().name("simulation".into()).stack_size(agentengine_core::jobs::STACK);
        let worker = thread.spawn_scoped(scope, move || simulate(recv))?;
        let result = run(attrs, presentation(send));
        let simulation = worker.join().unwrap_or_else(|_| Err(Fault::new("Simulation worker panicked")));
        match (result, simulation) {
            (Err(mut display), Err(shutdown)) => {
                // A display failure disconnects the worker. Its last save can fail too.
                if !display.fix.is_empty() {
                    display.fix.push('\n');
                }
                display.fix.push_str(&shutdown.to_string());
                Err(display)
            }
            (result, Ok(())) | (Ok(()), result) => result,
        }
    })
}

/// Call exactly once on the process main thread.
pub fn run(attrs: WindowAttributes, app: impl App) -> Result<()> {
    let events = EventLoop::builder().build().map_err(fault)?;
    #[cfg(target_os = "macos")]
    let _hooks = crate::macos::AppHooks::install(events.create_proxy())?;
    let mut runner = Runner {
        app,
        attrs,
        desktop: None,
        pads: Gilrs::new().ok(),
        motors: Motors::default(),
        error: None,
        next: Next::Wait,
    };
    events.run_app(&mut runner).map_err(fault)?;
    runner.error.map_or(Ok(()), Err)
}

impl<A: App> Runner<A> {
    fn dispatch(&mut self, event: WindowEvent) -> Result<bool> {
        if matches!(event, WindowEvent::CloseRequested) {
            self.app.input(Input::Quit);
            if let Some(desktop) = &self.desktop {
                desktop.window.request_redraw();
            }
            return Ok(true);
        }
        let Some(desktop) = self.desktop.as_mut() else { return Ok(true) };
        if matches!(event, WindowEvent::RedrawRequested) {
            desktop.settle();
            self.next = Next::Wait;
            self.app.draw(desktop)
        } else {
            desktop.translate(event, |e| self.app.input(e));
            Ok(true)
        }
    }
}
impl<A: App> ApplicationHandler for Runner<A> {
    fn user_event(&mut self, events: &ActiveEventLoop, _: ()) {
        if !events.exiting() {
            let _ = self.dispatch(WindowEvent::CloseRequested);
        }
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.desktop.is_some() {
            return;
        }
        if let Some(monitor) = events.primary_monitor() {
            let origin = monitor.position();
            let size = monitor.size();
            let area = work_area(monitor.scale_factor()).unwrap_or((origin.x, origin.y, size.width, size.height));
            self.app.usable_area(&mut self.attrs, area);
        }
        let setup = events.create_window(self.attrs.clone()).map_err(fault).and_then(|window| {
            let mut desktop = Desktop {
                keyboard: Keyboard::default(),
                focused: window.has_focus(),
                window: Arc::new(window),
                mouse: Mouse::default(),
                cursor: Vec2::ZERO,
                modifiers: ModifiersState::empty(),
                secondary: false,
                last_click: None,
                rumble: [0.; 2],
                gamepad: None,
            };
            self.app.ready(&mut desktop)?;
            self.app.input(desktop.resize());
            self.desktop = Some(desktop);
            Ok(())
        });
        if let Err(e) = setup {
            self.error = Some(e);
            events.exit();
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // AppKit can deliver another queued redraw while run_app unwinds.
        if events.exiting() {
            return;
        }
        let result = self.dispatch(event);
        match result {
            Ok(true) => {}
            Ok(false) => events.exit(),
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(d) = &self.desktop
            && d.focused
            && let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && let Some(input) =
                d.mouse.raw(d.cursor, x, y, if cfg!(target_os = "macos") { d.window.scale_factor() } else { 1. })
        {
            self.app.input(input);
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if events.exiting() {
            return;
        }
        if self.next == Next::Wait
            && let Some(d) = &mut self.desktop
        {
            if let Err(e) = self.app.wait(d) {
                self.error = Some(e);
                return events.exit();
            }
            self.next = Next::Input(Instant::now() + SETTLE);
        }
        if let Some(pads) = &mut self.pads {
            while let Some(event) = pads.next_event() {
                if let Some(input) = pad_event(event.event) {
                    if let Some(desktop) = &mut self.desktop {
                        desktop.gamepad = pads.gamepad(event.id).vendor_id();
                    }
                    self.app.input(input);
                }
            }
            let wanted = self.desktop.as_ref().filter(|desktop| desktop.focused).map_or([0.; 2], |d| d.rumble);
            self.motors.turn(pads, wanted);
        }
        // Continue polling controllers when the window is occluded.
        let mut wake = Instant::now() + Duration::from_millis(16);
        if let Some(d) = &self.desktop {
            if let Next::Input(until) = self.next {
                if Instant::now() < until {
                    wake = until;
                } else {
                    self.next = Next::Draw;
                }
            }
            if self.next == Next::Draw {
                d.window.request_redraw();
            }
        }
        events.set_control_flow(ControlFlow::WaitUntil(wake));
    }
}

fn event_key(key: PhysicalKey, _down: bool) -> Option<u32> {
    match key {
        #[cfg(target_os = "macos")]
        PhysicalKey::Code(winit::keyboard::KeyCode::Backquote) => Some(crate::macos::backquote(_down)),
        PhysicalKey::Code(code) => Some(physical_key(code)),
        PhysicalKey::Unidentified(NativeKeyCode::MacOS(code)) => Some(match code {
            0x0a => KEY_SECTION,
            0x5e => KEY_UNDERSCORE,
            0x5f => KEY_COMMA,
            0x66 => KEY_JIS_EISU,
            0x68 => KEY_JIS_KANA,
            0x6e => KEY_MENU,
            _ => KEY_UNKNOWN,
        }),
        _ => None,
    }
}
/// Godot names a key that types something after its character in capitals. The others, and
/// the block of digits, have the same name in every layout.
fn key_label(code: u32, key: &Key) -> u32 {
    let Key::Character(text) = key else { return code };
    let mut letters = text.chars().flat_map(char::to_uppercase);
    match (letters.next(), letters.next()) {
        (Some(letter), None) if code < KEY_SPECIAL => letter.into(),
        _ => code,
    }
}
fn held(modifiers: ModifiersState) -> Input {
    Input::Modifiers {
        shift: modifiers.shift_key(),
        ctrl: modifiers.control_key(),
        alt: modifiers.alt_key(),
        meta: modifiers.super_key(),
    }
}
/// `ctrl_pressed or meta_pressed`, as both readers of the clipboard in Godot have it, also
/// with Alt.
fn pastes(modifiers: ModifiersState) -> bool {
    modifiers.super_key() || modifiers.control_key()
}
/// A click with Control is one with the right button on a Mac, until it comes up again.
fn mac_button(button: u8, down: bool, control: bool, secondary: &mut bool) -> u8 {
    if button != 1 {
        return button;
    }
    if down {
        *secondary = control;
    }
    if *secondary { 2 } else { 1 }
}
fn pan(x: f64, y: f64, scale: f64) -> Vec2 {
    Vec2::new((-x / scale * 0.03) as f32, (-y / scale * 0.03) as f32)
}
fn captured(x: f64, y: f64, scale: f64) -> Vec2 {
    Vec2::new((x * scale) as f32, (y * scale) as f32)
}
fn click(last: &mut Option<(u8, Vec2, Instant)>, button: u8, down: bool, at: Vec2, now: Instant) -> Input {
    let double = down
        && last.is_some_and(|(b, p, t)| {
            b == button && now.duration_since(t) < Duration::from_millis(400) && (p.x - at.x).hypot(p.y - at.y) < 5.
        });
    if down {
        *last = (!double).then_some((button, at, now));
    }
    Input::Button { button, down, at, double }
}

#[test]
fn pointer_scaling_and_double_press() {
    assert_eq!(pan(40., -20., 2.), Vec2::new(-0.6, 0.3));
    assert_eq!(pan(20., -10., 1.), pan(40., -20., 2.));
    assert_eq!(captured(3., -1.5, 2.), Vec2::new(6., -3.));
    let mut last = None;
    let t = Instant::now();
    for (ms, down, double) in [
        (0, true, false),
        (50, false, false),
        (200, true, true),
        (260, false, false),
        (300, true, false),
        (800, true, false),
    ] {
        assert_eq!(
            click(&mut last, 1, down, Vec2::ZERO, t + Duration::from_millis(ms)),
            Input::Button { button: 1, down, at: Vec2::ZERO, double }
        );
    }
}
#[test]
fn a_key_has_the_label_of_the_layout() {
    let label = |code, text: &str| key_label(code, &Key::Character(text.into()));
    assert_eq!(label(KEY_Y, "z"), KEY_Z);
    assert_eq!(label(KEY_SEMICOLON, "ö"), 'Ö' as u32);
    assert_eq!(label(KEY_KP_1, "1"), KEY_KP_1);
    assert_eq!(label(KEY_S, "ß"), KEY_S);
    assert_eq!(key_label(KEY_ENTER, &Key::Named(NamedKey::Enter)), KEY_ENTER);
}
#[test]
fn command_and_control_paste() {
    let (ctrl, alt, meta) = (ModifiersState::CONTROL, ModifiersState::ALT, ModifiersState::SUPER);
    assert!(pastes(ctrl) && pastes(meta) && pastes(ctrl | ModifiersState::SHIFT) && pastes(ctrl | alt));
    assert!(!pastes(ModifiersState::empty()) && !pastes(alt));
}
#[test]
fn a_mac_click_with_control_is_the_right_button() {
    let mut secondary = false;
    // The button, down, Control, and what comes out. Control can come up first.
    for (button, down, control, out) in [
        (1, true, false, 1),
        (1, false, true, 1),
        (1, true, true, 2),
        (3, true, true, 3),
        (1, false, false, 2),
        (2, true, true, 2),
        (1, true, false, 1),
    ] {
        assert_eq!(mac_button(button, down, control, &mut secondary), out);
    }
}
#[test]
fn a_refused_pointer_is_asked_for_again() {
    struct Busy(std::cell::Cell<bool>, std::cell::Cell<&'static str>, std::cell::Cell<usize>);
    impl Pointer for Busy {
        fn grab(&self) -> Result<()> {
            if self.0.get() {
                return Err(Fault::new("the pointer is taken"));
            }
            self.1.set("held");
            Ok(())
        }
        fn center(&self) -> Result<Vec2> {
            // winit on macOS re-associates the mouse and cursor after warping.
            self.1.set("free");
            self.2.set(self.2.get() + 1);
            Ok(Vec2::ONE)
        }
        fn free(&self) -> Result<()> {
            if self.0.get() {
                return Err(Fault::new("the pointer is taken"));
            }
            self.1.set("free");
            Ok(())
        }
        fn show(&self, _: bool) {}
    }
    let window = Busy(true.into(), "free".into(), 0.into());
    let mut mouse = Mouse { wanted: MouseMode::Captured, ..Default::default() };
    assert_eq!((mouse.settle(&window, true), window.1.get()), (None, "free"));
    let mut cursor = Vec2::ZERO;
    assert!(mouse.raw(cursor, 4., 8., 1.).is_none());
    assert!(
        matches!(mouse.absolute(&mut cursor, Vec2::ONE), Some(Input::Move { at, delta }) if at == Vec2::ONE && delta == Vec2::ZERO)
    );
    assert_eq!(cursor, Vec2::ONE);
    assert_eq!(mouse.settle(&window, true), None);
    assert_eq!(window.1.get(), "free");
    window.0.set(false);
    assert_eq!((mouse.settle(&window, true), window.1.get()), (Some(Vec2::ONE), "held"));
    assert_eq!(window.2.get(), 1, "do not keep warping a busy pointer");
    assert!(mouse.absolute(&mut cursor, Vec2::ZERO).is_none());
    assert!(matches!(mouse.raw(cursor, 4., 8., 1.), Some(Input::Move {delta, ..}) if delta == Vec2::new(4.,8.)));
    assert_eq!(mouse.settle(&window, true), None, "once is enough");
    // The player switches to another program, which refuses at first.
    window.0.set(true);
    mouse.settle(&window, false);
    assert_eq!(window.1.get(), "held");
    window.0.set(false);
    mouse.settle(&window, false);
    assert_eq!(window.1.get(), "free");
    assert_eq!((mouse.settle(&window, true), window.1.get()), (Some(Vec2::ONE), "held"));
    // Opening and closing a page, including the quiet photo view.
    for mode in [MouseMode::Visible, MouseMode::Hidden] {
        mouse.wanted = mode;
        mouse.settle(&window, true);
        assert_eq!(window.1.get(), "free");
        mouse.wanted = MouseMode::Captured;
        mouse.settle(&window, true);
        assert_eq!(window.1.get(), "held");
    }
}
#[test]
fn held_keys_cannot_start_actions_or_type_after_focus_changes() {
    use winit::keyboard::KeyCode::*;
    let mut keyboard = Keyboard::default();
    for key in [Enter, KeyV, KeyW, F11, Backspace] {
        let code = Some(physical_key(key));
        let key = PhysicalKey::Code(key);
        assert_eq!(keyboard.key(key, true, false, false, true), code);
        keyboard.pressed.clear();
        assert_eq!(keyboard.key(key, true, true, false, true), None); // macOS repeat
        for focused in [false, true] {
            assert_eq!(keyboard.key(key, true, false, true, focused), None);
            assert_eq!(keyboard.key(key, true, true, false, true), None);
        }
        assert_eq!(keyboard.key(key, false, false, false, true), None);
        assert_eq!(keyboard.key(key, true, false, false, true), code);
        assert_eq!(keyboard.key(key, true, true, false, true), code);
        assert_eq!(keyboard.key(key, false, false, false, true), code);
    }
    // Two keys can have the same binding. A new press of one must never
    // admit a repeat from the other after switching windows.
    assert_eq!(keyboard.key(PhysicalKey::Code(ShiftLeft), true, false, false, true), Some(KEY_SHIFT));
    assert_eq!(keyboard.key(PhysicalKey::Code(ShiftRight), true, true, false, true), None);
}

#[test]
fn composition_consumes_candidate_keys_only_in_an_editor() {
    use winit::keyboard::KeyCode::*;
    let mut k = Keyboard::default();
    assert_eq!(k.ime(Ime::Commit("late".into()), |_| panic!()), None);
    k.editing = true;
    let mut held = Held::default();
    for key in [KeyW, KeyS] {
        let code = k.key(PhysicalKey::Code(key), true, false, false, true).unwrap();
        held.input(&Input::Key { code, label: code, down: true, repeat: false });
    }
    let preedit = k.ime(Ime::Preedit("な".into(), None), |event| held.input(&event));
    assert_eq!(preedit, Some(Input::Preedit("な".into())));
    assert!(held.keys.is_empty());
    assert_eq!(k.key(PhysicalKey::Code(KeyW), true, true, false, true), None);
    assert_eq!(k.key(PhysicalKey::Code(KeyW), false, false, false, true), None);
    // No release for S on macOS.
    assert_eq!(k.key(PhysicalKey::Code(Enter), true, false, false, true), None);
    assert_eq!(k.ime(Ime::Commit("名前".into()), |_| panic!()), Some(Input::Commit("名前".into())));
    assert_eq!(k.key(PhysicalKey::Code(KeyS), true, true, false, true), None);
    assert_eq!(k.key(PhysicalKey::Code(Enter), true, false, false, true), Some(KEY_ENTER));
}

#[test]
fn native_keys() {
    for (scan, code) in [
        (0x0a, KEY_SECTION),
        (0x5e, KEY_UNDERSCORE),
        (0x5f, KEY_COMMA),
        (0x66, KEY_JIS_EISU),
        (0x68, KEY_JIS_KANA),
        (0x6e, KEY_MENU),
    ] {
        assert_eq!(event_key(PhysicalKey::Unidentified(NativeKeyCode::MacOS(scan)), true), Some(code));
    }
}

fn pad_button(button: Button) -> Option<u8> {
    use Button::*;
    Some(match button {
        South => 0,
        East => 1,
        West => 2,
        North => 3,
        Select => 4,
        Mode => 5,
        Start => 6,
        LeftThumb => 7,
        RightThumb => 8,
        LeftTrigger => 9,
        RightTrigger => 10,
        DPadUp => 11,
        DPadDown => 12,
        DPadLeft => 13,
        DPadRight => 14,
        _ => return None,
    })
}

fn pad_axis(axis: Axis, value: f32) -> Option<Input> {
    use Axis::*;
    let (axis, value) = match axis {
        LeftStickX => (0, value),
        LeftStickY => (1, -value),
        RightStickX => (2, value),
        RightStickY => (3, -value),
        LeftZ => (4, (value + 1.) / 2.),
        RightZ => (5, (value + 1.) / 2.),
        _ => return None,
    };
    Some(Input::PadAxis { axis, value })
}

fn pad_event(event: EventType) -> Option<Input> {
    use EventType::*;
    Some(match event {
        ButtonPressed(b, _) | ButtonReleased(b, _) => {
            Input::PadButton { button: pad_button(b)?, down: matches!(event, ButtonPressed(..)) }
        }
        AxisChanged(axis, value, _) => return pad_axis(axis, value),
        ButtonChanged(Button::LeftTrigger2, value, _) => Input::PadAxis { axis: 4, value },
        ButtonChanged(Button::RightTrigger2, value, _) => Input::PadAxis { axis: 5, value },
        _ => return None,
    })
}

#[test]
fn menu_and_sticks() {
    assert_eq!(pad_button(Button::West), Some(2));
    assert_eq!(pad_button(Button::DPadLeft), Some(13));
    assert_eq!(pad_axis(Axis::LeftStickY, 1.), Some(Input::PadAxis { axis: 1, value: -1. }));
    assert_eq!(pad_axis(Axis::RightZ, -1.), Some(Input::PadAxis { axis: 5, value: 0. }));
}

#[test]
fn close_waits_for_the_application_to_finish_saving() -> Result<()> {
    struct Saving(usize);
    impl App for Saving {
        fn ready(&mut self, _: &mut Desktop) -> Result<()> {
            Ok(())
        }
        fn input(&mut self, input: Input) {
            if matches!(input, Input::Quit) {
                self.0 += 1;
            }
        }
        fn draw(&mut self, _: &mut Desktop) -> Result<bool> {
            Ok(true)
        }
    }
    let mut runner = Runner {
        app: Saving(0),
        attrs: WindowAttributes::default(),
        desktop: None,
        pads: None,
        motors: Motors::default(),
        error: None,
        next: Next::Wait,
    };
    for request in 1..=2 {
        assert!(runner.dispatch(WindowEvent::CloseRequested)?);
        assert_eq!(runner.app.0, request);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn overlapping_iso_keys_release_independently() {
    let key = PhysicalKey::Code(winit::keyboard::KeyCode::Backquote);
    for (first, second) in [(0x0a, 0x32), (0x32, 0x0a)] {
        let mut keyboard = Keyboard::default();
        let mut held = Held::default();
        crate::macos::editing(false);
        for (scan, down, repeat) in [
            (0x0a, true, false),
            (0x32, true, false),
            (0x0a, true, true),
            (first, false, false),
            (second, true, true),
            (second, false, false),
        ] {
            crate::macos::remember_quote(down, scan);
            let code = keyboard.key(key, down, repeat, false, true).unwrap();
            assert_eq!(code, if scan == 0x0a { KEY_SECTION } else { KEY_QUOTELEFT });
            held.input(&Input::Key { code, label: code, down, repeat });
            if scan == first && !down {
                assert_eq!(held.keys.len(), 1);
                assert_eq!(held.keys.contains(&KEY_SECTION), second == 0x0a);
            }
        }
        assert!(held.keys.is_empty());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn iso_key_released_across_an_editing_change() {
    let key = PhysicalKey::Code(winit::keyboard::KeyCode::Backquote);
    for editing in [false, true] {
        let mut keyboard = Keyboard::default();
        let mut held = Held::default();
        crate::macos::editing(editing);
        crate::macos::remember_quote(true, 0x0a);
        let press = keyboard.key(key, true, false, false, true).unwrap();
        assert_eq!(press, KEY_SECTION);
        held.input(&Input::Key { code: press, label: press, down: true, repeat: false });
        crate::macos::editing(!editing);
        crate::macos::remember_quote(false, 0x0a);
        let release = keyboard.key(key, false, false, false, true);
        assert_eq!(release, Some(press));
        let code = release.unwrap();
        held.input(&Input::Key { code, label: code, down: false, repeat: false });
        assert!(held.keys.is_empty() && keyboard.pressed.is_empty());
    }
    crate::macos::editing(false);
}
