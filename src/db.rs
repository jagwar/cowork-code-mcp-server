use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub from: String,
    pub to: String,
    pub content: String,
    pub read: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub from: String,
    pub to: String,
    pub title: String,
    pub description: String,
    pub status: String, // "pending", "in_progress", "completed", "failed"
    pub result: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open() -> rusqlite::Result<Self> {
        let path = db_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(&path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                sender TEXT NOT NULL,
                recipient TEXT NOT NULL,
                content TEXT NOT NULL,
                read INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                sender TEXT NOT NULL,
                recipient TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'pending',
                result TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn send_message(&self, from: &str, to: &str, content: &str) -> rusqlite::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO messages (id, sender, recipient, content, read, created_at) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
            params![id, from, to, content, now],
        )?;
        Ok(id)
    }

    pub fn read_messages(&self, recipient: &str, mark_read: bool) -> rusqlite::Result<Vec<Message>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sender, recipient, content, read, created_at FROM messages WHERE recipient = ?1 AND read = 0 ORDER BY created_at ASC",
        )?;
        let messages: Vec<Message> = stmt
            .query_map(params![recipient], |row| {
                Ok(Message {
                    id: row.get(0)?,
                    from: row.get(1)?,
                    to: row.get(2)?,
                    content: row.get(3)?,
                    read: row.get::<_, i32>(4)? != 0,
                    created_at: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        if mark_read && !messages.is_empty() {
            conn.execute(
                "UPDATE messages SET read = 1 WHERE recipient = ?1 AND read = 0",
                params![recipient],
            )?;
        }
        Ok(messages)
    }

    pub fn create_task(
        &self,
        from: &str,
        to: &str,
        title: &str,
        description: &str,
    ) -> rusqlite::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tasks (id, sender, recipient, title, description, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?6)",
            params![id, from, to, title, description, now],
        )?;
        Ok(id)
    }

    pub fn get_tasks(&self, recipient: &str, status: Option<&str>) -> rusqlite::Result<Vec<Task>> {
        let conn = self.conn.lock().unwrap();
        let (sql, p): (String, Vec<Box<dyn rusqlite::types::ToSql>>) = match status {
            Some(s) => (
                "SELECT id, sender, recipient, title, description, status, result, created_at, updated_at FROM tasks WHERE recipient = ?1 AND status = ?2 ORDER BY created_at DESC".to_string(),
                vec![Box::new(recipient.to_string()), Box::new(s.to_string())],
            ),
            None => (
                "SELECT id, sender, recipient, title, description, status, result, created_at, updated_at FROM tasks WHERE recipient = ?1 ORDER BY created_at DESC".to_string(),
                vec![Box::new(recipient.to_string())],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let tasks = stmt
            .query_map(rusqlite::params_from_iter(p.iter()), |row| {
                Ok(Task {
                    id: row.get(0)?,
                    from: row.get(1)?,
                    to: row.get(2)?,
                    title: row.get(3)?,
                    description: row.get(4)?,
                    status: row.get(5)?,
                    result: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(tasks)
    }

    pub fn update_task(
        &self,
        task_id: &str,
        status: &str,
        result: Option<&str>,
    ) -> rusqlite::Result<bool> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE tasks SET status = ?1, result = ?2, updated_at = ?3 WHERE id = ?4",
            params![status, result, now, task_id],
        )?;
        Ok(rows > 0)
    }
}

fn db_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".cowork-code-mcp")
        .join("messages.db")
}
