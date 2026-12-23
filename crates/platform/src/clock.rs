//! The clock on the wall, for names of files.

/// The local time as `2026-12-22_18-05-09`. Empty if the system cannot tell it.
#[cfg(unix)]
pub fn local_stamp() -> String {
    use nix::libc::{localtime_r, time, time_t, tm};
    // SAFETY: Both calls write into live values of this function only, and zero is a valid `tm`.
    let now = unsafe {
        let mut seconds: time_t = 0;
        let mut now: tm = std::mem::zeroed();
        if time(&mut seconds) == -1 || localtime_r(&seconds, &mut now).is_null() {
            return String::new();
        }
        now
    };
    stamp([now.tm_year + 1900, now.tm_mon + 1, now.tm_mday, now.tm_hour, now.tm_min, now.tm_sec])
}
#[cfg(windows)]
pub fn local_stamp() -> String {
    // SAFETY: The call has no requirements and returns a plain value.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    stamp([now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond].map(i32::from))
}

fn stamp([year, month, day, hour, minute, second]: [i32; 6]) -> String {
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
}

#[test]
fn the_stamp_is_the_local_time() {
    assert_eq!(stamp([2026, 3, 9, 8, 5, 0]), "2026-03-09_08-05-00");
    #[cfg(unix)]
    {
        let date = || {
            let out = std::process::Command::new("/bin/date").arg("+%Y-%m-%d_%H-%M-%S").output().unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        // The names sort like the times.
        let (before, now, after) = (date(), local_stamp(), date());
        assert!(before <= now && now <= after, "{before} {now} {after}");
    }
    assert_eq!(local_stamp().len(), 19);
}
