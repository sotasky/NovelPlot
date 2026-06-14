use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

use crate::{
    export,
    jobs::{insert_event, run_job},
    llm::LlmProvider,
    models::{
        ArtifactView, BatchSummaryView, CreateJobRequest, CreateParameterRequest,
        CreatePromptRequest, JobEventView, JobProgress, JobView, PageQuery, ParameterVersionView,
        PromptVersionView, TextDetail, TextListItem,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub llm: Arc<dyn LlmProvider>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self {
            ApiError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ApiError::Sqlx(sqlx::Error::RowNotFound) => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(json!({ "error": self.to_string() }))).into_response()
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/texts", get(list_texts).post(upload_text))
        .route("/api/texts/:id", get(get_text))
        .route("/api/prompts", get(list_prompts).post(create_prompt))
        .route("/api/prompts/:id", get(get_prompt))
        .route(
            "/api/parameters",
            get(list_parameters).post(create_parameter),
        )
        .route("/api/parameters/:id", get(get_parameter))
        .route("/api/jobs", get(list_jobs).post(create_job))
        .route("/api/jobs/:id", get(get_job))
        .route("/api/jobs/:id/start", post(start_job))
        .route("/api/jobs/:id/resume", post(start_job))
        .route("/api/jobs/:id/pause", post(pause_job))
        .route("/api/jobs/:id/cancel", post(cancel_job))
        .route("/api/jobs/:id/progress", get(get_progress))
        .route(
            "/api/jobs/:id/batch-summaries",
            get(list_job_batch_summaries),
        )
        .route("/api/batch-summaries/:id", get(get_batch_summary))
        .route("/api/artifacts/:id", get(get_artifact))
        .route("/api/jobs/:id/export/json", get(export_json))
        .route("/api/jobs/:id/export/markdown", get(export_markdown))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "novelplot-backend" }))
}

async fn upload_text(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<Value>, ApiError> {
    let mut filename = "upload.txt".to_string();
    let mut title: Option<String> = None;
    let mut author: Option<String> = None;
    let mut tags: Value = json!([]);
    let mut notes = String::new();
    let mut bytes: Option<Vec<u8>> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|err| ApiError::BadRequest(format!("invalid multipart upload: {err}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                if let Some(original) = field.file_name() {
                    filename = original.to_string();
                }
                bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|err| {
                            ApiError::BadRequest(format!("failed reading uploaded file: {err}"))
                        })?
                        .to_vec(),
                );
            }
            "title" => title = Some(field.text().await.unwrap_or_default()),
            "author" => {
                author = Some(field.text().await.unwrap_or_default()).filter(|s| !s.is_empty())
            }
            "tags" => {
                let text = field.text().await.unwrap_or_default();
                tags = serde_json::from_str(&text).unwrap_or_else(|_| json!([]));
            }
            "notes" => notes = field.text().await.unwrap_or_default(),
            _ => {}
        }
    }

    let bytes = bytes.ok_or_else(|| ApiError::BadRequest("missing file field".to_string()))?;
    let content = String::from_utf8(bytes.clone()).map_err(|_| {
        ApiError::BadRequest("only UTF-8 .txt files are supported in phase 1".into())
    })?;
    let content_hash = sha256_hex(&bytes);
    let title = title
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| filename.trim_end_matches(".txt").to_string());
    let char_count = content.chars().count() as i64;
    let size_bytes = bytes.len() as i64;

    let existing = sqlx::query("SELECT id FROM texts WHERE content_hash = ?")
        .bind(&content_hash)
        .fetch_optional(&state.pool)
        .await?;
    if let Some(row) = existing {
        return Ok(Json(json!({
            "id": row.get::<i64, _>("id"),
            "deduplicated": true
        })));
    }

    let id = sqlx::query(
        r#"
        INSERT INTO texts
            (title, author, tags, notes, original_filename, size_bytes, format, encoding,
             char_count, content_hash, created_at, content)
        VALUES (?, ?, ?, ?, ?, ?, 'txt', 'utf-8', ?, ?, datetime('now'), ?)
        "#,
    )
    .bind(title)
    .bind(author)
    .bind(tags.to_string())
    .bind(notes)
    .bind(filename)
    .bind(size_bytes)
    .bind(char_count)
    .bind(content_hash)
    .bind(content)
    .execute(&state.pool)
    .await?
    .last_insert_rowid();

    Ok(Json(json!({ "id": id, "deduplicated": false })))
}

