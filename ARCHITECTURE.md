# NovelPlot 架构文档

## 1. 项目概述

NovelPlot 是面向长篇叙事文本的多端故事线整理工具。系统支持上传长篇小说或叙事文本，通过大语言模型进行分块压缩、批次摘要、全局故事状态维护，并提供可视化工作台查看处理进度、管理提示词和参数版本、追踪生成物血缘。

## 2. 技术栈

### 后端 (Backend)
- **语言**: Rust (edition 2021)
- **异步运行时**: Tokio (多线程)
- **HTTP 框架**: Axum 0.7 (支持 multipart)
- **数据库**: SQLite + SQLx 0.8 (运行时类型安全)
- **序列化**: serde + serde_json
- **HTTP 客户端**: reqwest 0.12 (rustls-tls)
- **日志追踪**: tracing + tracing-subscriber
- **错误处理**: anyhow + thiserror

### 前端 (Frontend)
- **框架**: React 18 + TypeScript
- **构建工具**: Vite 5
- **图标库**: lucide-react
- **样式**: 原生 CSS (无 UI 框架依赖)

### 桌面封装 (Desktop Shell)
- **框架**: Tauri 2
- **打包目标**: Windows / macOS / Linux
- **移动端**: 架构预留 Tauri mobile 适配能力

## 3. 系统架构图

```
┌─────────────────────────────────────────────────────────────────┐
│                         Tauri 2 Desktop                         │
│  ┌───────────────────────────────────────────────────────────┐  │
│  │                  React Frontend (SPA)                     │  │
│  │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐    │  │
│  │  │ 文本管理 │ │ 提示词   │ │ 参数版本 │ │ 任务管理 │    │  │
│  │  │          │ │ 版本管理 │ │          │ │          │    │  │
│  │  └────┬─────┘ └────┬─────┘ └────┬─────┘ └────┬─────┘    │  │
│  │       │            │            │            │            │  │
│  │       └────────────┴────────────┴────────────┘            │  │
│  │                         │ HTTP API                        │  │
│  └─────────────────────────┼─────────────────────────────────┘  │
└────────────────────────────┼────────────────────────────────────┘
                             │
                     ┌───────▼───────┐
                     │   Vite Proxy  │
                     │  /api → :27789│
                     └───────┬───────┘
                             │
┌────────────────────────────┼────────────────────────────────────┐
│                    Rust Backend (Axum)                          │
│  ┌─────────────────────────▼─────────────────────────────────┐  │
│  │                    Route Handler Layer                     │  │
│  │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐    │  │
│  │  │ /api/    │ │ /api/    │ │ /api/    │ │ /api/    │    │  │
│  │  │ texts    │ │ prompts  │ │ jobs     │ │ llm-     │    │  │
│  │  │          │ │          │ │          │ │ providers│    │  │
│  │  └────┬─────┘ └────┬─────┘ └────┬─────┘ └────┬─────┘    │  │
│  │       │            │            │            │            │  │
│  │       └────────────┴─────┬──────┴────────────┘            │  │
│  │                          │                                │  │
│  │  ┌───────────────────────▼───────────────────────────┐    │  │
│  │  │              Business Logic Layer                  │    │  │
│  │  │  ┌──────────┐ ┌──────────┐ ┌──────────┐         │    │  │
│  │  │  │ chunking │ │ jobs     │ │ llm      │         │    │  │
│  │  │  │ 文本切块 │ │ 任务执行 │ │ LLM 适配 │         │    │  │
│  │  │  └────┬─────┘ └────┬─────┘ └────┬─────┘         │    │  │
│  │  │       │            │            │                 │    │  │
│  │  │       └────────────┴─────┬──────┘                 │    │  │
│  │  └──────────────────────────┼────────────────────────┘    │  │
│  │                             │                             │  │
│  │  ┌──────────────────────────▼────────────────────────┐    │  │
│  │  │            Data Access Layer (SQLx)                │    │  │
│  │  │  ┌──────────┐ ┌──────────┐ ┌──────────┐         │    │  │
│  │  │  │ db.rs    │ │ models.rs│ │ export.rs│         │    │  │
│  │  │  │ 迁移/种子 │ │ 数据模型 │ │ 导出逻辑 │         │    │  │
│  │  │  └──────────┘ └──────────┘ └──────────┘         │    │  │
│  │  └──────────────────────────┬────────────────────────┘    │  │
│  │                             │                             │  │
│  │  ┌──────────────────────────▼────────────────────────┐    │  │
│  │  │              SQLite Database                       │    │  │
│  │  │  novelplot.db                                     │    │  │
│  │  └──────────────────────────────────────────────────┘    │  │
│  └──────────────────────────────────────────────────────────┘  │
└────────────────────────────────────────────────────────────────┘
```

