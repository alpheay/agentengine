//! Cook the assets of a game.
//!
//!     cook --out FOLDER [--pack FILE] [PREFIX=]FOLDER ...
//!
//! Prints only problems and a final line. Exit code 0 means success, 1 a problem with a
//! file, 2 a wrong argument or that nothing could be done.
use agentengine_assets::{Root, cook, write_pack};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut out = None;
    let mut pack = None;
    let mut roots = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), arg.split_once('=')) {
            ("--out" | "--pack", _) => {
                let Some(path) = args.next().map(PathBuf::from) else {
                    return usage(&format!("{arg} needs a path"));
                };
                if arg == "--out" { out = Some(path) } else { pack = Some(path) }
            }
            (option, _) if option.starts_with('-') => {
                return usage(&format!("unknown option {option}"));
            }
            (_, Some((prefix, folder))) => roots.push(Root::new(prefix, folder)),
            (folder, None) => roots.push(Root::new("", folder)),
        }
    }
    let Some(out) = out.filter(|_| !roots.is_empty()) else {
        return usage("name the folder to write with --out, and the folders to cook");
    };

    let began = std::time::Instant::now();
    let report = match cook(&roots, &out) {
        Ok(report) => report,
        Err(fault) => {
            eprintln!("{fault}");
            return ExitCode::from(2);
        }
    };
    for fault in &report.faults {
        println!("{fault}");
    }
    println!(
        "cook: {} cooked, {} unchanged, {} removed, {} problems, {:.1} MB ({:.2} s)",
        report.cooked.len(),
        report.unchanged,
        report.removed.len(),
        report.faults.len(),
        report.bytes as f64 / 1e6,
        began.elapsed().as_secs_f64()
    );
    if !report.faults.is_empty() {
        return ExitCode::FAILURE;
    }
    if let Some(Err(fault)) = pack.map(|pack| write_pack(&out, &pack)) {
        eprintln!("{fault}");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("{problem}\nusage: cook --out FOLDER [--pack FILE] [PREFIX=]FOLDER ...");
    ExitCode::from(2)
}