async fn list_texts(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Vec<TextListItem>>, ApiError> {
    let (limit, offset) = query.limit_offset();
    let q = format!("%{}%", query.q.unwrap_or_default());
    let rows = sqlx::query(
        r#"
        SELECT id, title, author, tags, original_filename, size_bytes, format, encoding,
               char_count, content_hash, archived, created_at
        FROM texts
        WHERE title LIKE ? OR original_filename LIKE ?
        ORDER BY id DESC
        LIMIT ? OFFSET ?
        "#,
    )
    .bind(&q)
    .bind(&q)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    rows.into_iter()
        .map(text_from_row)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn get_text(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<TextDetail>, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT id, title, author, tags, notes, original_filename, size_bytes, format, encoding,
               char_count, content_hash, archived, created_at
        FROM texts
        WHERE id = ?
        "#,
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    let chunk_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM text_chunks WHERE text_id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let item = text_from_row(row)?;
    let notes: String = sqlx::query_scalar("SELECT notes FROM texts WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(TextDetail {
        item,
        notes,
        chunk_count,
    }))
}

async fn create_prompt(
    State(state): State<AppState>,
    Json(input): Json<CreatePromptRequest>,
) -> Result<Json<Value>, ApiError> {
    if input.name.trim().is_empty() || input.content.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "prompt name and content are required".into(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    let template_id = sqlx::query(
        "INSERT INTO prompt_templates (name, purpose, created_at) VALUES (?, ?, datetime('now'))",
    )
    .bind(&input.name)
    .bind(&input.purpose)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    let version_id = sqlx::query(
        r#"
        INSERT INTO prompt_versions
            (template_id, version, name, purpose, content, author_note, created_at, updated_at)
        VALUES (?, 1, ?, ?, ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(template_id)
    .bind(input.name)
    .bind(input.purpose)
    .bind(input.content)
    .bind(input.author_note.unwrap_or_default())
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    Ok(Json(
        json!({ "id": version_id, "template_id": template_id, "version": 1 }),
    ))
}

async fn list_prompts(
    State(state): State<AppState>,
) -> Result<Json<Vec<PromptVersionView>>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT pv.*, (SELECT COUNT(*) FROM artifacts a WHERE a.prompt_version_id = pv.id) AS artifact_count
        FROM prompt_versions pv
        ORDER BY pv.id DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    rows.into_iter()
        .map(prompt_from_row)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn get_prompt(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<PromptVersionView>, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT pv.*, (SELECT COUNT(*) FROM artifacts a WHERE a.prompt_version_id = pv.id) AS artifact_count
        FROM prompt_versions pv
        WHERE pv.id = ?
        "#,
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(prompt_from_row(row)?))
}

async fn create_parameter(
    State(state): State<AppState>,
    Json(input): Json<CreateParameterRequest>,
) -> Result<Json<Value>, ApiError> {
    if input.name.trim().is_empty() {
        return Err(ApiError::BadRequest("parameter name is required".into()));
    }
    let config = input.config.unwrap_or_default();
    let config_json = serde_json::to_string_pretty(&config)?;
    let mut tx = state.pool.begin().await?;
    let set_id =
        sqlx::query("INSERT INTO parameter_sets (name, created_at) VALUES (?, datetime('now'))")
            .bind(&input.name)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
    let version_id = sqlx::query(
        r#"
        INSERT INTO parameter_versions
            (set_id, version, name, config_json, notes, created_at, updated_at)
        VALUES (?, 1, ?, ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(set_id)
    .bind(input.name)
    .bind(config_json)
    .bind(input.notes.unwrap_or_default())
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    Ok(Json(
        json!({ "id": version_id, "set_id": set_id, "version": 1 }),
    ))
}

async fn list_parameters(
    State(state): State<AppState>,
) -> Result<Json<Vec<ParameterVersionView>>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT pv.*, (SELECT COUNT(*) FROM artifacts a WHERE a.parameter_version_id = pv.id) AS artifact_count
        FROM parameter_versions pv
        ORDER BY pv.id DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    rows.into_iter()
        .map(parameter_from_row)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn get_parameter(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ParameterVersionView>, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT pv.*, (SELECT COUNT(*) FROM artifacts a WHERE a.parameter_version_id = pv.id) AS artifact_count
        FROM parameter_versions pv
        WHERE pv.id = ?
        "#,
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(parameter_from_row(row)?))
}

async fn create_job(
    State(state): State<AppState>,
    Json(input): Json<CreateJobRequest>,
) -> Result<Json<Value>, ApiError> {
    let id = sqlx::query(
        r#"
        INSERT INTO jobs
            (text_id, prompt_version_id, parameter_version_id, model_route_id, status,
             created_at, updated_at)
        VALUES (?, ?, ?, ?, 'pending', datetime('now'), datetime('now'))
        "#,
    )
    .bind(input.text_id)
    .bind(input.prompt_version_id)
    .bind(input.parameter_version_id)
    .bind(input.model_route_id.unwrap_or(1))
    .execute(&state.pool)
    .await?
    .last_insert_rowid();
    insert_event(&state.pool, id, "info", "任务已创建").await?;
    Ok(Json(json!({ "id": id })))
}

async fn list_jobs(State(state): State<AppState>) -> Result<Json<Vec<JobView>>, ApiError> {
    let rows = sqlx::query(job_select_sql("ORDER BY j.id DESC").as_str())
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows.into_iter().map(job_from_row).collect()))
}

async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<JobView>, ApiError> {
    let sql = job_select_sql("WHERE j.id = ?");
    let row = sqlx::query(sql.as_str())
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(job_from_row(row)))
}

