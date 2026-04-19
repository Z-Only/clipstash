# ClipStash

A smart clipboard manager built in Rust. ClipStash runs a lightweight background daemon that monitors your system clipboard, automatically captures and categorizes everything you copy, and provides a fast CLI to search, manage, and reuse your clipboard history.

## Features

- **Automatic capture** - Background daemon polls the clipboard every 200ms and saves new entries
- **Content type detection** - Auto-classifies entries as `url`, `json`, `code`, or `text`
- **Dedup** - Duplicate content is recognized by SHA-256 hash; re-copying bumps it to the top instead of creating a new entry
- **Favorites & tags** - Star important clips to keep them forever; add comma-separated tags for organization
- **Fast search** - Fuzzy search across all clipboard history with optional type filtering
- **Retention policy** - Regular entries expire after 7 days; favorites are kept indefinitely
- **Unix socket IPC** - Daemon communicates via JSON Lines over a Unix domain socket
- **SQLite storage** - All data stored locally in `~/.local/share/clipstash/clipstash.db`

## Installation

### From source

```bash
git clone https://github.com/Z-Only/clipstash.git
cd clipstash
cargo build --release

# Binaries are at:
#   target/release/clipstash        (CLI)
#   target/release/clipstash-daemon (daemon)

# Optionally copy to your PATH:
cp target/release/clipstash target/release/clipstash-daemon ~/.local/bin/
```

### Requirements

- Rust 1.70+ (2021 edition)
- macOS or Linux (Unix domain sockets required)

## Quick Start

```bash
# Start the daemon
clipstash daemon start

# Check status
clipstash daemon status

# List recent clipboard entries
clipstash list

# Search your history
clipstash search "TODO"

# View full content of an entry
clipstash get 42

# Copy an old entry back to clipboard
clipstash copy 42

# Star an important entry
clipstash fav 42

# Tag it
clipstash tag 42 "work,important"

# Show statistics
clipstash stats

# Stop the daemon
clipstash daemon stop
```

## CLI Reference

```
clipstash daemon start [--foreground]   Start the background daemon
clipstash daemon stop                   Stop the daemon
clipstash daemon status                 Check if daemon is running

clipstash list [--limit N] [--type TYPE] [--favorite]
                                        List recent entries

clipstash search <query> [--type TYPE]  Search clipboard history
clipstash get <id>                      Show full content of an entry
clipstash copy <id>                     Copy entry back to clipboard

clipstash fav <id>                      Toggle favorite status
clipstash tag <id> <tags>               Set tags (comma-separated)
clipstash delete <id>                   Delete an entry
clipstash clear                         Delete all non-favorite entries

clipstash stats                         Show statistics
```

**Content types:** `url`, `json`, `code`, `text`

## Architecture

```
                     ┌─────────────────────┐
                     │  System Clipboard   │
                     └─────────┬───────────┘
                               │ poll every 200ms
                     ┌─────────▼───────────┐
                     │  clipstash-daemon    │
                     │  ┌───────────────┐  │
                     │  │ Clipboard     │  │
                     │  │ Monitor       │  │
                     │  └───────┬───────┘  │
                     │          │ insert    │
                     │  ┌───────▼───────┐  │
                     │  │   SQLite DB   │  │
                     │  └───────▲───────┘  │
                     │          │ query     │
                     │  ┌───────┴───────┐  │
                     │  │ IPC Server    │◄─┼──── Unix Socket
                     │  │ (JSON Lines)  │  │     /tmp/clipstash.sock
                     │  └───────────────┘  │
                     └─────────────────────┘
                               ▲
                               │ connect & send commands
                     ┌─────────┴───────────┐
                     │  clipstash (CLI)     │
                     │  Clap commands       │
                     │  Colored output      │
                     └─────────────────────┘
```

### Project Structure

```
clipstash/
├── Cargo.toml                 # Workspace root
├── crates/
│   ├── clipstash-core/        # Shared library
│   │   └── src/
│   │       ├── lib.rs         # Public exports
│   │       ├── clip.rs        # Clip struct, SHA-256 hashing
│   │       ├── content_type.rs# Auto-detection logic
│   │       ├── db.rs          # SQLite CRUD operations
│   │       ├── error.rs       # Unified error type
│   │       ├── ipc.rs         # Request/Response protocol
│   │       └── paths.rs       # File path constants
│   ├── clipstash-daemon/      # Background daemon
│   │   └── src/
│   │       ├── main.rs        # Entry point, daemonize, scheduling
│   │       ├── clipboard.rs   # Clipboard polling loop
│   │       ├── handler.rs     # IPC action dispatch
│   │       └── server.rs      # Unix socket server
│   └── clipstash-cli/         # CLI frontend
│       └── src/
│           ├── main.rs        # Clap definitions, command routing
│           ├── client.rs      # Socket client
│           └── display.rs     # Colored terminal output
```

## Testing

The project has a 4-layer test suite with 69 tests:

```bash
cargo test --workspace
```

| Layer | Count | What it covers |
|-------|-------|----------------|
| Unit tests | 14 | Content type detection, hashing, DB CRUD |
| Core integration | 19 | Retention policy, dedup edge cases, concurrent writes, UTF-8 byte sizes |
| Handler + IPC | 29 | All 11 IPC actions, socket communication, concurrent clients, malformed input |
| System / E2E | 7 | Full user workflows, CLI binary smoke tests, content type auto-detection |

## File Paths

| Purpose | Path |
|---------|------|
| Database | `~/.local/share/clipstash/clipstash.db` |
| Log file | `~/.local/share/clipstash/clipstash.log` |
| PID file | `~/.local/share/clipstash/clipstash.pid` |
| IPC socket | `/tmp/clipstash.sock` |

## License

MIT License. See [LICENSE](LICENSE) for details.
