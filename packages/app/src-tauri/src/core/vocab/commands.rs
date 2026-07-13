use super::models::*;
use sqlx::{Row, SqlitePool};
use tauri::{AppHandle, Manager};

/// 覆盖式保存一本书的生词扫描结果
#[tauri::command]
pub async fn save_book_words(
    app_handle: AppHandle,
    book_id: String,
    words: Vec<BookWord>,
) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let mut tx = db_pool
        .begin()
        .await
        .map_err(|e| format!("开启事务失败: {}", e))?;

    sqlx::query("DELETE FROM book_words WHERE book_id = ?")
        .bind(&book_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("清理旧生词失败: {}", e))?;

    for word in &words {
        sqlx::query("INSERT OR REPLACE INTO book_words (book_id, lemma, context_sentence) VALUES (?, ?, ?)")
            .bind(&book_id)
            .bind(&word.lemma)
            .bind(&word.context_sentence)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("保存生词失败: {}", e))?;
    }

    tx.commit()
        .await
        .map_err(|e| format!("提交事务失败: {}", e))
}

#[tauri::command]
pub async fn get_book_words(app_handle: AppHandle, book_id: String) -> Result<Vec<BookWord>, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let rows = sqlx::query("SELECT lemma, context_sentence FROM book_words WHERE book_id = ?")
        .bind(&book_id)
        .fetch_all(&db_pool)
        .await
        .map_err(|e| format!("获取生词失败: {}", e))?;

    Ok(rows
        .iter()
        .map(|row| BookWord {
            lemma: row.get("lemma"),
            context_sentence: row.get("context_sentence"),
        })
        .collect())
}

/// 保存一批语境释义（按书），同时回填全局兜底缓存中缺失的词
#[tauri::command]
pub async fn save_book_glosses(
    app_handle: AppHandle,
    book_id: String,
    glosses: Vec<GlossInput>,
) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let now = chrono::Utc::now().timestamp_millis();
    let mut tx = db_pool
        .begin()
        .await
        .map_err(|e| format!("开启事务失败: {}", e))?;

    for item in &glosses {
        sqlx::query("INSERT OR REPLACE INTO book_glosses (book_id, lemma, gloss, created_at) VALUES (?, ?, ?, ?)")
            .bind(&book_id)
            .bind(&item.lemma)
            .bind(&item.gloss)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("保存释义失败: {}", e))?;

        sqlx::query("INSERT OR IGNORE INTO word_glosses (lemma, gloss, level, created_at) VALUES (?, ?, ?, ?)")
            .bind(&item.lemma)
            .bind(&item.gloss)
            .bind(item.level)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("回填全局释义失败: {}", e))?;
    }

    tx.commit()
        .await
        .map_err(|e| format!("提交事务失败: {}", e))
}

#[tauri::command]
pub async fn get_book_glosses(app_handle: AppHandle, book_id: String) -> Result<Vec<WordGloss>, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let rows = sqlx::query("SELECT lemma, gloss FROM book_glosses WHERE book_id = ?")
        .bind(&book_id)
        .fetch_all(&db_pool)
        .await
        .map_err(|e| format!("获取释义失败: {}", e))?;

    Ok(rows
        .iter()
        .map(|row| WordGloss {
            lemma: row.get("lemma"),
            gloss: row.get("gloss"),
            level: None,
        })
        .collect())
}

