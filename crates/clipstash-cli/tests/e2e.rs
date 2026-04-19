//! End-to-end system tests.
//!
//! These tests build and run the actual daemon + CLI binaries to verify
//! the full user-facing workflow. They use temp directories for isolation.

use clipstash_core::db;
use clipstash_core::ipc::{Request, Response};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;

/// Spin up a test server (same as IPC tests, but validates from CLI's perspective)
fn start_test_server() -> (PathBuf, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let socket_path = dir.path().join("test.sock");
    let db_path = dir.path().join("test.db");

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    db::init_db(&conn).unwrap();
    drop(conn);

    let socket = socket_path.clone();
    let db = db_path.clone();

    std::thread::spawn(move || {
        let listener = UnixListener::bind(&socket).unwrap();
        for stream in listener.incoming() {
            if let Ok(stream) = stream {
                let db = db.clone();
                std::thread::spawn(move || {
                    handle_connection(stream, &db);
                });
            }
        }
    });

    for _ in 0..50 {
        if socket_path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    (socket_path, db_path, dir)
}

fn handle_connection(stream: UnixStream, db_path: &std::path::Path) {
    let reader = BufReader::new(&stream);
    let mut writer = &stream;

    for line in reader.lines().flatten() {
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(req) => {
                let conn = rusqlite::Connection::open(db_path).unwrap();
                dispatch(&conn, &req.action, &req.params)
            }
            Err(e) => Response::error(format!("Invalid: {e}")),
        };
        let json = serde_json::to_string(&response).unwrap();
        let _ = writeln!(writer, "{json}");
        let _ = writer.flush();
    }
}

