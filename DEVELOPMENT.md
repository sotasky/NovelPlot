# NovelPlot 开发快速上手指南

## 1. 项目简介

NovelPlot 是一个面向长篇叙事文本的多端故事线整理工具。核心能力：

- 上传 `.txt` 小说文本
- 自动切块、批次调用 LLM 生成摘要
- 管理提示词版本和参数版本
- 追踪每个生成物的来源（提示词 + 参数 + 模型 + 文本范围）
- 导出 JSON / Markdown 报告

**技术栈**: Rust (Axum + SQLite) 后端 + React (Vite) 前端 + Tauri 2 桌面封装

## 2. 环境准备

### 后端

```powershell
# 需要 Rust 工具链 (rustup)
rustc --version

# 进入后端目录
cd backend

# 首次运行会自动下载依赖并编译
cargo run
```

后端启动后监听 `http://127.0.0.1:27789`，数据库文件 `novelplot.db` 会在首次运行时自动创建。

### 前端

```powershell
# 需要 Node.js 18+
node --version

# 安装依赖
npm install

# 启动开发服务器
npm run dev
```

前端启动后访问 `http://localhost:42817`，Vite 会自动将 `/api` 请求代理到后端。

### 同时启动

**终端 1** (后端):
```powershell
cd backend
cargo run
```

**终端 2** (前端):
```powershell
npm run dev
```

## 3. 前后端交互方式

### 3.1 请求流程

```
浏览器 (React)
    │
    │  fetch("/api/texts")
    │
    ▼
Vite Dev Server (localhost:42817)
    │
    │  代理规则: /api/* → http://127.0.0.1:27789
    │
    ▼
Rust Backend (localhost:27789)
    │
    │  Axum Router 匹配路由
    │  → Handler 函数
    │  → SQLx 查询 SQLite
    │  → JSON 响应
    │
    ▼
浏览器接收 JSON
```

### 3.2 API 基础地址

- **开发模式**: 前端直接请求 `/api/*`，由 Vite 代理
- **生产/Tauri**: 前端请求 `http://127.0.0.1:27789/api/*`
- **环境变量**: 可通过 `VITE_API_BASE_URL` 覆盖

### 3.3 前端 API 调用示例

```typescript
// src/main.tsx 中的 api() 辅助函数
const API_BASE_URL = import.meta.env.VITE_API_BASE_URL ?? "http://127.0.0.1:27789";

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && !(init.body instanceof FormData)) {
    headers.set("Content-Type", "application/json");
  }
  const response = await fetch(apiUrl(path), { ...init, headers });
  if (!response.ok) {
    const text = await response.text();
    throw new Error(text || `${response.status} ${response.statusText}`);
  }
  return response.json();
}

// 使用示例
const texts = await api<TextItem[]>("/api/texts");
const job = await api<Job>(`/api/jobs/${jobId}`, {
  method: "POST",
  body: JSON.stringify({ text_id: 1, parameter_version_id: 1 }),
});
```

## 4. API 接口详解

### 4.1 文本管理

#### 上传文本
```
POST /api/texts
Content-Type: multipart/form-data

Fields:
  file        (必填) .txt 文件
  title       (可选) 标题
  author      (可选) 作者
  tags        (可选) JSON 数组，如 ["奇幻", "修仙"]
  notes       (可选) 备注

Response: { "id": 1, "title": "...", "content_hash": "..." }
```

#### 文本列表
```
GET /api/texts?page=1&page_size=30

Response: TextListItem[]
{
  id: number,
  title: string,
  author: string | null,
  original_filename: string,
  size_bytes: number,
  char_count: number,
  content_hash: string,
  created_at: string
}
```

#### 文本详情
```
GET /api/texts/:id

Response: TextDetail (包含 notes, chunk_count)
```

### 4.2 LLM 供应商管理

#### 创建供应商
```
POST /api/llm-providers
Content-Type: application/json

{
  "name": "OpenAI",
  "base_url": "https://api.openai.com/v1",
  "api_key": "sk-xxx",
  "enabled": true,
  "models": [
    { "model_id": "gpt-4o", "max_tokens": 4096, "enabled": true }
  ]
}
```

