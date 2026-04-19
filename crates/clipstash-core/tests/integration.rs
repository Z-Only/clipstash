//! Integration tests for clipstash-core.
//!
//! These go beyond unit tests to verify complex multi-step scenarios,
//! edge cases, and cross-module interactions.

use clipstash_core::clip::compute_hash;
use clipstash_core::content_type::ContentType;
use clipstash_core::db;
use rusqlite::{params, Connection};

fn setup() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    db::init_db(&conn).unwrap();
    conn
}

// ─── Retention policy ────────────────────────────────────────────

#[test]
fn cleanup_removes_only_old_non_favorites() {
    let conn = setup();

    // Insert a clip and manually backdate it to 8 days ago
    db::insert_clip(&conn, "old clip").unwrap();
    conn.execute(
        "UPDATE clips SET created_at = datetime('now', '-8 days') WHERE content = 'old clip'",
        [],
    )
    .unwrap();

    // Insert a recent clip
    db::insert_clip(&conn, "recent clip").unwrap();

    // Insert an old favorite — should NOT be cleaned
    let old_fav = db::insert_clip(&conn, "old favorite").unwrap();
    db::toggle_favorite(&conn, old_fav.id).unwrap();
    conn.execute(
        "UPDATE clips SET created_at = datetime('now', '-30 days') WHERE id = ?1",
        params![old_fav.id],
    )
    .unwrap();

    let removed = db::cleanup_expired(&conn).unwrap();
    assert_eq!(removed, 1, "should remove exactly the old non-favorite clip");

    let remaining = db::list_clips(&conn, 100, None, false).unwrap();
    assert_eq!(remaining.len(), 2);

    // Verify the right ones survived
    let contents: Vec<&str> = remaining.iter().map(|c| c.content.as_str()).collect();
    assert!(contents.contains(&"recent clip"));
    assert!(contents.contains(&"old favorite"));
}

#[test]
fn cleanup_on_empty_db_is_noop() {
    let conn = setup();
    let removed = db::cleanup_expired(&conn).unwrap();
    assert_eq!(removed, 0);
}

// ─── Dedup behaviour ─────────────────────────────────────────────

#[test]
fn dedup_preserves_favorite_and_tags() {
    let conn = setup();

    let clip = db::insert_clip(&conn, "keep my metadata").unwrap();
    db::toggle_favorite(&conn, clip.id).unwrap();
    db::set_tags(&conn, clip.id, "important,keep").unwrap();

    // Re-insert same content — should update timestamp but keep fav+tags
    let deduped = db::insert_clip(&conn, "keep my metadata").unwrap();
    assert_eq!(deduped.id, clip.id);
    assert!(deduped.is_favorite, "favorite flag must survive dedup");
    assert_eq!(
        deduped.tags.as_deref(),
        Some("important,keep"),
        "tags must survive dedup"
    );
}

#[test]
fn dedup_brings_clip_to_top_of_list() {
    let conn = setup();

    db::insert_clip(&conn, "first").unwrap();
    // Backdate "first" to 10 seconds ago
    conn.execute(
        "UPDATE clips SET created_at = datetime('now', '-10 seconds') WHERE content = 'first'",
        [],
    ).unwrap();

    db::insert_clip(&conn, "second").unwrap();
    // Set "second" to 5 seconds ago
    conn.execute(
        "UPDATE clips SET created_at = datetime('now', '-5 seconds') WHERE content = 'second'",
        [],
    ).unwrap();

    // Re-insert "first" — dedup bumps created_at to now
    db::insert_clip(&conn, "first").unwrap();

    let list = db::list_clips(&conn, 10, None, false).unwrap();
    assert_eq!(list[0].content, "first", "deduped clip should be most recent");
    assert_eq!(list[1].content, "second");
}

// ─── Content type detection edge cases ───────────────────────────

