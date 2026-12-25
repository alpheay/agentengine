//! `film --clip`: a game draws every tick and sends the pictures to a port of this computer, and here they become a
//! video. So the encoder is in this program only, and in no game.
use crate::problem::{Problem, Result};
use agentengine_video::Writer;
use serde_json::{Value, json};
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A game draws a picture in milliseconds. One that says nothing for so long has stopped.
const SILENCE: Duration = Duration::from_secs(60);
/// No picture has more bytes, whatever somebody sends.
const LARGEST: usize = 1 << 28;

/// Why there is no video: the pictures ended too early, which only the game can explain, or something here.
type Done = std::result::Result<(), Option<Problem>>;

/// `ask` gets where to send the pictures, and returns when the game has answered. Then the video is there, or why not.
pub fn receive<T>(file: &Path, ask: impl FnOnce(Value) -> Result<T>) -> Result<(T, Done)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|listener| {
        listener.set_nonblocking(true)?;
        Ok((listener.local_addr()?.port(), listener))
    });
    let (port, listener) = listener.map_err(|e| Problem::no(format!("no port is free for the pictures: {e}")))?;
    // Whoever else finds the port does not know it.
    let token = format!("{:016x}", RandomState::new().hash_one(port));
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let video = scope.spawn(|| make(&listener, &token, file, &over));
        let answer = ask(json!({"port": port, "token": token}));
        over.store(true, Ordering::Release);
        let video = video.join().unwrap_or(Err(None));
        Ok((answer?, video))
    })
}

/// The game and its first line: the width, the height and the pictures in a second.
fn accept(listener: &TcpListener, token: &str, over: &AtomicBool) -> Option<(BufReader<TcpStream>, [u32; 3])> {
    loop {
        let last = over.load(Ordering::Acquire);
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == ErrorKind::WouldBlock && !last => {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => return None,
        };
        stream.set_nonblocking(false).and_then(|()| stream.set_read_timeout(Some(SILENCE))).ok()?;
        let mut from = BufReader::with_capacity(1 << 20, stream);
        let mut head = String::new();
        // Whoever else comes to this port is sent away.
        if from.by_ref().take(100).read_line(&mut head).is_ok()
            && let Some(numbers) = head.strip_prefix(token)
        {
            let numbers: Vec<u32> = numbers.split_whitespace().filter_map(|word| word.parse().ok()).collect();
            return Some((from, numbers.try_into().ok()?));
        }
    }
}

fn make(listener: &TcpListener, token: &str, file: &Path, over: &AtomicBool) -> Done {
    let (mut from, [width, height, rate]) = accept(listener, token, over).ok_or(None)?;
    let long = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    if long > LARGEST {
        return Err(Some(Problem::no(format!("a video of {width}x{height} is too large"))));
    }
    let failed = |failure: agentengine_video::Failure| Some(Problem::no(failure.cause).fix(failure.fix));
    let mut video = Writer::new(file, [width, height], rate).map_err(failed)?;
    let mut picture = vec![0; long];
    loop {
        // Before each picture comes a 1, and in the end a 0. Without that something has gone wrong.
        let mut more = [0];
        from.read_exact(&mut more).map_err(|_| None)?;
        if more == [0] {
            return video.finish().map_err(failed);
        }
        from.read_exact(&mut picture).map_err(|_| None)?;
        video.push(&picture).map_err(failed)?;
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::io::Write;

    fn send(to: &Value, token: &str, frames: u8, ends: bool) -> std::io::Result<()> {
        let mut out = TcpStream::connect((Ipv4Addr::LOCALHOST, to["port"].as_u64().unwrap() as u16))?;
        writeln!(out, "{token} 64 32 60")?;
        for i in 0..frames {
            out.write_all(&[1])?;
            out.write_all(&[i * 9; 64 * 32 * 4])?;
        }
        if ends { out.write_all(&[0]) } else { Ok(()) }
    }

    #[test]
    fn a_video_is_there_only_when_all_of_it_came() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.mp4");
        let token = |to: &Value| to["token"].as_str().unwrap().to_owned();
        assert_eq!(receive(&file, |to| Ok(send(&to, &token(&to), 5, false).is_ok())).unwrap(), (true, Err(None)));
        assert_eq!(receive(&file, |_| Ok(())).unwrap().1, Err(None));
        assert!(!file.exists());
        // Somebody else who comes first does not matter.
        let both = |to: Value| {
            let _ = send(&to, "guess", 0, false);
            Ok(send(&to, &token(&to), 5, true).is_ok())
        };
        assert_eq!(receive(&file, both).unwrap(), (true, Ok(())));
        assert!(file.metadata().unwrap().len() > 500);
    }
}