async fn start_job(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let status: String = sqlx::query_scalar("SELECT status FROM jobs WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    if status == "running" {
        return Ok(Json(json!({ "id": id, "status": "running" })));
    }
    let run_state = state.clone();
    tokio::spawn(async move {
        run_job(run_state, id).await;
    });
    Ok(Json(json!({ "id": id, "status": "running" })))
}

async fn pause_job(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    sqlx::query("UPDATE jobs SET status = 'paused', updated_at = datetime('now') WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    insert_event(&state.pool, id, "warn", "用户暂停任务").await?;
    Ok(Json(json!({ "id": id, "status": "paused" })))
}

async fn cancel_job(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    sqlx::query("UPDATE jobs SET status = 'canceled', updated_at = datetime('now') WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    insert_event(&state.pool, id, "warn", "用户取消任务").await?;
    Ok(Json(json!({ "id": id, "status": "canceled" })))
}

async fn get_progress(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<JobProgress>, ApiError> {
    let job = get_job(State(state.clone()), Path(id)).await?.0;
    let latest_events = load_events(&state.pool, id).await?;
    let percent_batches = if job.total_batches == 0 {
        0.0
    } else {
        job.completed_batches as f64 / job.total_batches as f64
    };
    Ok(Json(JobProgress {
        job,
        percent_batches,
        latest_events,
    }))
}

async fn list_job_batch_summaries(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Vec<BatchSummaryView>>, ApiError> {
    let (limit, offset) = query.limit_offset();
    let rows = sqlx::query(
        r#"
        SELECT * FROM batch_summaries
        WHERE job_id = ?
        ORDER BY batch_index
        LIMIT ? OFFSET ?
        "#,
    )
    .bind(id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;
    rows.into_iter()
        .map(batch_from_row)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn get_batch_summary(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<BatchSummaryView>, ApiError> {
    let row = sqlx::query("SELECT * FROM batch_summaries WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(batch_from_row(row)?))
}

async fn get_artifact(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ArtifactView>, ApiError> {
    let row = sqlx::query("SELECT * FROM artifacts WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let input_range: Value = serde_json::from_str(&row.get::<String, _>("input_range"))?;
    Ok(Json(ArtifactView {
        id: row.get("id"),
        artifact_type: row.get("artifact_type"),
        source_table: row.get("source_table"),
        source_id: row.get("source_id"),
        job_id: row.get("job_id"),
        text_id: row.get("text_id"),
        input_range,
        prompt_version_id: row.get("prompt_version_id"),
        parameter_version_id: row.get("parameter_version_id"),
        schema_version: row.get("schema_version"),
        model_route_id: row.get("model_route_id"),
        json_parse_status: row.get("json_parse_status"),
        validation_status: row.get("validation_status"),
        content_hash: row.get("content_hash"),
        created_at: row.get("created_at"),
    }))
}

async fn export_json(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(export::export_job_json(&state.pool, id).await?))
}

async fn export_markdown(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let markdown = export::export_job_markdown(&state.pool, id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"novelplot-report.md\"",
            ),
        ],
        markdown,
    )
        .into_response())
}

fn text_from_row(row: sqlx::sqlite::SqliteRow) -> Result<TextListItem, ApiError> {
    Ok(TextListItem {
        id: row.get("id"),
        title: row.get("title"),
        author: row.get("author"),
        tags: serde_json::from_str(&row.get::<String, _>("tags"))?,
        original_filename: row.get("original_filename"),
        size_bytes: row.get("size_bytes"),
        format: row.get("format"),
        encoding: row.get("encoding"),
        char_count: row.get("char_count"),
        content_hash: row.get("content_hash"),
        archived: row.get::<i64, _>("archived") != 0,
        created_at: row.get("created_at"),
    })
}

fn prompt_from_row(row: sqlx::sqlite::SqliteRow) -> Result<PromptVersionView, ApiError> {
    Ok(PromptVersionView {
        id: row.get("id"),
        template_id: row.get("template_id"),
        version: row.get("version"),
        name: row.get("name"),
        purpose: row.get("purpose"),
        content: row.get("content"),
        author_note: row.get("author_note"),
        disabled: row.get::<i64, _>("disabled") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        artifact_count: row.get("artifact_count"),
    })
}

fn parameter_from_row(row: sqlx::sqlite::SqliteRow) -> Result<ParameterVersionView, ApiError> {
    Ok(ParameterVersionView {
        id: row.get("id"),
        set_id: row.get("set_id"),
        version: row.get("version"),
        name: row.get("name"),
        config: serde_json::from_str(&row.get::<String, _>("config_json"))?,
        notes: row.get("notes"),
        disabled: row.get::<i64, _>("disabled") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        artifact_count: row.get("artifact_count"),
    })
}

fn batch_from_row(row: sqlx::sqlite::SqliteRow) -> Result<BatchSummaryView, ApiError> {
    Ok(BatchSummaryView {
        id: row.get("id"),
        job_id: row.get("job_id"),
        text_id: row.get("text_id"),
        batch_index: row.get("batch_index"),
        chunk_start: row.get("chunk_start"),
        chunk_end: row.get("chunk_end"),
        prompt_version_id: row.get("prompt_version_id"),
        parameter_version_id: row.get("parameter_version_id"),
        schema_version: row.get("schema_version"),
        model_route_id: row.get("model_route_id"),
        request_started_at: row.get("request_started_at"),
        request_ended_at: row.get("request_ended_at"),
        duration_ms: row.get("duration_ms"),
        prompt_tokens: row.get("prompt_tokens"),
        completion_tokens: row.get("completion_tokens"),
        total_tokens: row.get("total_tokens"),
        json_parse_status: row.get("json_parse_status"),
        validation_status: row.get("validation_status"),
        cached: row.get::<i64, _>("cached") != 0,
        content_hash: row.get("content_hash"),
        content: serde_json::from_str(&row.get::<String, _>("content_json"))?,
        error: row.get("error"),
    })
}

fn job_select_sql(suffix: &str) -> String {
    format!(
        r#"
        SELECT j.*, t.title AS text_title
        FROM jobs j
        JOIN texts t ON t.id = j.text_id
        {suffix}
        "#
    )
}

fn job_from_row(row: sqlx::sqlite::SqliteRow) -> JobView {
    JobView {
        id: row.get("id"),
        text_id: row.get("text_id"),
        text_title: row.get("text_title"),
        prompt_version_id: row.get("prompt_version_id"),
        parameter_version_id: row.get("parameter_version_id"),
        model_route_id: row.get("model_route_id"),
        status: row.get("status"),
        total_chunks: row.get("total_chunks"),
        processed_chunks: row.get("processed_chunks"),
        total_batches: row.get("total_batches"),
        completed_batches: row.get("completed_batches"),
        total_state_updates: row.get("total_state_updates"),
        completed_state_updates: row.get("completed_state_updates"),
        current_error: row.get("current_error"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

async fn load_events(pool: &SqlitePool, job_id: i64) -> Result<Vec<JobEventView>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, level, message, created_at
        FROM job_events
        WHERE job_id = ?
        ORDER BY id DESC
        LIMIT 20
        "#,
    )
    .bind(job_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| JobEventView {
            id: row.get("id"),
            level: row.get("level"),
            message: row.get("message"),
            created_at: row.get("created_at"),
        })
        .collect())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
