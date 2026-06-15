use std::time::Instant;

use anyhow::Context;
use chrono::Utc;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

use crate::{
    chunking::{split_text, NewChunk},
    llm::{validate_batch_summary, LlmBatchRequest},
    models::ParameterConfig,
    routes::AppState,
};

pub async fn run_job(state: AppState, job_id: i64) {
    if let Err(err) = run_job_inner(state.clone(), job_id).await {
        let message = err.to_string();
        tracing::error!(job_id, error = %message, "job failed");
        let _ = sqlx::query(
            "UPDATE jobs SET status = 'failed', current_error = ?, updated_at = datetime('now') WHERE id = ?",
        )
        .bind(&message)
        .bind(job_id)
        .execute(&state.pool)
        .await;
        let _ = insert_event(&state.pool, job_id, "error", &message).await;
    }
}

async fn run_job_inner(state: AppState, job_id: i64) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE jobs SET status = 'running', current_error = NULL, updated_at = datetime('now') WHERE id = ?",
    )
    .bind(job_id)
    .execute(&state.pool)
    .await?;
    insert_event(&state.pool, job_id, "info", "任务开始或恢复").await?;

    let job = sqlx::query(
        r#"
        SELECT j.text_id, j.prompt_version_id, j.parameter_version_id, j.model_route_id,
               t.content, p.content AS prompt_content, p.system_prompt, p.user_prompt, pv.config_json
        FROM jobs j
        JOIN texts t ON t.id = j.text_id
        JOIN prompt_versions p ON p.id = j.prompt_version_id
        JOIN parameter_versions pv ON pv.id = j.parameter_version_id
        WHERE j.id = ?
        "#,
    )
    .bind(job_id)
    .fetch_one(&state.pool)
    .await
    .context("job not found")?;

    let text_id: i64 = job.get("text_id");
    let prompt_version_id: i64 = job.get("prompt_version_id");
    let parameter_version_id: i64 = job.get("parameter_version_id");
    let model_route_id: i64 = job.get("model_route_id");
    let content: String = job.get("content");
    let prompt_content: String = job.get("prompt_content");
    let system_prompt: String = non_empty_or_default(
        job.get("system_prompt"),
        default_batch_summary_system_prompt(),
    );
    let user_prompt: String =
        non_empty_or_default(job.get("user_prompt"), default_batch_summary_user_prompt());
    let config: ParameterConfig = serde_json::from_str(&job.get::<String, _>("config_json"))
        .context("parameter config is invalid JSON")?;

    ensure_chunks(&state.pool, text_id, &content, &config).await?;
    let chunks = load_chunks(&state.pool, text_id).await?;
    let batches = make_batches(&chunks, config.batch_size.max(1));
    let total_batches = batches.len() as i64;
    let total_chunks = chunks.len() as i64;
    let completed_batches = count_completed_batches(&state.pool, job_id).await?;
    let processed_chunks = completed_processed_chunks(&state.pool, job_id).await?;

    sqlx::query(
        r#"
        UPDATE jobs
        SET total_chunks = ?, processed_chunks = ?, total_batches = ?, completed_batches = ?,
            total_state_updates = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(total_chunks)
    .bind(processed_chunks)
    .bind(total_batches)
    .bind(completed_batches)
    .bind(if config.enable_story_state {
        ((total_batches as f64) / (config.state_delta_batch_size.max(1) as f64)).ceil() as i64
    } else {
        0
    })
    .bind(job_id)
    .execute(&state.pool)
    .await?;

    // Collect pending batches (skip already-completed ones, check for cancellation)
    let mut pending_batches: Vec<(i64, Vec<NewChunk>)> = Vec::new();
    for (batch_index, batch_chunks) in batches.into_iter().enumerate() {
        if !is_job_running(&state.pool, job_id).await? {
            insert_event(
                &state.pool,
                job_id,
                "warn",
                "任务已暂停或取消，停止后台处理",
            )
            .await?;
            return Ok(());
        }
        let batch_index = batch_index as i64;
        if batch_exists(&state.pool, job_id, batch_index).await? {
            continue;
        }
        pending_batches.push((batch_index, batch_chunks));
    }

    // Spawn all pending batches concurrently, limited by global semaphore
    if !pending_batches.is_empty() {
        let semaphore = state.batch_semaphore.clone();
        let mut handles = Vec::with_capacity(pending_batches.len());

        for (batch_index, batch_chunks) in pending_batches {
            let permit = semaphore.clone().acquire_owned().await
                .context("semaphore closed")?;
            let batch_state = state.clone();
            let prompt_clone = prompt_content.clone();
            let sys_clone = system_prompt.clone();
            let usr_clone = user_prompt.clone();

            let handle = tokio::spawn(async move {
                let _permit = permit; // held until task completes
                let result = process_batch(
                    batch_state,
                    job_id,
                    text_id,
                    prompt_version_id,
                    parameter_version_id,
                    model_route_id,
                    batch_index,
                    config.schema_version,
                    prompt_clone,
                    sys_clone,
                    usr_clone,
                    batch_chunks,
                ).await;
                if let Err(err) = &result {
                    tracing::error!(job_id, batch_index, error = %err, "batch failed");
                }
                result
            });
            handles.push(handle);
        }

        // Wait for all batches; if any fail, propagate the first error
        let mut first_error: Option<anyhow::Error> = None;
        for handle in handles {
            match handle.await {
                Ok(Ok(())) => {
                    update_progress(&state.pool, job_id).await?;
                }
                Ok(Err(err)) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
                Err(e) => {
                    if first_error.is_none() {
                        first_error = Some(anyhow::anyhow!("batch task panicked: {e}"));
                    }
                }
            }
        }
        if let Some(err) = first_error {
            return Err(err);
        }
    }

    sqlx::query(
        "UPDATE jobs SET status = 'completed', current_error = NULL, updated_at = datetime('now') WHERE id = ?",
    )
    .bind(job_id)
    .execute(&state.pool)
    .await?;
    insert_event(&state.pool, job_id, "info", "任务完成").await?;
    Ok(())
}

