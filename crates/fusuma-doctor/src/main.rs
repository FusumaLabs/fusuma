//! The `fusuma-doctor` program.

mod linux_plan;
mod scaffold;

use fusuma_doctor::{
    AndroidDevice, System, android_device_snapshot, builtin, examine, fixes, json, parse,
    read_target_layer, render, select_targets, user_targets_path,
};
use std::io::{IsTerminal, Read};
use std::process::ExitCode;

const HELP: &str = "fusuma-doctor: check local Fusuma development prerequisites

usage: fusuma-doctor [fix] [AREA...] [--yes] [--json] [--checks FILE] [--no-color] [--list]
       fusuma-doctor android-device [--serial EXACT] < successful-adb-devices-list.txt
       fusuma-doctor scaffold-linux PATH --package NAME --app-id ID --title TITLE
       fusuma-doctor plan-linux PATH --target TRIPLE --target-dir ABSOLUTE_NEW_PATH

  AREA          check only these (core, desktop, web, android, ios, linux-phone,
                ubuntu-touch, esp, embedded...); include core to check Rust as well.
                A missing piece or unsupported host in a named area fails the run.
                With none named, everything is shown; core and desktop are enforced.
  Project defaults: .fusuma/targets.toml (project) overrides the user targets.toml.
  Named AREA arguments override both; selection is not platform verification.
  --checks FILE add or replace areas from a TOML file (the shape of the built-in checks.toml)
  fix           show the commands that install what is missing; with --yes, run them
  --yes         run the commands of `fix` (without it nothing is changed)
  --json        the report as JSON, for a script or an editor
  --list        the areas and what each is for
  --no-color    plain text (also when NO_COLOR is set or the output is not a terminal)
  android-device  inspect supplied adb devices -l stdout (not live discovery or device proof)
  scaffold-linux  create a new Linux Wayland starter; never overwrite, build or install
  plan-linux      validate an unmodified starter and print a build/run plan; never execute

Checks are read-only; `fix --yes` and `scaffold-linux` explicitly write or run commands.
Tool presence does not verify builds, running apps, simulators, signing, or physical devices.
exit code: 0 checked prerequisites found, 1 missing or unsupported host, 2 wrong use";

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
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|s| s == "android-device") {
        return android_device(&arguments[1..]);
    }
    if arguments.first().is_some_and(|s| s == "scaffold-linux") {
        return scaffold_linux(&arguments[1..]);
    }
    if arguments.first().is_some_and(|s| s == "plan-linux") {
        return plan_linux(&arguments[1..]);
    }
    let mut named = Vec::new();
    let mut file = None;
    let (mut list, mut plain, mut json_out, mut fix, mut yes) = (false, false, false, false, false);
    let mut args = arguments.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(ExitCode::SUCCESS);
            }
            "--list" => list = true,
            "--no-color" => plain = true,
            "--json" => json_out = true,
            "--yes" | "-y" => yes = true,
            "fix" if named.is_empty() && !fix => fix = true,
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
    let user_path = user_targets_path();
    let project_path = std::path::Path::new(".fusuma/targets.toml");
    let user = user_path
        .as_deref()
        .map(read_target_layer)
        .transpose()?
        .flatten();
    let project = read_target_layer(project_path)?;
    let selected = select_targets(
        &checks,
        user_path.as_deref().zip(user.as_deref()),
        project.as_deref().map(|text| (project_path, text)),
        &named,
    )?;
    let report = examine(&checks, &System::new(), &selected)?;
    if fix {
        return Ok(run_fixes(&fixes(&report), yes));
    }
    if json_out {
        print!("{}", json(&report));
        return Ok(if report.ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }
    let color = !plain && std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal();
    print!("{}", render(&report, color));
    Ok(if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn plan_linux(args: &[String]) -> Result<ExitCode, String> {
    let [path, target_flag, target, dir_flag, dir] = args else {
        return Err(
            "usage: fusuma-doctor plan-linux PATH --target TRIPLE --target-dir ABSOLUTE_NEW_PATH"
                .into(),
        );
    };
    if target_flag != "--target" || dir_flag != "--target-dir" {
        return Err(
            "usage: fusuma-doctor plan-linux PATH --target TRIPLE --target-dir ABSOLUTE_NEW_PATH"
                .into(),
        );
    }
    let plan = linux_plan::plan(
        std::path::Path::new(path),
        target,
        std::path::Path::new(dir),
    )?;
    print!("{plan}");
    Ok(ExitCode::SUCCESS)
}

fn scaffold_linux(args: &[String]) -> Result<ExitCode, String> {
    let [path, package_flag, package, id_flag, id, title_flag, title] = args else {
        return Err(
            "usage: fusuma-doctor scaffold-linux PATH --package NAME --app-id ID --title TITLE"
                .into(),
        );
    };
    if package_flag != "--package" || id_flag != "--app-id" || title_flag != "--title" {
        return Err(
            "usage: fusuma-doctor scaffold-linux PATH --package NAME --app-id ID --title TITLE"
                .into(),
        );
    }
    scaffold::create(std::path::Path::new(path), package, id, title)?;
    println!("Created Linux Wayland starter at {path}; review README.md before building.");
    Ok(ExitCode::SUCCESS)
}

/// Inspect an operator-supplied snapshot only; never invoke adb or print device identifiers.
fn android_device(args: &[String]) -> Result<ExitCode, String> {
    let serial = match args {
        [] => None,
        [flag, serial] if flag == "--serial" => Some(serial.as_str()),
        _ => return Err("usage: fusuma-doctor android-device [--serial EXACT] < successful-adb-devices-list.txt".into()),
    };
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read Android device snapshot")?;
    if bytes.len() as u64 > LIMIT {
        return Err("Android device snapshot exceeds 1 MiB".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "Android device snapshot is not UTF-8")?;
    let result = android_device_snapshot(text, serial);
    println!("{}", result.message());
    Ok(if result == AndroidDevice::Connected {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// Shows the install commands; runs them only with `yes`, one after the other, and stops at the first that fails.
fn run_fixes(list: &[(String, String, String)], yes: bool) -> ExitCode {
    if list.is_empty() {
        println!("Nothing to install.");
        return ExitCode::SUCCESS;
    }
    for (area, name, cmd) in list {
        println!("[{area}] {name}\n    {cmd}");
        if !yes {
            continue;
        }
        let status = if cfg!(windows) {
            std::process::Command::new("cmd").args(["/C", cmd]).status()
        } else {
            std::process::Command::new("sh").args(["-c", cmd]).status()
        };
        if !status.is_ok_and(|s| s.success()) {
            eprintln!("fusuma-doctor: that failed; stopping");
            return ExitCode::from(1);
        }
    }
    if !yes {
        println!("\nNothing was run. Add --yes to run these.");
    }
    ExitCode::SUCCESS
}
