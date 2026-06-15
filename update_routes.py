import re

with open(r'D:\projects\NovelPlot\backend\src\routes.rs', 'r', encoding='utf-8') as f:
    content = f.read()

# Add route
old_route = '        .route(\"/api/texts/:id\", get(get_text))'
new_route = '        .route(\"/api/texts/:id\", get(get_text))\n        .route(\"/api/texts/:id/chunks\", get(get_text_chunks))'
content = content.replace(old_route, new_route)

# Add handler function
old_handler = 'async fn list_llm_providers(\n    State(state): State<AppState>,\n) -> Result<Json<Vec<LlmProviderView>>, ApiError> {'
new_handler = r'''#[derive(serde::Deserialize)]
struct ChunkQuery {
    page: Option<u32>,
    page_size: Option<u32>,
}

#[derive(serde::Serialize)]
struct TextChunkView {
    id: i64,
    chunk_index: i64,
    start_char: i64,
    end_char: i64,
    chapter_hint: String,
    estimated_tokens: i64,
    content: String,
}

#[derive(serde::Serialize)]
struct TextChunksResponse {
    chunks: Vec<TextChunkView>,
    total: i64,
    page: u32,
    page_size: u32,
}

async fn get_text_chunks(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<ChunkQuery>,
) -> Result<Json<TextChunksResponse>, ApiError> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(50).clamp(1, 100);
    let offset = ((page - 1) * page_size) as i64;
    let limit = page_size as i64;

    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM text_chunks WHERE text_id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;

    let rows = sqlx::query(
        r#"
        SELECT id, chunk_index, start_char, end_char, chapter_hint, estimated_tokens, content
        FROM text_chunks
        WHERE text_id = ?
        ORDER BY chunk_index
        LIMIT ? OFFSET ?
        "#,
    )
    .bind(id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    let chunks = rows
        .into_iter()
        .map(|row| TextChunkView {
            id: row.get("id"),
            chunk_index: row.get("chunk_index"),
            start_char: row.get("start_char"),
            end_char: row.get("end_char"),
            chapter_hint: row.get("chapter_hint"),
            estimated_tokens: row.get("estimated_tokens"),
            content: row.get("content"),
        })
        .collect();

    Ok(Json(TextChunksResponse {
        chunks,
        total,
        page,
        page_size,
    }))
}

async fn list_llm_providers(
    State(state): State<AppState>,
) -> Result<Json<Vec<LlmProviderView>>, ApiError> {'''
content = content.replace(old_handler, new_handler)

with open(r'D:\projects\NovelPlot\backend\src\routes.rs', 'w', encoding='utf-8') as f:
    f.write(content)

print('Backend updated successfully')