## 4. 核心模块说明

### 4.1 文本切块模块 (`chunking.rs`)

负责将原始文本按目标字符数切分为 chunk，同时支持章节边界检测。

**核心逻辑**:
- 按 `chunk_target_chars` 目标大小切分
- 在切分点附近寻找句子/段落边界（换行、句号、问号、感叹号）
- 章节标题检测：支持正则模式匹配（中文数字章、英文 Chapter 等）
- 每个 chunk 记录章节提示 (`chapter_hint`)
- Token 估算：字符数 / 1.8 向上取整

### 4.2 任务执行模块 (`jobs.rs`)

管理任务的生命周期：创建、启动、暂停、恢复、取消。

**执行流程**:
1. 从数据库加载任务配置（文本、提示词、参数、模型路由）
2. 确保文本已切块（调用 `ensure_chunks`）
3. 按 `batch_size` 将 chunks 组装为批次
4. 逐批次调用 LLM 生成摘要
5. 每批次完成后更新进度、记录事件
6. 所有批次完成后标记任务状态为 `completed`

**可恢复性**:
- 每个批次完成后立即持久化结果
- 恢复任务时跳过已存在的批次（基于 `job_id + batch_index` 唯一性）
- 任务状态检查点：每个批次处理前检查任务是否仍在运行

### 4.3 LLM 适配模块 (`llm.rs`)

抽象 LLM 供应商为 `LlmProvider` trait，支持多路由。

**当前支持**:
- `openai-compatible`: OpenAI 兼容格式（Chat Completions API）
- `mock-local`: 内置 mock 适配器，用于验证管线、恢复、血缘和导出

**路由机制**:
- `model_routes` 表存储路由配置（logical_name + config_json）
- `RoutedLlmProvider` 根据 route_id 动态选择供应商
- 支持运行时切换供应商，无需重启服务

### 4.4 数据库模块 (`db.rs`)

管理 SQLite 数据库初始化、迁移和种子数据。

**迁移策略**:
- 使用 `PRAGMA foreign_keys = ON`
- 增量式表结构迁移（检查列是否存在后添加）
- 内置默认提示词种子数据（`batch_summary` 和 `state_delta` 任务类型）

### 4.5 导出模块 (`export.rs`)

支持按任务导出处理结果。

**导出格式**:
- **JSON**: 包含任务元数据 + 所有批次摘要的完整结构化数据
- **Markdown**: 人类可读的任务报告，包含批次摘要和血缘信息

## 5. 数据模型

### 5.1 核心表结构

