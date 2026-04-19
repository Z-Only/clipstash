mod clipboard;
mod handler;
mod server;

use clipstash_core::paths;
use std::fs;
use std::io::Write;
use std::process;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let foreground = args.iter().any(|a| a == "--foreground");

    // Ensure data dir exists
    let _ = paths::data_dir();

    if !foreground {
        daemonize();
    }

    // Write PID file
    let pid_path = paths::pid_path();
    if let Ok(mut f) = fs::File::create(&pid_path) {
        let _ = write!(f, "{}", process::id());
    }

    // Set up logging
    let log_path = paths::log_path();
    let log_file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .expect("Failed to open log file");

    // Redirect stderr to log
    if !foreground {
        use std::os::unix::io::AsRawFd;
        unsafe {
            libc::dup2(log_file.as_raw_fd(), 2);
        }
    }

    log(&log_path, "clipstash-daemon started");

    // Remove stale socket
    let socket_path = paths::socket_path();
    let _ = fs::remove_file(&socket_path);

    // Initialize database
    let db_path = paths::db_path();
    let conn = rusqlite::Connection::open(&db_path).expect("Failed to open database");
    clipstash_core::db::init_db(&conn).expect("Failed to init database");

    // Run initial cleanup
    match clipstash_core::db::cleanup_expired(&conn) {
        Ok(n) if n > 0 => log(&log_path, &format!("Cleaned up {n} expired clips")),
        _ => {}
    }
    drop(conn);

    // Start clipboard monitor in background thread
    let db_path_clone = db_path.clone();
    let log_path_clone = log_path.clone();
    std::thread::spawn(move || {
        clipboard::monitor_clipboard(&db_path_clone, &log_path_clone);
    });

    // Start cleanup scheduler in background thread
    let db_path_clone2 = db_path.clone();
    let log_path_clone2 = log_path.clone();
    std::thread::spawn(move || {
        cleanup_scheduler(&db_path_clone2, &log_path_clone2);
    });

    // Start IPC server on main thread
    server::run_server(&socket_path, &db_path, &log_path);
}

fn daemonize() {
    use daemonize::Daemonize;

    let daemon = Daemonize::new()
        .working_directory("/tmp")
        .umask(0o077);

    match daemon.start() {
        Ok(_) => {}
        Err(e) => {
            eprintln!("Failed to daemonize: {e}");
            process::exit(1);
        }
    }
}

fn cleanup_scheduler(db_path: &std::path::Path, log_path: &std::path::Path) {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
        match rusqlite::Connection::open(db_path) {
            Ok(conn) => match clipstash_core::db::cleanup_expired(&conn) {
                Ok(n) if n > 0 => log(log_path, &format!("Scheduled cleanup: removed {n} clips")),
                Ok(_) => {}
                Err(e) => log(log_path, &format!("Cleanup error: {e}")),
            },
            Err(e) => log(log_path, &format!("Cleanup DB open error: {e}")),
        }
    }
}

fn log(log_path: &std::path::Path, msg: &str) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log_path) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{ts}] {msg}");
    }
    eprintln!("{msg}");
}
