//! The window manager itself. It has no console

#![windows_subsystem = "windows"]

use nospace::win::app::{run, Options};

const HELP: &str = "USAGE: nospace-app [-h|--help] [-v|--version] [--config-path <path>] [--read-only] [--quit]

OPTIONS:
  -h, --help              Print help
  -v, --version           Print version
  --config-path <path>    Use this config instead of the one in the home directory
  --read-only             Track the windows, but don't move, hide or focus them. Useful for debugging
  --quit                  Stop the running nospace and wait until it has shown all the windows";

fn main() {
    // Print to the terminal that has started the program, if any
    let _ = unsafe { windows::Win32::System::Console::AttachConsole(u32::MAX) };
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return println!("{HELP}"),
            "-v" | "--version" => return println!("{}", nospace::protocol::version()),
            "--watchdog" => return nospace::win::native::watchdog(),
            "--quit" => std::process::exit(if nospace::win::app::quit_running() { 0 } else { 1 }),
            "--read-only" => options.read_only = true,
            "--config-path" => match args.next() {
                Some(path) => options.config_path = Some(path.into()),
                None => fail("Missing <path> in --config-path"),
            },
            it => fail(&format!("Unrecognized flag '{it}'")),
        }
    }
    std::process::exit(run(options));
}

fn fail(message: &str) {
    eprintln!("{message}");
    std::process::exit(1);
}