```
texts                    # 文本库
├── id, title, author, tags, notes
├── original_filename, size_bytes, format, encoding, char_count
├── content_hash (UNIQUE), archived, created_at, content

text_chunks              # 文本切块
├── id, text_id (FK→texts), chunk_index
├── start_char, end_char, chapter_hint
├── estimated_tokens, content
└── UNIQUE(text_id, chunk_index)

prompt_templates         # 提示词模板
├── id, name, purpose, disabled, created_at

prompt_versions          # 提示词版本
├── id, template_id (FK→prompt_templates), version
├── name, purpose, content, author_note
├── disabled, created_at, updated_at
├── task_kind, source (system/user)
├── system_prompt, user_prompt, is_default
└── UNIQUE(template_id, version)

parameter_sets           # 参数集
├── id, name, disabled, created_at

parameter_versions       # 参数版本
├── id, set_id (FK→parameter_sets), version
├── name, config_json (ParameterConfig), notes
├── is_default, disabled, created_at, updated_at
└── UNIQUE(set_id, version)

llm_providers            # LLM 供应商配置
├── id, name (UNIQUE), base_url, api_key
├── enabled, created_at, updated_at

llm_models               # LLM 模型配置
├── id, provider_id (FK→llm_providers), model_id
├── max_tokens, enabled, model_route_id
├── created_at, updated_at
└── UNIQUE(provider_id, model_id)

model_routes             # 模型路由
├── id, logical_name (UNIQUE), provider
├── config_json, disabled, created_at

jobs                     # 处理任务
├── id, text_id (FK→texts), prompt_version_id (FK)
├── parameter_version_id (FK), model_route_id (FK)
├── status (pending/running/paused/completed/failed/canceled)
├── total_chunks, processed_chunks
├── total_batches, completed_batches
├── total_state_updates, completed_state_updates
├── current_error, created_at, updated_at

job_events               # 任务事件日志
├── id, job_id (FK→jobs), level, message, created_at

batch_summaries          # 批次摘要
├── id, job_id (FK→jobs), text_id (FK→texts)
├── batch_index, chunk_start, chunk_end
├── prompt_version_id, parameter_version_id
├── schema_version, model_route_id
├── request_started_at, request_ended_at, duration_ms
├── prompt_tokens, completion_tokens, total_tokens
├── json_parse_status, validation_status
├── cached, content_hash, content_json, error

artifacts                # 生成物血缘
├── id, artifact_type, source_table, source_id
├── job_id, text_id, input_range
├── prompt_version_id, parameter_version_id
├── schema_version, model_route_id
├── json_parse_status, validation_status
├── content_hash, created_at

llm_requests             # LLM 请求记录
├── id, job_id, batch_index, model_route_id
├── request_started_at, ended_at, status
├── request_payload, raw_response_excerpt
├── prompt_tokens, completion_tokens, error
```

### 5.2 关键数据关系

```
texts ─────────┬──────────────────────────────────────────┐
               │                                          │
               ▼                                          ▼
text_chunks              jobs ──────────────────────────► artifacts
  (切块结果)               │                              (生成物血缘)
                          │
                          ├──► batch_summaries (批次摘要)
                          │
                          ├──► job_events (事件日志)
                          │
                          └──► llm_requests (请求记录)

prompt_versions ◄──────────┐
                           │
parameter_versions ◄───────┤
                           │
model_routes ◄─────────────┴──── jobs (任务配置引用)
```

## 6. 任务处理流程

### 6.1 完整任务生命周期

