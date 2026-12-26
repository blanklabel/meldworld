//! What players have decided about each other.

use sqlx::Row;
use uuid::Uuid;

use super::{Backend, Db, DbError};

impl Db {
    pub(super) async fn migrate_social(&self) -> Result<(), DbError> {
        let Backend::Pg(pool) = &self.backend else { return Ok(()) };
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS chat_blocks (
                player_id UUID NOT NULL REFERENCES players(player_id),
                username  TEXT NOT NULL,
                PRIMARY KEY (player_id, username)
            )",
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The names this player has blocked.
    pub async fn get_chat_blocks(&self, player_id: Uuid) -> Result<Vec<String>, DbError> {
        match &self.backend {
            Backend::Pg(pool) => {
                let rows = sqlx::query("SELECT username FROM chat_blocks WHERE player_id = $1 ORDER BY username")
                    .bind(player_id)
                    .fetch_all(pool)
                    .await?;
                Ok(rows.iter().map(|r| r.get("username")).collect())
            }
            Backend::Mem(m) => Ok(m
                .lock()
                .unwrap()
                .chat_blocks
                .get(&player_id)
                .map(|names| names.iter().cloned().collect())
                .unwrap_or_default()),
        }
    }

    pub async fn set_chat_block(&self, player_id: Uuid, username: &str, blocked: bool) -> Result<(), DbError> {
        match &self.backend {
            Backend::Pg(pool) => {
                let q = if blocked {
                    "INSERT INTO chat_blocks (player_id, username) VALUES ($1, $2) ON CONFLICT DO NOTHING"
                } else {
                    "DELETE FROM chat_blocks WHERE player_id = $1 AND username = $2"
                };
                sqlx::query(q).bind(player_id).bind(username).execute(pool).await?;
            }
            Backend::Mem(m) => {
                let mut mem = m.lock().unwrap();
                let names = mem.chat_blocks.entry(player_id).or_default();
                if blocked {
                    names.insert(username.to_string());
                } else {
                    names.remove(username);
                }
            }
        }
        Ok(())
    }
}
