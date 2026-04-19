use crate::clip::{compute_hash, Clip};
use crate::content_type::ContentType;
use crate::error::ClipstashError;
use rusqlite::{params, Connection};

pub fn init_db(conn: &Connection) -> Result<(), ClipstashError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS clips (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            content     TEXT NOT NULL,
            content_type TEXT NOT NULL,
            hash        TEXT NOT NULL UNIQUE,
            byte_size   INTEGER NOT NULL,
            created_at  DATETIME NOT NULL DEFAULT (datetime('now')),
            is_favorite INTEGER NOT NULL DEFAULT 0,
            tags        TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_clips_created_at ON clips(created_at);
        CREATE INDEX IF NOT EXISTS idx_clips_content_type ON clips(content_type);
        CREATE INDEX IF NOT EXISTS idx_clips_favorite ON clips(is_favorite);",
    )?;
    Ok(())
}

pub fn insert_clip(conn: &Connection, content: &str) -> Result<Clip, ClipstashError> {
    let hash = compute_hash(content);
    let content_type = ContentType::detect(content);
    let byte_size = content.len() as i64;

    // Use INSERT ... ON CONFLICT to atomically handle dedup.
    // If the hash already exists, just update created_at (bump to top).
    conn.execute(
        "INSERT INTO clips (content, content_type, hash, byte_size)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(hash) DO UPDATE SET created_at = datetime('now')",
        params![content, content_type.as_str(), hash, byte_size],
    )?;

    let id: i64 = conn.query_row(
        "SELECT id FROM clips WHERE hash = ?1",
        params![hash],
        |row| row.get(0),
    )?;
    get_clip(conn, id)
}

pub fn get_clip(conn: &Connection, id: i64) -> Result<Clip, ClipstashError> {
    let clip = conn.query_row(
        "SELECT id, content, content_type, hash, byte_size, created_at, is_favorite, tags FROM clips WHERE id = ?1",
        params![id],
        |row| {
            Ok(Clip {
                id: row.get(0)?,
                content: row.get(1)?,
                content_type: parse_content_type(&row.get::<_, String>(2)?),
                hash: row.get(3)?,
                byte_size: row.get(4)?,
                created_at: row.get(5)?,
                is_favorite: row.get::<_, i32>(6)? != 0,
                tags: row.get(7)?,
            })
        },
    )?;
    Ok(clip)
}

