//! AppKit termination and key details absent from winit events.
use agentengine_core::{Fault, Result};
use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ptr::NonNull,
};
use winit::event_loop::EventLoopProxy;

// winit folds ISO Section (0x0a) and ANSI Backquote (0x32) into Backquote.
// Preserve their order through AppKit's deferred delivery without consuming
// the event, so typed text and dead keys still go through the input method.
thread_local! {
    static QUIT: RefCell<Option<EventLoopProxy<()>>> = const { RefCell::new(None) };
    static EDITING: Cell<bool> = const { Cell::new(false) };
    // A text field can swallow a dead key. Keep only the current event there.
    static EDIT_SECTION: Cell<Option<bool>> = const { Cell::new(None) };
    static QUOTES: RefCell<VecDeque<(bool, u16)>> = const { RefCell::new(VecDeque::new()) };
}
// AppKit may consume dead keys without sending winit the corresponding
// event. Never carry their scan codes from a text field into key bindings.
pub fn editing(active: bool) {
    EDITING.set(active);
    EDIT_SECTION.set(None);
    QUOTES.with_borrow_mut(VecDeque::clear);
}
pub(crate) fn remember_quote(down: bool, code: u16) {
    if EDITING.get() {
        EDIT_SECTION.set((code == 0x0a).then_some(down));
    } else if matches!(code, 0x0a | 0x32) {
        QUOTES.with_borrow_mut(|queue| {
            if queue.len() == 32 {
                queue.pop_front();
            }
            queue.push_back((down, code));
        });
    }
}
pub fn backquote(down: bool) -> u32 {
    if EDITING.get() {
        return if EDIT_SECTION.take() == Some(down) { crate::KEY_SECTION } else { crate::KEY_QUOTELEFT };
    }
    QUOTES.with_borrow_mut(|queue| {
        if let Some(i) = queue.iter().position(|&(pressed, _)| pressed == down)
            && let Some((_, 0x0a)) = queue.remove(i)
        {
            return crate::KEY_SECTION;
        }
        crate::KEY_QUOTELEFT
    })
}

/// winit cannot replace the previous letter for the press-and-hold menu.
/// Register a volatile fallback. An explicit global or app preference wins.
#[cfg(not(test))]
pub fn register_key_repeat() {
    use objc2::{class, msg_send};
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: These Foundation class methods return the indicated objects.
        // The UTF-8 key is static, and the dictionary retains its NSNumber.
        unsafe {
            let key: Retained<AnyObject> =
                msg_send![class!(NSString), stringWithUTF8String: c"ApplePressAndHoldEnabled".as_ptr()];
            let value: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithBool: false];
            let defaults: Retained<AnyObject> = msg_send![class!(NSUserDefaults), standardUserDefaults];
            let dict: Retained<AnyObject> =
                msg_send![class!(NSDictionary), dictionaryWithObject: &*value, forKey: &*key];
            let _: () = msg_send![&*defaults, registerDefaults: &*dict];
        }
    });
}

// AppKit would otherwise exit the process inside terminate:, bypassing the
// simulation join. Cancel termination and let the regular Quit event save.
extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
    QUIT.with_borrow(|proxy| {
        if let Some(proxy) = proxy {
            let _ = proxy.send_event(());
        }
    });
    0 // NSTerminateCancel
}

pub struct AppHooks(Retained<AnyObject>);
impl AppHooks {
    pub fn install(proxy: EventLoopProxy<()>) -> Result<Self> {
        let class = AnyClass::get(c"WinitApplicationDelegate")
            .ok_or_else(|| Fault::new("Cannot find the winit application delegate"))?;
        // SAFETY: winit registers this class before returning the event loop.
        // class_addMethod never replaces an existing implementation. The ABI
        // is NSUInteger (64-bit on macOS), self, selector, NSApplication *.
        let added = unsafe {
            objc2::ffi::class_addMethod(
                class as *const _ as *mut _,
                objc2::sel!(applicationShouldTerminate:),
                std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize, Imp>(
                    should_terminate,
                ),
                c"Q@:@".as_ptr(),
            )
        };
        if !added.as_bool() {
            return Err(Fault::new("Cannot install the macOS quit handler"));
        }
        let callback = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit supplies a live key event for this callback.
            let key = unsafe { event.as_ref() };
            let down = key.r#type() == NSEventType::KeyDown;
            let code = key.keyCode();
            remember_quote(down, code);
            event.as_ptr()
        });
        // SAFETY: the local monitor runs on the main thread and returns
        // its original event unchanged.
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown | NSEventMask::KeyUp, &callback)
        }
        .ok_or_else(|| Fault::new("Cannot install macOS keyboard event monitor"))?;
        QUIT.set(Some(proxy));
        Ok(Self(monitor))
    }
}
impl Drop for AppHooks {
    fn drop(&mut self) {
        QUIT.set(None);
        // SAFETY: sole owner of the token returned by addLocalMonitor above.
        unsafe { NSEvent::removeMonitor(&self.0) }
    }
}

#[test]
fn iso_and_ansi_share_one_winit_key() {
    remember_quote(true, 0x0a);
    editing(true);
    remember_quote(true, 0x0a);
    assert!(QUOTES.with_borrow(VecDeque::is_empty));
    editing(false);
    remember_quote(true, 0x32);
    assert_eq!(backquote(true), crate::KEY_QUOTELEFT);
    remember_quote(true, 0x0a);
    remember_quote(false, 0x0a);
    remember_quote(true, 0x32);
    assert_eq!(backquote(true), crate::KEY_SECTION);
    assert_eq!(backquote(false), crate::KEY_SECTION);
    assert_eq!(backquote(true), crate::KEY_QUOTELEFT);
}

/// A startup fault may precede both the event loop and the first window.
#[cfg(not(test))]
pub fn error_dialog(title: &str, message: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSApplication};
    use objc2_foundation::NSString;
    // A worker panic is also reported by the window when it joins the worker.
    let Some(main) = MainThreadMarker::new() else { return };
    objc2::rc::autoreleasepool(|_| {
        let _application = NSApplication::sharedApplication(main);
        let alert = NSAlert::new(main);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        let _ = alert.runModal();
    });
}
