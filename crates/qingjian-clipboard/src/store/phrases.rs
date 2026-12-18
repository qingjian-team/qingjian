//! 常用语的本地存储：与剪贴板历史共用同一个 SQLite 库，但独立建表，不受历史条数上限、清空和同步淘汰影响。

use rusqlite::{Connection, Row, params};

use super::{ClipStore, SCHEMA_VERSION};
use crate::capture::MAX_TEXT_CHARS;
use crate::error::ClipboardError;
use crate::phrase::{ClipPhrase, DEFAULT_PHRASE_GROUP};

/// 最多存多少条常用语，与 `qingjian_learning::PhraseBook` 上限一致。
const MAX_PHRASES: i64 = 10_000;

/// 输入码最长字符数，与 `qingjian_learning::MAX_CODE_CHARS` 一致。
const MAX_CODE_CHARS: usize = 32;

pub(super) const CREATE_PHRASES: &str = "
CREATE TABLE IF NOT EXISTS phrases (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    grp TEXT NOT NULL DEFAULT '默认',
    code TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS phrases_recent ON phrases (updated_at DESC);
";

const SELECT_PHRASE: &str = "SELECT id, text, grp, code, updated_at FROM phrases";

fn read_phrase(row: &Row) -> rusqlite::Result<ClipPhrase> {
    Ok(ClipPhrase {
        id: row.get(0)?,
        text: row.get(1)?,
        group: row.get(2)?,
        code: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

/// 清洗字段：纯空白文字返回 `None`；空分组回退 [`DEFAULT_PHRASE_GROUP`]；输入码只留小写 ASCII 字母。
fn normalize(text: &str, group: &str, code: &str) -> Option<(String, String, String)> {
    if text.trim().is_empty() {
        return None;
    }
    let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
    let group = group.trim();
    let group = if group.is_empty() {
        DEFAULT_PHRASE_GROUP
    } else {
        group
    }
    .to_owned();
    let code: String = code
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|ch| ch.to_ascii_lowercase())
        .take(MAX_CODE_CHARS)
        .collect();
    Some((text, group, code))
}

/// 版本 3 的库就地升级：新增 `phrases` 表，已有的剪贴板历史与同步状态原样保留。
pub(super) fn migrate_from_v3(connection: &Connection) -> Result<(), ClipboardError> {
    connection.execute_batch(CREATE_PHRASES)?;
    connection.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))?;
    Ok(())
}

impl ClipStore {
    /// 新增一条常用语；文字为空或达到上限时不写入，返回是否成功写入。
    pub fn add_phrase(
        &mut self,
        text: &str,
        group: &str,
        code: &str,
        now: i64,
    ) -> Result<bool, ClipboardError> {
        let Some((text, group, code)) = normalize(text, group, code) else {
            return Ok(false);
        };
        let transaction = self.connection.transaction()?;
        let count: i64 =
            transaction.query_row("SELECT COUNT(*) FROM phrases", [], |row| row.get(0))?;
        if count >= MAX_PHRASES {
            return Ok(false);
        }
        let sequence: i64 = transaction.query_row(
            "INSERT INTO meta (key, value) VALUES ('phrase_sequence', '1')
             ON CONFLICT (key) DO UPDATE SET value = CAST(value AS INTEGER) + 1
             RETURNING CAST(value AS INTEGER)",
            [],
            |row| row.get(0),
        )?;
        let id = format!("phrase-{sequence:x}");
        transaction.execute(
            "INSERT INTO phrases (id, text, grp, code, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, text, group, code, now],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    /// 列出常用语，最近新增或编辑的在前；`query` 非空时匹配正文或分组（ASCII 不分大小写）。
    pub fn search_phrases(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ClipPhrase>, ClipboardError> {
        let pattern = format!(
            "%{}%",
            query
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut statement = self.connection.prepare_cached(&format!(
            "{SELECT_PHRASE}
             WHERE text LIKE ?1 ESCAPE '\\' OR grp LIKE ?1 ESCAPE '\\'
             ORDER BY updated_at DESC, rowid DESC LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![pattern, limit as i64], read_phrase)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 修改一条常用语；纯空白文字或目标不存在时不改，返回是否修改。
    pub fn update_phrase(
        &mut self,
        id: &str,
        text: &str,
        group: &str,
        code: &str,
        now: i64,
    ) -> Result<bool, ClipboardError> {
        let Some((text, group, code)) = normalize(text, group, code) else {
            return Ok(false);
        };
        let changed = self.connection.execute(
            "UPDATE phrases SET text = ?1, grp = ?2, code = ?3, updated_at = ?4 WHERE id = ?5",
            params![text, group, code, now, id],
        )?;
        Ok(changed > 0)
    }

    /// 删除一条常用语。
    pub fn delete_phrase(&mut self, id: &str) -> Result<(), ClipboardError> {
        self.connection
            .execute("DELETE FROM phrases WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::capture::Capture;
    use crate::kind::ClipFilter;

    fn store() -> ClipStore {
        ClipStore::with_connection(Connection::open_in_memory().unwrap(), 10).unwrap()
    }

    #[test]
    fn add_search_update_and_delete_phrases() {
        let mut store = store();
        assert!(store.add_phrase("收到，谢谢", "", "", 10).unwrap());
        assert!(
            store
                .add_phrase("正在开会，稍后联系", "工作", "Kh1!", 20)
                .unwrap()
        );
        let list = store.search_phrases("", 10).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].text, "正在开会，稍后联系");
        assert_eq!(list[0].group, "工作");
        assert_eq!(list[0].code, "kh");
        assert_eq!(list[1].group, DEFAULT_PHRASE_GROUP);

        let matched = store.search_phrases("工作", 10).unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, list[0].id);

        assert!(
            store
                .update_phrase(&list[1].id, "好的，马上处理", "日常", "hd", 30)
                .unwrap()
        );
        let updated = store.search_phrases("", 10).unwrap();
        assert_eq!(updated[0].id, list[1].id);
        assert_eq!(updated[0].text, "好的，马上处理");
        assert_eq!(updated[0].group, "日常");
        assert_eq!(updated[0].code, "hd");

        store.delete_phrase(&list[0].id).unwrap();
        let left = store.search_phrases("", 10).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, list[1].id);
    }

    #[test]
    fn blank_phrases_are_rejected_and_wildcards_are_literal() {
        let mut store = store();
        assert!(!store.add_phrase("   \n\t", "", "", 1).unwrap());
        assert!(store.add_phrase("进度 100%_完成", "", "", 2).unwrap());
        let id = store.search_phrases("", 10).unwrap().remove(0).id;
        assert!(!store.update_phrase(&id, "  ", "", "", 3).unwrap());
        assert_eq!(store.search_phrases("100%_", 10).unwrap().len(), 1);
        assert!(store.search_phrases("100X", 10).unwrap().is_empty());
    }

    #[test]
    fn clear_history_keeps_phrases() {
        let mut store = store();
        store
            .add(&Capture::text("temp".into(), String::new(), Vec::new()), 1)
            .unwrap();
        store.add_phrase("常用回复", "", "", 2).unwrap();
        store.clear(3).unwrap();
        assert!(store.search("", ClipFilter::All, 10).unwrap().is_empty());
        let phrases = store.search_phrases("", 10).unwrap();
        assert_eq!(phrases.len(), 1);
        assert_eq!(phrases[0].text, "常用回复");
    }

    #[test]
    fn v3_databases_migrate_losslessly_and_support_phrases() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE items (id TEXT PRIMARY KEY, device_id TEXT NOT NULL, kind TEXT NOT NULL,
                     text TEXT NOT NULL, source TEXT NOT NULL, fingerprint TEXT NOT NULL,
                     created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
                     deleted INTEGER NOT NULL DEFAULT 0, forgotten INTEGER NOT NULL DEFAULT 0,
                     sync_id TEXT);
                 CREATE TABLE formats (item_id TEXT NOT NULL, name TEXT NOT NULL, data BLOB NOT NULL,
                     PRIMARY KEY (item_id, name));
                 INSERT INTO items VALUES ('x', 'd', 'text', 'kept', '', 'f', 1, 1, 0, 0, 's1');
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        let mut store = ClipStore::with_connection(connection, 10).unwrap();
        assert_eq!(
            store.search("", ClipFilter::All, 9).unwrap()[0].text,
            "kept"
        );
        assert!(store.add_phrase("新常用语", "", "", 5).unwrap());
        assert_eq!(store.search_phrases("", 9).unwrap()[0].text, "新常用语");
    }
}
