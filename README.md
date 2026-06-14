# NovelPlot

NovelPlot 是面向长篇叙事文本的故事线整理工作台。当前实现聚焦第一阶段验收范围：上传 `.txt`、创建提示词版本和参数版本、创建并启动可恢复任务、生成 batch summaries、记录生成物血缘，并导出 JSON/Markdown。

## 架构

- `backend/`：Rust + Tokio + Axum + SQLite。核心业务、任务恢复、切块、LLM 适配器、血缘追踪和导出都在这里。
- `src/`：Vite + React + TypeScript 工作台。通过 HTTP API 调用后端。
- `src-tauri/`：Tauri 2 桌面封装骨架，后续可以把同一前端和后端能力封装为桌面应用。

## 当前能力

- 文本库：上传 UTF-8 `.txt`，记录文件名、大小、字符数、哈希和去重结果。
- 提示词版本：创建可追踪的 batch summary 提示词版本。
- 参数版本：创建可追踪的处理参数版本，参数以 JSON 持久化。
- 任务：创建、启动、暂停、恢复；恢复时跳过已保存且校验通过的 batch summary。
- 生成物：保存 prompt version、parameter version、model route、chunk 范围、token 估算、JSON/校验状态和内容哈希。
- 导出：按任务导出 JSON 和 Markdown。
- LLM：当前内置 `mock-local` 适配器，用于验证管线、恢复、血缘和导出；真实供应商应作为新的 `LlmProvider` 实现接入。

## 本地运行

先启动后端：

```powershell
cd backend
cargo run
```

再启动前端：

```powershell
npm install
npm run dev
```

前端默认访问 `http://localhost:5173`，Vite 会把 `/api` 代理到 `http://127.0.0.1:27789`。

## API 概览

- `POST /api/texts`：multipart 上传文本。
- `GET /api/texts`、`GET /api/texts/:id`：文本列表和详情。
- `POST /api/prompts`、`GET /api/prompts`、`GET /api/prompts/:id`：提示词版本。
- `POST /api/parameters`、`GET /api/parameters`、`GET /api/parameters/:id`：参数版本。
- `POST /api/jobs`、`GET /api/jobs`、`GET /api/jobs/:id`：任务。
- `POST /api/jobs/:id/start`、`/resume`、`/pause`、`/cancel`：任务控制。
- `GET /api/jobs/:id/progress`：进度和最近事件。
- `GET /api/jobs/:id/batch-summaries`、`GET /api/batch-summaries/:id`：批次摘要。
- `GET /api/artifacts/:id`：生成物血缘。
- `GET /api/jobs/:id/export/json`、`/markdown`：导出。

## 测试

后端包含切块和 JSON schema 基础校验的单元测试：

```powershell
cd backend
cargo test
```

## 后续阶段

- 接入真实 LLM provider，并把 API key 放到本地安全配置，不写入生成物。
- 实现 story state delta 和全局 story state snapshot。
- 增加提示词/参数复制、禁用、引用查询和指定 batch 重跑。
- 增加任务归档包导出。
- 完成 Tauri 后端生命周期管理和桌面打包。
