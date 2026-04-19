#[macro_use]
extern crate rust_i18n;

i18n!("locales", fallback = "en");

mod client;
mod display;

use clap::{Parser, Subcommand};
use clipstash_core::paths;
use rust_i18n::t;
use std::fs;
use std::process;

#[derive(Parser)]
#[command(name = "clipstash", about = "Smart clipboard manager")]
struct Cli {
    /// Language override (e.g. en, zh-CN)
    #[arg(long, global = true)]
    lang: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Manage the daemon
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// List recent clipboard entries
    List {
        /// Number of entries to show
        #[arg(long, default_value = "20")]
        limit: i64,
        /// Filter by content type
        #[arg(long = "type")]
        content_type: Option<String>,
        /// Show only favorites
        #[arg(long)]
        favorite: bool,
    },
    /// Search clipboard history
    Search {
        /// Search query
        query: String,
        /// Filter by content type
        #[arg(long = "type")]
        content_type: Option<String>,
    },
    /// Get full content of an entry
    Get {
        /// Entry ID
        id: i64,
    },
    /// Copy an entry back to clipboard
    Copy {
        /// Entry ID
        id: i64,
    },
    /// Toggle favorite status
    Fav {
        /// Entry ID
        id: i64,
    },
    /// Add tags to an entry
    Tag {
        /// Entry ID
        id: i64,
        /// Tags (comma-separated)
        tags: String,
    },
    /// Delete an entry
    Delete {
        /// Entry ID
        id: i64,
    },
    /// Clear all non-favorite entries
    Clear,
    /// Show statistics
    Stats,
}

#[derive(Subcommand)]
enum DaemonAction {
    /// Start the daemon
    Start {
        /// Run in foreground
        #[arg(long)]
        foreground: bool,
    },
    /// Stop the daemon
    Stop,
    /// Show daemon status
    Status,
}

fn main() {
    let cli = Cli::parse();

    let locale = clipstash_core::locale::detect_locale(cli.lang.as_deref());
    rust_i18n::set_locale(&locale);

    match cli.command {
        Commands::Daemon { action } => handle_daemon(action),
        Commands::List {
            limit,
            content_type,
            favorite,
        } => {
            let mut params = serde_json::json!({"limit": limit});
            if let Some(ct) = content_type {
                params["type"] = serde_json::Value::String(ct);
            }
            if favorite {
                params["favorite"] = serde_json::Value::Bool(true);
            }
            send_and_display("list", params);
        }
        Commands::Search {
            query,
            content_type,
        } => {
            let mut params = serde_json::json!({"query": query});
            if let Some(ct) = content_type {
                params["type"] = serde_json::Value::String(ct);
            }
            send_and_display("search", params);
        }
        Commands::Get { id } => {
            send_and_display("get", serde_json::json!({"id": id}));
        }
        Commands::Copy { id } => {
            send_and_display("copy", serde_json::json!({"id": id}));
        }
        Commands::Fav { id } => {
            send_and_display("fav", serde_json::json!({"id": id}));
        }
        Commands::Tag { id, tags } => {
            send_and_display("tag", serde_json::json!({"id": id, "tags": tags}));
        }
        Commands::Delete { id } => {
            send_and_display("delete", serde_json::json!({"id": id}));
        }
        Commands::Clear => {
            eprint!("{}", t!("prompt.clear_confirm"));
            let mut input = String::new();
            std::io::stdin().read_line(&mut input).ok();
            if input.trim().eq_ignore_ascii_case("y") {
                send_and_display("clear", serde_json::json!({}));
            } else {
                eprintln!("{}", t!("prompt.cancelled"));
            }
        }
        Commands::Stats => {
            send_and_display("stats", serde_json::json!({}));
        }
    }
}

fn handle_daemon(action: DaemonAction) {
    match action {
        DaemonAction::Start { foreground } => {
            // Check if already running
            if is_daemon_running() {
                eprintln!("{}", t!("daemon.already_running"));
                process::exit(1);
            }
            if foreground {
                // exec the daemon binary in foreground
                let exe = std::env::current_exe().unwrap();
                let daemon_path = exe.parent().unwrap().join("clipstash-daemon");
                let status = process::Command::new(&daemon_path)
                    .arg("--foreground")
                    .status();
                match status {
                    Ok(s) => process::exit(s.code().unwrap_or(1)),
                    Err(e) => {
                        eprintln!("{}", t!("daemon.failed_start", detail = e.to_string()));
                        process::exit(1);
                    }
                }
            } else {
                let exe = std::env::current_exe().unwrap();
                let daemon_path = exe.parent().unwrap().join("clipstash-daemon");
                match process::Command::new(&daemon_path).spawn() {
                    Ok(_) => {
                        // Wait briefly for socket to appear
                        for _ in 0..20 {
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            if paths::socket_path().exists() {
                                println!("{}", t!("daemon.started"));
                                return;
                            }
                        }
                        println!("{}", t!("daemon.started_slow"));
                    }
                    Err(e) => {
                        eprintln!("{}", t!("daemon.failed_start", detail = e.to_string()));
                        process::exit(1);
                    }
                }
            }
        }
        DaemonAction::Stop => {
            match client::send_request("stop", serde_json::json!({})) {
                Ok(resp) => {
                    if resp.ok {
                        println!("{}", t!("daemon.stopped"));
                    } else {
                        let detail = resp.error.unwrap_or_default();
                        eprintln!("{}", t!("error.generic", detail = detail));
                    }
                }
                Err(e) => {
                    // Try to kill by PID
                    let pid_path = paths::pid_path();
                    if let Ok(pid_str) = fs::read_to_string(&pid_path) {
                        if let Ok(pid) = pid_str.trim().parse::<i32>() {
                            unsafe {
                                libc::kill(pid, libc::SIGTERM);
                            }
                            let _ = fs::remove_file(&pid_path);
                            let _ = fs::remove_file(paths::socket_path());
                            println!("{}", t!("daemon.stopped_signal"));
                            return;
                        }
                    }
                    eprintln!("{}", t!("daemon.failed_stop", detail = e.to_string()));
                    process::exit(1);
                }
            }
        }
        DaemonAction::Status => {
            match client::send_request("status", serde_json::json!({})) {
                Ok(resp) => {
                    if resp.ok {
                        let pid_str = resp.data.as_ref()
                            .and_then(|d| d.get("pid"))
                            .and_then(|p| p.as_u64())
                            .map(|p| p.to_string())
                            .unwrap_or_else(|| "unknown".into());
                        println!("{}", t!("daemon.running", pid = pid_str));
                    }
                }
                Err(_) => {
                    println!("{}", t!("daemon.not_running"));
                }
            }
        }
    }
}

fn is_daemon_running() -> bool {
    client::send_request("status", serde_json::json!({})).is_ok()
}

fn send_and_display(action: &str, params: serde_json::Value) {
    match client::send_request(action, params) {
        Ok(resp) => {
            if resp.ok {
                if let Some(ref d) = resp.data {
                    display::display_response(action, d);
                }
            } else {
                let detail = resp.error.unwrap_or_else(|| t!("error.unknown").to_string());
                eprintln!("{}", t!("error.generic", detail = detail));
                process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("{}", t!("error.connect_failed", detail = e.to_string()));
            eprintln!("{}", t!("error.daemon_hint"));
            process::exit(1);
        }
    }
}