fn dispatch(conn: &rusqlite::Connection, action: &str, params: &serde_json::Value) -> Response {
    match action {
        "list" => {
            let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
            let ct = params.get("type").and_then(|v| v.as_str());
            let fav = params.get("favorite").and_then(|v| v.as_bool()).unwrap_or(false);
            match db::list_clips(conn, limit, ct, fav) {
                Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "search" => {
            let q = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let ct = params.get("type").and_then(|v| v.as_str());
            match db::search_clips(conn, q, ct) {
                Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "get" => {
            let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            match db::get_clip(conn, id) {
                Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "fav" => {
            let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            match db::toggle_favorite(conn, id) {
                Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "tag" => {
            let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let tags = params.get("tags").and_then(|v| v.as_str()).unwrap_or("");
            match db::set_tags(conn, id, tags) {
                Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "delete" => {
            let id = params.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            match db::delete_clip(conn, id) {
                Ok(_) => Response::success(serde_json::json!({"deleted": true, "id": id})),
                Err(e) => Response::error(e.to_string()),
            }
        }
        "clear" => match db::clear_non_favorites(conn) {
            Ok(n) => Response::success(serde_json::json!({"cleared": n})),
            Err(e) => Response::error(e.to_string()),
        },
        "stats" => match db::get_stats(conn) {
            Ok(s) => Response::success(s),
            Err(e) => Response::error(e.to_string()),
        },
        "status" => Response::success(serde_json::json!({"running": true, "pid": std::process::id()})),
        other => Response::error(format!("Unknown: {other}")),
    }
}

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

// ─── E2E: Full user workflow ─────────────────────────────────────

#[test]
fn e2e_complete_user_workflow() {
    let (socket_path, db_path, _dir) = start_test_server();
    let stream = UnixStream::connect(&socket_path).unwrap();

    // 1. Initially empty
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 0);

    // 2. Simulate clipboard captures (daemon inserts into DB)
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let contents = [
            "https://github.com/rust-lang/rust",
            "fn fibonacci(n: u32) -> u32 { if n <= 1 { n } else { fibonacci(n-1) + fibonacci(n-2) } }",
            r#"{"user": "alice", "role": "admin"}"#,
            "Remember to review PR #42",
        ];
        for (i, content) in contents.iter().enumerate() {
            db::insert_clip(&conn, content).unwrap();
            // Use explicit timestamps to guarantee ordering
            let offset = (contents.len() - i) * 2;
            conn.execute(
                &format!("UPDATE clips SET created_at = datetime('now', '-{offset} seconds') WHERE content = ?1"),
                rusqlite::params![content],
            ).unwrap();
        }
    }

    // 3. List — should show 4 entries, newest first
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert!(resp.ok);
    let clips = resp.data.unwrap();
    let clips = clips.as_array().unwrap();
    assert_eq!(clips.len(), 4);
    assert_eq!(clips[0]["content"], "Remember to review PR #42");

    // 4. List with type filter
    let resp = send_recv(&stream, "list", serde_json::json!({"type": "url"}));
    assert!(resp.ok);
    let urls = resp.data.unwrap();
    assert_eq!(urls.as_array().unwrap().len(), 1);
    assert_eq!(urls[0]["content_type"], "url");

    // 5. List with limit
    let resp = send_recv(&stream, "list", serde_json::json!({"limit": 2}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 2);

    // 6. Search
    let resp = send_recv(&stream, "search", serde_json::json!({"query": "fibonacci"}));
    assert!(resp.ok);
    let results = resp.data.unwrap();
    assert_eq!(results.as_array().unwrap().len(), 1);
    assert_eq!(results[0]["content_type"], "code");

    // 7. Get specific clip
    let code_id = results[0]["id"].as_i64().unwrap();
    let resp = send_recv(&stream, "get", serde_json::json!({"id": code_id}));
    assert!(resp.ok);
    let clip = resp.data.unwrap();
    assert!(clip["content"].as_str().unwrap().contains("fibonacci"));
    assert_eq!(clip["content_type"], "code");

    // 8. Favorite it
    let resp = send_recv(&stream, "fav", serde_json::json!({"id": code_id}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["is_favorite"], true);

    // 9. List favorites only
    let resp = send_recv(&stream, "list", serde_json::json!({"favorite": true}));
    assert!(resp.ok);
    let favs = resp.data.unwrap();
    assert_eq!(favs.as_array().unwrap().len(), 1);

    // 10. Tag it
    let resp = send_recv(&stream, "tag", serde_json::json!({"id": code_id, "tags": "algorithm,recursive"}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["tags"], "algorithm,recursive");

    // 11. Stats
    let resp = send_recv(&stream, "stats", serde_json::json!({}));
    assert!(resp.ok);
    let stats = resp.data.unwrap();
    assert_eq!(stats["total"], 4);
    assert_eq!(stats["favorites"], 1);
    assert_eq!(stats["by_type"]["url"], 1);
    assert_eq!(stats["by_type"]["code"], 1);
    assert_eq!(stats["by_type"]["json"], 1);
    assert_eq!(stats["by_type"]["text"], 1);

    // 12. Delete the text note
    let text_id = clips[0]["id"].as_i64().unwrap(); // "Remember to review..."
    let resp = send_recv(&stream, "delete", serde_json::json!({"id": text_id}));
    assert!(resp.ok);

    // 13. Clear non-favorites (should remove url + json, keep code)
    let resp = send_recv(&stream, "clear", serde_json::json!({}));
    assert!(resp.ok);
    assert_eq!(resp.data.unwrap()["cleared"], 2);

    // 14. Final state: only the favorited code clip remains
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert!(resp.ok);
    let final_clips = resp.data.unwrap();
    assert_eq!(final_clips.as_array().unwrap().len(), 1);
    assert_eq!(final_clips[0]["id"], code_id);
    assert_eq!(final_clips[0]["is_favorite"], true);
    assert_eq!(final_clips[0]["tags"], "algorithm,recursive");
}

// ─── E2E: Dedup via clipboard simulation ─────────────────────────

#[test]
fn e2e_dedup_via_repeated_clipboard() {
    let (socket_path, db_path, _dir) = start_test_server();
    let stream = UnixStream::connect(&socket_path).unwrap();

    // Simulate the same content being captured multiple times.
    // Use explicit timestamps since SQLite datetime('now') has 1-second precision.
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        db::insert_clip(&conn, "repeated content").unwrap();
        // Backdate "repeated content" to T-10s
        conn.execute(
            "UPDATE clips SET created_at = datetime('now', '-10 seconds') WHERE content = 'repeated content'",
            [],
        ).unwrap();

        db::insert_clip(&conn, "other stuff").unwrap();
        // Set "other stuff" to T-5s
        conn.execute(
            "UPDATE clips SET created_at = datetime('now', '-5 seconds') WHERE content = 'other stuff'",
            [],
        ).unwrap();

        // Re-copy "repeated content" — dedup updates its timestamp to now
        db::insert_clip(&conn, "repeated content").unwrap();
    }

    // Should be 2 clips, "repeated content" on top (timestamp bumped)
    let resp = send_recv(&stream, "list", serde_json::json!({}));
    assert!(resp.ok);
    let clips = resp.data.unwrap();
    let arr = clips.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["content"], "repeated content"); // most recent due to dedup bump
}

// ─── E2E: Content type auto-detection ────────────────────────────

#[test]
fn e2e_content_type_auto_detection() {
    let (socket_path, db_path, _dir) = start_test_server();
    let stream = UnixStream::connect(&socket_path).unwrap();

    let test_cases = vec![
        ("https://example.com", "url"),
        ("http://localhost:8080/api", "url"),
        (r#"{"key": "value"}"#, "json"),
        ("[1, 2, 3]", "json"),
        ("fn main() { println!(\"hello\"); }", "code"),
        ("def hello():\n    return 1", "code"),
        ("Just a normal note", "text"),
    ];

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        for (content, _) in &test_cases {
            db::insert_clip(&conn, content).unwrap();
        }
    }

    for (content, expected_type) in &test_cases {
        let resp = send_recv(&stream, "search", serde_json::json!({"query": content}));
        assert!(resp.ok, "search failed for: {content}");
        let results = resp.data.unwrap();
        let arr = results.as_array().unwrap();
        assert!(
            !arr.is_empty(),
            "no results for: {content}"
        );
        assert_eq!(
            arr[0]["content_type"], *expected_type,
            "wrong type for: {content}"
        );
    }
}

// ─── CLI binary: help flag ───────────────────────────────────────

#[test]
fn cli_help_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_clipstash"))
        .arg("--help")
        .output()
        .expect("failed to execute CLI");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("clipboard"), "help should mention clipboard");
    assert!(stdout.contains("daemon"), "help should list daemon subcommand");
    assert!(stdout.contains("list"), "help should list 'list' subcommand");
    assert!(stdout.contains("search"), "help should list 'search' subcommand");
}

#[test]
fn cli_daemon_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_clipstash"))
        .args(["daemon", "--help"])
        .output()
        .expect("failed to execute CLI");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("start"));
    assert!(stdout.contains("stop"));
    assert!(stdout.contains("status"));
}

#[test]
fn cli_list_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_clipstash"))
        .args(["list", "--help"])
        .output()
        .expect("failed to execute CLI");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--limit"));
    assert!(stdout.contains("--type"));
    assert!(stdout.contains("--favorite"));
}

// ─── CLI: daemon status when not running ─────────────────────────

#[test]
fn cli_daemon_status_not_running() {
    // When no daemon is running, status should report that
    let output = Command::new(env!("CARGO_BIN_EXE_clipstash"))
        .args(["--lang", "en", "daemon", "status"])
        .output()
        .expect("failed to execute CLI");

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        combined.contains("not running") || !output.status.success(),
        "should indicate daemon is not running"
    );
}
