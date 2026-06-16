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
        is_default INTEGER NOT NULL DEFAULT 0,
        disabled INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE(set_id, version)
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS llm_providers (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL UNIQUE,
        base_url TEXT NOT NULL,
        api_key TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS llm_models (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider_id INTEGER NOT NULL REFERENCES llm_providers(id) ON DELETE CASCADE,
        model_id TEXT NOT NULL,
        max_tokens INTEGER NOT NULL,
        max_context_size INTEGER NOT NULL DEFAULT 8192,
        enabled INTEGER NOT NULL DEFAULT 1,
        model_route_id INTEGER REFERENCES model_routes(id) ON DELETE SET NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE(provider_id, model_id)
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
    CREATE TABLE IF NOT EXISTS chapter_rules (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        pattern TEXT NOT NULL UNIQUE,
        enabled INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )
    "#,
    r#"
    CREATE TABLE IF NOT EXISTS text_split_settings (
        text_id INTEGER PRIMARY KEY REFERENCES texts(id) ON DELETE CASCADE,
        config_json TEXT NOT NULL,
        updated_at TEXT NOT NULL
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
        input_token_limit INTEGER NOT NULL DEFAULT 8192,
        split_config_json TEXT NOT NULL DEFAULT '{}',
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

    pool.execute("DROP TABLE IF EXISTS text_chunks").await?;

    ensure_column(
        pool,
        "prompt_versions",
        "task_kind",
        "TEXT NOT NULL DEFAULT 'batch_summary'",
    )
    .await?;
    ensure_column(
        pool,
        "parameter_versions",
        "is_default",
        "INTEGER NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "prompt_versions",
        "source",
        "TEXT NOT NULL DEFAULT 'user'",
    )
    .await?;
    ensure_column(
        pool,
        "prompt_versions",
        "system_prompt",
        "TEXT NOT NULL DEFAULT ''",
    )
    .await?;
    ensure_column(
        pool,
        "prompt_versions",
        "user_prompt",
        "TEXT NOT NULL DEFAULT ''",
    )
    .await?;
    ensure_column(
        pool,
        "prompt_versions",
        "is_default",
        "INTEGER NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "llm_models",
        "max_context_size",
        "INTEGER NOT NULL DEFAULT 8192",
    )
    .await?;
    ensure_column(
        pool,
        "jobs",
        "input_token_limit",
        "INTEGER NOT NULL DEFAULT 8192",
    )
    .await?;
    ensure_column(
        pool,
        "jobs",
        "split_config_json",
        "TEXT NOT NULL DEFAULT '{}'",
    )
    .await?;
    ensure_column(
        pool,
        "llm_models",
        "default_batch_summary",
        "INTEGER NOT NULL DEFAULT 0",
    )
    .await?;
    ensure_column(
        pool,
        "llm_models",
        "default_state_delta",
        "INTEGER NOT NULL DEFAULT 0",
    )
    .await?;

    sqlx::query(
        r#"
        INSERT OR IGNORE INTO model_routes (id, logical_name, provider, config_json, created_at)
        VALUES (1, 'mock-local', 'mock', '{"mode":"deterministic"}', datetime('now'))
        "#,
    )
    .execute(pool)
    .await?;

    seed_builtin_prompt(
        pool,
        "batch_summary",
        "系统默认：Batch Summary",
        BATCH_SUMMARY_SYSTEM_PROMPT,
        BATCH_SUMMARY_USER_PROMPT,
    )
    .await?;
    seed_builtin_prompt(
        pool,
        "state_delta",
        "系统默认：State Delta",
        STATE_DELTA_SYSTEM_PROMPT,
        STATE_DELTA_USER_PROMPT,
    )
    .await?;
    seed_default_chapter_rules(pool).await?;

    sqlx::query(
        r#"
        UPDATE parameter_versions
        SET is_default = 1
        WHERE id = (
            SELECT id FROM parameter_versions
            WHERE disabled = 0
            ORDER BY id DESC
            LIMIT 1
        )
          AND NOT EXISTS (SELECT 1 FROM parameter_versions WHERE is_default = 1)
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn ensure_column(
    pool: &SqlitePool,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), sqlx::Error> {
    let rows = sqlx::query(&format!("PRAGMA table_info({table})"))
        .fetch_all(pool)
        .await?;
    let exists = rows.iter().any(|row| {
        use sqlx::Row;
        row.get::<String, _>("name") == column
    });
    if !exists {
        pool.execute(format!("ALTER TABLE {table} ADD COLUMN {column} {definition}").as_str())
            .await?;
    }
    Ok(())
}

async fn seed_default_chapter_rules(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let defaults = [
        ("中文章标题", r"第[零一二三四五六七八九十百千万\d]+章"),
        ("中文节标题", r"第[零一二三四五六七八九十百千万\d]+节"),
        ("英文 Chapter", r"Chapter\s+\d+"),
        ("英文大写 CHAPTER", r"CHAPTER\s+\d+"),
        ("开篇", "开篇"),
        ("开头", "开头"),
    ];
    for (name, pattern) in defaults {
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO chapter_rules (name, pattern, enabled, created_at, updated_at)
            VALUES (?, ?, 1, datetime('now'), datetime('now'))
            "#,
        )
        .bind(name)
        .bind(pattern)
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn seed_builtin_prompt(
    pool: &SqlitePool,
    task_kind: &str,
    name: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<(), sqlx::Error> {
    let existing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM prompt_versions WHERE task_kind = ? AND source = 'system' AND is_default = 1",
    )
    .bind(task_kind)
    .fetch_one(pool)
    .await?;
    if existing > 0 {
        return Ok(());
    }

    let mut tx = pool.begin().await?;
    let template_id = sqlx::query(
        "INSERT INTO prompt_templates (name, purpose, created_at) VALUES (?, ?, datetime('now'))",
    )
    .bind(name)
    .bind(task_kind)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    let content = format!("{system_prompt}\n\n---\n\n{user_prompt}");
    sqlx::query(
        r#"
        INSERT INTO prompt_versions
            (template_id, version, name, purpose, content, author_note, created_at, updated_at,
             task_kind, source, system_prompt, user_prompt, is_default)
        VALUES (?, 1, ?, ?, ?, 'NovelPlot 1.1 built-in default', datetime('now'), datetime('now'),
                ?, 'system', ?, ?, 1)
        "#,
    )
    .bind(template_id)
    .bind(name)
    .bind(task_kind)
    .bind(content)
    .bind(task_kind)
    .bind(system_prompt)
    .bind(user_prompt)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

const BATCH_SUMMARY_SYSTEM_PROMPT: &str = r#"你是中文长篇网文剧情压缩助手。
目标是降维压缩，而不是结构化扩写。
只保留会影响后续剧情理解的信息。
重复描写、寒暄、赶路、氛围铺垫、无新信息对话和水文应压缩或丢弃。
不编造原文没有的信息。
输出必须是合法 JSON object。
JSON key 使用指定英文 key，所有字符串值必须使用简体中文。
人物、势力、地点、物品名称保留原文中文名。"#;

const BATCH_SUMMARY_USER_PROMPT: &str = r#"请阅读输入 chunk，输出一个 JSON 对象，至少包含：
- summary
- key_events
- character_state_changes
- open_threads
- resolved_threads
- discarded_filler

要求：
- summary 必须具备叙事可读性，不能写成元说明式开头。
- 不使用“本片段围绕……”“本批次主要讲述……”“剧情聚焦于……”等元话术。
- key_events 只记录真正影响后续理解的事件。
- character_state_changes 只记录目标、立场、关系、处境、能力暴露或重要决定的变化。
- open_threads / resolved_threads 只记录值得后续追踪的伏笔或回收内容。
- discarded_filler 用一句话概括被压缩或丢弃的水文。"#;

const STATE_DELTA_SYSTEM_PROMPT: &str = r#"你是中文长篇网文剧情压缩助手。
输出语言与命名规则与 batch_summary 一致。
输出必须是合法 JSON object。
JSON key 使用指定英文 key，所有字符串值必须使用简体中文。
人物、势力、地点、物品名称保留原文中文名。
不编造原文没有的信息。"#;

const STATE_DELTA_USER_PROMPT: &str = r#"请根据一组 batch summary 输出 Story State 增量 JSON，至少包含：
- main_plot_append
- timeline_append
- upsert_characters
- foreshadowing_open_append
- foreshadowing_resolve
- filler_log_append

要求：
- 不输出完整 Story State，只输出追加或更新的增量。
- 维护一份轻量的全书剧情记忆，不扩展成百科或知识图谱。
- main_plot_append 直接写人物行动、冲突与结果，不能写成“本次状态更新记录……”。
- timeline_append 只追加关键剧情事件。
- upsert_characters 只更新出现明确状态变化的人物。
- foreshadowing_open_append / foreshadowing_resolve 只处理值得后续追踪的悬念或回收。
- filler_log_append 只用一句话记录被丢弃的水文。"#;
