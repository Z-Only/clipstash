use clipstash_core::db;
use clipstash_core::ipc::Response;
use rust_i18n::t;
use rusqlite::Connection;
use std::path::Path;

/// Open a connection from path and dispatch. Used by the server.
pub fn handle_request(
    action: &str,
    params: &serde_json::Value,
    db_path: &Path,
) -> Response {
    let conn = match Connection::open(db_path) {
        Ok(c) => c,
        Err(e) => return Response::error(t!("handler.db_error", detail = e.to_string())),
    };
    dispatch(&conn, action, params)
}

/// Dispatch a request to the appropriate handler given an open connection.
/// Separated for testability.
pub fn dispatch(
    conn: &Connection,
    action: &str,
    params: &serde_json::Value,
) -> Response {
    match action {
        "list" => handle_list(conn, params),
        "search" => handle_search(conn, params),
        "get" => handle_get(conn, params),
        "copy" => handle_copy(conn, params),
        "fav" => handle_fav(conn, params),
        "tag" => handle_tag(conn, params),
        "delete" => handle_delete(conn, params),
        "clear" => handle_clear(conn),
        "stats" => handle_stats(conn),
        "status" => handle_status(),
        "stop" => handle_stop(),
        _ => Response::error(t!("handler.unknown_action", action = action)),
    }
}