#### 供应商列表
```
GET /api/llm-providers

Response: LlmProviderView[]
{
  id: number,
  name: string,
  base_url: string,
  api_key_set: boolean,  // 是否已设置 key（不返回明文）
  enabled: boolean,
  models: LlmModelView[]
}
```

#### 更新供应商
```
PUT /api/llm-providers/:id
{
  "name": "OpenAI",
  "base_url": "https://api.openai.com/v1",
  "api_key": "sk-new",    // 可选，不传则不更新
  "enabled": true
}
```

#### 添加模型
```
POST /api/llm-providers/:id/models
{
  "model_id": "gpt-4o-mini",
  "max_tokens": 2048,
  "enabled": true
}
```

#### 设为默认模型
```
POST /api/llm-models/:id/default
{
  "task_kind": "batch_summary"  // 或 "state_delta"
}
```

### 4.3 提示词管理

#### 创建提示词版本
```
POST /api/prompts
{
  "name": "自定义摘要提示词",
  "purpose": "batch_summary",
  "task_kind": "batch_summary",  // 可选，默认 batch_summary
  "system_prompt": "你是...",
  "user_prompt": "请阅读...",
  "author_note": "优化了摘要质量"
}

Response: PromptVersionView
{
  id: number,
  template_id: number,
  version: number,
  name: string,
  task_kind: string,
  source: "system" | "user",
  system_prompt: string,
  user_prompt: string,
  is_default: boolean,
  artifact_count: number
}
```

#### 从系统默认复制
```
POST /api/prompts/from-default
{
  "task_kind": "batch_summary",
  "name": "我的 batch_summary 提示词"
}
```

### 4.4 参数管理

#### 创建参数版本
```
POST /api/parameters
{
  "name": "高精度参数",
  "notes": "适合需要更细粒度切块的场景",
  "config": {
    "schema_version": 1,
    "chunk_target_chars": 2000,    // 目标切块字符数
    "chunk_overlap_chars": 100,    // 切块重叠字符数
    "batch_size": 10,              // 每批包含的 chunk 数
    "batch_overlap_chars": 500,    // 批次重叠字符数
    "enable_story_state": false,   // 是否启用全局状态维护
    "state_delta_batch_size": 5,   // 状态更新批次大小
    "output_format": "json",       // json / markdown / json+markdown
    "concurrency": 4,              // 并发数
    "retry": {
      "max_request_retries": 3,
      "max_json_retries": 3,
      "initial_backoff_ms": 5000
    },
    "rate_limit": {
      "enabled": true,
      "requests_per_minute": 20
    },
    "validation": {
      "require_json": true,
      "require_simplified_chinese_values": true
    },
    "chapter_rules": {
      "enabled": true,
      "patterns": [
        "第[零一二三四五六七八九十百千万\\d]+章",
        "Chapter\\s+\\d+"
      ]
    }
  }
}
```

#### 设为默认参数
```
POST /api/parameters/:id/default
```

### 4.5 任务管理

#### 创建任务
```
POST /api/jobs
{
  "text_id": 1,                          // 必填
  "prompt_version_id": null,             // 可选，null 使用默认
  "parameter_version_id": null,          // 可选，null 使用默认
  "model_route_id": null                 // 可选，null 使用默认
}

Response: { "id": 1, "status": "pending", ... }
```

#### 启动任务
```
POST /api/jobs/:id/start

Response: { "status": "running" }
```

#### 暂停任务
```
POST /api/jobs/:id/pause
```

#### 恢复任务
```
POST /api/jobs/:id/resume
```

#### 取消任务
```
POST /api/jobs/:id/cancel
```

#### 查看进度
```
GET /api/jobs/:id/progress

Response: JobProgress
{
  job: Job,
  percent_batches: number,     // 0.0 ~ 100.0
  latest_events: JobEvent[]
}
```

#### 任务列表
```
GET /api/jobs?page=1&page_size=30

Response: Job[]
{
  id: number,
  text_title: string,
  status: string,
  total_chunks: number,
  processed_chunks: number,
  total_batches: number,
  completed_batches: number,
  model_label: string,
  current_error: string | null
}
```

### 4.6 批次摘要

