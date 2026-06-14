use anyhow::Context;
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use crate::models::BatchSummaryView;

pub async fn export_job_json(pool: &SqlitePool, job_id: i64) -> anyhow::Result<Value> {
    let job = sqlx::query(
        r#"
        SELECT j.id, j.status, j.text_id, t.title AS text_title, j.prompt_version_id,
               j.parameter_version_id, j.model_route_id, j.total_chunks, j.total_batches,
               j.completed_batches, j.created_at, j.updated_at
        FROM jobs j
        JOIN texts t ON t.id = j.text_id
        WHERE j.id = ?
        "#,
    )
    .bind(job_id)
    .fetch_one(pool)
    .await
    .context("job not found")?;

    let summaries = load_batch_summaries(pool, job_id).await?;
    Ok(json!({
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "schema_version": 1,
        "job": {
            "id": job.get::<i64, _>("id"),
            "status": job.get::<String, _>("status"),
            "text_id": job.get::<i64, _>("text_id"),
            "text_title": job.get::<String, _>("text_title"),
            "prompt_version_id": job.get::<i64, _>("prompt_version_id"),
            "parameter_version_id": job.get::<i64, _>("parameter_version_id"),
            "model_route_id": job.get::<i64, _>("model_route_id"),
            "total_chunks": job.get::<i64, _>("total_chunks"),
            "total_batches": job.get::<i64, _>("total_batches"),
            "completed_batches": job.get::<i64, _>("completed_batches"),
            "created_at": job.get::<String, _>("created_at"),
            "updated_at": job.get::<String, _>("updated_at")
        },
        "batch_summaries": summaries
    }))
}

pub async fn export_job_markdown(pool: &SqlitePool, job_id: i64) -> anyhow::Result<String> {
    let value = export_job_json(pool, job_id).await?;
    let job = &value["job"];
    let mut out = String::new();
    out.push_str(&format!("# NovelPlot 任务报告 #{}\n\n", job["id"]));
    out.push_str(&format!(
        "- 生成时间：{}\n",
        value["generated_at"].as_str().unwrap_or("")
    ));
    out.push_str(&format!(
        "- 文本：{}\n",
        job["text_title"].as_str().unwrap_or("")
    ));
    out.push_str(&format!(
        "- 状态：{}\n",
        job["status"].as_str().unwrap_or("")
    ));
    out.push_str(&format!(
        "- Prompt Version ID：{}\n",
        job["prompt_version_id"]
    ));
    out.push_str(&format!(
        "- Parameter Version ID：{}\n",
        job["parameter_version_id"]
    ));
    out.push_str(&format!("- Model Route ID：{}\n\n", job["model_route_id"]));
    out.push_str("## 批次摘要\n\n");

    if let Some(summaries) = value["batch_summaries"].as_array() {
        for summary in summaries {
            out.push_str(&format!(
                "### Batch {}\n\n",
                summary["batch_index"].as_i64().unwrap_or_default()
            ));
            out.push_str(&format!(
                "- Chunk 范围：{} - {}\n",
                summary["chunk_start"], summary["chunk_end"]
            ));
            out.push_str(&format!(
                "- 血缘：prompt_version_id={}，parameter_version_id={}，model_route_id={}\n",
                summary["prompt_version_id"],
                summary["parameter_version_id"],
                summary["model_route_id"]
            ));
            out.push_str(&format!(
                "- 校验：JSON={}，Validation={}\n\n",
                summary["json_parse_status"].as_str().unwrap_or(""),
                summary["validation_status"].as_str().unwrap_or("")
            ));
            out.push_str(
                summary["content"]["summary"]
                    .as_str()
                    .or_else(|| summary["content"]["narrative_summary"].as_str())
                    .unwrap_or(""),
            );
            out.push_str("\n\n");
        }
    }

    Ok(out)
}

async fn load_batch_summaries(
    pool: &SqlitePool,
    job_id: i64,
) -> anyhow::Result<Vec<BatchSummaryView>> {
    let rows = sqlx::query(
        r#"
        SELECT b.*, COALESCE(r.logical_name, 'route#' || b.model_route_id) AS model_label
        FROM batch_summaries b
        LEFT JOIN model_routes r ON r.id = b.model_route_id
        WHERE b.job_id = ?
        ORDER BY b.batch_index
        "#,
    )
    .bind(job_id)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            let content: Value = serde_json::from_str(&row.get::<String, _>("content_json"))?;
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
                model_label: row.get("model_label"),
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
                content,
                error: row.get("error"),
            })
        })
        .collect()
}