async fn ensure_chunks(
    pool: &SqlitePool,
    text_id: i64,
    content: &str,
    config: &ParameterConfig,
) -> anyhow::Result<()> {
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM text_chunks WHERE text_id = ?")
        .bind(text_id)
        .fetch_one(pool)
        .await?;
    if existing > 0 {
        return Ok(());
    }

    let chunks = split_text(
        content,
        config.chunk_target_chars,
        config.chunk_overlap_chars,
        Some(&config.chapter_rules),
    );
    let mut tx = pool.begin().await?;
    for chunk in chunks {
        sqlx::query(
            r#"
            INSERT INTO text_chunks
                (text_id, chunk_index, start_char, end_char, chapter_hint, estimated_tokens, content)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(text_id)
        .bind(chunk.chunk_index)
        .bind(chunk.start_char)
        .bind(chunk.end_char)
        .bind(chunk.chapter_hint)
        .bind(chunk.estimated_tokens)
        .bind(chunk.content)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn load_chunks(pool: &SqlitePool, text_id: i64) -> anyhow::Result<Vec<NewChunk>> {
    let rows = sqlx::query(
        r#"
        SELECT chunk_index, start_char, end_char, chapter_hint, estimated_tokens, content
        FROM text_chunks
        WHERE text_id = ?
        ORDER BY chunk_index
        "#,
    )
    .bind(text_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| NewChunk {
            chunk_index: row.get("chunk_index"),
            start_char: row.get("start_char"),
            end_char: row.get("end_char"),
            chapter_hint: row.get("chapter_hint"),
            estimated_tokens: row.get("estimated_tokens"),
            content: row.get("content"),
        })
        .collect())
}

fn make_batches(chunks: &[NewChunk], batch_size: usize) -> Vec<Vec<NewChunk>> {
    chunks
        .chunks(batch_size)
        .map(|chunk_group| chunk_group.to_vec())
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn process_batch(
    state: AppState,
    job_id: i64,
    text_id: i64,
    prompt_version_id: i64,
    parameter_version_id: i64,
    model_route_id: i64,
    batch_index: i64,
    schema_version: i64,
    prompt: String,
    system_prompt: String,
    user_prompt: String,
    chunks: Vec<NewChunk>,
) -> anyhow::Result<()> {
    let first_chunk = chunks.first().context("empty batch")?.chunk_index;
    let last_chunk = chunks.last().context("empty batch")?.chunk_index;
    let input_range = json!({ "chunk_start": first_chunk, "chunk_end": last_chunk });
    let started_at = Utc::now();
    let request_id = sqlx::query(
        r#"
        INSERT INTO llm_requests
            (job_id, artifact_type, prompt_version_id, parameter_version_id, model_route_id,
             input_range, started_at, status)
        VALUES (?, 'batch_summary', ?, ?, ?, ?, ?, 'running')
        "#,
    )
    .bind(job_id)
    .bind(prompt_version_id)
    .bind(parameter_version_id)
    .bind(model_route_id)
    .bind(input_range.to_string())
    .bind(started_at.to_rfc3339())
    .execute(&state.pool)
    .await?
    .last_insert_rowid();

    let timer = Instant::now();
    let response = state
        .llm
        .summarize_batch(LlmBatchRequest {
            job_id,
            model_route_id,
            batch_index,
            schema_version,
            system_prompt: system_prompt,
            user_prompt: if user_prompt.trim().is_empty() {
                prompt
            } else {
                user_prompt
            },
            chunks,
        })
        .await;
    let ended_at = Utc::now();
    let duration_ms = timer.elapsed().as_millis() as i64;

    match response {
        Ok(response) => {
            let validation_status = match validate_batch_summary(&response.content) {
                Ok(()) => "valid".to_string(),
                Err(err) => format!("invalid: {err}"),
            };
            let content_json = serde_json::to_string_pretty(&response.content)?;
            let content_hash = content_hash(&content_json);
            let total_tokens = response.prompt_tokens + response.completion_tokens;
            let mut tx = state.pool.begin().await?;
            let summary_id: i64 = sqlx::query_scalar(
                r#"
                INSERT INTO batch_summaries
                    (job_id, text_id, batch_index, chunk_start, chunk_end, prompt_version_id,
                     parameter_version_id, schema_version, model_route_id, request_started_at,
                     request_ended_at, duration_ms, prompt_tokens, completion_tokens, total_tokens,
                     json_parse_status, validation_status, cached, content_hash, content_json, error)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'parsed', ?, 0, ?, ?, NULL)
                ON CONFLICT(job_id, batch_index) DO UPDATE SET
                    text_id = excluded.text_id,
                    chunk_start = excluded.chunk_start,
                    chunk_end = excluded.chunk_end,
                    prompt_version_id = excluded.prompt_version_id,
                    parameter_version_id = excluded.parameter_version_id,
                    schema_version = excluded.schema_version,
                    model_route_id = excluded.model_route_id,
                    request_started_at = excluded.request_started_at,
                    request_ended_at = excluded.request_ended_at,
                    duration_ms = excluded.duration_ms,
                    prompt_tokens = excluded.prompt_tokens,
                    completion_tokens = excluded.completion_tokens,
                    total_tokens = excluded.total_tokens,
                    json_parse_status = excluded.json_parse_status,
                    validation_status = excluded.validation_status,
                    cached = excluded.cached,
                    content_hash = excluded.content_hash,
                    content_json = excluded.content_json,
                    error = NULL
                RETURNING id
                "#,
            )
            .bind(job_id)
            .bind(text_id)
            .bind(batch_index)
            .bind(first_chunk)
            .bind(last_chunk)
            .bind(prompt_version_id)
            .bind(parameter_version_id)
            .bind(schema_version)
            .bind(model_route_id)
            .bind(started_at.to_rfc3339())
            .bind(ended_at.to_rfc3339())
            .bind(duration_ms)
            .bind(response.prompt_tokens)
            .bind(response.completion_tokens)
            .bind(total_tokens)
            .bind(&validation_status)
            .bind(&content_hash)
            .bind(&content_json)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query(
                "DELETE FROM artifacts WHERE source_table = 'batch_summaries' AND source_id = ?",
            )
            .bind(summary_id)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO artifacts
                    (artifact_type, source_table, source_id, job_id, text_id, input_range,
                     prompt_version_id, parameter_version_id, schema_version, model_route_id,
                     json_parse_status, validation_status, content_hash, created_at)
                VALUES ('batch_summary', 'batch_summaries', ?, ?, ?, ?, ?, ?, ?, ?, 'parsed', ?, ?, ?)
                "#,
            )
            .bind(summary_id)
            .bind(job_id)
            .bind(text_id)
            .bind(input_range.to_string())
            .bind(prompt_version_id)
            .bind(parameter_version_id)
            .bind(schema_version)
            .bind(model_route_id)
            .bind(&validation_status)
            .bind(&content_hash)
            .bind(ended_at.to_rfc3339())
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                UPDATE llm_requests
                SET ended_at = ?, status = 'completed', raw_response_excerpt = ?
                WHERE id = ?
                "#,
            )
            .bind(ended_at.to_rfc3339())
            .bind(response.raw_response.chars().take(500).collect::<String>())
            .bind(request_id)
            .execute(&mut *tx)
            .await?;

            tx.commit().await?;
            insert_event(
                &state.pool,
                job_id,
                "info",
                &format!("batch {batch_index} 已生成摘要"),
            )
            .await?;
            Ok(())
        }
        Err(err) => {
            let message = err.to_string();
            sqlx::query(
                r#"
                UPDATE llm_requests
                SET ended_at = ?, status = 'failed', error = ?
                WHERE id = ?
                "#,
            )
            .bind(ended_at.to_rfc3339())
            .bind(&message)
            .bind(request_id)
            .execute(&state.pool)
            .await?;
            Err(err)
        }
    }
}