/// 从全局兜底缓存查询一批词的释义
#[tauri::command]
pub async fn get_word_glosses(
    app_handle: AppHandle,
    lemmas: Vec<String>,
) -> Result<Vec<WordGloss>, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let mut result = Vec::new();
    for chunk in lemmas.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT lemma, gloss, level FROM word_glosses WHERE lemma IN ({})",
            placeholders
        );
        let mut query = sqlx::query(&sql);
        for lemma in chunk {
            query = query.bind(lemma);
        }
        let rows = query
            .fetch_all(&db_pool)
            .await
            .map_err(|e| format!("查询全局释义失败: {}", e))?;
        for row in rows.iter() {
            result.push(WordGloss {
                lemma: row.get("lemma"),
                gloss: row.get("gloss"),
                level: row.get("level"),
            });
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn add_known_word(
    app_handle: AppHandle,
    lemma: String,
    source: String,
) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let now = chrono::Utc::now().timestamp_millis();
    sqlx::query("INSERT OR REPLACE INTO known_words (lemma, source, created_at) VALUES (?, ?, ?)")
        .bind(&lemma)
        .bind(&source)
        .bind(now)
        .execute(&db_pool)
        .await
        .map_err(|e| format!("保存已认识单词失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn remove_known_word(app_handle: AppHandle, lemma: String) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    sqlx::query("DELETE FROM known_words WHERE lemma = ?")
        .bind(&lemma)
        .execute(&db_pool)
        .await
        .map_err(|e| format!("移除已认识单词失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn get_known_words(app_handle: AppHandle) -> Result<Vec<String>, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let rows = sqlx::query("SELECT lemma FROM known_words")
        .fetch_all(&db_pool)
        .await
        .map_err(|e| format!("获取已认识单词失败: {}", e))?;
    Ok(rows.iter().map(|row| row.get("lemma")).collect())
}

/// 加入生词本；已存在时不覆盖，返回是否新增
#[tauri::command]
pub async fn vocab_book_add(app_handle: AppHandle, entry: VocabBookAddInput) -> Result<bool, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let now = chrono::Utc::now().timestamp_millis();
    let result = sqlx::query(
        "INSERT OR IGNORE INTO vocab_book (lemma, word, gloss, level, context_sentence, book_id, status, review_count, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 'learning', 0, ?, ?)",
    )
    .bind(&entry.lemma)
    .bind(&entry.word)
    .bind(&entry.gloss)
    .bind(entry.level)
    .bind(&entry.context_sentence)
    .bind(&entry.book_id)
    .bind(now)
    .bind(now)
    .execute(&db_pool)
    .await
    .map_err(|e| format!("加入生词本失败: {}", e))?;
    Ok(result.rows_affected() > 0)
}

#[tauri::command]
pub async fn vocab_book_list(app_handle: AppHandle) -> Result<Vec<VocabBookEntry>, String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let rows = sqlx::query(
        "SELECT lemma, word, gloss, level, context_sentence, book_id, status, review_count, created_at, updated_at
         FROM vocab_book ORDER BY created_at DESC",
    )
    .fetch_all(&db_pool)
    .await
    .map_err(|e| format!("获取生词本失败: {}", e))?;

    Ok(rows
        .iter()
        .map(|row| VocabBookEntry {
            lemma: row.get("lemma"),
            word: row.get("word"),
            gloss: row.get("gloss"),
            level: row.get("level"),
            context_sentence: row.get("context_sentence"),
            book_id: row.get("book_id"),
            status: row.get("status"),
            review_count: row.get("review_count"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        })
        .collect())
}

#[tauri::command]
pub async fn vocab_book_remove(app_handle: AppHandle, lemma: String) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    sqlx::query("DELETE FROM vocab_book WHERE lemma = ?")
        .bind(&lemma)
        .execute(&db_pool)
        .await
        .map_err(|e| format!("移除生词失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn vocab_book_set_status(
    app_handle: AppHandle,
    lemma: String,
    status: String,
) -> Result<(), String> {
    if status != "learning" && status != "mastered" {
        return Err(format!("无效状态: {}", status));
    }
    let db_pool = get_db_pool(&app_handle).await?;
    let now = chrono::Utc::now().timestamp_millis();
    sqlx::query("UPDATE vocab_book SET status = ?, updated_at = ? WHERE lemma = ?")
        .bind(&status)
        .bind(now)
        .bind(&lemma)
        .execute(&db_pool)
        .await
        .map_err(|e| format!("更新生词状态失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn vocab_book_review(app_handle: AppHandle, lemma: String) -> Result<(), String> {
    let db_pool = get_db_pool(&app_handle).await?;
    let now = chrono::Utc::now().timestamp_millis();
    sqlx::query("UPDATE vocab_book SET review_count = review_count + 1, updated_at = ? WHERE lemma = ?")
        .bind(now)
        .bind(&lemma)
        .execute(&db_pool)
        .await
        .map_err(|e| format!("记录复习失败: {}", e))?;
    Ok(())
}

async fn get_db_pool(app_handle: &AppHandle) -> Result<SqlitePool, String> {
    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("获取应用目录失败: {}", e))?;

    let db_path = app_data_dir.join("database").join("app.db");
    let db_url = format!("sqlite:{}", db_path.display());

    SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("连接数据库失败: {}", e))
}
