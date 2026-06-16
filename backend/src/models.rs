use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterRuleConfig {
    pub enabled: bool,
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitConfig {
    pub chunk_size_chars: usize,
    pub chunk_overlap_chars: usize,
    pub chapter_rules: ChapterRuleConfig,
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            chunk_size_chars: 4000,
            chunk_overlap_chars: 0,
            chapter_rules: ChapterRuleConfig {
                enabled: true,
                patterns: default_chapter_patterns(),
            },
        }
    }
}

fn default_chapter_patterns() -> Vec<String> {
    vec![
        r"第[零一二三四五六七八九十百千万\d]+章".to_string(),
        r"第[零一二三四五六七八九十百千万\d]+节".to_string(),
        r"Chapter\s+\d+".to_string(),
        r"CHAPTER\s+\d+".to_string(),
        "开篇".to_string(),
        "开头".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    pub max_request_retries: u32,
    pub max_json_retries: u32,
    pub initial_backoff_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub requests_per_minute: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationConfig {
    pub require_json: bool,
    pub require_simplified_chinese_values: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterConfig {
    pub schema_version: i64,
    pub chunk_target_chars: usize,
    pub chunk_overlap_chars: usize,
    pub batch_size: usize,
    pub batch_overlap_chars: usize,
    pub enable_story_state: bool,
    pub state_delta_batch_size: usize,
    pub output_format: String,
    pub concurrency: usize,
    pub retry: RetryConfig,
    pub rate_limit: RateLimitConfig,
    pub validation: ValidationConfig,
    pub chapter_rules: ChapterRuleConfig,
}

impl Default for ParameterConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            chunk_target_chars: 4000,
            chunk_overlap_chars: 0,
            batch_size: 20,
            batch_overlap_chars: 1200,
            enable_story_state: false,
            state_delta_batch_size: 5,
            output_format: "json".to_string(),
            concurrency: 4,
            retry: RetryConfig {
                max_request_retries: 3,
                max_json_retries: 3,
                initial_backoff_ms: 5000,
            },
            rate_limit: RateLimitConfig {
                enabled: true,
                requests_per_minute: 20,
            },
            validation: ValidationConfig {
                require_json: true,
                require_simplified_chinese_values: true,
            },
            chapter_rules: ChapterRuleConfig {
                enabled: true,
                patterns: vec![
                    r"第[零一二三四五六七八九十百千万\d]+章".to_string(),
                    r"第[零一二三四五六七八九十百千万\d]+节".to_string(),
                    r"Chapter\s+\d+".to_string(),
                    r"CHAPTER\s+\d+".to_string(),
                    "开篇".to_string(),
                    "开头".to_string(),
                ],
            },
        }
    }
}

