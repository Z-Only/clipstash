use colored::Colorize;

pub fn display_response(action: &str, value: &serde_json::Value) {
    match action {
        "list" | "search" => display_clip_list(value),
        "get" => display_clip_detail(value),
        "copy" => {
            let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} Copied clip #{id} to clipboard", "✓".green());
        }
        "fav" => display_clip_brief(value, "Toggled favorite"),
        "tag" => display_clip_brief(value, "Updated tags"),
        "delete" => {
            let id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} Deleted clip #{id}", "✓".green());
        }
        "clear" => {
            let n = value.get("cleared").and_then(|v| v.as_i64()).unwrap_or(0);
            println!("{} Cleared {n} entries", "✓".green());
        }
        "stats" => display_stats(value),
        "status" => {
            let pid = value.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
            println!("Daemon is running (PID: {pid})");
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
            println!("No entries.");
            return;
        }
    };

    if clips.is_empty() {
        println!("No entries found.");
        return;
    }

    // Header
    println!(
        "{:>5}  {:<6}  {:<3}  {:<19}  {}",
        "ID".bold(),
        "TYPE".bold(),
        "FAV".bold(),
        "CREATED".bold(),
        "CONTENT".bold(),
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

    println!("{}: #{id}", "ID".bold());
    println!("{}: {ct}", "Type".bold());
    println!("{}: {}", "Favorite".bold(), if fav { "Yes ★" } else { "No" });
    println!("{}: {created}", "Created".bold());
    println!("{}: {byte_size} bytes", "Size".bold());
    if !tags.is_empty() {
        println!("{}: {tags}", "Tags".bold());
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

    println!("{}", "ClipStash Statistics".bold());
    println!("{}", "=".repeat(30));
    println!("Total entries:  {total}");
    println!("Favorites:      {favs}");
    println!("Total size:     {} KB", bytes / 1024);
    println!();
    println!("{}", "By type:".bold());
    if let Some(bt) = by_type {
        for (k, v) in bt.as_object().into_iter().flatten() {
            let n = v.as_i64().unwrap_or(0);
            let bar = "█".repeat(n.min(30) as usize);
            println!("  {:<6} {:>4}  {}", k, n, bar.cyan());
        }
    }
}
