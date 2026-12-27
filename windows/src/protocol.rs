//! The protocol between the CLI and the app. The same as on macOS, but over a named pipe:
//! the client sends its protocol version as u32, the app answers with its own version.
//! Then they exchange JSON messages with u32 length prefixes

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: u32 = 1;
const MAX_MESSAGE: u32 = 64 * 1024 * 1024;

pub fn version() -> String {
    format!("{} (windows)", env!("CARGO_PKG_VERSION"))
}

pub fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\alexyavo.nospace-{user}")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub args: Vec<String>,
    pub stdin: String,
    pub window_id: Option<u32>,
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub server_version_and_hash: String,
}

pub fn write_message(w: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let mut message = (bytes.len() as u32).to_le_bytes().to_vec();
    message.extend(bytes);
    w.write_all(&message)?;
    w.flush()
}

pub fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    r.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

pub fn read_message(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let length = read_u32(r)?;
    if length > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "The message is too long"));
    }
    let mut bytes = vec![0; length as usize];
    r.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut buffer = vec![];
        write_message(&mut buffer, b"hello").unwrap();
        assert_eq!(read_message(&mut &buffer[..]).unwrap(), b"hello");
        let request: Request = serde_json::from_str(r#"{"args":["focus"],"windowId":5}"#).unwrap();
        assert_eq!(request.window_id, Some(5));
    }
}