```
用户上传文本 (.txt)
       │
       ▼
┌──────────────┐
│ POST /api/   │  multipart 上传
│ texts        │  → 记录文件元数据、内容哈希
└──────┬───────┘  → 原始文本存入 texts.content
       │
       ▼
┌──────────────┐
│ POST /api/   │  创建任务
│ jobs         │  → 引用 text_id, prompt_version_id,
└──────┬───────┘    parameter_version_id, model_route_id
       │
       ▼
┌──────────────┐
│ POST /api/   │  启动/恢复任务
│ jobs/:id/    │  → 异步执行 run_job()
│ start        │  → 状态: pending → running
└──────┬───────┘
       │
       ▼
┌──────────────────────────────────────────────────────┐
│                   Job Execution Loop                  │
│                                                      │
│  1. 加载配置                                          │
│     ├── texts.content (原始文本)                      │
│     ├── prompt_versions (system_prompt + user_prompt) │
│     ├── parameter_versions.config_json (切块/批次参数) │
│     └── model_routes (LLM 供应商路由)                  │
│                                                      │
│  2. 文本切块 (ensure_chunks)                          │
│     ├── 按 chunk_target_chars 目标大小切分             │
│     ├── 章节边界检测                                   │
│     └── 存入 text_chunks 表                           │
│                                                      │
│  3. 组装批次                                          │
│     └── 按 batch_size 分组 chunks → batches           │
│                                                      │
│  4. 逐批次处理                                        │
│     ├── 检查任务状态 (is_job_running)                  │
│     ├── 跳过已存在批次 (batch_exists)                  │
│     ├── 构建 LLM 请求                                 │
│     │   ├── system_prompt + user_prompt               │
│     │   └── chunk 文本拼接                             │
│     ├── 调用 LLM (openai-compatible / mock)           │
│     ├── 解析响应 + JSON 校验                           │
│     ├── 持久化 batch_summaries + artifacts            │
│     ├── 记录 llm_requests                             │
│     └── 更新 job 进度                                  │
│                                                      │
│  5. 所有批次完成                                       │
│     └── 状态: running → completed                     │
└──────────────────────────────────────────────────────┘
       │
       ▼
┌──────────────┐
│ GET /api/    │  查看批次摘要列表
│ jobs/:id/    │  → 按 batch_index 排序
│ batch-       │  → 每个批次包含 summary, key_events,
│ summaries    │    character_state_changes 等
└──────┬───────┘
       │
       ▼
┌──────────────┐
│ GET /api/    │  导出结果
│ jobs/:id/    │  → JSON: 完整结构化数据
│ export/      │  → Markdown: 人类可读报告
│ json|markdown│
└──────────────┘
```

### 6.2 任务状态机

```
                    ┌─────────┐
                    │ pending │
                    └────┬────┘
                         │ start_job()
                         ▼
                    ┌─────────┐
         ┌──────── │ running │ ◄────────┐
         │         └────┬────┘          │
         │              │               │
    pause_job()    finish/error     resume_job()
         │              │               │
         ▼              ▼               │
    ┌─────────┐  ┌───────────┐         │
    │ paused  │  │ completed │         │
    └────┬────┘  │  /failed  │         │
         │       └───────────┘         │
         └─────────────────────────────┘

         cancel_job()
    ┌──────────────────────────────────┐
    │  任何状态 ──────────► canceled   │
    └──────────────────────────────────┘
```

### 6.3 任务可恢复性设计

```
任务中断/暂停
       │
       ▼
任务恢复 (resume_job)
       │
       ├── 加载已完成的 batch_summaries
       │   └── SELECT COUNT(*) FROM batch_summaries WHERE job_id = ?
       │
       ├── 确定已完成批次集合
       │   └── completed_batches = {batch_index | exists in batch_summaries}
       │
       └── 逐批次处理
           ├── batch_exists(job_id, batch_index)?
           │   ├── YES → 跳过，update_progress()
           │   └── NO  → 执行 LLM 调用，持久化结果
           │
           └── 每批次完成后检查 is_job_running()
               ├── YES → 继续
               └── NO  → 停止，等待下次恢复
```

## 7. API 路由架构

### 7.1 路由总览

