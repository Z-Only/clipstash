//! Handler integration tests.
//!
//! Tests the full request→dispatch→DB→response chain for all IPC actions,
//! using a temp-file DB (handler::handle_request opens its own connection).

use clipstash_core::db;
use std::path::PathBuf;

/// Create a temp DB file and return its path.
fn setup_temp_db() -> (PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    db::init_db(&conn).unwrap();
    (db_path, dir)
}

// Since the daemon is a binary crate, we can't import handler::dispatch
// from integration tests. The handler dispatch tests live inside
// handler.rs (#[cfg(test)]). Here we verify multi-step DB workflows
// that the handler depends on.

#[test]
fn full_workflow_insert_list_search_fav_tag_delete() {
    let (db_path, _dir) = setup_temp_db();
    let conn = rusqlite::Connection::open(&db_path).unwrap();

    // 1. Insert clips
    let url_clip = db::insert_clip(&conn, "https://example.com").unwrap();
    let code_clip = db::insert_clip(&conn, "fn main() {}").unwrap();
    let text_clip = db::insert_clip(&conn, "meeting notes for Monday").unwrap();

    // 2. List all — should return 3 in reverse chronological order
    let list = db::list_clips(&conn, 20, None, false).unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].content, "meeting notes for Monday");

    // 3. List filtered by type
    let urls_only = db::list_clips(&conn, 20, Some("url"), false).unwrap();
    assert_eq!(urls_only.len(), 1);
    assert_eq!(urls_only[0].id, url_clip.id);

    // 4. Search
    let search = db::search_clips(&conn, "meeting", None).unwrap();
    assert_eq!(search.len(), 1);
    assert_eq!(search[0].id, text_clip.id);

    // 5. Favorite
    let faved = db::toggle_favorite(&conn, code_clip.id).unwrap();
    assert!(faved.is_favorite);

    let favs_only = db::list_clips(&conn, 20, None, true).unwrap();
    assert_eq!(favs_only.len(), 1);
    assert_eq!(favs_only[0].id, code_clip.id);

    // 6. Tag
    let tagged = db::set_tags(&conn, text_clip.id, "work,meeting").unwrap();
    assert_eq!(tagged.tags.as_deref(), Some("work,meeting"));

    // 7. Delete
    db::delete_clip(&conn, url_clip.id).unwrap();
    let after_delete = db::list_clips(&conn, 20, None, false).unwrap();
    assert_eq!(after_delete.len(), 2);
    assert!(after_delete.iter().all(|c| c.id != url_clip.id));

    // 8. Clear non-favorites
    let cleared = db::clear_non_favorites(&conn).unwrap();
    assert_eq!(cleared, 1); // text_clip
    let after_clear = db::list_clips(&conn, 20, None, false).unwrap();
    assert_eq!(after_clear.len(), 1);
    assert!(after_clear[0].is_favorite);

    // 9. Stats
    let stats = db::get_stats(&conn).unwrap();
    assert_eq!(stats["total"], 1);
    assert_eq!(stats["favorites"], 1);
}

#[test]
fn ipc_response_format_matches_protocol() {
    use clipstash_core::ipc::Response;

    // Success response
    let resp = Response::success(serde_json::json!({"key": "value"}));
    let json = serde_json::to_string(&resp).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["data"]["key"], "value");
    assert!(parsed.get("error").is_none());

    // Error response
    let resp = Response::error("something failed");
    let json = serde_json::to_string(&resp).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["error"], "something failed");
    assert!(parsed.get("data").is_none());
}

#[test]
fn request_deserialization() {
    use clipstash_core::ipc::Request;

    let json = r#"{"action": "list", "params": {"limit": 5, "type": "url"}}"#;
    let req: Request = serde_json::from_str(json).unwrap();
    assert_eq!(req.action, "list");
    assert_eq!(req.params["limit"], 5);
    assert_eq!(req.params["type"], "url");

    // Params can be omitted (defaults to null)
    let json = r#"{"action": "stats"}"#;
    let req: Request = serde_json::from_str(json).unwrap();
    assert_eq!(req.action, "stats");
    assert!(req.params.is_null());
}

#[test]
fn concurrent_inserts_dedup_correctly() {
    let (db_path, _dir) = setup_temp_db();

    // Simulate concurrent inserts by using multiple connections
    let handles: Vec<_> = (0..10)
        .map(|i| {
            let path = db_path.clone();
            std::thread::spawn(move || {
                let conn = rusqlite::Connection::open(&path).unwrap();
                // All threads insert the same content — should dedup to 1 record
                db::insert_clip(&conn, "shared content").unwrap();
                // Also insert unique content
                db::insert_clip(&conn, &format!("unique-{i}")).unwrap();
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap();
    }

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let all = db::list_clips(&conn, 100, None, false).unwrap();
    // Should have 1 shared + 10 unique = 11
    assert_eq!(all.len(), 11);

    // Verify only one "shared content"
    let shared: Vec<_> = all.iter().filter(|c| c.content == "shared content").collect();
    assert_eq!(shared.len(), 1);
}
