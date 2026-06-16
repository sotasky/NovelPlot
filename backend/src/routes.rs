use tokio::sync::Semaphore;
use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

use crate::{
    chunking::{split_text, NewChunk},
    export,
    jobs::{insert_event, run_job},
    llm::LlmProvider,
    models::{
        ArtifactView, BatchSummaryView, ChapterRuleConfig, ChapterRuleView, CopyDefaultPromptRequest,
        CreateChapterRuleRequest, CreateJobRequest, CreateModelRequest, CreateParameterRequest,
        CreatePromptRequest, CreateProviderRequest, JobEventView, JobProgress, JobView,
        LlmModelView, LlmProviderView, PageQuery, ParameterVersionView, PreviewSplitRequest,
        PromptVersionView, SaveTextSplitConfigRequest, SetDefaultModelRequest, SplitConfig,
        SplitPreviewResponse, TextDetail, TextListItem, UpdateChapterRuleRequest,
        UpdateModelRequest, UpdateParameterRequest, UpdateProviderRequest,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub llm: Arc<dyn LlmProvider>,
    pub batch_semaphore: Arc<Semaphore>,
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
        .route("/api/texts/:id/chunks", get(get_text_chunks))
        .route("/api/texts/:id/chunks/preview", post(preview_text_chunks))
        .route(
            "/api/texts/:id/split-config",
            get(get_text_split_config).put(save_text_split_config),
        )
        .route("/api/chapter-rules", get(list_chapter_rules).post(create_chapter_rule))
        .route(
            "/api/chapter-rules/:id",
            put(update_chapter_rule).delete(delete_chapter_rule),
        )
        .route("/api/prompts", get(list_prompts).post(create_prompt))
        .route("/api/prompt-defaults", get(list_prompt_defaults))
        .route("/api/prompts/:id", get(get_prompt))
        .route("/api/prompts/from-default", post(copy_default_prompt))
        .route(
            "/api/llm-providers",
            get(list_llm_providers).post(create_llm_provider),
        )
        .route(
            "/api/llm-providers/:id",
            put(update_llm_provider).delete(delete_llm_provider),
        )
        .route("/api/llm-providers/:id/models", post(create_llm_model))
        .route(
            "/api/llm-models/:id",
            put(update_llm_model).delete(delete_llm_model),
        )
        .route("/api/llm-models/:id/default", post(set_default_llm_model))
        .route(
            "/api/parameters",
            get(list_parameters).post(create_parameter),
        )
        .route("/api/parameters/:id", get(get_parameter).put(update_parameter))
        .route("/api/parameters/:id/default", post(set_default_parameter))
        .route("/api/jobs", get(list_jobs).post(create_job))
        .route("/api/jobs/:id", get(get_job).delete(delete_job))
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
    let item = text_from_row(row)?;
    let notes: String = sqlx::query_scalar("SELECT notes FROM texts WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(TextDetail { item, notes }))
}

#[derive(serde::Deserialize)]
struct ChunkQuery {
    page: Option<u32>,
    page_size: Option<u32>,
}

async fn get_text_chunks(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<ChunkQuery>,
) -> Result<Json<SplitPreviewResponse>, ApiError> {
    let config = load_text_split_config(&state.pool, id).await?;
    preview_chunks_for_text(&state.pool, id, config, query).await.map(Json)
}

async fn preview_text_chunks(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<ChunkQuery>,
    Json(input): Json<PreviewSplitRequest>,
) -> Result<Json<SplitPreviewResponse>, ApiError> {
    let config = input
        .config
        .unwrap_or(load_text_split_config(&state.pool, id).await?);
    preview_chunks_for_text(&state.pool, id, config, query).await.map(Json)
}

async fn get_text_split_config(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<SplitConfig>, ApiError> {
    Ok(Json(load_text_split_config(&state.pool, id).await?))
}

async fn save_text_split_config(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<SaveTextSplitConfigRequest>,
) -> Result<Json<SplitConfig>, ApiError> {
    ensure_text_exists(&state.pool, id).await?;
    let config_json = serde_json::to_string_pretty(&input.config)?;
    sqlx::query(
        r#"
        INSERT INTO text_split_settings (text_id, config_json, updated_at)
        VALUES (?, ?, datetime('now'))
        ON CONFLICT(text_id) DO UPDATE SET
            config_json = excluded.config_json,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(id)
    .bind(config_json)
    .execute(&state.pool)
    .await?;
    Ok(Json(input.config))
}

async fn list_chapter_rules(State(state): State<AppState>) -> Result<Json<Vec<ChapterRuleView>>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT id, name, pattern, enabled, created_at, updated_at
        FROM chapter_rules
        ORDER BY id
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows.into_iter().map(chapter_rule_from_row).collect()))
}

async fn create_chapter_rule(
    State(state): State<AppState>,
    Json(input): Json<CreateChapterRuleRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_chapter_rule(&input.name, &input.pattern)?;
    let id = sqlx::query(
        r#"
        INSERT INTO chapter_rules (name, pattern, enabled, created_at, updated_at)
        VALUES (?, ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(input.name.trim())
    .bind(input.pattern.trim())
    .bind(bool_to_i64(input.enabled.unwrap_or(true)))
    .execute(&state.pool)
    .await?
    .last_insert_rowid();
    Ok(Json(json!({ "id": id })))
}

async fn update_chapter_rule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateChapterRuleRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_chapter_rule(&input.name, &input.pattern)?;
    sqlx::query(
        r#"
        UPDATE chapter_rules
        SET name = ?, pattern = ?, enabled = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(input.name.trim())
    .bind(input.pattern.trim())
    .bind(bool_to_i64(input.enabled))
    .bind(id)
    .execute(&state.pool)
    .await?;
    Ok(Json(json!({ "id": id })))
}

async fn delete_chapter_rule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    sqlx::query("DELETE FROM chapter_rules WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    Ok(Json(json!({ "id": id, "deleted": true })))
}

async fn preview_chunks_for_text(
    pool: &SqlitePool,
    text_id: i64,
    config: SplitConfig,
    query: ChunkQuery,
) -> Result<SplitPreviewResponse, ApiError> {
    let content: String = sqlx::query_scalar("SELECT content FROM texts WHERE id = ?")
        .bind(text_id)
        .fetch_one(pool)
        .await?;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(50).clamp(1, 100);
    let offset = ((page - 1) * page_size) as usize;
    let chunks = split_text(
        &content,
        config.chunk_size_chars,
        config.chunk_overlap_chars,
        Some(&config.chapter_rules),
    );
    let total = chunks.len() as i64;
    let page_chunks = chunks
        .into_iter()
        .skip(offset)
        .take(page_size as usize)
        .map(split_chunk_from_new_chunk)
        .collect();
    Ok(SplitPreviewResponse {
        chunks: page_chunks,
        total,
        page,
        page_size,
        config,
    })
}

async fn load_text_split_config(pool: &SqlitePool, text_id: i64) -> Result<SplitConfig, ApiError> {
    ensure_text_exists(pool, text_id).await?;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT config_json FROM text_split_settings WHERE text_id = ?")
            .bind(text_id)
            .fetch_optional(pool)
            .await?;
    if let Some(config_json) = stored {
        return Ok(serde_json::from_str(&config_json)?);
    }
    Ok(SplitConfig {
        chapter_rules: ChapterRuleConfig {
            enabled: true,
            patterns: load_enabled_chapter_patterns(pool).await?,
        },
        ..SplitConfig::default()
    })
}

async fn load_enabled_chapter_patterns(pool: &SqlitePool) -> Result<Vec<String>, ApiError> {
    let patterns: Vec<String> = sqlx::query_scalar(
        "SELECT pattern FROM chapter_rules WHERE enabled = 1 ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    if patterns.is_empty() {
        Ok(SplitConfig::default().chapter_rules.patterns)
    } else {
        Ok(patterns)
    }
}

async fn ensure_text_exists(pool: &SqlitePool, text_id: i64) -> Result<(), ApiError> {
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM texts WHERE id = ?")
        .bind(text_id)
        .fetch_one(pool)
        .await?;
    if exists == 0 {
        return Err(ApiError::BadRequest(format!("text {text_id} not found")));
    }
    Ok(())
}

fn split_chunk_from_new_chunk(chunk: NewChunk) -> crate::models::SplitChunkView {
    let char_count = chunk.content.chars().count() as i64;
    crate::models::SplitChunkView {
        id: chunk.chunk_index,
        chunk_index: chunk.chunk_index,
        start_char: chunk.start_char,
        end_char: chunk.end_char,
        char_count,
        token_count: chunk.token_count,
        chapter_hint: chunk.chapter_hint,
        content: chunk.content,
    }
}

async fn list_llm_providers(
    State(state): State<AppState>,
) -> Result<Json<Vec<LlmProviderView>>, ApiError> {
    let provider_rows = sqlx::query(
        r#"
        SELECT id, name, base_url, api_key, enabled, created_at, updated_at
        FROM llm_providers
        ORDER BY id DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut providers = Vec::new();
    for row in provider_rows {
        let provider_id: i64 = row.get("id");
        let model_rows = sqlx::query(
            r#"
            SELECT m.id, m.provider_id, m.model_id, m.max_tokens, m.max_context_size, m.enabled,
                   m.default_batch_summary, m.default_state_delta, m.model_route_id,
                   m.created_at, m.updated_at, r.logical_name AS route_label
            FROM llm_models m
            LEFT JOIN model_routes r ON r.id = m.model_route_id
            WHERE m.provider_id = ?
            ORDER BY m.id
            "#,
        )
        .bind(provider_id)
        .fetch_all(&state.pool)
        .await?;
        providers.push(LlmProviderView {
            id: provider_id,
            name: row.get("name"),
            base_url: row.get("base_url"),
            api_key_set: !row.get::<String, _>("api_key").is_empty(),
            enabled: row.get::<i64, _>("enabled") != 0,
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            models: model_rows.into_iter().map(model_from_row).collect(),
        });
    }
    Ok(Json(providers))
}

async fn create_llm_provider(
    State(state): State<AppState>,
    Json(input): Json<CreateProviderRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_provider_input(&input.name, &input.base_url, Some(&input.api_key))?;
    let mut tx = state.pool.begin().await?;
    let provider_id = sqlx::query(
        r#"
        INSERT INTO llm_providers (name, base_url, api_key, enabled, created_at, updated_at)
        VALUES (?, ?, ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(input.name.trim())
    .bind(input.base_url.trim())
    .bind(&input.api_key)
    .bind(bool_to_i64(input.enabled.unwrap_or(true)))
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();

    for model in input.models.unwrap_or_default() {
        insert_llm_model(
            &mut tx,
            provider_id,
            input.name.trim(),
            input.base_url.trim(),
            &input.api_key,
            model,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({ "id": provider_id })))
}

async fn update_llm_provider(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateProviderRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_provider_input(&input.name, &input.base_url, input.api_key.as_deref())?;
    let current_key: String = sqlx::query_scalar("SELECT api_key FROM llm_providers WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let next_key = input
        .api_key
        .filter(|key| !key.trim().is_empty())
        .unwrap_or(current_key);
    sqlx::query(
        r#"
        UPDATE llm_providers
        SET name = ?, base_url = ?, api_key = ?, enabled = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(input.name.trim())
    .bind(input.base_url.trim())
    .bind(next_key)
    .bind(bool_to_i64(input.enabled))
    .bind(id)
    .execute(&state.pool)
    .await?;
    refresh_provider_model_routes(&state.pool, id).await?;
    Ok(Json(json!({ "id": id })))
}

async fn delete_llm_provider(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let route_ids: Vec<i64> =
        sqlx::query_scalar("SELECT model_route_id FROM llm_models WHERE provider_id = ? AND model_route_id IS NOT NULL")
            .bind(id)
            .fetch_all(&state.pool)
            .await?;
    sqlx::query("DELETE FROM llm_providers WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    for route_id in route_ids {
        delete_or_sanitize_route(&state.pool, route_id).await?;
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
}

async fn create_llm_model(
    State(state): State<AppState>,
    Path(provider_id): Path<i64>,
    Json(input): Json<CreateModelRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_model_input(&input.model_id, input.max_tokens, input.max_context_size)?;
    let provider = sqlx::query("SELECT name, base_url, api_key FROM llm_providers WHERE id = ?")
        .bind(provider_id)
        .fetch_one(&state.pool)
        .await?;
    let mut tx = state.pool.begin().await?;
    let id = insert_llm_model(
        &mut tx,
        provider_id,
        &provider.get::<String, _>("name"),
        &provider.get::<String, _>("base_url"),
        &provider.get::<String, _>("api_key"),
        input,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn update_llm_model(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateModelRequest>,
) -> Result<Json<Value>, ApiError> {
    validate_model_input(&input.model_id, input.max_tokens, input.max_context_size)?;
    let row = sqlx::query(
        r#"
        SELECT m.provider_id, m.model_route_id, p.name AS provider_name
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE m.id = ?
        "#,
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    let route_label = format!(
        "{}:{}",
        row.get::<String, _>("provider_name"),
        input.model_id
    );
    let max_context_size = input.max_context_size.unwrap_or(input.max_tokens);
    let route_config = openai_route_config_json(
        &state.pool,
        id,
        &input.model_id,
        input.max_tokens,
        max_context_size,
    )
    .await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r#"
        UPDATE llm_models
        SET model_id = ?, max_tokens = ?, max_context_size = ?, enabled = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(input.model_id)
    .bind(input.max_tokens)
    .bind(max_context_size)
    .bind(bool_to_i64(input.enabled))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if let Some(route_id) = row.get::<Option<i64>, _>("model_route_id") {
        sqlx::query(
            r#"
            UPDATE model_routes
            SET logical_name = ?, config_json = ?, disabled = ?
            WHERE id = ?
            "#,
        )
        .bind(route_label)
        .bind(route_config)
        .bind(bool_to_i64(!input.enabled))
        .bind(route_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn set_default_llm_model(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<SetDefaultModelRequest>,
) -> Result<Json<Value>, ApiError> {
    let column = match input.task_kind.as_str() {
        "batch_summary" => "default_batch_summary",
        "state_delta" => "default_state_delta",
        _ => {
            return Err(ApiError::BadRequest(
                "task_kind must be batch_summary or state_delta".into(),
            ))
        }
    };
    let provider_enabled: i64 = sqlx::query_scalar(
        r#"
        SELECT p.enabled
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE m.id = ? AND m.enabled = 1
        "#,
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    if provider_enabled == 0 {
        return Err(ApiError::BadRequest(
            "cannot set a model under a disabled provider as default".into(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query(format!("UPDATE llm_models SET {column} = 0").as_str())
        .execute(&mut *tx)
        .await?;
    sqlx::query(format!("UPDATE llm_models SET {column} = 1 WHERE id = ?").as_str())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "task_kind": input.task_kind })))
}

async fn delete_llm_model(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let route_id: Option<i64> =
        sqlx::query_scalar("SELECT model_route_id FROM llm_models WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?
            .flatten();
    sqlx::query("DELETE FROM llm_models WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if let Some(route_id) = route_id {
        delete_or_sanitize_route(&state.pool, route_id).await?;
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
}

async fn create_prompt(
    State(state): State<AppState>,
    Json(input): Json<CreatePromptRequest>,
) -> Result<Json<Value>, ApiError> {
    let task_kind = input
        .task_kind
        .clone()
        .unwrap_or_else(|| input.purpose.clone());
    let system_prompt = input.system_prompt.unwrap_or_default();
    let user_prompt = input.user_prompt.unwrap_or_default();
    let content = input
        .content
        .unwrap_or_else(|| format!("{system_prompt}\n\n---\n\n{user_prompt}"));
    if input.name.trim().is_empty() || content.trim().is_empty() {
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
    .bind(&content)
    .bind(input.author_note.unwrap_or_default())
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    sqlx::query(
        r#"
        UPDATE prompt_versions
        SET task_kind = ?, source = 'user', system_prompt = ?, user_prompt = ?, is_default = 0
        WHERE id = ?
        "#,
    )
    .bind(task_kind)
    .bind(system_prompt)
    .bind(user_prompt)
    .bind(version_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "id": version_id, "template_id": template_id, "version": 1 }),
    ))
}

async fn list_prompt_defaults(
    State(state): State<AppState>,
) -> Result<Json<Vec<PromptVersionView>>, ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT pv.*, (SELECT COUNT(*) FROM artifacts a WHERE a.prompt_version_id = pv.id) AS artifact_count
        FROM prompt_versions pv
        WHERE pv.source = 'system' AND pv.is_default = 1
        ORDER BY pv.task_kind
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    rows.into_iter()
        .map(prompt_from_row)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn copy_default_prompt(
    State(state): State<AppState>,
    Json(input): Json<CopyDefaultPromptRequest>,
) -> Result<Json<Value>, ApiError> {
    if input.name.trim().is_empty() {
        return Err(ApiError::BadRequest("prompt name is required".into()));
    }
    let default = sqlx::query(
        r#"
        SELECT name, purpose, task_kind, content, system_prompt, user_prompt
        FROM prompt_versions
        WHERE task_kind = ? AND source = 'system' AND is_default = 1
        "#,
    )
    .bind(&input.task_kind)
    .fetch_one(&state.pool)
    .await?;
    let request = CreatePromptRequest {
        name: input.name,
        purpose: default.get("purpose"),
        task_kind: Some(default.get("task_kind")),
        content: Some(default.get("content")),
        system_prompt: Some(default.get("system_prompt")),
        user_prompt: Some(default.get("user_prompt")),
        author_note: Some("copied from system default".to_string()),
    };
    create_prompt(State(state), Json(request)).await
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
    let has_default: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM parameter_versions WHERE is_default = 1")
            .fetch_one(&mut *tx)
            .await?;
    if has_default == 0 {
        sqlx::query("UPDATE parameter_versions SET is_default = 1 WHERE id = ?")
            .bind(version_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(
        json!({ "id": version_id, "set_id": set_id, "version": 1 }),
    ))
}

async fn update_parameter(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateParameterRequest>,
) -> Result<Json<Value>, ApiError> {
    if input.name.trim().is_empty() {
        return Err(ApiError::BadRequest("parameter name is required".into()));
    }
    sqlx::query(
        r#"
        UPDATE parameter_versions
        SET name = ?, updated_at = datetime('now')
        WHERE id = ?
        "#,
    )
    .bind(input.name.trim())
    .bind(id)
    .execute(&state.pool)
    .await?;
    Ok(Json(json!({ "id": id })))
}

async fn set_default_parameter(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM parameter_versions WHERE id = ? AND disabled = 0")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    if exists == 0 {
        return Err(ApiError::BadRequest("parameter version not found".into()));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE parameter_versions SET is_default = 0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE parameter_versions SET is_default = 1, updated_at = datetime('now') WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "is_default": true })))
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
    let prompt_version_id = match input.prompt_version_id {
        Some(id) => id,
        None => default_prompt_id(&state.pool, "batch_summary").await?,
    };
    let parameter_version_id = match input.parameter_version_id {
        Some(id) => id,
        None => default_parameter_id(&state.pool).await?,
    };
    let model_route_id = match input.model_route_id {
        Some(id) => id,
        None => default_model_route_id(&state.pool).await?,
    };
    let model_max_context = model_max_context_size(&state.pool, model_route_id).await?;
    let input_token_limit = input.input_token_limit.unwrap_or(model_max_context);
    if input_token_limit <= 0 || input_token_limit > model_max_context {
        return Err(ApiError::BadRequest(format!(
            "input_token_limit must be between 1 and model max_context_size ({model_max_context})"
        )));
    }
    let split_config = input
        .split_config
        .unwrap_or(load_text_split_config(&state.pool, input.text_id).await?);
    let split_config_json = serde_json::to_string_pretty(&split_config)?;
    let id = sqlx::query(
        r#"
        INSERT INTO jobs
            (text_id, prompt_version_id, parameter_version_id, model_route_id, status,
             input_token_limit, split_config_json, created_at, updated_at)
        VALUES (?, ?, ?, ?, 'pending', ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(input.text_id)
    .bind(prompt_version_id)
    .bind(parameter_version_id)
    .bind(model_route_id)
    .bind(input_token_limit)
    .bind(split_config_json)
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

async fn delete_job(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM artifacts WHERE job_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM batch_summaries WHERE job_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM llm_requests WHERE job_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM job_events WHERE job_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM jobs WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::BadRequest(format!("job {id} not found")));
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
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
        SELECT b.*, COALESCE(r.logical_name, 'route#' || b.model_route_id) AS model_label
        FROM batch_summaries b
        LEFT JOIN model_routes r ON r.id = b.model_route_id
        WHERE b.job_id = ?
        ORDER BY b.batch_index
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
    let row = sqlx::query(
        r#"
        SELECT b.*, COALESCE(r.logical_name, 'route#' || b.model_route_id) AS model_label
        FROM batch_summaries b
        LEFT JOIN model_routes r ON r.id = b.model_route_id
        WHERE b.id = ?
        "#,
    )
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

fn chapter_rule_from_row(row: sqlx::sqlite::SqliteRow) -> ChapterRuleView {
    ChapterRuleView {
        id: row.get("id"),
        name: row.get("name"),
        pattern: row.get("pattern"),
        enabled: row.get::<i64, _>("enabled") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

fn validate_chapter_rule(name: &str, pattern: &str) -> Result<(), ApiError> {
    if name.trim().is_empty() {
        return Err(ApiError::BadRequest("rule name is required".into()));
    }
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err(ApiError::BadRequest("rule pattern is required".into()));
    }
    regex::Regex::new(pattern)
        .map_err(|err| ApiError::BadRequest(format!("invalid regex: {err}")))?;
    Ok(())
}

fn prompt_from_row(row: sqlx::sqlite::SqliteRow) -> Result<PromptVersionView, ApiError> {
    Ok(PromptVersionView {
        id: row.get("id"),
        template_id: row.get("template_id"),
        version: row.get("version"),
        name: row.get("name"),
        purpose: row.get("purpose"),
        task_kind: row.get("task_kind"),
        source: row.get("source"),
        content: row.get("content"),
        system_prompt: row.get("system_prompt"),
        user_prompt: row.get("user_prompt"),
        is_default: row.get::<i64, _>("is_default") != 0,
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
        is_default: row.get::<i64, _>("is_default") != 0,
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
        model_label: row
            .try_get("model_label")
            .unwrap_or_else(|_| format!("route#{}", row.get::<i64, _>("model_route_id"))),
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
        SELECT j.*, t.title AS text_title, COALESCE(r.logical_name, 'route#' || j.model_route_id) AS model_label
        FROM jobs j
        JOIN texts t ON t.id = j.text_id
        LEFT JOIN model_routes r ON r.id = j.model_route_id
        {suffix}
        "#
    )
}

fn job_from_row(row: sqlx::sqlite::SqliteRow) -> JobView {
    let split_config_json = row
        .try_get::<String, _>("split_config_json")
        .unwrap_or_else(|_| "{}".to_string());
    let split_config = serde_json::from_str(&split_config_json).unwrap_or_default();
    JobView {
        id: row.get("id"),
        text_id: row.get("text_id"),
        text_title: row.get("text_title"),
        prompt_version_id: row.get("prompt_version_id"),
        parameter_version_id: row.get("parameter_version_id"),
        model_route_id: row.get("model_route_id"),
        model_label: row.get("model_label"),
        status: row.get("status"),
        total_chunks: row.get("total_chunks"),
        processed_chunks: row.get("processed_chunks"),
        total_batches: row.get("total_batches"),
        completed_batches: row.get("completed_batches"),
        total_state_updates: row.get("total_state_updates"),
        completed_state_updates: row.get("completed_state_updates"),
        input_token_limit: row.try_get("input_token_limit").unwrap_or(8192),
        split_config,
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

fn model_from_row(row: sqlx::sqlite::SqliteRow) -> LlmModelView {
    LlmModelView {
        id: row.get("id"),
        provider_id: row.get("provider_id"),
        model_id: row.get("model_id"),
        max_tokens: row.get("max_tokens"),
        max_context_size: row.try_get("max_context_size").unwrap_or_else(|_| row.get("max_tokens")),
        enabled: row.get::<i64, _>("enabled") != 0,
        default_batch_summary: row.get::<i64, _>("default_batch_summary") != 0,
        default_state_delta: row.get::<i64, _>("default_state_delta") != 0,
        model_route_id: row.get("model_route_id"),
        route_label: row.get("route_label"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

fn validate_provider_input(
    name: &str,
    base_url: &str,
    api_key: Option<&str>,
) -> Result<(), ApiError> {
    if name.trim().is_empty() {
        return Err(ApiError::BadRequest("provider name is required".into()));
    }
    if base_url.trim().is_empty() {
        return Err(ApiError::BadRequest("base_url is required".into()));
    }
    if let Some(api_key) = api_key {
        if api_key.trim().is_empty() {
            return Err(ApiError::BadRequest("api_key is required".into()));
        }
    }
    Ok(())
}

fn validate_model_input(
    model_id: &str,
    max_tokens: i64,
    max_context_size: Option<i64>,
) -> Result<(), ApiError> {
    if model_id.trim().is_empty() {
        return Err(ApiError::BadRequest("model_id is required".into()));
    }
    if max_tokens <= 0 {
        return Err(ApiError::BadRequest("max_tokens must be positive".into()));
    }
    if max_context_size.unwrap_or(max_tokens) <= 0 {
        return Err(ApiError::BadRequest(
            "max_context_size must be positive".into(),
        ));
    }
    Ok(())
}

fn bool_to_i64(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

async fn insert_llm_model(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    provider_id: i64,
    provider_name: &str,
    base_url: &str,
    api_key: &str,
    input: CreateModelRequest,
) -> Result<i64, ApiError> {
    validate_model_input(&input.model_id, input.max_tokens, input.max_context_size)?;
    let enabled = input.enabled.unwrap_or(true);
    let max_context_size = input.max_context_size.unwrap_or(input.max_tokens);
    let route_label = format!("{}:{}", provider_name, input.model_id.trim());
    let route_config = route_config_for_values(
        provider_id,
        0,
        base_url,
        api_key,
        input.model_id.trim(),
        input.max_tokens,
        max_context_size,
    );
    let route_id = sqlx::query(
        r#"
        INSERT INTO model_routes (logical_name, provider, config_json, disabled, created_at)
        VALUES (?, 'openai-compatible', ?, ?, datetime('now'))
        "#,
    )
    .bind(&route_label)
    .bind(route_config)
    .bind(bool_to_i64(!enabled))
    .execute(&mut **tx)
    .await?
    .last_insert_rowid();
    let model_id = sqlx::query(
        r#"
        INSERT INTO llm_models
            (provider_id, model_id, max_tokens, max_context_size, enabled, model_route_id, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, datetime('now'), datetime('now'))
        "#,
    )
    .bind(provider_id)
    .bind(input.model_id.trim())
    .bind(input.max_tokens)
    .bind(max_context_size)
    .bind(bool_to_i64(enabled))
    .bind(route_id)
    .execute(&mut **tx)
    .await?
    .last_insert_rowid();
    let route_config = route_config_for_values(
        provider_id,
        model_id,
        base_url,
        api_key,
        input.model_id.trim(),
        input.max_tokens,
        max_context_size,
    );
    sqlx::query("UPDATE model_routes SET config_json = ? WHERE id = ?")
        .bind(route_config)
        .bind(route_id)
        .execute(&mut **tx)
        .await?;
    Ok(model_id)
}

async fn refresh_provider_model_routes(
    pool: &SqlitePool,
    provider_id: i64,
) -> Result<(), ApiError> {
    let rows = sqlx::query(
        r#"
        SELECT m.id, m.model_id, m.max_tokens, m.max_context_size, m.enabled, m.model_route_id, p.name, p.base_url, p.api_key
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE m.provider_id = ?
        "#,
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await?;
    for row in rows {
        if let Some(route_id) = row.get::<Option<i64>, _>("model_route_id") {
            let route_label = format!(
                "{}:{}",
                row.get::<String, _>("name"),
                row.get::<String, _>("model_id")
            );
            let route_config = route_config_for_values(
                provider_id,
                row.get("id"),
                &row.get::<String, _>("base_url"),
                &row.get::<String, _>("api_key"),
                &row.get::<String, _>("model_id"),
                row.get("max_tokens"),
                row.get("max_context_size"),
            );
            sqlx::query(
                "UPDATE model_routes SET logical_name = ?, config_json = ?, disabled = ? WHERE id = ?",
            )
            .bind(route_label)
            .bind(route_config)
            .bind(bool_to_i64(row.get::<i64, _>("enabled") == 0))
            .bind(route_id)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

async fn openai_route_config_json(
    pool: &SqlitePool,
    llm_model_row_id: i64,
    model_id: &str,
    max_tokens: i64,
    max_context_size: i64,
) -> Result<String, ApiError> {
    let row = sqlx::query(
        r#"
        SELECT p.id AS provider_id, p.base_url, p.api_key
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE m.id = ?
        "#,
    )
    .bind(llm_model_row_id)
    .fetch_one(pool)
    .await?;
    Ok(route_config_for_values(
        row.get("provider_id"),
        llm_model_row_id,
        &row.get::<String, _>("base_url"),
        &row.get::<String, _>("api_key"),
        model_id,
        max_tokens,
        max_context_size,
    ))
}

fn route_config_for_values(
    provider_id: i64,
    model_row_id: i64,
    base_url: &str,
    api_key: &str,
    model_id: &str,
    max_tokens: i64,
    max_context_size: i64,
) -> String {
    json!({
        "provider_id": provider_id,
        "model_id": model_row_id,
        "base_url": base_url,
        "api_key": api_key,
        "model": model_id,
        "max_tokens": max_tokens,
        "max_context_size": max_context_size
    })
    .to_string()
}

async fn default_prompt_id(pool: &SqlitePool, task_kind: &str) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM prompt_versions WHERE task_kind = ? AND source = 'system' AND is_default = 1 LIMIT 1",
    )
    .bind(task_kind)
    .fetch_one(pool)
    .await?)
}

async fn default_parameter_id(pool: &SqlitePool) -> Result<i64, ApiError> {
    let default_id: Option<i64> = sqlx::query_scalar(
        r#"
        SELECT id
        FROM parameter_versions
        WHERE disabled = 0 AND is_default = 1
        ORDER BY id DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(pool)
    .await?;
    if let Some(id) = default_id {
        return Ok(id);
    }
    Ok(sqlx::query_scalar(
        r#"
        SELECT id
        FROM parameter_versions
        WHERE disabled = 0
        ORDER BY id DESC
        LIMIT 1
        "#,
    )
    .fetch_one(pool)
    .await?)
}

async fn default_model_route_id(pool: &SqlitePool) -> Result<i64, ApiError> {
    let openai_route: Option<i64> = sqlx::query_scalar(
        r#"
        SELECT m.model_route_id
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE p.enabled = 1 AND m.enabled = 1 AND m.default_batch_summary = 1
              AND m.model_route_id IS NOT NULL
        ORDER BY p.id, m.id
        LIMIT 1
        "#,
    )
    .fetch_optional(pool)
    .await?;
    if openai_route.is_some() {
        return Ok(openai_route.unwrap_or(1));
    }
    let openai_route: Option<i64> = sqlx::query_scalar(
        r#"
        SELECT m.model_route_id
        FROM llm_models m
        JOIN llm_providers p ON p.id = m.provider_id
        WHERE p.enabled = 1 AND m.enabled = 1 AND m.model_route_id IS NOT NULL
        ORDER BY p.id, m.id
        LIMIT 1
        "#,
    )
    .fetch_optional(pool)
    .await?;
    Ok(openai_route.unwrap_or(1))
}

async fn model_max_context_size(pool: &SqlitePool, model_route_id: i64) -> Result<i64, ApiError> {
    if model_route_id == 1 {
        return Ok(8192);
    }
    let value: Option<i64> = sqlx::query_scalar(
        "SELECT max_context_size FROM llm_models WHERE model_route_id = ?",
    )
    .bind(model_route_id)
    .fetch_optional(pool)
    .await?;
    Ok(value.unwrap_or(8192))
}

async fn delete_or_sanitize_route(pool: &SqlitePool, route_id: i64) -> Result<(), ApiError> {
    let usage: i64 = sqlx::query_scalar(
        r#"
        SELECT
          (SELECT COUNT(*) FROM jobs WHERE model_route_id = ?) +
          (SELECT COUNT(*) FROM artifacts WHERE model_route_id = ?) +
          (SELECT COUNT(*) FROM llm_requests WHERE model_route_id = ?)
        "#,
    )
    .bind(route_id)
    .bind(route_id)
    .bind(route_id)
    .fetch_one(pool)
    .await?;
    if usage == 0 {
        sqlx::query("DELETE FROM model_routes WHERE id = ?")
            .bind(route_id)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            "UPDATE model_routes SET disabled = 1, config_json = '{\"deleted\":true}' WHERE id = ?",
        )
        .bind(route_id)
        .execute(pool)
        .await?;
    }
    Ok(())
}
