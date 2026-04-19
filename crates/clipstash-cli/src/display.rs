use colored::Colorize;
use rust_i18n::t;

pub fn display_response(action: &str, value: &serde_json::Value) {
    match action {
        "list" | "search" => display_clip_list(value),
        "get" => display_clip_detail(value),
        "copy" => {
            let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} {}", "✓".green(), t!("display.copied", id = id));
        }
        "fav" => display_clip_brief(value, &t!("display.toggled_fav")),
        "tag" => display_clip_brief(value, &t!("display.updated_tags")),
        "delete" => {
            let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} {}", "✓".green(), t!("display.deleted", id = id));
        }
        "clear" => {
            let n = value.get("cleared").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} {}", "✓".green(), t!("display.cleared", n = n));
        }
        "stats" => display_stats(value),
        "status" => {
            let pid = value.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
            println!("{}", t!("display.daemon_running", pid = pid));
        }
        _ => {
            println!("{}", serde_json::to_string_pretty(value).unwrap_or_default());
        }
    }
}

fn display_clip_list(value: &serde_json::Value) {
    let clips = match value.as_array() {
        Some(arr) => arr,
        None => {
            println!("{}", t!("display.no_entries"));
            return;
        }
    };

    if clips.is_empty() {
        println!("{}", t!("display.no_entries_found"));
        return;
    }

    // Header
    println!(
        "{:>5}  {:<6}  {:<3}  {:<19}  {}",
        t!("display.header.id").to_string().bold(),
        t!("display.header.type").to_string().bold(),
        t!("display.header.fav").to_string().bold(),
        t!("display.header.created").to_string().bold(),
        t!("display.header.content").to_string().bold(),
    );
    println!("{}", "-".repeat(80));

    for clip in clips {
        let id = clip.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let ct = clip
            .get("content_type")
            .and_then(|v| v.as_str())
            .unwrap_or("text");
        let fav = clip.get("is_favorite").and_then(|v| v.as_bool()).unwrap_or(false);
        let created = clip
            .get("created_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .get(..19)
            .unwrap_or("");
        let content = clip
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let fav_icon = if fav { "★" } else { " " };
        let type_colored = match ct {
            "url" => ct.cyan().to_string(),
            "code" => ct.yellow().to_string(),
            "json" => ct.magenta().to_string(),
            _ => ct.white().to_string(),
        };

        // Truncate content to fit
        let preview: String = content
            .chars()
            .take(50)
            .map(|c| if c == '\n' { '↵' } else { c })
            .collect();

        println!(
            "{:>5}  {:<6}  {:<3}  {:<19}  {}",
            id, type_colored, fav_icon, created, preview,
        );
    }
}

fn display_clip_detail(value: &serde_json::Value) {
    let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let ct = value
        .get("content_type")
        .and_then(|v| v.as_str())
        .unwrap_or("text");
    let fav = value.get("is_favorite").and_then(|v| v.as_bool()).unwrap_or(false);
    let created = value
        .get("created_at")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let content = value
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let tags = value
        .get("tags")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let byte_size = value.get("byte_size").and_then(|v| v.as_i64()).unwrap_or(0);

    let fav_display = if fav { t!("display.fav_yes") } else { t!("display.fav_no") };

    println!("{}: #{id}", t!("display.label.id").to_string().bold());
    println!("{}: {ct}", t!("display.label.type").to_string().bold());
    println!("{}: {fav_display}", t!("display.label.favorite").to_string().bold());
    println!("{}: {created}", t!("display.label.created").to_string().bold());
    println!("{}: {}", t!("display.label.size").to_string().bold(), t!("display.bytes", n = byte_size));
    if !tags.is_empty() {
        println!("{}: {tags}", t!("display.label.tags").to_string().bold());
    }
    println!("{}", "-".repeat(40));
    println!("{content}");
}

fn display_clip_brief(value: &serde_json::Value, label: &str) {
    let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let fav = value.get("is_favorite").and_then(|v| v.as_bool()).unwrap_or(false);
    let tags = value
        .get("tags")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    print!("{} {label} for clip #{id}", "✓".green());
    if !tags.is_empty() {
        print!(" [tags: {tags}]");
    }
    if fav {
        print!(" ★");
    }
    println!();
}

fn display_stats(value: &serde_json::Value) {
    let total = value.get("total").and_then(|v| v.as_i64()).unwrap_or(0);
    let favs = value.get("favorites").and_then(|v| v.as_i64()).unwrap_or(0);
    let bytes = value.get("total_bytes").and_then(|v| v.as_i64()).unwrap_or(0);
    let by_type = value.get("by_type");

    println!("{}", t!("display.stats.title").to_string().bold());
    println!("{}", "=".repeat(30));
    println!("{}:  {total}", t!("display.stats.total"));
    println!("{}:  {favs}", t!("display.stats.favorites"));
    println!("{}:  {}", t!("display.stats.total_size"), t!("display.stats.kb", n = bytes / 1024));
    println!();
    println!("{}", t!("display.stats.by_type").to_string().bold());
    if let Some(bt) = by_type {
        for (k, v) in bt.as_object().into_iter().flatten() {
            let n = v.as_i64().unwrap_or(0);
            let bar = "█".repeat(n.min(30) as usize);
            println!("  {:<6} {:>4}  {}", k, n, bar.cyan());
        }
    }
}
