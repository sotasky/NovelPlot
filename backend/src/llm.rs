use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use crate::chunking::NewChunk;

#[derive(Debug, Clone)]
pub struct LlmBatchRequest {
    pub job_id: i64,
    pub model_route_id: i64,
    pub batch_index: i64,
    pub schema_version: i64,
    pub system_prompt: String,
    pub user_prompt: String,
    pub chunks: Vec<NewChunk>,
}

#[derive(Debug, Clone)]
pub struct LlmBatchResponse {
    pub content: Value,
    pub raw_response: String,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn summarize_batch(&self, request: LlmBatchRequest) -> anyhow::Result<LlmBatchResponse>;
}

#[derive(Debug, Clone)]
pub struct RoutedLlmProvider {
    pool: SqlitePool,
    client: reqwest::Client,
}

impl RoutedLlmProvider {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            client: reqwest::Client::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct RouteConfig {
    provider: String,
    logical_name: String,
    config: Value,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct OpenAiRouteConfig {
    provider_id: i64,
    model_id: i64,
    base_url: String,
    api_key: String,
    model: String,
    max_tokens: i64,
}

#[async_trait]
impl LlmProvider for RoutedLlmProvider {
    async fn summarize_batch(&self, request: LlmBatchRequest) -> anyhow::Result<LlmBatchResponse> {
        let route = load_route(&self.pool, request.model_route_id).await?;
        if route.provider == "openai-compatible" {
            let config: OpenAiRouteConfig = serde_json::from_value(route.config)?;
            return summarize_openai_compatible(&self.client, route.logical_name, config, request)
                .await;
        }
        MockLlmProvider::default()
            .summarize_batch_with_label(route.logical_name, request)
            .await
    }
}

#[derive(Debug, Default)]
pub struct MockLlmProvider;

#[async_trait]
impl LlmProvider for MockLlmProvider {
    async fn summarize_batch(&self, request: LlmBatchRequest) -> anyhow::Result<LlmBatchResponse> {
        self.summarize_batch_with_label("mock-local".to_string(), request)
            .await
    }
}

impl MockLlmProvider {
    async fn summarize_batch_with_label(
        &self,
        model_label: String,
        request: LlmBatchRequest,
    ) -> anyhow::Result<LlmBatchResponse> {
        let first = request.chunks.first().map(|c| c.chunk_index).unwrap_or(0);
        let last = request
            .chunks
            .last()
            .map(|c| c.chunk_index)
            .unwrap_or(first);
        let chapters: Vec<String> = request
            .chunks
            .iter()
            .map(|c| c.chapter_hint.clone())
            .filter(|chapter| chapter != "未识别章节")
            .collect();
        let total_chars: usize = request
            .chunks
            .iter()
            .map(|c| c.content.chars().count())
            .sum();
        let preview = request
            .chunks
            .iter()
            .flat_map(|c| c.content.chars())
            .take(220)
            .collect::<String>()
            .replace('\n', " ");

        let content = json!({
            "schema_version": request.schema_version,
            "job_id": request.job_id,
            "batch_index": request.batch_index,
            "chunk_range": { "start": first, "end": last },
            "chapters": chapters,
            "summary": format!("Mock 摘要：本批次覆盖 {} 个 chunk，约 {} 字。开头内容：{}", request.chunks.len(), total_chars, preview),
            "key_events": [
                {
                    "event": "待接入真实 LLM 后生成关键事件",
                    "source_chunks": [first, last]
                }
            ],
            "character_state_changes": [],
            "open_threads": [],
            "resolved_threads": [],
            "discarded_filler": "mock-local 适配器仅用于验证任务恢复、血缘记录和导出链路",
            "_llm": {
                "provider": "mock",
                "model": model_label,
                "route_id": request.model_route_id
            }
        });
        let raw_response = serde_json::to_string(&content)?;
        Ok(LlmBatchResponse {
            prompt_tokens: estimate_prompt_tokens(
                &request.system_prompt,
                &request.user_prompt,
                &request.chunks,
            ),
            completion_tokens: (raw_response.chars().count() as f64 / 1.8).ceil() as i64,
            content,
            raw_response,
        })
    }
}

pub fn validate_batch_summary(value: &Value) -> Result<(), String> {
    let required = [
        "schema_version",
        "batch_index",
        "chunk_range",
        "chapters",
        "summary",
        "key_events",
        "character_state_changes",
        "open_threads",
        "resolved_threads",
        "discarded_filler",
    ];
    for key in required {
        if value.get(key).is_none() {
            return Err(format!("missing required key: {key}"));
        }
    }
    Ok(())
}

async fn load_route(pool: &SqlitePool, model_route_id: i64) -> anyhow::Result<RouteConfig> {
    let row =
        sqlx::query("SELECT logical_name, provider, config_json FROM model_routes WHERE id = ?")
            .bind(model_route_id)
            .fetch_one(pool)
            .await?;
    Ok(RouteConfig {
        logical_name: row.get("logical_name"),
        provider: row.get("provider"),
        config: serde_json::from_str(&row.get::<String, _>("config_json"))?,
    })
}

async fn summarize_openai_compatible(
    client: &reqwest::Client,
    route_label: String,
    config: OpenAiRouteConfig,
    request: LlmBatchRequest,
) -> anyhow::Result<LlmBatchResponse> {
    let user_content = render_user_prompt(&request.user_prompt, &request.chunks);
    let url = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
    let response = client
        .post(url)
        .bearer_auth(&config.api_key)
        .json(&json!({
            "model": config.model,
            "messages": [
                { "role": "system", "content": request.system_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0,
            "max_tokens": config.max_tokens,
            "response_format": { "type": "json_object" }
        }))
        .send()
        .await?;

    let status = response.status();
    let response_value: Value = response.json().await?;
    if !status.is_success() {
        return Err(anyhow::anyhow!(
            "OpenAI compatible request failed: status={} body={}",
            status,
            redact_api_key(response_value.to_string())
        ));
    }
    let content_text = response_value["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("missing choices[0].message.content"))?;
    let mut content: Value = serde_json::from_str(content_text)?;
    if let Some(object) = content.as_object_mut() {
        object.insert("schema_version".to_string(), json!(request.schema_version));
        object.insert("batch_index".to_string(), json!(request.batch_index));
        object.insert(
            "_llm".to_string(),
            json!({
                "provider": "openai-compatible",
                "model": config.model,
                "route": route_label,
                "route_id": request.model_route_id
            }),
        );
    }
    let usage = &response_value["usage"];
    Ok(LlmBatchResponse {
        content,
        raw_response: content_text.to_string(),
        prompt_tokens: usage["prompt_tokens"].as_i64().unwrap_or_else(|| {
            estimate_prompt_tokens(
                &request.system_prompt,
                &request.user_prompt,
                &request.chunks,
            )
        }),
        completion_tokens: usage["completion_tokens"]
            .as_i64()
            .unwrap_or_else(|| (content_text.chars().count() as f64 / 1.8).ceil() as i64),
    })
}

fn render_user_prompt(user_prompt: &str, chunks: &[NewChunk]) -> String {
    let chunk_text = chunks
        .iter()
        .map(|chunk| {
            format!(
                "[chunk {} | chars {}-{} | chapter {}]\n{}",
                chunk.chunk_index,
                chunk.start_char,
                chunk.end_char,
                chunk.chapter_hint,
                chunk.content
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{user_prompt}\n\n输入 chunks：\n{chunk_text}")
}

fn estimate_prompt_tokens(system_prompt: &str, user_prompt: &str, chunks: &[NewChunk]) -> i64 {
    let prompt_chars = system_prompt.chars().count() + user_prompt.chars().count();
    let chunk_chars: usize = chunks
        .iter()
        .map(|chunk| chunk.content.chars().count())
        .sum();
    (((prompt_chars + chunk_chars) as f64) / 1.8).ceil() as i64
}

fn redact_api_key(text: String) -> String {
    text.replace("sk-", "sk-***")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_required_keys() {
        let value = json!({
            "schema_version": 1,
            "batch_index": 0,
            "chunk_range": {"start": 0, "end": 0},
            "chapters": [],
            "summary": "摘要",
            "key_events": [],
            "character_state_changes": [],
            "open_threads": [],
            "resolved_threads": [],
            "discarded_filler": "无"
        });
        assert!(validate_batch_summary(&value).is_ok());
    }
}
