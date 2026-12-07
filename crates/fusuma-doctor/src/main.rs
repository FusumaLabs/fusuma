//! The `fusuma-doctor` program.

use fusuma_doctor::{System, builtin, examine, parse, render};
use std::io::IsTerminal;
use std::process::ExitCode;

const HELP: &str = "fusuma-doctor: can this machine build and run Fusuma apps?

usage: fusuma-doctor [AREA...] [--checks FILE] [--no-color] [--list]

  AREA          check only these (desktop, web, android, ios, linux-phone, esp, embedded...);
                a missing piece in a named area fails the run. With none named, everything
                is shown and only the core and desktop areas fail it.
  --checks FILE add or replace areas from a TOML file (the shape of the built-in checks.toml)
  --list        the areas and what each is for
  --no-color    plain text (also when NO_COLOR is set or the output is not a terminal)

exit code: 0 all well, 1 something needed is missing, 2 wrong use";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fusuma-doctor: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut named = Vec::new();
    let mut file = None;
    let (mut list, mut plain) = (false, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(ExitCode::SUCCESS);
            }
            "--list" => list = true,
            "--no-color" => plain = true,
            "--checks" => file = Some(args.next().ok_or("--checks needs a file")?),
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option {flag}; try --help"));
            }
            _ => named.push(a),
        }
    }
    let mut checks = builtin();
    if let Some(f) = file {
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
        checks = checks.merged(parse(&text).map_err(|e| format!("{f}: {e}"))?);
    }
    if list {
        for a in &checks.area {
            println!(
                "{:<14} {}",
                a.id,
                if a.about.is_empty() {
                    &a.title
                } else {
                    &a.about
                }
            );
        }
        return Ok(ExitCode::SUCCESS);
    }
    let report = examine(&checks, &System::new(), &named)?;
    let color = !plain && std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal();
    print!("{}", render(&report, color));
    Ok(if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
