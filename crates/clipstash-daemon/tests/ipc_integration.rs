//! IPC integration tests.
//!
//! Tests real Unix socket communication: server thread ↔ client connections,
//! JSON Lines protocol, concurrent clients, and malformed input handling.

use clipstash_core::db;
use clipstash_core::ipc::{Request, Response};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// Spin up a minimal IPC server in a thread, returns (socket_path, db_path, TempDir).
/// The TempDir is returned to keep it alive for the test.
fn start_test_server() -> (PathBuf, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let socket_path = dir.path().join("test.sock");
    let db_path = dir.path().join("test.db");
    let log_path = dir.path().join("test.log");

    // Init DB
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    db::init_db(&conn).unwrap();
    drop(conn);

    let socket = socket_path.clone();
    let db = db_path.clone();
    let log = log_path.clone();

    std::thread::spawn(move || {
        let listener = UnixListener::bind(&socket).unwrap();
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let db = db.clone();
                    let log = log.clone();
                    std::thread::spawn(move || {
                        handle_test_connection(stream, &db, &log);
                    });
                }
                Err(_) => break,
            }
        }
    });

    // Wait for socket to be ready
    for _ in 0..50 {
        if socket_path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    (socket_path, db_path, dir)
}

/// Mimics the daemon's connection handler.
fn handle_test_connection(stream: UnixStream, db_path: &std::path::Path, _log_path: &std::path::Path) {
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

        let response = match serde_json::from_str::<Request>(&line) {
            Ok(req) => {
                let conn = rusqlite::Connection::open(db_path).unwrap();
                // Inline dispatch (can't import binary crate's handler)
                match req.action.as_str() {
                    "list" => {
                        let limit = req.params.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
                        let ct = req.params.get("type").and_then(|v| v.as_str());
                        let fav = req.params.get("favorite").and_then(|v| v.as_bool()).unwrap_or(false);
                        match db::list_clips(&conn, limit, ct, fav) {
                            Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "search" => {
                        let query = req.params.get("query").and_then(|v| v.as_str()).unwrap_or("");
                        let ct = req.params.get("type").and_then(|v| v.as_str());
                        match db::search_clips(&conn, query, ct) {
                            Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "get" => {
                        let id = req.params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        match db::get_clip(&conn, id) {
                            Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "fav" => {
                        let id = req.params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        match db::toggle_favorite(&conn, id) {
                            Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "tag" => {
                        let id = req.params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        let tags = req.params.get("tags").and_then(|v| v.as_str()).unwrap_or("");
                        match db::set_tags(&conn, id, tags) {
                            Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "delete" => {
                        let id = req.params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        match db::delete_clip(&conn, id) {
                            Ok(_) => Response::success(serde_json::json!({"deleted": true, "id": id})),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "clear" => {
                        match db::clear_non_favorites(&conn) {
                            Ok(n) => Response::success(serde_json::json!({"cleared": n})),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "stats" => {
                        match db::get_stats(&conn) {
                            Ok(stats) => Response::success(stats),
                            Err(e) => Response::error(e.to_string()),
                        }
                    }
                    "status" => {
                        Response::success(serde_json::json!({"running": true, "pid": std::process::id()}))
                    }
                    other => Response::error(format!("Unknown action: {other}")),
                }
            }
            Err(e) => Response::error(format!("Invalid request: {e}")),
        };

        let json = serde_json::to_string(&response).unwrap();
        let _ = writeln!(writer, "{json}");
        let _ = writer.flush();
    }
}

/// Helper: send a request and read the response over a stream.
fn send_recv(stream: &UnixStream, action: &str, params: serde_json::Value) -> Response {
    let mut writer = stream;
    let req = Request {
        action: action.to_string(),
        params,
    };
    let json = serde_json::to_string(&req).unwrap();
    writeln!(writer, "{json}").unwrap();
    writer.flush().unwrap();

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(line.trim()).unwrap()
}

// ─── Basic IPC round-trip ────────────────────────────────────────

#[test]
fn ipc_status_roundtrip() {
    let (socket_path, _db_path, _dir) = start_test_server();
    let stream = UnixStream::connect(&socket_path).unwrap();

    let resp = send_recv(&stream, "status", serde_json::json!({}));
    assert!(resp.ok);
    assert_eq!(resp.data.as_ref().unwrap()["running"], true);
}

// ─── Full workflow over socket ───────────────────────────────────

#[test]
fn ipc_full_workflow() {
    let (socket_path, db_path, _dir) = start_test_server();

    // Seed data directly into DB
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        db::insert_clip(&conn, "https://rust-lang.org").unwrap();
        db::insert_clip(&conn, "fn main() {}").unwrap();
        db::insert_clip(&conn, "hello world").unwrap();
    }

    let stream = UnixStream::connect(&socket_path).unwrap();

    // List all
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert!(resp.ok);
    let clips = resp.data.unwrap();
    assert_eq!(clips.as_array().unwrap().len(), 3);

    // Search
    let resp = send_recv(&stream, "search", serde_json::json!({"query": "rust"}));
    assert!(resp.ok);
    let results = resp.data.unwrap();
    assert_eq!(results.as_array().unwrap().len(), 1);

    // Get specific
    let id = clips[0]["id"].as_i64().unwrap();
    let resp = send_recv(&stream, "get", serde_json::json!({"id": id}));
    assert!(resp.ok);

    // Fav
    let resp = send_recv(&stream, "fav", serde_json::json!({"id": id}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["is_favorite"], true);

    // Tag
    let resp = send_recv(&stream, "tag", serde_json::json!({"id": id, "tags": "test,ipc"}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["tags"], "test,ipc");

    // Stats
    let resp = send_recv(&stream, "stats", serde_json::json!({}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["total"], 3);

    // Delete
    let resp = send_recv(&stream, "delete", serde_json::json!({"id": id}));
    assert!(resp.ok);

    // Verify deletion
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 2);
}

// ─── Multiple requests on same connection ────────────────────────

#[test]
fn ipc_multiple_requests_same_connection() {
    let (socket_path, db_path, _dir) = start_test_server();

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        for i in 0..5 {
            db::insert_clip(&conn, &format!("clip {i}")).unwrap();
        }
    }

    let stream = UnixStream::connect(&socket_path).unwrap();

    // Send multiple requests on the same connection
    for _ in 0..5 {
        let resp = send_recv(&stream, "list", serde_json::json!({"limit": 3}));
        assert!(resp.ok);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 3);
    }
}

// ─── Concurrent clients ─────────────────────────────────────────

#[test]
fn ipc_concurrent_clients() {
    let (socket_path, db_path, _dir) = start_test_server();

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        db::insert_clip(&conn, "shared data").unwrap();
    }

    let handles: Vec<_> = (0..5)
        .map(|_| {
            let path = socket_path.clone();
            std::thread::spawn(move || {
                let stream = UnixStream::connect(&path).unwrap();
                let resp = send_recv(&stream, "list", serde_json::json!({}));
                assert!(resp.ok);
                assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 1);
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap();
    }
}

// ─── Malformed request ──────────────────────────────────────────

#[test]
fn ipc_malformed_request() {
    let (socket_path, _db_path, _dir) = start_test_server();

    let stream = UnixStream::connect(&socket_path).unwrap();
    let mut writer = &stream;

    // Send invalid JSON
    writeln!(writer, "this is not json").unwrap();
    writer.flush().unwrap();

    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();

    let resp: Response = serde_json::from_str(line.trim()).unwrap();
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("Invalid request"));
}

// ─── Empty lines are ignored ─────────────────────────────────────

#[test]
fn ipc_empty_lines_ignored() {
    let (socket_path, _db_path, _dir) = start_test_server();

    let stream = UnixStream::connect(&socket_path).unwrap();
    let mut writer = &stream;

    // Send empty lines
    writeln!(writer, "").unwrap();
    writeln!(writer, "   ").unwrap();
    writer.flush().unwrap();

    // Then a valid request — should still work
    let resp = send_recv(&stream, "status", serde_json::json!({}));
    assert!(resp.ok);
}

// ─── Unknown action ──────────────────────────────────────────────

#[test]
fn ipc_unknown_action() {
    let (socket_path, _db_path, _dir) = start_test_server();

    let stream = UnixStream::connect(&socket_path).unwrap();
    let resp = send_recv(&stream, "nonexistent_action", serde_json::json!({}));
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("Unknown action"));
}
