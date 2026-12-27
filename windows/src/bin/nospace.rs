//! The CLI. Sends the command to the app. Port of Sources/Cli

use nospace::args::*;
use nospace::help::SUBCOMMANDS;
use nospace::protocol::*;
use std::fs::File;
use std::io::{IsTerminal, Read, Write};
use std::time::{Duration, Instant};

const PIPE_BUSY: i32 = 231;
const MAX_STDIN_LINES: usize = 1000;

fn exit(code: i32, message: &str, is_error: bool) -> ! {
    // Ignore closed pipes, e.g. 'nospace list-windows --all | head'
    let _ = if message.is_empty() {
        Ok(())
    } else if is_error {
        writeln!(std::io::stderr(), "{message}")
    } else {
        writeln!(std::io::stdout(), "{message}")
    };
    std::process::exit(code)
}

fn usage() -> String {
    let width = SUBCOMMANDS.iter().map(|x| x.0.len()).max().unwrap_or(0);
    let list: Vec<_> = SUBCOMMANDS.iter().map(|x| format!("   {:width$}   {}", x.0, x.1).trim_end().to_string()).collect();
    format!("USAGE: nospace [-h|--help] [-v|--version] <subcommand> [<args>...]\n\nSUBCOMMANDS:\n{}", list.join("\n"))
}

fn connect() -> std::io::Result<File> {
    let start = Instant::now();
    let mut pipe = loop {
        match File::options().read(true).write(true).open(pipe_name()) {
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            it => break it?,
        }
    };
    pipe.write_all(&PROTOCOL_VERSION.to_le_bytes())?;
    if read_u32(&mut pipe)? != PROTOCOL_VERSION {
        let message = "nospace client/server versions are incompatible. Restart nospace";
        return Err(std::io::Error::other(message));
    }
    Ok(pipe)
}

fn send(pipe: &mut File, request: &Request) -> std::io::Result<Answer> {
    write_message(pipe, &serde_json::to_vec(request)?)?;
    Ok(serde_json::from_slice(&read_message(pipe)?)?)
}

fn print_version() -> ! {
    // An empty command fails, but the answer contains the version
    let server = connect().and_then(|mut x| send(&mut x, &Request::default())).ok().map(|x| x.server_version_and_hash);
    println!("nospace CLI client version: {}", version());
    let shown = server.as_deref().unwrap_or("Unknown. The server is not responding");
    println!("nospace-app server version: {shown}");
    if server.is_some_and(|x| x != version()) {
        eprintln!("Warning: nospace client/server versions don't match. Restart nospace");
    }
    std::process::exit(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|x| x.as_str()) {
        None => exit(2, &usage(), true),
        Some("-h" | "--help") => exit(0, &usage(), false),
        Some("-v" | "--version") => print_version(),
        Some(_) => {}
    }
    let command = match parse_args(&args) {
        Ok(Command { cmd: Cmd::True, .. }) => exit(0, "", false),
        Ok(Command { cmd: Cmd::False, .. }) => exit(1, "", false),
        Ok(it) => it,
        Err(ParseError::Help(help)) => exit(0, &help, false),
        Err(ParseError::Failure(message)) => exit(2, &message, true),
    };
    let mut pipe = connect().unwrap_or_else(|e| {
        exit(2, &format!("Can't connect to nospace server. Is nospace-app running?\n{e}"), true);
    });

    let request = Request {
        stdin: read_stdin(&command),
        args,
        window_id: std::env::var("AEROSPACE_WINDOW_ID").ok().and_then(|x| x.parse().ok()),
        workspace: std::env::var("AEROSPACE_WORKSPACE").ok(),
    };
    if let Cmd::Subscribe { .. } = command.cmd {
        subscribe(&mut pipe, &request);
    }
    let answer = send(&mut pipe, &request).unwrap_or_else(|e| {
        exit(2, &format!("Failed to talk to nospace server: {e}"), true);
    });
    if !answer.stdout.is_empty() {
        let _ = writeln!(std::io::stdout(), "{}", answer.stdout);
    }
    let mut stderr = answer.stderr;
    if answer.exit_code != 0 && answer.server_version_and_hash != version() {
        stderr += "\nWarning: nospace client/server versions don't match. Restart nospace";
    }
    exit(answer.exit_code, stderr.trim_start_matches('\n'), true)
}

fn read_stdin(command: &Command) -> String {
    let is_relative = matches!(
        command.cmd,
        Cmd::Workspace { target: WorkspaceTarget::Relative(_), .. }
            | Cmd::MoveNodeToWorkspace { target: WorkspaceTarget::Relative(_), .. }
    );
    let has_stdin = !std::io::stdin().is_terminal();
    if command.stdin.is_none() && is_relative && has_stdin {
        exit(
            2,
            "ERROR: Implicit stdin is detected (stdin is not TTY). Implicit stdin was forbidden in AeroSpace v0.20.0.\n\
            1. Please supply '--stdin' flag to make stdin explicit and preserve old AeroSpace behavior\n\
            2. You can also use '--no-stdin' flag to behave as if no stdin was supplied\n\
            Breaking change issue: https://github.com/nikitabobko/AeroSpace/issues/1683",
            true,
        );
    }
    if command.stdin != Some(true) {
        return String::new();
    }
    let mut stdin = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut stdin) {
        exit(2, &format!("Can't read stdin: {e}"), true);
    }
    if stdin.lines().count() > MAX_STDIN_LINES {
        exit(2, "stdin number of lines limit is exceeded", true);
    }
    stdin
}

fn subscribe(pipe: &mut File, request: &Request) -> ! {
    let mut run = || -> std::io::Result<()> {
        write_message(pipe, &serde_json::to_vec(request)?)?;
        loop {
            let message = read_message(pipe)?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(&message)?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }
    };
    let message = run().err().map(|e| format!("subscribe error: {e}")).unwrap_or_default();
    exit(2, &message, true)
}