```
/api/health                          GET    健康检查

/api/texts                           GET    文本列表 (分页)
/api/texts                           POST   上传文本 (multipart)
/api/texts/:id                       GET    文本详情

/api/prompts                         GET    提示词版本列表
/api/prompts                         POST   创建提示词版本
/api/prompts/:id                     GET    提示词版本详情
/api/prompts/from-default            POST   从系统默认复制提示词
/api/prompt-defaults                 GET    系统默认提示词列表

/api/parameters                      GET    参数版本列表
/api/parameters                      POST   创建参数版本
/api/parameters/:id                  GET    参数版本详情
/api/parameters/:id                  PUT    更新参数版本
/api/parameters/:id/default          POST   设为默认参数

/api/llm-providers                   GET    LLM 供应商列表
/api/llm-providers                   POST   创建 LLM 供应商
/api/llm-providers/:id               PUT    更新 LLM 供应商
/api/llm-providers/:id               DELETE 删除 LLM 供应商
/api/llm-providers/:id/models        POST   添加模型
/api/llm-models/:id                  PUT    更新模型
/api/llm-models/:id                  DELETE 删除模型
/api/llm-models/:id/default          POST   设为默认模型

/api/jobs                            GET    任务列表
/api/jobs                            POST   创建任务
/api/jobs/:id                        GET    任务详情
/api/jobs/:id                        DELETE 删除任务
/api/jobs/:id/start                  POST   启动/恢复任务
/api/jobs/:id/resume                 POST   恢复任务
/api/jobs/:id/pause                  POST   暂停任务
/api/jobs/:id/cancel                 POST   取消任务
/api/jobs/:id/progress               GET    任务进度 + 最近事件
/api/jobs/:id/batch-summaries        GET    任务批次摘要列表
/api/jobs/:id/export/json            GET    导出 JSON
/api/jobs/:id/export/markdown        GET    导出 Markdown

/api/batch-summaries/:id             GET    批次摘要详情
/api/artifacts/:id                   GET    生成物血缘详情
```

## 8. 前端架构

### 8.1 应用结构

```
src/
├── main.tsx          # 应用入口，包含所有组件和页面逻辑
├── styles.css        # 全局样式
└── vite-env.d.ts     # Vite 类型声明
```

### 8.2 页面/视图划分

| 视图 | 功能 |
|------|------|
| **文本管理** | 上传 .txt 文件、查看文本列表、文本详情 |
| **提示词管理** | 查看/创建/编辑提示词版本、系统默认 vs 用户自定义 |
| **参数管理** | 查看/创建/编辑参数版本、配置切块和批次参数 |
| **LLM 供应商** | 配置 OpenAI 兼容供应商、管理模型列表 |
| **任务管理** | 创建任务、启动/暂停/恢复/取消、查看进度和事件 |
| **Batch Summary** | 按批次查看摘要列表和详情、查看血缘信息 |
| **导出** | 按任务导出 JSON 或 Markdown |

### 8.3 前端状态管理

- 使用 React useState 管理各页面状态
- 通过 `api()` 辅助函数调用后端 API
- API 基础地址：`http://127.0.0.1:27789`（通过环境变量 `VITE_API_BASE_URL` 可覆盖）
- Vite 开发服务器将 `/api` 代理到后端地址

## 9. 通信架构

### 9.1 开发模式

```
浏览器 (localhost:42817)
    │
    │  Vite Dev Server
    │  (React HMR + Proxy)
    │
    │  /api/* → http://127.0.0.1:27789
    │
    ▼
Rust Backend (localhost:27789)
    │
    │  SQLite
    │
    ▼
novelplot.db
```

### 9.2 桌面模式 (Tauri)

```
Tauri Webview
    │
    │  前端打包资源 (dist/)
    │
    │  /api/* → http://127.0.0.1:27789
    │  (Tauri 进程内启动后端)
    │
    ▼
Rust Backend
    │
    │  SQLite
    │
    ▼
novelplot.db
```

## 10. 关键设计决策

1. **单进程后端**: 后端作为独立 HTTP 服务运行，支持开发和生产环境复用同一套代码。

2. **SQLite 作为唯一存储**: 无需外部数据库依赖，适合桌面应用场景。通过 SQLx 的运行时类型检查保证查询安全。

3. **内容哈希去重**: 文本上传时计算 SHA-256 哈希，相同内容不重复存储。

4. **版本化引用**: 任务绑定特定版本的提示词、参数和模型路由，确保可追溯性。

5. **批量持久化**: 每个批次完成后立即写入数据库，支持任务随时中断和恢复。

6. **供应商抽象**: LLM 供应商通过 trait 抽象，新增供应商只需实现 `LlmProvider` trait。

7. **Mock 验证管线**: 内置 mock 适配器用于验证任务恢复、血缘追踪和导出逻辑，无需真实 API key 即可测试。