pub fn list_clips(
    conn: &Connection,
    limit: i64,
    content_type: Option<&str>,
    favorite_only: bool,
) -> Result<Vec<Clip>, ClipstashError> {
    let mut sql = String::from(
        "SELECT id, content, content_type, hash, byte_size, created_at, is_favorite, tags FROM clips WHERE 1=1",
    );
    let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

    if let Some(ct) = content_type {
        sql.push_str(" AND content_type = ?");
        param_values.push(Box::new(ct.to_string()));
    }
    if favorite_only {
        sql.push_str(" AND is_favorite = 1");
    }
    sql.push_str(" ORDER BY created_at DESC LIMIT ?");
    param_values.push(Box::new(limit));

    let params_ref: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let clips = stmt
        .query_map(params_ref.as_slice(), |row| {
            Ok(Clip {
                id: row.get(0)?,
                content: row.get(1)?,
                content_type: parse_content_type(&row.get::<_, String>(2)?),
                hash: row.get(3)?,
                byte_size: row.get(4)?,
                created_at: row.get(5)?,
                is_favorite: row.get::<_, i32>(6)? != 0,
                tags: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(clips)
}

pub fn search_clips(
    conn: &Connection,
    query: &str,
    content_type: Option<&str>,
) -> Result<Vec<Clip>, ClipstashError> {
    let pattern = format!("%{query}%");
    let mut sql = String::from(
        "SELECT id, content, content_type, hash, byte_size, created_at, is_favorite, tags FROM clips WHERE content LIKE ?",
    );
    let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(pattern)];

    if let Some(ct) = content_type {
        sql.push_str(" AND content_type = ?");
        param_values.push(Box::new(ct.to_string()));
    }
    sql.push_str(" ORDER BY created_at DESC LIMIT 50");

    let params_ref: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let clips = stmt
        .query_map(params_ref.as_slice(), |row| {
            Ok(Clip {
                id: row.get(0)?,
                content: row.get(1)?,
                content_type: parse_content_type(&row.get::<_, String>(2)?),
                hash: row.get(3)?,
                byte_size: row.get(4)?,
                created_at: row.get(5)?,
                is_favorite: row.get::<_, i32>(6)? != 0,
                tags: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(clips)
}

pub fn toggle_favorite(conn: &Connection, id: i64) -> Result<Clip, ClipstashError> {
    conn.execute(
        "UPDATE clips SET is_favorite = CASE WHEN is_favorite = 0 THEN 1 ELSE 0 END WHERE id = ?1",
        params![id],
    )?;
    get_clip(conn, id)
}

pub fn set_tags(conn: &Connection, id: i64, tags: &str) -> Result<Clip, ClipstashError> {
    conn.execute("UPDATE clips SET tags = ?1 WHERE id = ?2", params![tags, id])?;
    get_clip(conn, id)
}

pub fn delete_clip(conn: &Connection, id: i64) -> Result<(), ClipstashError> {
    conn.execute("DELETE FROM clips WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn clear_non_favorites(conn: &Connection) -> Result<usize, ClipstashError> {
    let count = conn.execute("DELETE FROM clips WHERE is_favorite = 0", [])?;
    Ok(count)
}

pub fn cleanup_expired(conn: &Connection) -> Result<usize, ClipstashError> {
    let count = conn.execute(
        "DELETE FROM clips WHERE is_favorite = 0 AND created_at < datetime('now', '-7 days')",
        [],
    )?;
    Ok(count)
}

pub fn get_stats(conn: &Connection) -> Result<serde_json::Value, ClipstashError> {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0))?;
    let favorites: i64 = conn.query_row("SELECT COUNT(*) FROM clips WHERE is_favorite = 1", [], |r| r.get(0))?;
    let urls: i64 = conn.query_row("SELECT COUNT(*) FROM clips WHERE content_type = 'url'", [], |r| r.get(0))?;
    let code: i64 = conn.query_row("SELECT COUNT(*) FROM clips WHERE content_type = 'code'", [], |r| r.get(0))?;
    let json_count: i64 = conn.query_row("SELECT COUNT(*) FROM clips WHERE content_type = 'json'", [], |r| r.get(0))?;
    let text: i64 = conn.query_row("SELECT COUNT(*) FROM clips WHERE content_type = 'text'", [], |r| r.get(0))?;
    let total_size: i64 = conn.query_row("SELECT COALESCE(SUM(byte_size), 0) FROM clips", [], |r| r.get(0))?;

    Ok(serde_json::json!({
        "total": total,
        "favorites": favorites,
        "by_type": {
            "url": urls,
            "code": code,
            "json": json_count,
            "text": text,
        },
        "total_bytes": total_size,
    }))
}

fn parse_content_type(s: &str) -> ContentType {
    match s {
        "url" => ContentType::Url,
        "json" => ContentType::Json,
        "code" => ContentType::Code,
        _ => ContentType::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        conn
    }

    #[test]
    fn insert_and_get() {
        let conn = setup_db();
        let clip = insert_clip(&conn, "hello world").unwrap();
        assert_eq!(clip.content, "hello world");
        assert_eq!(clip.content_type, ContentType::Text);
        assert!(!clip.is_favorite);

        let fetched = get_clip(&conn, clip.id).unwrap();
        assert_eq!(fetched.content, clip.content);
    }

    #[test]
    fn dedup_updates_timestamp() {
        let conn = setup_db();
        let clip1 = insert_clip(&conn, "dup content").unwrap();
        // Insert same content again
        let clip2 = insert_clip(&conn, "dup content").unwrap();
        assert_eq!(clip1.id, clip2.id);
    }

    #[test]
    fn list_and_filter() {
        let conn = setup_db();
        insert_clip(&conn, "https://example.com").unwrap();
        insert_clip(&conn, "plain text").unwrap();

        let all = list_clips(&conn, 10, None, false).unwrap();
        assert_eq!(all.len(), 2);

        let urls = list_clips(&conn, 10, Some("url"), false).unwrap();
        assert_eq!(urls.len(), 1);
    }

    #[test]
    fn search_works() {
        let conn = setup_db();
        insert_clip(&conn, "rust programming").unwrap();
        insert_clip(&conn, "python scripting").unwrap();

        let results = search_clips(&conn, "rust", None).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "rust programming");
    }

    #[test]
    fn favorite_toggle() {
        let conn = setup_db();
        let clip = insert_clip(&conn, "fav test").unwrap();
        assert!(!clip.is_favorite);

        let clip = toggle_favorite(&conn, clip.id).unwrap();
        assert!(clip.is_favorite);

        let clip = toggle_favorite(&conn, clip.id).unwrap();
        assert!(!clip.is_favorite);
    }

    #[test]
    fn tags() {
        let conn = setup_db();
        let clip = insert_clip(&conn, "tagged").unwrap();
        let clip = set_tags(&conn, clip.id, "a,b,c").unwrap();
        assert_eq!(clip.tags.as_deref(), Some("a,b,c"));
    }

    #[test]
    fn delete_and_clear() {
        let conn = setup_db();
        let c1 = insert_clip(&conn, "one").unwrap();
        let c2 = insert_clip(&conn, "two").unwrap();
        toggle_favorite(&conn, c2.id).unwrap();

        delete_clip(&conn, c1.id).unwrap();
        assert!(get_clip(&conn, c1.id).is_err());

        insert_clip(&conn, "three").unwrap();
        let cleared = clear_non_favorites(&conn).unwrap();
        assert_eq!(cleared, 1); // "three" removed, "two" is favorite

        let remaining = list_clips(&conn, 10, None, false).unwrap();
        assert_eq!(remaining.len(), 1);
        assert!(remaining[0].is_favorite);
    }

    #[test]
    fn stats() {
        let conn = setup_db();
        insert_clip(&conn, "https://foo.com").unwrap();
        insert_clip(&conn, "hello").unwrap();
        let stats = get_stats(&conn).unwrap();
        assert_eq!(stats["total"], 2);
    }
}
