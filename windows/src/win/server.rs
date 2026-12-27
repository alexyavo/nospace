//! The pipe that the CLI connects to

use super::*;
use crate::args::{parse_args, Cmd, ParseError};
use crate::protocol::*;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;

fn create_pipe(is_first: bool) -> windows::core::Result<HANDLE> {
    let name = wide(&pipe_name());
    let first = if is_first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // By default, only the user has write access
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | first,
            mode,
            PIPE_UNLIMITED_INSTANCES,
            65536,
            65536,
            0,
            None,
        )
    };
    if handle.is_invalid() { Err(windows::core::Error::from_win32()) } else { Ok(handle) }
}

/// Fails if another nospace is running
pub fn start() -> windows::core::Result<()> {
    let first = create_pipe(true)?.0 as usize;
    std::thread::spawn(move || {
        let mut pipe = HANDLE(first as _);
        loop {
            // Reports an error if the client has connected before the call. It doesn't matter: if there is no client,
            // reading from the pipe fails
            let _ = unsafe { ConnectNamedPipe(pipe, None) };
            let connected = pipe.0 as usize;
            // Create the next instance first, otherwise clients can't find the pipe for a moment
            pipe = loop {
                match create_pipe(false) {
                    Ok(it) => break it,
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                }
            };
            std::thread::spawn(move || {
                let mut file = unsafe { File::from_raw_handle(connected as _) };
                let _ = serve(&mut file);
                // Otherwise, the client may lose the end of the answer
                let _ = file.sync_all();
            });
        }
    });
    Ok(())
}

fn serve(pipe: &mut (impl Read + Write)) -> std::io::Result<()> {
    if read_u32(pipe)? != PROTOCOL_VERSION {
        return pipe.write_all(&PROTOCOL_VERSION.to_le_bytes());
    }
    pipe.write_all(&PROTOCOL_VERSION.to_le_bytes())?;
    loop {
        let message = read_message(pipe)?;
        let request = match serde_json::from_slice::<Request>(&message) {
            Ok(it) => it,
            Err(e) => {
                answer(pipe, 2, String::new(), format!("Can't parse the request: {e}"))?;
                continue;
            }
        };
        if request.args.is_empty() {
            answer(pipe, 2, String::new(), "Can't parse empty string command".into())?;
            continue;
        }
        match parse_args(&request.args) {
            Err(ParseError::Help(help)) => answer(pipe, 0, help, String::new())?,
            Err(ParseError::Failure(message)) => answer(pipe, 2, String::new(), message)?,
            Ok(command) => {
                if let Cmd::Subscribe { events, send_initial } = command.cmd {
                    let (sender, receiver) = mpsc::channel();
                    push(Event::Subscribe { events, send_initial, sender });
                    for message in receiver {
                        write_message(pipe, message.as_bytes())?;
                    }
                    return Ok(());
                }
                let (sender, receiver) = mpsc::channel();
                push(Event::Request(request, sender));
                let Ok(output) = receiver.recv() else { return Ok(()) };
                answer(pipe, output.exit_code, output.stdout.join("\n"), output.stderr.join("\n"))?;
            }
        }
    }
}

fn answer(pipe: &mut impl Write, exit_code: i32, stdout: String, stderr: String) -> std::io::Result<()> {
    let answer = Answer { exit_code, stdout, stderr, server_version_and_hash: version() };
    write_message(pipe, &serde_json::to_vec(&answer)?)
}
