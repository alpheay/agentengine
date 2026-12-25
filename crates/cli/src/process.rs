//! Processes of the system: start one that outlives this program, find out what it is, end it.
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a helper of the system may take.
const HELPER: Duration = Duration::from_secs(10);

/// Windows gives a new process every handle that may be inherited. A game would hold the pipes of whoever has called this
/// program, and whoever reads them to their end would wait until the game is over. What a child shall have it still gets.
pub fn keep_pipes() {
    #[cfg(windows)]
    {
        use std::io::{stderr, stdin, stdout};
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        for handle in [stdin().as_raw_handle(), stdout().as_raw_handle(), stderr().as_raw_handle()] {
            // SAFETY: it only changes a flag of a handle of this process, and refuses what is none.
            #[allow(unsafe_code)]
            unsafe {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// The game does not end with the terminal or with Ctrl-C of a later command.
pub fn detach(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
}

/// Start something that nobody waits for: without output, and behind everything else that this computer does.
pub fn behind(program: &Path, args: &[&str], folder: &Path) -> Option<Child> {
    #[cfg(unix)]
    let mut command = {
        let mut command = Command::new("nice");
        command.args(["-n", "10"]).arg(program);
        detach(&mut command);
        command
    };
    #[cfg(not(unix))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0200;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }
    command.args(args).current_dir(folder);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}

/// End what [`behind`] has started, with all that it has started itself, and wait until it is gone. Only if the process
/// with this number was called with these words. Windows only tells the first of them.
pub fn end_behind(pid: u32, words: &[&str]) {
    let runs = || {
        let line = line(pid);
        words.iter().take(if cfg!(windows) { 1 } else { words.len() }).all(|word| line.contains(word))
    };
    if !runs() {
        return;
    }
    if cfg!(windows) {
        ask("taskkill", &["/F", "/T", "/PID", &pid.to_string()]);
    } else {
        ask("kill", &["-9", "--", &format!("-{pid}")]);
    }
    let began = Instant::now();
    while runs() && began.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The output of a helper of the system, or nothing. Some of them can wait for something that never
/// comes, and then this program must not wait with them.
pub fn ask(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    let mut child =
        command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // The other end is gone when it was too late.
        let _ = pipe.read_to_end(&mut bytes).map(|_| send.send(bytes));
    });
    let said = receive.recv_timeout(HELPER);
    if said.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    said.ok().filter(|_| status.success()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether the process with this number is still the program that was started with it by its whole path.
/// A number is given to another process some time after the first has ended.
pub fn is_program(pid: u32, program: &Path) -> bool {
    if cfg!(windows) {
        return line(pid).contains(&name(program));
    }
    line(pid).starts_with(&*program.to_string_lossy())
}

/// Whether the process with this number is this tool, which a shell has started in whatever way.
pub fn is_tool(pid: u32) -> bool {
    line(pid).contains(&name(&std::env::current_exe().unwrap_or_default()))
}

fn name(program: &Path) -> String {
    program.file_name().unwrap_or(program.as_os_str()).to_string_lossy().into_owned()
}

/// How the process with this number was called, or nothing.
fn line(pid: u32) -> String {
    let pid = pid.to_string();
    let found = if cfg!(windows) {
        ask("tasklist", &["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
    } else {
        ask("ps", &["-ww", "-o", "command=", "-p", &pid])
    };
    found.unwrap_or_default()
}

/// End a process without asking it. Only for one that [`is_program`] knows.
pub fn kill(pid: u32) {
    let pid = pid.to_string();
    if cfg!(windows) {
        ask("taskkill", &["/F", "/PID", &pid]);
    } else {
        ask("kill", &["-9", &pid]);
    }
}

/// The functions in which a process that hangs is busy, innermost first. Only macOS brings a tool for it,
/// and without the developer mode that tool opens a window that asks for a password. Nobody may be there.
pub fn busy(pid: u32) -> Vec<String> {
    let may = || ask("DevToolsSecurity", &["-status"]).is_some_and(|text| text.contains("currently enabled"));
    if !cfg!(target_os = "macos") || !may() {
        return Vec::new();
    }
    ask("sample", &[&pid.to_string(), "1", "-mayDie"]).map_or_else(Vec::new, |text| busiest(&text))
}

/// The heaviest way through the call graph of `sample`, of the first thread that does not wait.
fn busiest(sample: &str) -> Vec<String> {
    const WAITS: [&str; 9] = [
        "__psynch_cvwait",
        "mach_msg",
        "kevent",
        "__semwait_signal",
        "__select",
        "__recvfrom",
        "__accept",
        "__ulock_wait",
        "__workq_kernreturn",
    ];
    let graph = sample.split("Call graph:").nth(1).unwrap_or_default();
    let graph = graph.split("Total number in stack").next().unwrap_or_default();
    let mut threads: Vec<Vec<(usize, &str)>> = Vec::new();
    for line in graph.lines() {
        // `    +     ! 812 ball::step  (in ball) + 44  [0x1000]  main.rs:55`
        let Some(start) = line.find(|c: char| c.is_ascii_digit()) else { continue };
        let text = &line[start..];
        if text.contains(" Thread_") || threads.is_empty() {
            threads.push(Vec::new());
            continue;
        }
        let thread = threads.last_mut().filter(|stack| stack.last().is_none_or(|(depth, _)| start > *depth));
        // The first branch is the one with the most samples. The others are further to the left.
        if let Some(stack) = thread {
            stack.push((start, text));
        }
    }
    let works = |stack: &&Vec<(usize, &str)>| {
        stack.last().is_some_and(|(_, leaf)| !WAITS.iter().any(|wait| leaf.contains(wait)))
    };
    let Some(stack) = threads.iter().find(works) else { return Vec::new() };
    let own = |line: &&str| line.contains(".rs:");
    let name = |line: &str| {
        let name = line.split_once(' ').map_or(line, |(_, rest)| rest).split("  (in ").next().unwrap_or(line);
        format!("{} at {}", name.split("::h").next().unwrap_or(name), line.rsplit("  ").next().unwrap_or_default())
    };
    let foreign = |line: &&str| {
        [" std::", " core::", " <core::", " <alloc::", " alloc::", " __rust", "agentengine_"]
            .iter()
            .any(|p| line.contains(p))
    };
    stack.iter().rev().map(|(_, line)| *line).filter(own).filter(|line| !foreign(line)).take(5).map(name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_own_process() {
        let own = std::env::current_exe().unwrap();
        assert!(is_program(std::process::id(), &own));
        assert!(is_tool(std::process::id()) && !is_tool(4_000_000));
        assert!(!is_program(std::process::id(), Path::new("/somewhere/else")));
        assert!(!is_program(4_000_000, &own));
    }

    #[cfg(unix)]
    #[test]
    fn what_runs_behind_ends_with_all_that_it_has_started() {
        let folder = tempfile::tempdir().unwrap();
        // The shell waits for a second process.
        let script = "sleep 47 & echo $! > pid; wait";
        let mut child = behind(Path::new("/bin/sh"), &["-c", script], folder.path()).unwrap();
        let began = Instant::now();
        let read = || std::fs::read_to_string(folder.path().join("pid")).ok()?.trim().parse::<u32>().ok();
        let second = loop {
            if let Some(pid) = read() {
                break pid;
            }
            assert!(began.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        };
        let pid = child.id();
        end_behind(pid, &["cargo"]);
        assert!(line(second).contains("sleep 47"), "it was called in another way");
        std::thread::spawn(move || child.wait());
        end_behind(pid, &["/bin/sh", "sleep 47"]);
        assert!(line(pid).is_empty());
        while line(second).contains("sleep 47") {
            assert!(began.elapsed() < Duration::from_secs(20));
        }
    }

    #[test]
    fn finds_the_thread_that_works() {
        let sample = "Analysis
Call graph:
    812 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)
    + 812 start  (in dyld) + 6076  [0x1]
    +   812 ball::main::h0123  (in ball) + 20  [0x2]  main.rs:88
    +     812 __psynch_cvwait  (in libsystem_kernel.dylib) + 8  [0x3]
    812 Thread_2: simulation
      812 std::sys::thread_start  (in ball) + 20  [0x4]  unix.rs:7
        812 ball::World::step::h0123  (in ball) + 20  [0x5]  main.rs:55
          700 ball::ai::find_path::h77  (in ball) + 20  [0x6]  ai.rs:12
          112 ball::ai::other::h77  (in ball) + 20  [0x6]  ai.rs:90

Total number in stack (recursive counted multiple, when >=5):
";
        assert_eq!(busiest(sample), ["ball::ai::find_path at ai.rs:12", "ball::World::step at main.rs:55"]);
        assert!(busiest("").is_empty());
    }
}
