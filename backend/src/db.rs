use sqlx::{Executor, SqlitePool};

const MIGRATIONS: &[&str] = &[
    "PRAGMA foreign_keys = ON",
    r#"
    CREATE TABLE IF NOT EXISTS texts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        title TEXT NOT NULL,
        author TEXT,
        tags TEXT NOT NULL DEFAULT '[]',
        notes TEXT NOT NULL DEFAULT '',
        original_filename TEXT NOT NULL,
        size_bytes INTEGER NOT NULL,
        format TEXT NOT NULL,
        encoding TEXT NOT NULL,
        char_count INTEGER NOT NULL,
        content_hash TEXT NOT NULL UNIQUE,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        content TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS text_chunks (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        text_id INTEGER NOT NULL REFERENCES texts(id) ON DELETE RESTRICT,
        chunk_index INTEGER NOT NULL,
        start_char INTEGER NOT NULL,
        end_char INTEGER NOT NULL,
        chapter_hint TEXT NOT NULL,
        estimated_tokens INTEGER NOT NULL,
        content TEXT NOT NULL,
        UNIQUE(text_id, chunk_index)
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS prompt_templates (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        purpose TEXT NOT NULL,
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS prompt_versions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        template_id INTEGER NOT NULL REFERENCES prompt_templates(id) ON DELETE RESTRICT,
        version INTEGER NOT NULL,
        name TEXT NOT NULL,
        purpose TEXT NOT NULL,
        content TEXT NOT NULL,
        author_note TEXT NOT NULL DEFAULT '',
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE(template_id, version)
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS parameter_sets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS parameter_versions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        set_id INTEGER NOT NULL REFERENCES parameter_sets(id) ON DELETE RESTRICT,
        version INTEGER NOT NULL,
        name TEXT NOT NULL,
        config_json TEXT NOT NULL,
        notes TEXT NOT NULL DEFAULT '',
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE(set_id, version)
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS model_routes (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        logical_name TEXT NOT NULL UNIQUE,
        provider TEXT NOT NULL,
        config_json TEXT NOT NULL,
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS jobs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        text_id INTEGER NOT NULL REFERENCES texts(id) ON DELETE RESTRICT,
        prompt_version_id INTEGER NOT NULL REFERENCES prompt_versions(id) ON DELETE RESTRICT,
        parameter_version_id INTEGER NOT NULL REFERENCES parameter_versions(id) ON DELETE RESTRICT,
        model_route_id INTEGER NOT NULL REFERENCES model_routes(id) ON DELETE RESTRICT,
        status TEXT NOT NULL,
        total_chunks INTEGER NOT NULL DEFAULT 0,
        processed_chunks INTEGER NOT NULL DEFAULT 0,
        total_batches INTEGER NOT NULL DEFAULT 0,
        completed_batches INTEGER NOT NULL DEFAULT 0,
        total_state_updates INTEGER NOT NULL DEFAULT 0,
        completed_state_updates INTEGER NOT NULL DEFAULT 0,
        current_error TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS job_events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        job_id INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
        level TEXT NOT NULL,
        message TEXT NOT NULL,
        created_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS batch_summaries (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        job_id INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
        text_id INTEGER NOT NULL REFERENCES texts(id) ON DELETE RESTRICT,
        batch_index INTEGER NOT NULL,
        chunk_start INTEGER NOT NULL,
        chunk_end INTEGER NOT NULL,
        prompt_version_id INTEGER NOT NULL REFERENCES prompt_versions(id) ON DELETE RESTRICT,
        parameter_version_id INTEGER NOT NULL REFERENCES parameter_versions(id) ON DELETE RESTRICT,
        schema_version INTEGER NOT NULL,
        model_route_id INTEGER NOT NULL REFERENCES model_routes(id) ON DELETE RESTRICT,
        request_started_at TEXT NOT NULL,
        request_ended_at TEXT NOT NULL,
        duration_ms INTEGER NOT NULL,
        prompt_tokens INTEGER,
        completion_tokens INTEGER,
        total_tokens INTEGER,
        json_parse_status TEXT NOT NULL,
        validation_status TEXT NOT NULL,
        cached INTEGER NOT NULL DEFAULT 0,
        content_hash TEXT NOT NULL,
        content_json TEXT NOT NULL,
        error TEXT,
        UNIQUE(job_id, batch_index)
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS artifacts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        artifact_type TEXT NOT NULL,
        source_table TEXT NOT NULL,
        source_id INTEGER NOT NULL,
        job_id INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
        text_id INTEGER NOT NULL REFERENCES texts(id) ON DELETE RESTRICT,
        input_range TEXT NOT NULL,
        prompt_version_id INTEGER REFERENCES prompt_versions(id) ON DELETE RESTRICT,
        parameter_version_id INTEGER REFERENCES parameter_versions(id) ON DELETE RESTRICT,
        schema_version INTEGER NOT NULL,
        model_route_id INTEGER REFERENCES model_routes(id) ON DELETE RESTRICT,
        json_parse_status TEXT NOT NULL,
        validation_status TEXT NOT NULL,
        content_hash TEXT NOT NULL,
        created_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS llm_requests (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        job_id INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
        artifact_type TEXT NOT NULL,
        prompt_version_id INTEGER NOT NULL REFERENCES prompt_versions(id) ON DELETE RESTRICT,
        parameter_version_id INTEGER NOT NULL REFERENCES parameter_versions(id) ON DELETE RESTRICT,
        model_route_id INTEGER NOT NULL REFERENCES model_routes(id) ON DELETE RESTRICT,
        input_range TEXT NOT NULL,
        started_at TEXT NOT NULL,
        ended_at TEXT,
        status TEXT NOT NULL,
        error TEXT,
        raw_response_excerpt TEXT
    )
    "#,
];

pub async fn init_db(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for migration in MIGRATIONS {
        pool.execute(*migration).await?;
    }

    sqlx::query(
        r#"
        INSERT OR IGNORE INTO model_routes (id, logical_name, provider, config_json, created_at)
        VALUES (1, 'mock-local', 'mock', '{"mode":"deterministic"}', datetime('now'))
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}
