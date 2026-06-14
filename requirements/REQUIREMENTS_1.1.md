# REQUIREMENTS_1.1.md

本文件以增量方式记录 NovelPlot / StoryLedger 1.1 的新增需求，仅补充 `REQUIREMENTS_1.0.md` 尚未覆盖的内容。  
1.0 已定义的目标、多端架构、数据模型、任务流程、导出、离线查看等要求继续有效，本文不再重复。

---

## 1.1 版本范围

1.1 的新增重点：

1. 前后端新增 LLM 厂商配置能力，当前只支持 OpenAI 兼容格式。
2. 任务级别 LLM Prompt 可配置，并把当前实现中的默认 Prompt 作为基准默认值。
3. 前端新增 Batch Summary 标签页。

---

## 1. LLM 厂商配置（OpenAI 兼容）

### 1.1 后端能力

后端需要新增独立的厂商配置管理能力，支持：

- 新增/编辑/删除一个 LLM 厂商配置。
- 每个厂商至少包含：
  - 厂商名称
  - 接口地址（`base_url`）
  - API Key
  - 是否启用
  - 该厂商下的模型列表
- 每个模型至少包含：
  - 模型 ID
  - 最大输出长度（`max_tokens`）
  - 是否启用
- 当前版本只需要支持 **OpenAI 兼容格式**：
  - 请求协议兼容 OpenAI Chat Completions。
  - API Key 与 `base_url` 由厂商配置提供。
  - 不要求在 1.1 中实现非 OpenAI 兼容的专属协议。

### 1.2 前端能力

前端需要新增厂商配置页面或配置区域，至少支持：

- 查看已有厂商列表
- 新增厂商
- 编辑厂商与模型信息
- 启用/禁用厂商
- 启用/禁用某个模型
- 校验必填项（例如名称、接口地址、API Key）

### 1.3 数据约束

- 厂商配置必须保存为可持久化配置。
- 任务运行时应能读取并使用最新厂商配置，而不是只能依赖手工改文件。
- API Key 的展示与存储需遵循 1.0 中的安全要求：不在日志、生成物、导出包中泄露。

---

## 2. 任务 Prompt 可配置

### 2.1 总体要求

1.1 需要支持按任务管理 Prompt，而不是把 Prompt 硬编码在业务逻辑中。

每个任务应支持：

- 查看当前使用的 Prompt
- 编辑 Prompt
- 保存 Prompt 版本
- 至少提供“恢复默认 Prompt”能力

### 2.2 当前需要支持的任务

根据当前代码与配置，系统当前存在以下与 LLM 直接相关的任务：

#### 2.2.1 `batch_summary`

用途：对一批原始 chunk 进行压缩式剧情摘要。

当前默认系统 Prompt 要求：

- 以中文长篇网文剧情压缩助手身份输出。
- 目标是降维压缩，而不是结构化扩写。
- 只保留会影响后续剧情理解的信息。
- 重复描写、寒暄、赶路、氛围铺垫、无新信息对话和水文应压缩或丢弃。
- 不编造原文没有的信息。
- 输出 JSON key 使用指定英文 key，所有字符串值必须使用简体中文。
- 人物、势力、地点、物品名称保留原文中文名。

当前默认用户 Prompt 要求模型输出一个 JSON 对象，至少包含：

- `summary`
- `key_events`
- `character_state_changes`
- `open_threads`
- `resolved_threads`
- `discarded_filler`

并且要求：

- `summary` 必须具备叙事可读性，不能写成元说明式开头。
- 不使用“本片段围绕……”“本批次主要讲述……”“剧情聚焦于……”等元话术。
- `key_events` 只记录真正影响后续理解的事件。
- `character_state_changes` 只记录目标、立场、关系、处境、能力暴露或重要决定的变化。
- `open_threads` / `resolved_threads` 只记录值得后续追踪的伏笔或回收内容。
- `discarded_filler` 用一句话概括被压缩或丢弃的水文。

#### 2.2.2 `state_delta`

用途：根据一组 batch summary 更新全局 Story State 增量。

