//! CPU accounting for this process on Darwin. libproc reports nanoseconds.
use nix::libc;
use std::{collections::HashMap, mem::size_of_val, time::Duration};

pub struct Cpu {
    total: u64,
    threads: HashMap<u64, u64>,
}

impl Cpu {
    /// Includes retired threads in the process total. A thread which is
    /// already gone at the second sample cannot contribute to the maximum.
    pub fn read() -> Option<Self> {
        // sys/proc_info.h. LISTTHREADS returns the handles accepted by THREADINFO.
        const LIST_THREADS: i32 = 6;
        let pid = std::process::id() as i32;
        let mut ids = [0_u64; 256];
        // SAFETY: ids is writable for exactly the byte count passed to libproc.
        let bytes =
            unsafe { libc::proc_pidinfo(pid, LIST_THREADS, 0, ids.as_mut_ptr().cast(), size_of_val(&ids) as i32) };
        if bytes <= 0 || bytes as usize >= size_of_val(&ids) {
            return None;
        }
        let mut threads = HashMap::new();
        for &id in &ids[..bytes as usize / size_of::<u64>()] {
            let mut info = std::mem::MaybeUninit::<libc::proc_threadinfo>::uninit();
            let size = size_of_val(&info) as i32;
            // SAFETY: a complete THREADINFO result initializes the matching C struct.
            unsafe {
                if libc::proc_pidinfo(pid, libc::PROC_PIDTHREADINFO, id, info.as_mut_ptr().cast(), size) == size {
                    let info = info.assume_init();
                    threads.insert(id, info.pth_user_time + info.pth_system_time);
                }
            }
        }
        let mut clock = std::mem::MaybeUninit::uninit();
        // SAFETY: clock_gettime writes one timespec on success.
        let t = unsafe {
            if libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, clock.as_mut_ptr()) != 0 {
                return None;
            }
            clock.assume_init()
        };
        let total = t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64;
        Some(Self { total, threads })
    }

    pub fn since(&self, start: &Self) -> Option<(Duration, Duration)> {
        let peak = self.threads.iter().map(|(id, t)| t.saturating_sub(*start.threads.get(id).unwrap_or(&0))).max()?;
        Some((Duration::from_nanos(self.total.saturating_sub(start.total)), Duration::from_nanos(peak)))
    }
}

#[test]
fn includes_the_calling_thread() {
    let before = Cpu::read().unwrap();
    let mut value = 1_u64;
    for _ in 0..100000 {
        value = std::hint::black_box(value.wrapping_mul(13));
    }
    let (total, peak) = Cpu::read().unwrap().since(&before).unwrap();
    assert!(!total.is_zero() && !peak.is_zero());
}