#[test]
fn content_type_edge_cases() {
    // URL with trailing whitespace
    assert_eq!(ContentType::detect("  https://example.com  "), ContentType::Url);

    // Nested JSON
    assert_eq!(
        ContentType::detect(r#"{"a": {"b": [1,2,3]}}"#),
        ContentType::Json
    );

    // Bare number is valid JSON
    assert_eq!(ContentType::detect("42"), ContentType::Json);

    // JSON string literal
    assert_eq!(ContentType::detect(r#""hello""#), ContentType::Json);

    // Just braces — not enough for code detection (needs semicolons too)
    assert_eq!(ContentType::detect("{}"), ContentType::Json); // valid JSON

    // Rust code
    assert_eq!(
        ContentType::detect("pub fn main() { println!(\"hi\"); }"),
        ContentType::Code
    );

    // Python code
    assert_eq!(ContentType::detect("def foo():\n    return 1"), ContentType::Code);

    // JavaScript arrow
    assert_eq!(ContentType::detect("const f = (x) => x + 1"), ContentType::Code);

    // Plain sentence with code-like word embedded should still be text
    // (none of the exact indicators match)
    assert_eq!(ContentType::detect("I love functions"), ContentType::Text);

    // Empty-ish string
    assert_eq!(ContentType::detect("   "), ContentType::Text);
}

// ─── Hash correctness ───────────────────────────────────────────

#[test]
fn hash_is_sha256() {
    // Known SHA-256 for "hello"
    let expected = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    assert_eq!(compute_hash("hello"), expected);
}

#[test]
fn hash_is_content_sensitive() {
    // Trailing whitespace changes hash
    assert_ne!(compute_hash("hello"), compute_hash("hello "));
    assert_ne!(compute_hash("hello"), compute_hash("Hello"));
}

// ─── Byte size tracking ─────────────────────────────────────────

#[test]
fn byte_size_tracks_actual_bytes() {
    let conn = setup();

    let ascii = db::insert_clip(&conn, "hello").unwrap();
    assert_eq!(ascii.byte_size, 5);

    // Multi-byte UTF-8: "你好" = 6 bytes
    let cjk = db::insert_clip(&conn, "你好").unwrap();
    assert_eq!(cjk.byte_size, 6);

    // Emoji: "😀" = 4 bytes
    let emoji = db::insert_clip(&conn, "😀").unwrap();
    assert_eq!(emoji.byte_size, 4);
}

// ─── List ordering and limits ────────────────────────────────────

#[test]
fn list_respects_limit() {
    let conn = setup();
    for i in 0..10 {
        db::insert_clip(&conn, &format!("clip {i}")).unwrap();
    }

    let three = db::list_clips(&conn, 3, None, false).unwrap();
    assert_eq!(three.len(), 3);

    let all = db::list_clips(&conn, 100, None, false).unwrap();
    assert_eq!(all.len(), 10);
}

#[test]
fn list_orders_by_created_at_desc() {
    let conn = setup();
    for i in 0..5 {
        db::insert_clip(&conn, &format!("clip {i}")).unwrap();
        // Use explicit timestamps with second-level offsets
        conn.execute(
            &format!("UPDATE clips SET created_at = datetime('now', '-{} seconds') WHERE content = 'clip {i}'", 10 - i * 2),
            [],
        ).unwrap();
    }

    let list = db::list_clips(&conn, 10, None, false).unwrap();
    // Most recent first (clip 4 has offset -2s, clip 0 has offset -10s)
    assert_eq!(list[0].content, "clip 4");
    assert_eq!(list[4].content, "clip 0");
}

// ─── Search edge cases ──────────────────────────────────────────

#[test]
fn search_case_insensitive_sqlite_default() {
    let conn = setup();
    db::insert_clip(&conn, "Hello World").unwrap();

    // SQLite LIKE is case-insensitive for ASCII by default
    let results = db::search_clips(&conn, "hello", None).unwrap();
    assert_eq!(results.len(), 1);
}

#[test]
fn search_with_type_filter() {
    let conn = setup();
    db::insert_clip(&conn, "https://rust-lang.org").unwrap();
    db::insert_clip(&conn, "visit https://example.com later").unwrap(); // text, not url
    db::insert_clip(&conn, "fn main() { let url = \"test\"; }").unwrap(); // code

    let url_results = db::search_clips(&conn, "http", Some("url")).unwrap();
    assert_eq!(url_results.len(), 1);
    assert_eq!(url_results[0].content_type, ContentType::Url);
}

#[test]
fn search_no_results() {
    let conn = setup();
    db::insert_clip(&conn, "hello world").unwrap();

    let results = db::search_clips(&conn, "nonexistent", None).unwrap();
    assert!(results.is_empty());
}

// ─── Delete non-existent / get non-existent ─────────────────────

#[test]
fn get_nonexistent_returns_error() {
    let conn = setup();
    assert!(db::get_clip(&conn, 9999).is_err());
}

#[test]
fn delete_nonexistent_is_ok() {
    let conn = setup();
    // Should not error — just deletes 0 rows
    db::delete_clip(&conn, 9999).unwrap();
}

// ─── Stats accuracy ─────────────────────────────────────────────

#[test]
fn stats_reflect_all_operations() {
    let conn = setup();

    // Empty stats
    let stats = db::get_stats(&conn).unwrap();
    assert_eq!(stats["total"], 0);
    assert_eq!(stats["favorites"], 0);
    assert_eq!(stats["total_bytes"], 0);

    // Add various types
    db::insert_clip(&conn, "https://example.com").unwrap();
    let code = db::insert_clip(&conn, "fn main() {}").unwrap();
    db::insert_clip(&conn, r#"{"key": "val"}"#).unwrap();
    db::insert_clip(&conn, "plain text").unwrap();
    db::toggle_favorite(&conn, code.id).unwrap();

    let stats = db::get_stats(&conn).unwrap();
    assert_eq!(stats["total"], 4);
    assert_eq!(stats["favorites"], 1);
    assert_eq!(stats["by_type"]["url"], 1);
    assert_eq!(stats["by_type"]["code"], 1);
    assert_eq!(stats["by_type"]["json"], 1);
    assert_eq!(stats["by_type"]["text"], 1);

    let expected_bytes: i64 = ["https://example.com", "fn main() {}", r#"{"key": "val"}"#, "plain text"]
        .iter()
        .map(|s| s.len() as i64)
        .sum();
    assert_eq!(stats["total_bytes"], expected_bytes);
}

// ─── Clear preserves favorites ──────────────────────────────────

#[test]
fn clear_preserves_all_favorites() {
    let conn = setup();

    for i in 0..5 {
        let clip = db::insert_clip(&conn, &format!("clip {i}")).unwrap();
        if i % 2 == 0 {
            db::toggle_favorite(&conn, clip.id).unwrap();
        }
    }

    let cleared = db::clear_non_favorites(&conn).unwrap();
    assert_eq!(cleared, 2); // clips 1, 3

    let remaining = db::list_clips(&conn, 100, None, false).unwrap();
    assert_eq!(remaining.len(), 3);
    assert!(remaining.iter().all(|c| c.is_favorite));
}

// ─── Tag overwrite ──────────────────────────────────────────────

#[test]
fn set_tags_overwrites_previous() {
    let conn = setup();
    let clip = db::insert_clip(&conn, "tagged").unwrap();

    let clip = db::set_tags(&conn, clip.id, "a,b").unwrap();
    assert_eq!(clip.tags.as_deref(), Some("a,b"));

    let clip = db::set_tags(&conn, clip.id, "x,y,z").unwrap();
    assert_eq!(clip.tags.as_deref(), Some("x,y,z"));
}

// ─── DB init is idempotent ──────────────────────────────────────

#[test]
fn init_db_twice_is_ok() {
    let conn = Connection::open_in_memory().unwrap();
    db::init_db(&conn).unwrap();
    db::insert_clip(&conn, "before").unwrap();

    // Second init should not drop data
    db::init_db(&conn).unwrap();
    let clips = db::list_clips(&conn, 10, None, false).unwrap();
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].content, "before");
}