#### 任务的批次摘要列表
```
GET /api/jobs/:id/batch-summaries

Response: BatchSummaryView[]
{
  id: number,
  batch_index: number,
  chunk_start: number,
  chunk_end: number,
  schema_version: number,
  model_label: string,
  json_parse_status: string,
  validation_status: string,
  total_tokens: number | null,
  content: {            // LLM 生成的 JSON 内容
    summary: string,
    key_events: object[],
    character_state_changes: object[],
    open_threads: object[],
    resolved_threads: object[],
    discarded_filler: string
  }
}
```

#### 单个批次摘要详情
```
GET /api/batch-summaries/:id

Response: BatchSummaryView (同上，包含完整 content)
```

### 4.7 导出

#### 导出 JSON
```
GET /api/jobs/:id/export/json

Response: {
  generated_at: string,
  schema_version: 1,
  job: { ... },
  batch_summaries: [ ... ]
}
```

#### 导出 Markdown
```
GET /api/jobs/:id/export/markdown

Response: Markdown 文本（可直接下载）
```

## 5. 后端代码结构

```
backend/src/
├── main.rs          # 入口：启动 Axum 服务、初始化 DB
├── routes.rs        # 路由定义 + 所有 HTTP Handler
├── models.rs        # 数据模型（请求/响应结构体 + ParameterConfig）
├── db.rs            # 数据库初始化、迁移、种子数据
├── jobs.rs          # 任务执行引擎（核心业务逻辑）
├── llm.rs           # LLM 适配层（OpenAI 兼容 + Mock）
├── chunking.rs      # 文本切块逻辑
└── export.rs        # JSON/Markdown 导出逻辑
```

## 6. 前端代码结构

```
src/
├── main.tsx         # 单文件 SPA（所有组件、页面、API 调用）
├── styles.css       # 全局样式
└── vite-env.d.ts    # Vite 类型声明
```

**注意**: 当前前端为单文件架构，所有组件定义在 `main.tsx` 中。

## 7. 数据库文件

- 位置: `backend/novelplot.db`（SQLite）
- 首次运行自动创建
- 迁移: `db.rs` 中的 `MIGRATIONS` 数组定义建表语句
- 种子数据: 系统内置默认提示词（`batch_summary` 和 `state_delta`）

## 8. 运行测试

```powershell
cd backend
cargo test
```

当前测试覆盖:
- 文本切块逻辑 (`chunking.rs`)
- 批次摘要 JSON 校验 (`llm.rs`)

## 9. 常见开发场景

### 场景 1: 添加新的 LLM 供应商类型

1. 在 `backend/src/llm.rs` 中实现 `LlmProvider` trait
2. 在 `RoutedLlmProvider::summarize_batch` 中添加路由匹配
3. 在 `backend/src/models.rs` 中添加对应的配置结构体
4. 在 `backend/src/routes.rs` 中添加创建/更新路由

### 场景 2: 添加新的 API 端点

1. 在 `backend/src/routes.rs` 的 `router()` 函数中添加路由
2. 实现对应的 Handler 函数
3. 在 `src/main.tsx` 中添加对应的 API 调用和 UI 组件

### 场景 3: 修改数据库结构

1. 在 `backend/src/db.rs` 的 `MIGRATIONS` 中添加新表或 ALTER 语句
2. 更新 `models.rs` 中的对应结构体
3. 更新 `routes.rs` 中的查询逻辑

## 10. 环境变量

| 变量 | 默认值 | 说明 |
|------|--------|------|
| `DATABASE_URL` | `sqlite://novelplot.db` | SQLite 连接字符串 |
| `NOVELPLOT_BIND` | `127.0.0.1:27789` | 后端监听地址 |
| `VITE_API_BASE_URL` | `http://127.0.0.1:27789` | 前端 API 基础地址 |
| `RUST_LOG` | `novelplot_backend=debug,tower_http=info,axum=info` | 日志级别 |

## 11. 注意事项

1. **API Key 安全**: API Key 存储在 `llm_providers` 表中，API 响应中只返回 `api_key_set: true/false`，不会泄露明文。

2. **内容哈希**: 文本上传时计算 SHA-256 哈希，相同内容不会重复存储。

3. **任务可恢复**: 任务可在任意批次中断后恢复，已完成的批次不会重复处理。

4. **版本绑定**: 每个任务绑定创建时的提示词版本、参数版本和模型路由，修改后续版本不影响历史任务。

5. **Mock 模式**: 未配置真实 LLM 供应商时，系统使用内置 mock 适配器，可用于验证完整管线。
