use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("clipstash");
    std::fs::create_dir_all(&dir).ok();
    dir
}

pub fn db_path() -> PathBuf {
    data_dir().join("clipstash.db")
}

pub fn log_path() -> PathBuf {
    data_dir().join("clipstash.log")
}

pub fn pid_path() -> PathBuf {
    data_dir().join("clipstash.pid")
}

pub fn socket_path() -> PathBuf {
    PathBuf::from("/tmp/clipstash.sock")
}
