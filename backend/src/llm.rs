use async_trait::async_trait;
use serde_json::{json, Value};

use crate::chunking::NewChunk;

#[derive(Debug, Clone)]
pub struct LlmBatchRequest {
    pub job_id: i64,
    pub batch_index: i64,
    pub schema_version: i64,
    pub prompt: String,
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

#[derive(Debug, Default)]
pub struct MockLlmProvider;

#[async_trait]
impl LlmProvider for MockLlmProvider {
    async fn summarize_batch(&self, request: LlmBatchRequest) -> anyhow::Result<LlmBatchResponse> {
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
            "narrative_summary": format!("Mock 摘要：本批次覆盖 {} 个 chunk，约 {} 字。开头内容：{}", request.chunks.len(), total_chars, preview),
            "key_events": [
                {
                    "event": "待接入真实 LLM 后生成关键事件",
                    "source_chunks": [first, last]
                }
            ],
            "character_changes": [],
            "new_foreshadowing": [],
            "resolved_foreshadowing": [],
            "compressed_low_value_content": [
                "mock-local 适配器仅用于验证任务恢复、血缘记录和导出链路"
            ]
        });
        let raw_response = serde_json::to_string(&content)?;
        Ok(LlmBatchResponse {
            prompt_tokens: estimate_prompt_tokens(&request.prompt, &request.chunks),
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
        "narrative_summary",
        "key_events",
        "character_changes",
        "new_foreshadowing",
        "resolved_foreshadowing",
        "compressed_low_value_content",
    ];
    for key in required {
        if value.get(key).is_none() {
            return Err(format!("missing required key: {key}"));
        }
    }
    Ok(())
}

fn estimate_prompt_tokens(prompt: &str, chunks: &[NewChunk]) -> i64 {
    let prompt_chars = prompt.chars().count();
    let chunk_chars: usize = chunks
        .iter()
        .map(|chunk| chunk.content.chars().count())
        .sum();
    (((prompt_chars + chunk_chars) as f64) / 1.8).ceil() as i64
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
            "narrative_summary": "摘要",
            "key_events": [],
            "character_changes": [],
            "new_foreshadowing": [],
            "resolved_foreshadowing": [],
            "compressed_low_value_content": []
        });
        assert!(validate_batch_summary(&value).is_ok());
    }
}