async fn update_progress(pool: &SqlitePool, job_id: i64) -> anyhow::Result<()> {
    let completed_batches = count_completed_batches(pool, job_id).await?;
    let processed_chunks = completed_processed_chunks(pool, job_id).await?;
    sqlx::query(
        r#"
        UPDATE jobs
        SET completed_batches = ?, processed_chunks = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(completed_batches)
    .bind(processed_chunks)
    .bind(job_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn batch_exists(pool: &SqlitePool, job_id: i64, batch_index: i64) -> anyhow::Result<bool> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM batch_summaries WHERE job_id = ? AND batch_index = ?",
    )
    .bind(job_id)
    .bind(batch_index)
    .fetch_one(pool)
    .await?;
    Ok(count > 0)
}

async fn count_completed_batches(pool: &SqlitePool, job_id: i64) -> anyhow::Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM batch_summaries WHERE job_id = ?")
            .bind(job_id)
            .fetch_one(pool)
            .await?,
    )
}

async fn completed_processed_chunks(pool: &SqlitePool, job_id: i64) -> anyhow::Result<i64> {
    let value: Option<i64> = sqlx::query_scalar(
        "SELECT SUM(chunk_end - chunk_start + 1) FROM batch_summaries WHERE job_id = ?",
    )
    .bind(job_id)
    .fetch_one(pool)
    .await?;
    Ok(value.unwrap_or(0))
}

async fn is_job_running(pool: &SqlitePool, job_id: i64) -> anyhow::Result<bool> {
    let status: String = sqlx::query_scalar("SELECT status FROM jobs WHERE id = ?")
        .bind(job_id)
        .fetch_one(pool)
        .await?;
    Ok(status == "running")
}

pub async fn insert_event(
    pool: &SqlitePool,
    job_id: i64,
    level: &str,
    message: &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO job_events (job_id, level, message, created_at) VALUES (?, ?, ?, datetime('now'))",
    )
    .bind(job_id)
    .bind(level)
    .bind(message)
    .execute(pool)
    .await?;
    Ok(())
}

fn content_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

fn non_empty_or_default(value: String, fallback: &str) -> String {
    if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value
    }
}

fn default_batch_summary_system_prompt() -> &'static str {
    "你是中文长篇网文剧情压缩助手。目标是降维压缩，而不是结构化扩写。只保留会影响后续剧情理解的信息。不编造原文没有的信息。输出必须是合法 JSON object。"
}

fn default_batch_summary_user_prompt() -> &'static str {
    "请输出 JSON 对象，至少包含 summary、key_events、character_state_changes、open_threads、resolved_threads、discarded_filler。"
}
