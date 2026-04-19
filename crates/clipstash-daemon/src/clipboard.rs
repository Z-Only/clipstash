use rust_i18n::t;
use std::path::Path;
use std::thread;
use std::time::Duration;

pub fn monitor_clipboard(db_path: &Path, log_path: &Path) {
    let mut board = match arboard::Clipboard::new() {
        Ok(b) => b,
        Err(e) => {
            super::log(log_path, &t!("clipboard.init_failed", detail = e.to_string()));
            return;
        }
    };

    let mut last_hash = String::new();

    loop {
        thread::sleep(Duration::from_millis(200));

        let text = match board.get_text() {
            Ok(t) => t,
            Err(_) => continue,
        };

        if text.is_empty() {
            continue;
        }

        let hash = clipstash_core::clip::compute_hash(&text);
        if hash == last_hash {
            continue;
        }
        last_hash = hash;

        match rusqlite::Connection::open(db_path) {
            Ok(conn) => {
                if let Err(e) = clipstash_core::db::insert_clip(&conn, &text) {
                    super::log(log_path, &t!("clipboard.insert_failed", detail = e.to_string()));
                }
            }
            Err(e) => {
                super::log(log_path, &t!("clipboard.db_error", detail = e.to_string()));
            }
        }
    }
}
