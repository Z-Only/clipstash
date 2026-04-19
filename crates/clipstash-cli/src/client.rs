use clipstash_core::ipc::{Request, Response};
use clipstash_core::paths;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

pub fn send_request(
    action: &str,
    params: serde_json::Value,
) -> Result<Response, Box<dyn std::error::Error>> {
    let socket_path = paths::socket_path();
    let mut stream = UnixStream::connect(&socket_path)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;

    let request = Request {
        action: action.to_string(),
        params,
    };

    let json = serde_json::to_string(&request)?;
    writeln!(stream, "{json}")?;
    stream.flush()?;

    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;

    let response: Response = serde_json::from_str(line.trim())?;
    Ok(response)
}
