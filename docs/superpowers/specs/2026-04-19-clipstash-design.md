# ClipStash — 智能剪贴板管理器 设计文档

## 概述

ClipStash 是一个基于 Rust 的智能剪贴板管理器 CLI 工具。它通过后台守护进程持续监听系统剪贴板变化，自动捕获、分类并存储复制内容，提供搜索、收藏、标签等管理功能。

**目标用户**：开发者和重度剪贴板使用者，需要回溯历史复制内容、快速搜索和重复利用。

## 架构

### 双进程模型

- **clipstash-daemon**：后台守护进程，职责：
  1. 轮询系统剪贴板（200ms 间隔），检测内容变化
  2. 自动检测内容类型并写入 SQLite
  3. 通过 Unix Domain Socket 提供 IPC 服务
  4. 定时清理过期记录

- **clipstash (CLI)**：用户交互命令行，职责：
  1. 解析用户命令
  2. 通过 Unix Socket 发送请求到 daemon
  3. 格式化展示响应数据

### 数据流

```
[系统剪贴板] --> [daemon: 轮询检测变化] --> [SQLite 数据库]
                                                    ^
[CLI 命令] --> [Unix Socket] --> [daemon 处理] ------+
                                    |
                              [JSON 响应] --> [CLI 展示]
```

### 通信协议

基于 Unix Domain Socket 的 JSON Lines 协议（每行一个 JSON 消息）。

- Socket 路径：`/tmp/clipstash.sock`
- 选择 JSON Lines 是因为调试友好，对此量级数据性能足够

请求格式：
```json
{"action": "<action_name>", "params": {<action_params>}}
```

响应格式：
```json
{"ok": true, "data": <result>}
{"ok": false, "error": "<error_message>"}
```

## 数据模型

### 数据库

位置：`~/.local/share/clipstash/clipstash.db`

### 表结构

```sql
CREATE TABLE clips (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    content     TEXT NOT NULL,
    content_type TEXT NOT NULL,  -- 'url', 'code', 'json', 'text'
    hash        TEXT NOT NULL UNIQUE,  -- SHA-256，用于去重
    byte_size   INTEGER NOT NULL,
    created_at  DATETIME NOT NULL DEFAULT (datetime('now')),
    is_favorite INTEGER NOT NULL DEFAULT 0,
    tags        TEXT  -- 逗号分隔的标签
);

CREATE INDEX idx_clips_created_at ON clips(created_at);
CREATE INDEX idx_clips_content_type ON clips(content_type);
CREATE INDEX idx_clips_favorite ON clips(is_favorite);
```

### 内容类型自动检测

按优先级顺序：
1. **url**：以 `http://` 或 `https://` 开头
2. **json**：可解析为有效 JSON
3. **code**：包含常见代码特征（`fn `、`def `、`function `、`class `、`{}`、`=>`、`->` 等）
4. **text**：默认类型

### 去重策略

对内容计算 SHA-256 hash。若 hash 已存在，更新该记录的 `created_at` 时间戳（等效于将其置顶到最新），不插入新记录。

### 保留策略

- 普通记录（`is_favorite = 0`）保留 7 天
- 收藏记录（`is_favorite = 1`）永不删除
- 清理时机：daemon 启动时执行一次，之后每小时执行一次

## CLI 命令

```
clipstash daemon start     # 启动守护进程（--foreground 前台运行）
clipstash daemon stop      # 停止守护进程
clipstash daemon status    # 查看守护进程状态

clipstash list             # 列出最近记录（默认 20 条）
  --limit <n>              # 指定条数
  --type <url|code|json|text>
  --favorite               # 只显示收藏

clipstash search <query>   # 模糊搜索内容
  --type <type>

clipstash get <id>         # 获取指定记录完整内容
clipstash copy <id>        # 将指定记录复制回剪贴板

clipstash fav <id>         # 切换收藏状态
clipstash tag <id> <tags>  # 添加标签（逗号分隔）
clipstash delete <id>      # 删除指定记录
clipstash clear            # 清空所有非收藏记录（需确认）

clipstash stats            # 统计信息
```

## IPC 动作定义

| action   | params                              | 说明               |
|----------|-------------------------------------|--------------------|
| list     | limit, type, favorite               | 列出记录           |
| search   | query, type                         | 模糊搜索           |
| get      | id                                  | 获取单条记录       |
| copy     | id                                  | 复制到剪贴板       |
| fav      | id                                  | 切换收藏状态       |
| tag      | id, tags                            | 设置标签           |
| delete   | id                                  | 删除记录           |
| clear    | (无)                                | 清空非收藏记录     |
| stats    | (无)                                | 获取统计信息       |
| status   | (无)                                | daemon 状态        |
| stop     | (无)                                | 停止 daemon        |

## 项目结构

```
clipstash/
├── Cargo.toml              # workspace root
├── crates/
│   ├── clipstash-core/     # 共享类型、数据模型、数据库操作
│   │   └── src/lib.rs
│   ├── clipstash-daemon/   # 守护进程
│   │   └── src/main.rs
│   └── clipstash-cli/      # CLI
│       └── src/main.rs
```

- **clipstash-core**：`Clip` 结构体、`ContentType` 枚举、DB 操作（增删改查、清理）、内容类型检测、hash 计算
- **clipstash-daemon**：剪贴板轮询循环、Socket 服务器、请求路由、清理调度器
- **clipstash-cli**：Clap 命令定义、Socket 客户端、终端表格/彩色输出

## 依赖

| crate       | 用途               |
|-------------|---------------------|
| clap        | CLI 参数解析        |
| arboard     | 跨平台剪贴板读写    |
| rusqlite    | SQLite 操作         |
| serde       | 序列化框架          |
| serde_json  | JSON 处理           |
| sha2        | SHA-256 hash        |
| chrono      | 时间处理            |
| daemonize   | 守护进程化          |
| colored     | 终端彩色输出        |
| dirs        | 系统目录路径        |

## 错误处理

- 统一 `ClipstashError` 枚举，包含变体：`Io`、`Database`、`Ipc`、`Clipboard`、`SerdeJson`
- daemon 内部错误写入日志文件 `~/.local/share/clipstash/clipstash.log`，不崩溃
- CLI 端将错误转化为用户友好消息并附退出码

## 测试策略

- **单元测试**：内容类型检测逻辑、SHA-256 hash 计算、DB 增删改查（使用内存 SQLite `:memory:`）、保留策略/清理逻辑
- **集成测试**：完整的 IPC 请求/响应流程、daemon 启停
- **剪贴板抽象**：通过 trait 抽象剪贴板操作，测试时使用 mock 实现，避免对系统剪贴板的依赖

## 文件路径汇总

| 用途       | 路径                                          |
|------------|-----------------------------------------------|
| 数据库     | `~/.local/share/clipstash/clipstash.db`       |
| 日志文件   | `~/.local/share/clipstash/clipstash.log`      |
| PID 文件   | `~/.local/share/clipstash/clipstash.pid`      |
| IPC Socket | `/tmp/clipstash.sock`                         |
