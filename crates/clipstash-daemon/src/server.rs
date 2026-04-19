use clipstash_core::ipc::{Request, Response};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;

pub fn run_server(socket_path: &Path, db_path: &Path, log_path: &Path) {
    let listener = match UnixListener::bind(socket_path) {
        Ok(l) => l,
        Err(e) => {
            super::log(log_path, &format!("Failed to bind socket: {e}"));
            std::process::exit(1);
        }
    };

    super::log(log_path, &format!("Listening on {}", socket_path.display()));

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let db_path = db_path.to_path_buf();
                let log_path = log_path.to_path_buf();
                std::thread::spawn(move || {
                    handle_connection(stream, &db_path, &log_path);
                });
            }
            Err(e) => {
                super::log(log_path, &format!("Accept error: {e}"));
            }
        }
    }
}

fn handle_connection(
    stream: std::os::unix::net::UnixStream,
    db_path: &Path,
    log_path: &Path,
) {
    let reader = BufReader::new(&stream);
    let mut writer = &stream;

    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };

        if line.trim().is_empty() {
            continue;
        }

        let request: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let resp = Response::error(format!("Invalid request: {e}"));
                let _ = send_response(&mut writer, &resp);
                continue;
            }
        };

        super::log(log_path, &format!("Request: {}", request.action));
        let response = super::handler::handle_request(&request.action, &request.params, db_path);
        if send_response(&mut writer, &response).is_err() {
            break;
        }
    }
}

fn send_response(writer: &mut impl Write, response: &Response) -> std::io::Result<()> {
    let json = serde_json::to_string(response)?;
    writeln!(writer, "{json}")?;
    writer.flush()?;
    Ok(())
}