impl From<&ParameterConfig> for SplitConfig {
    fn from(value: &ParameterConfig) -> Self {
        Self {
            chunk_size_chars: value.chunk_target_chars,
            chunk_overlap_chars: value.chunk_overlap_chars,
            chapter_rules: value.chapter_rules.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TextListItem {
    pub id: i64,
    pub title: String,
    pub author: Option<String>,
    pub tags: Value,
    pub original_filename: String,
    pub size_bytes: i64,
    pub format: String,
    pub encoding: String,
    pub char_count: i64,
    pub content_hash: String,
    pub archived: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TextDetail {
    #[serde(flatten)]
    pub item: TextListItem,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChapterRuleView {
    pub id: i64,
    pub name: String,
    pub pattern: String,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitChunkView {
    pub id: i64,
    pub chunk_index: i64,
    pub start_char: i64,
    pub end_char: i64,
    pub char_count: i64,
    pub token_count: i64,
    pub chapter_hint: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitPreviewResponse {
    pub chunks: Vec<SplitChunkView>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub config: SplitConfig,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptVersionView {
    pub id: i64,
    pub template_id: i64,
    pub version: i64,
    pub name: String,
    pub purpose: String,
    pub task_kind: String,
    pub source: String,
    pub content: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub is_default: bool,
    pub author_note: String,
    pub disabled: bool,
    pub created_at: String,
    pub updated_at: String,
    pub artifact_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParameterVersionView {
    pub id: i64,
    pub set_id: i64,
    pub version: i64,
    pub name: String,
    pub config: ParameterConfig,
    pub notes: String,
    pub is_default: bool,
    pub disabled: bool,
    pub created_at: String,
    pub updated_at: String,
    pub artifact_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobView {
    pub id: i64,
    pub text_id: i64,
    pub text_title: String,
    pub prompt_version_id: i64,
    pub parameter_version_id: i64,
    pub model_route_id: i64,
    pub model_label: String,
    pub status: String,
    pub total_chunks: i64,
    pub processed_chunks: i64,
    pub total_batches: i64,
    pub completed_batches: i64,
    pub total_state_updates: i64,
    pub completed_state_updates: i64,
    pub input_token_limit: i64,
    pub split_config: SplitConfig,
    pub current_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobProgress {
    pub job: JobView,
    pub percent_batches: f64,
    pub latest_events: Vec<JobEventView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobEventView {
    pub id: i64,
    pub level: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchSummaryView {
    pub id: i64,
    pub job_id: i64,
    pub text_id: i64,
    pub batch_index: i64,
    pub chunk_start: i64,
    pub chunk_end: i64,
    pub prompt_version_id: i64,
    pub parameter_version_id: i64,
    pub schema_version: i64,
    pub model_route_id: i64,
    pub model_label: String,
    pub request_started_at: String,
    pub request_ended_at: String,
    pub duration_ms: i64,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub json_parse_status: String,
    pub validation_status: String,
    pub cached: bool,
    pub content_hash: String,
    pub content: Value,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArtifactView {
    pub id: i64,
    pub artifact_type: String,
    pub source_table: String,
    pub source_id: i64,
    pub job_id: i64,
    pub text_id: i64,
    pub input_range: Value,
    pub prompt_version_id: Option<i64>,
    pub parameter_version_id: Option<i64>,
    pub schema_version: i64,
    pub model_route_id: Option<i64>,
    pub json_parse_status: String,
    pub validation_status: String,
    pub content_hash: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmProviderView {
    pub id: i64,
    pub name: String,
    pub base_url: String,
    pub api_key_set: bool,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
    pub models: Vec<LlmModelView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmModelView {
    pub id: i64,
    pub provider_id: i64,
    pub model_id: String,
    pub max_tokens: i64,
    pub max_context_size: i64,
    pub enabled: bool,
    pub default_batch_summary: bool,
    pub default_state_delta: bool,
    pub model_route_id: Option<i64>,
    pub route_label: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePromptRequest {
    pub name: String,
    pub purpose: String,
    pub task_kind: Option<String>,
    pub content: Option<String>,
    pub system_prompt: Option<String>,
    pub user_prompt: Option<String>,
    pub author_note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CopyDefaultPromptRequest {
    pub task_kind: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateParameterRequest {
    pub name: String,
    pub config: Option<ParameterConfig>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateParameterRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateJobRequest {
    pub text_id: i64,
    pub prompt_version_id: Option<i64>,
    pub parameter_version_id: Option<i64>,
    pub model_route_id: Option<i64>,
    pub split_config: Option<SplitConfig>,
    pub input_token_limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SaveTextSplitConfigRequest {
    pub config: SplitConfig,
}

#[derive(Debug, Deserialize)]
pub struct PreviewSplitRequest {
    pub config: Option<SplitConfig>,
}

#[derive(Debug, Deserialize)]
pub struct CreateChapterRuleRequest {
    pub name: String,
    pub pattern: String,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateChapterRuleRequest {
    pub name: String,
    pub pattern: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateProviderRequest {
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub enabled: Option<bool>,
    pub models: Option<Vec<CreateModelRequest>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProviderRequest {
    pub name: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateModelRequest {
    pub model_id: String,
    pub max_tokens: i64,
    pub max_context_size: Option<i64>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateModelRequest {
    pub model_id: String,
    pub max_tokens: i64,
    pub max_context_size: Option<i64>,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetDefaultModelRequest {
    pub task_kind: String,
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub q: Option<String>,
}

impl PageQuery {
    pub fn limit_offset(&self) -> (i64, i64) {
        let page_size = self.page_size.unwrap_or(30).clamp(1, 200) as i64;
        let page = self.page.unwrap_or(1).max(1) as i64;
        (page_size, (page - 1) * page_size)
    }
}