fn handle_list(conn: &Connection, params: &serde_json::Value) -> Response {
    let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
    let content_type = params.get("type").and_then(|v| v.as_str());
    let favorite = params.get("favorite").and_then(|v| v.as_bool()).unwrap_or(false);

    match db::list_clips(conn, limit, content_type, favorite) {
        Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_search(conn: &Connection, params: &serde_json::Value) -> Response {
    let query = match params.get("query").and_then(|v| v.as_str()) {
        Some(q) => q,
        None => return Response::error(t!("handler.missing_query")),
    };
    let content_type = params.get("type").and_then(|v| v.as_str());

    match db::search_clips(conn, query, content_type) {
        Ok(clips) => Response::success(serde_json::to_value(clips).unwrap()),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_get(conn: &Connection, params: &serde_json::Value) -> Response {
    let id = match params.get("id").and_then(|v| v.as_i64()) {
        Some(id) => id,
        None => return Response::error(t!("handler.missing_id")),
    };
    match db::get_clip(conn, id) {
        Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_copy(conn: &Connection, params: &serde_json::Value) -> Response {
    let id = match params.get("id").and_then(|v| v.as_i64()) {
        Some(id) => id,
        None => return Response::error(t!("handler.missing_id")),
    };
    let clip = match db::get_clip(conn, id) {
        Ok(c) => c,
        Err(e) => return Response::error(e.to_string()),
    };
    match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&clip.content)) {
        Ok(_) => Response::success(serde_json::json!({"copied": true, "id": id})),
        Err(e) => Response::error(t!("handler.clipboard_error", detail = e.to_string())),
    }
}

fn handle_fav(conn: &Connection, params: &serde_json::Value) -> Response {
    let id = match params.get("id").and_then(|v| v.as_i64()) {
        Some(id) => id,
        None => return Response::error(t!("handler.missing_id")),
    };
    match db::toggle_favorite(conn, id) {
        Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_tag(conn: &Connection, params: &serde_json::Value) -> Response {
    let id = match params.get("id").and_then(|v| v.as_i64()) {
        Some(id) => id,
        None => return Response::error(t!("handler.missing_id")),
    };
    let tags = match params.get("tags").and_then(|v| v.as_str()) {
        Some(t) => t,
        None => return Response::error(t!("handler.missing_tags")),
    };
    match db::set_tags(conn, id, tags) {
        Ok(clip) => Response::success(serde_json::to_value(clip).unwrap()),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_delete(conn: &Connection, params: &serde_json::Value) -> Response {
    let id = match params.get("id").and_then(|v| v.as_i64()) {
        Some(id) => id,
        None => return Response::error(t!("handler.missing_id")),
    };
    match db::delete_clip(conn, id) {
        Ok(_) => Response::success(serde_json::json!({"deleted": true, "id": id})),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_clear(conn: &Connection) -> Response {
    match db::clear_non_favorites(conn) {
        Ok(n) => Response::success(serde_json::json!({"cleared": n})),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_stats(conn: &Connection) -> Response {
    match db::get_stats(conn) {
        Ok(stats) => Response::success(stats),
        Err(e) => Response::error(e.to_string()),
    }
}

fn handle_status() -> Response {
    Response::success(serde_json::json!({
        "running": true,
        "pid": std::process::id(),
    }))
}

fn handle_stop() -> Response {
    let resp = Response::success(serde_json::json!({"stopped": true}));
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let _ = std::fs::remove_file(clipstash_core::paths::socket_path());
        let _ = std::fs::remove_file(clipstash_core::paths::pid_path());
        std::process::exit(0);
    });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::init_db(&conn).unwrap();
        conn
    }

    fn assert_ok(resp: &Response) {
        assert!(resp.ok, "expected ok=true, got error: {:?}", resp.error);
    }

    fn assert_err(resp: &Response) {
        assert!(!resp.ok, "expected ok=false, got ok=true");
    }

    // ─── list action ────────────────────────────────────────────

    #[test]
    fn dispatch_list_empty() {
        let conn = setup();
        let resp = dispatch(&conn, "list", &serde_json::json!({}));
        assert_ok(&resp);
        let arr = resp.data.unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 0);
    }

    #[test]
    fn dispatch_list_with_data() {
        let conn = setup();
        db::insert_clip(&conn, "https://example.com").unwrap();
        db::insert_clip(&conn, "plain text").unwrap();

        let resp = dispatch(&conn, "list", &serde_json::json!({"limit": 10}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn dispatch_list_type_filter() {
        let conn = setup();
        db::insert_clip(&conn, "https://example.com").unwrap();
        db::insert_clip(&conn, "plain text").unwrap();

        let resp = dispatch(&conn, "list", &serde_json::json!({"type": "url"}));
        assert_ok(&resp);
        let arr = resp.data.unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 1);
        assert_eq!(arr[0]["content_type"], "url");
    }

    #[test]
    fn dispatch_list_favorite_filter() {
        let conn = setup();
        let clip = db::insert_clip(&conn, "fav me").unwrap();
        db::toggle_favorite(&conn, clip.id).unwrap();
        db::insert_clip(&conn, "not fav").unwrap();

        let resp = dispatch(&conn, "list", &serde_json::json!({"favorite": true}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 1);
    }

    // ─── search action ──────────────────────────────────────────

    #[test]
    fn dispatch_search() {
        let conn = setup();
        db::insert_clip(&conn, "rust programming").unwrap();
        db::insert_clip(&conn, "python scripting").unwrap();

        let resp = dispatch(&conn, "search", &serde_json::json!({"query": "rust"}));
        assert_ok(&resp);
        let arr = resp.data.unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 1);
        assert_eq!(arr[0]["content"], "rust programming");
    }

    #[test]
    fn dispatch_search_missing_query() {
        let conn = setup();
        let resp = dispatch(&conn, "search", &serde_json::json!({}));
        assert_err(&resp);
        assert!(resp.error.unwrap().contains("query"));
    }

    // ─── get action ─────────────────────────────────────────────

    #[test]
    fn dispatch_get() {
        let conn = setup();
        let clip = db::insert_clip(&conn, "get me").unwrap();

        let resp = dispatch(&conn, "get", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["content"], "get me");
    }

    #[test]
    fn dispatch_get_missing_id() {
        let conn = setup();
        let resp = dispatch(&conn, "get", &serde_json::json!({}));
        assert_err(&resp);
    }

    #[test]
    fn dispatch_get_nonexistent() {
        let conn = setup();
        let resp = dispatch(&conn, "get", &serde_json::json!({"id": 9999}));
        assert_err(&resp);
    }

    // ─── fav action ─────────────────────────────────────────────

    #[test]
    fn dispatch_fav_toggle() {
        let conn = setup();
        let clip = db::insert_clip(&conn, "toggle me").unwrap();

        let resp = dispatch(&conn, "fav", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.as_ref().unwrap()["is_favorite"], true);

        let resp = dispatch(&conn, "fav", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.as_ref().unwrap()["is_favorite"], false);
    }

    // ─── tag action ─────────────────────────────────────────────

    #[test]
    fn dispatch_tag() {
        let conn = setup();
        let clip = db::insert_clip(&conn, "tag me").unwrap();

        let resp = dispatch(&conn, "tag", &serde_json::json!({"id": clip.id, "tags": "a,b,c"}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["tags"], "a,b,c");
    }

    #[test]
    fn dispatch_tag_missing_params() {
        let conn = setup();
        let resp = dispatch(&conn, "tag", &serde_json::json!({"id": 1}));
        assert_err(&resp);
        assert!(resp.error.unwrap().contains("tags"));
    }

    // ─── delete action ──────────────────────────────────────────

    #[test]
    fn dispatch_delete() {
        let conn = setup();
        let clip = db::insert_clip(&conn, "delete me").unwrap();

        let resp = dispatch(&conn, "delete", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["deleted"], true);

        // Verify gone
        let resp = dispatch(&conn, "get", &serde_json::json!({"id": clip.id}));
        assert_err(&resp);
    }

    // ─── clear action ───────────────────────────────────────────

    #[test]
    fn dispatch_clear() {
        let conn = setup();
        let fav = db::insert_clip(&conn, "favorite").unwrap();
        db::toggle_favorite(&conn, fav.id).unwrap();
        db::insert_clip(&conn, "normal1").unwrap();
        db::insert_clip(&conn, "normal2").unwrap();

        let resp = dispatch(&conn, "clear", &serde_json::json!({}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["cleared"], 2);

        // Only favorite remains
        let resp = dispatch(&conn, "list", &serde_json::json!({}));
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 1);
    }

    // ─── stats action ───────────────────────────────────────────

    #[test]
    fn dispatch_stats() {
        let conn = setup();
        db::insert_clip(&conn, "https://example.com").unwrap();
        db::insert_clip(&conn, "hello").unwrap();

        let resp = dispatch(&conn, "stats", &serde_json::json!({}));
        assert_ok(&resp);
        let d = resp.data.unwrap();
        assert_eq!(d["total"], 2);
        assert_eq!(d["by_type"]["url"], 1);
        assert_eq!(d["by_type"]["text"], 1);
    }

    // ─── status action ──────────────────────────────────────────

    #[test]
    fn dispatch_status() {
        let conn = setup();
        let resp = dispatch(&conn, "status", &serde_json::json!({}));
        assert_ok(&resp);
        assert_eq!(resp.data.as_ref().unwrap()["running"], true);
        assert!(resp.data.unwrap()["pid"].as_u64().unwrap() > 0);
    }

    // ─── unknown action ─────────────────────────────────────────

    #[test]
    fn dispatch_unknown_action() {
        let conn = setup();
        let resp = dispatch(&conn, "nonexistent", &serde_json::json!({}));
        assert_err(&resp);
        assert!(resp.error.unwrap().contains("Unknown action"));
    }

    // ─── multi-step workflow via dispatch ────────────────────────

    #[test]
    fn dispatch_full_workflow() {
        let conn = setup();

        // Insert via DB (daemon does this from clipboard)
        let clip = db::insert_clip(&conn, "workflow test content").unwrap();

        // List via dispatch
        let resp = dispatch(&conn, "list", &serde_json::json!({}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 1);

        // Get via dispatch
        let resp = dispatch(&conn, "get", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["content"], "workflow test content");

        // Fav via dispatch
        let resp = dispatch(&conn, "fav", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["is_favorite"], true);

        // Tag via dispatch
        let resp = dispatch(&conn, "tag", &serde_json::json!({"id": clip.id, "tags": "workflow"}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["tags"], "workflow");

        // Search via dispatch
        let resp = dispatch(&conn, "search", &serde_json::json!({"query": "workflow"}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 1);

        // Stats via dispatch
        let resp = dispatch(&conn, "stats", &serde_json::json!({}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap()["total"], 1);

        // Delete via dispatch
        let resp = dispatch(&conn, "delete", &serde_json::json!({"id": clip.id}));
        assert_ok(&resp);

        // Verify empty
        let resp = dispatch(&conn, "list", &serde_json::json!({}));
        assert_ok(&resp);
        assert_eq!(resp.data.unwrap().as_array().unwrap().len(), 0);
    }
}