当前默认系统 Prompt 同样要求：

- 以中文长篇网文剧情压缩助手身份输出。
- 输出语言与命名规则与 `batch_summary` 一致。

当前默认用户 Prompt 要求模型输出增量 JSON，至少包含：

- `main_plot_append`
- `timeline_append`
- `upsert_characters`
- `foreshadowing_open_append`
- `foreshadowing_resolve`
- `filler_log_append`

并且要求：

- 不输出完整 Story State，只输出追加或更新的增量。
- 维护一份轻量的全书剧情记忆，不扩展成百科或知识图谱。
- `main_plot_append` 直接写人物行动、冲突与结果，不能写成“本次状态更新记录……”。
- `timeline_append` 只追加关键剧情事件。
- `upsert_characters` 只更新出现明确状态变化的人物。
- `foreshadowing_open_append` / `foreshadowing_resolve` 只处理值得后续追踪的悬念或回收。
- `filler_log_append` 只用一句话记录被丢弃的水文。

### 2.3 Prompt 配置与默认值规则

- 当前上述 Prompt 内容应作为 1.1 的系统内置默认 Prompt。
- 用户可基于默认 Prompt 创建新的 Prompt 版本。
- 每次任务运行时，应记录实际使用的 Prompt 版本或 Prompt 快照。
- 已生成产物不得只记录模型名称，而忽略所用 Prompt 版本。
- 若任务 Prompt 为空，应使用系统默认 Prompt，而不是直接把空 Prompt 发给模型。

### 2.4 Prompt 编辑体验

前端至少要能：

- 按任务查看默认 Prompt
- 编辑并保存自定义 Prompt
- 区分“系统默认”与“用户自定义”
- 在任务配置中选择使用哪套 Prompt

---

## 3. 前端 Batch Summary 标签页

### 3.1 目标

前端需要新增一个专门用于查看小说 Batch Summary 的标签页，而不是只依赖通用列表或弹窗间接查看。

### 3.2 列表要求

该标签页至少支持：

- 按批次顺序展示 batch summary 列表
- 显示关键摘要字段，例如：
  - `batch_index`
  - `chunk_range`
  - `chapters`
  - `summary`
- 显示生成状态，例如：
  - 已完成
  - 有解析错误
  - 是否已纳入后续 state 更新

### 3.3 详情要求

点击某个 batch summary 后，应能查看更完整信息，至少包括：

- `summary`
- `key_events`
- `character_state_changes`
- `open_threads`
- `resolved_threads`
- `discarded_filler`
- `_llm`
- `chunk_range`、`chapters`、`schema_version`

### 3.4 关联信息要求

Batch Summary 详情中，建议额外显示：

- 当前 batch 使用的模型信息
- 当前 batch 使用的 prompt 版本/标识
- 当前 batch 的输入 chunk 范围
- 当前 batch 是否被后续 story state delta 使用

### 3.5 数据来源

- 前端可复用已有的 `/api/batches`、`/api/batch` 等接口。
- 如果现有接口字段不足，后端应补字段，但不破坏已有结构。
- 前端不应在页面上泄露 API Key。

---

## 4. 与 1.0 的关系

以下内容继续沿用 1.0，不在 1.1 重复展开：

- 项目目标与边界
- 技术栈约束
- 文件上传、文本切块、任务恢复、导出、审计等主流程
- 多端形态与通信方式
- 安全、隐私、日志、离线查看等通用要求

1.1 只聚焦三件事：

- OpenAI 兼容厂商配置
- 任务 Prompt 可配置
- Batch Summary 前端标签页

---

## 5. 验收建议

1.1 完成标准建议为：

- 可在前后端维护 OpenAI 兼容厂商配置，并在任务中使用。
- 可查看并修改 `batch_summary`、`state_delta` 的 Prompt，且系统内置当前默认 Prompt。
- 可在前端 Batch Summary 标签页中浏览 batch summary 列表与详情。
- 新增 batch summary 或新厂商配置后，系统仍可正常运行并保持可追溯性。
