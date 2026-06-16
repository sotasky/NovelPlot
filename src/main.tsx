import React from "react";
import ReactDOM from "react-dom/client";
import {
  Archive,
  BookOpen,
  Bot,
  Braces,
  ClipboardList,
  Download,
  FileText,
  Pause,
  Play,
  Plus,
  Save,
  Settings2,
  ScrollText,
  Search,
  Trash2,
  Upload,
  X,
  PanelLeftClose,
  PanelLeftOpen,
} from "lucide-react";
import "./styles.css";

type TextChunk = {
  id: number;
  chunk_index: number;
  start_char: number;
  end_char: number;
  char_count: number;
  token_count: number;
  chapter_hint: string;
  content: string;
};

type TextChunksResponse = {
  chunks: TextChunk[];
  total: number;
  page: number;
  page_size: number;
  config: SplitConfig;
};

type ChapterRule = {
  id: number;
  name: string;
  pattern: string;
  enabled: boolean;
  created_at: string;
  updated_at: string;
};

type TextItem = {
  id: number;
  title: string;
  author?: string | null;
  original_filename: string;
  size_bytes: number;
  char_count: number;
  content_hash: string;
  created_at: string;
};

type PromptVersion = {
  id: number;
  template_id: number;
  version: number;
  name: string;
  purpose: string;
  task_kind: string;
  source: "system" | "user";
  content: string;
  system_prompt: string;
  user_prompt: string;
  is_default: boolean;
  artifact_count: number;
};

type ParameterVersion = {
  id: number;
  set_id: number;
  version: number;
  name: string;
  config: ParameterConfig;
  artifact_count: number;
  is_default: boolean;
};

type ParameterConfig = {
  schema_version: number;
  chunk_target_chars: number;
  chunk_overlap_chars: number;
  batch_size: number;
  batch_overlap_chars: number;
  enable_story_state: boolean;
  state_delta_batch_size: number;
  output_format: string;
  concurrency: number;
  retry: {
    max_request_retries: number;
    max_json_retries: number;
    initial_backoff_ms: number;
  };
  rate_limit: {
    enabled: boolean;
    requests_per_minute: number;
  };
  validation: {
    require_json: boolean;
    require_simplified_chinese_values: boolean;
  };
  chapter_rules: {
    enabled: boolean;
    patterns: string[];
  };
};

type SplitConfig = {
  chunk_size_chars: number;
  chunk_overlap_chars: number;
  chapter_rules: {
    enabled: boolean;
    patterns: string[];
  };
};

type LlmProviderConfig = {
  id: number;
  name: string;
  base_url: string;
  api_key_set: boolean;
  enabled: boolean;
  models: LlmModelConfig[];
};

type LlmModelConfig = {
  id: number;
  provider_id: number;
  model_id: string;
  max_tokens: number;
  max_context_size: number;
  enabled: boolean;
  default_batch_summary: boolean;
  default_state_delta: boolean;
  model_route_id?: number | null;
  route_label?: string | null;
};

type Job = {
  id: number;
  text_id: number;
  text_title: string;
  prompt_version_id: number;
  parameter_version_id: number;
  model_route_id: number;
  model_label: string;
  status: string;
  total_chunks: number;
  processed_chunks: number;
  total_batches: number;
  completed_batches: number;
  current_error?: string | null;
  input_token_limit: number;
  split_config: SplitConfig;
  updated_at: string;
};

type JobEvent = {
  id: number;
  level: string;
  message: string;
  created_at: string;
};

type JobProgress = {
  job: Job;
  percent_batches: number;
  latest_events: JobEvent[];
};

type BatchSummary = {
  id: number;
  job_id: number;
  batch_index: number;
  chunk_start: number;
  chunk_end: number;
  prompt_version_id: number;
  parameter_version_id: number;
  model_route_id: number;
  model_label: string;
  schema_version: number;
  json_parse_status: string;
  validation_status: string;
  total_tokens?: number | null;
  content_hash: string;
  content: Record<string, unknown>;
};

const API_BASE_URL = import.meta.env.VITE_API_BASE_URL ?? "http://127.0.0.1:27789";

const defaultConfig: ParameterConfig = {
  schema_version: 1,
  chunk_target_chars: 4000,
  chunk_overlap_chars: 0,
  batch_size: 20,
  batch_overlap_chars: 1200,
  enable_story_state: false,
  state_delta_batch_size: 5,
  output_format: "json",
  concurrency: 4,
  retry: {
    max_request_retries: 3,
    max_json_retries: 3,
    initial_backoff_ms: 5000,
  },
  rate_limit: {
    enabled: true,
    requests_per_minute: 20,
  },
  validation: {
    require_json: true,
    require_simplified_chinese_values: true,
  },
  chapter_rules: {
    enabled: true,
    patterns: [
      "第[零一二三四五六七八九十百千万\\d]+章",
      "第[零一二三四五六七八九十百千万\\d]+节",
      "Chapter\\s+\\d+",
      "CHAPTER\\s+\\d+",
      "开篇",
      "开头",
    ],
  },
};

const defaultSplitConfig: SplitConfig = {
  chunk_size_chars: 4000,
  chunk_overlap_chars: 0,
  chapter_rules: {
    enabled: true,
    patterns: [
      "第[零一二三四五六七八九十百千万\\d]+章",
      "第[零一二三四五六七八九十百千万\\d]+节",
      "Chapter\\s+\\d+",
      "CHAPTER\\s+\\d+",
      "开篇",
      "开头",
    ],
  },
};

const fallbackBatchSystemPrompt = `你是中文长篇网文剧情压缩助手。
目标是降维压缩，而不是结构化扩写。
只保留会影响后续剧情理解的信息。
重复描写、寒暄、赶路、氛围铺垫、无新信息对话和水文应压缩或丢弃。
不编造原文没有的信息。
输出必须是合法 JSON object。
JSON key 使用指定英文 key，所有字符串值必须使用简体中文。`;

const fallbackBatchUserPrompt = `请阅读输入 chunk，输出一个 JSON 对象，至少包含：
summary、key_events、character_state_changes、open_threads、resolved_threads、discarded_filler。

summary 必须具备叙事可读性，不能写成元说明式开头。
key_events 只记录真正影响后续理解的事件。
discarded_filler 用一句话概括被压缩或丢弃的水文。`;

const tabs = [
  { id: "batch", label: "Batch Summary", icon: ScrollText },
  { id: "texts", label: "文本库", icon: BookOpen },
  { id: "jobs", label: "任务", icon: ClipboardList },
  { id: "prompts", label: "任务 Prompt", icon: FileText },
  { id: "providers", label: "模型配置", icon: Bot },
  { id: "parameters", label: "参数", icon: Settings2 },
  { id: "exports", label: "导出", icon: Archive },
] as const;

type TabId = (typeof tabs)[number]["id"];


function Overlay({ onClose, children }: { onClose: () => void; children: React.ReactNode }) {
  return (
    <div className="modal-backdrop" role="presentation" onClick={onClose}>
      <div onClick={(e) => e.stopPropagation()}>{children}</div>
    </div>
  );
}

function App() {
  const [activeTab, setActiveTab] = React.useState<TabId>("batch");
  const [sidebarCollapsed, setSidebarCollapsed] = React.useState(false);
  const [texts, setTexts] = React.useState<TextItem[]>([]);
  const [prompts, setPrompts] = React.useState<PromptVersion[]>([]);
  const [promptDefaults, setPromptDefaults] = React.useState<PromptVersion[]>([]);
  const [parameters, setParameters] = React.useState<ParameterVersion[]>([]);
  const [chapterRules, setChapterRules] = React.useState<ChapterRule[]>([]);
  const [providers, setProviders] = React.useState<LlmProviderConfig[]>([]);
  const [jobs, setJobs] = React.useState<Job[]>([]);
  const [selectedJobId, setSelectedJobId] = React.useState<number | null>(null);
  const [progress, setProgress] = React.useState<JobProgress | null>(null);
  const [summaries, setSummaries] = React.useState<BatchSummary[]>([]);
  const [selectedSummary, setSelectedSummary] = React.useState<BatchSummary | null>(null);
  const [status, setStatus] = React.useState("未连接");

  const refreshAll = React.useCallback(async () => {
    setStatus("加载中...");
    function settle<T>(p: Promise<T>) { return p.then((v) => ({ ok: true as const, v })).catch(() => ({ ok: false as const, v: null as T | null })); }
    const [textsR, promptsR, defaultsR, paramsR, rulesR, providersR, jobsR] = await Promise.all([
      settle(api<TextItem[]>("/api/texts")),
      settle(api<PromptVersion[]>("/api/prompts")),
      settle(api<PromptVersion[]>("/api/prompt-defaults")),
      settle(api<ParameterVersion[]>("/api/parameters")),
      settle(api<ChapterRule[]>("/api/chapter-rules")),
      settle(api<LlmProviderConfig[]>("/api/llm-providers")),
      settle(api<Job[]>("/api/jobs")),
    ]);
    if (textsR.ok) setTexts(textsR.v);
    if (promptsR.ok) setPrompts(promptsR.v);
    if (defaultsR.ok) setPromptDefaults(defaultsR.v);
    if (paramsR.ok) setParameters(paramsR.v);
    if (rulesR.ok) setChapterRules(rulesR.v);
    if (providersR.ok) setProviders(providersR.v);
    if (jobsR.ok) {
      setJobs(jobsR.v);
      if (!selectedJobId && jobsR.v.length > 0) {
        setSelectedJobId(jobsR.v[0].id);
      }
    }
    setStatus("已同步");
  }, [selectedJobId]);

  React.useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  React.useEffect(() => {
    if (!selectedJobId) {
      setProgress(null);
      setSummaries([]);
      setSelectedSummary(null);
      return;
    }
    let stopped = false;
    const load = async () => {
      const [progressData, summaryData] = await Promise.all([
        api<JobProgress>(`/api/jobs/${selectedJobId}/progress`),
        api<BatchSummary[]>(`/api/jobs/${selectedJobId}/batch-summaries?page_size=100`),
      ]);
      if (!stopped) {
        setProgress(progressData);
        setJobs((current) =>
          current.map((job) => (job.id === progressData.job.id ? progressData.job : job)),
        );
        setSummaries(summaryData);
        setSelectedSummary((current) => (current?.job_id === selectedJobId ? current : null));
      }
    };
    load().catch((error: Error) => setStatus(error.message));
    const timer = window.setInterval(() => {
      load().catch((error: Error) => setStatus(error.message));
    }, 2500);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [selectedJobId]);

  const selectedJob = progress?.job ?? jobs.find((job) => job.id === selectedJobId) ?? null;

  return (
    <div className="app-shell">
      <aside className={`sidebar ${sidebarCollapsed ? "collapsed" : ""}`}>
        <div className="brand" onClick={() => setSidebarCollapsed(!sidebarCollapsed)} style={{ cursor: "pointer" }}>
          {!sidebarCollapsed && <strong>NovelPlot</strong>}
          <span className="sidebar-toggle">
            {sidebarCollapsed ? <PanelLeftOpen size={16} /> : <PanelLeftClose size={16} />}
          </span>
        </div>
        <nav>
          {tabs.map((tab) => {
            const Icon = tab.icon;
            return (
              <button
                key={tab.id}
                className={activeTab === tab.id ? "active" : ""}
                onClick={() => setActiveTab(tab.id)}
                title={tab.label}
              >
                <Icon size={18} />
                {!sidebarCollapsed && <span>{tab.label}</span>}
              </button>
            );
          })}
        </nav>
      </aside>

      <main>

        {activeTab === "texts" && <TextsView texts={texts} chapterRules={chapterRules} onChanged={refreshAll} onUploaded={refreshAll} />}
        {activeTab === "jobs" && (
          <JobsView
            texts={texts}
            prompts={prompts}
            parameters={parameters}
            providers={providers}
            chapterRules={chapterRules}
            jobs={jobs}
            selectedJob={selectedJob}
            progress={progress}
            selectedJobId={selectedJobId}
            onSelectedJob={setSelectedJobId}
            onChanged={refreshAll}
          />
        )}
        {activeTab === "batch" && (
          <BatchSummaryView
            texts={texts}
            jobs={jobs}
            selectedJobId={selectedJobId}
            summaries={summaries}
            selectedSummary={selectedSummary}
            onSelect={setSelectedSummary}
            onSelectJob={setSelectedJobId}
            onOpenJob={(jobId) => {
              setSelectedJobId(jobId);
              setActiveTab("jobs");
            }}
          />
        )}
        {activeTab === "prompts" && (
          <PromptsView prompts={prompts} defaults={promptDefaults} onChanged={refreshAll} />
        )}
        {activeTab === "providers" && <ProvidersView providers={providers} onChanged={refreshAll} />}
        {activeTab === "parameters" && <ParametersView parameters={parameters} onChanged={refreshAll} />}
        {activeTab === "exports" && <ExportsView jobs={jobs} selectedJobId={selectedJobId} />}
      </main>
    </div>
  );
}

function TextsView({
  texts,
  chapterRules,
  onChanged,
  onUploaded,
}: {
  texts: TextItem[];
  chapterRules: ChapterRule[];
  onChanged: () => Promise<void>;
  onUploaded: () => Promise<void>;
}) {
  const [showUpload, setShowUpload] = React.useState(false);
  const [showRules, setShowRules] = React.useState(false);
  const [file, setFile] = React.useState<File | null>(null);
  const [title, setTitle] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState("");
  const [showChunks, setShowChunks] = React.useState(false);
  const [selectedTextId, setSelectedTextId] = React.useState<number | null>(null);
  const [selectedTextTitle, setSelectedTextTitle] = React.useState("");
  const [splitConfig, setSplitConfig] = React.useState<SplitConfig>(defaultSplitConfig);
  const [newPattern, setNewPattern] = React.useState("");
  const [addToGlobal, setAddToGlobal] = React.useState(true);
  const [chunks, setChunks] = React.useState<TextChunk[]>([]);
  const [chunksTotal, setChunksTotal] = React.useState(0);
  const [chunksPage, setChunksPage] = React.useState(1);
  const [chunksLoading, setChunksLoading] = React.useState(false);
  const [expandedChunkId, setExpandedChunkId] = React.useState<number | null>(null);

  const loadChunks = async (textId: number, page: number = 1, config = splitConfig) => {
    setChunksLoading(true);
    try {
      const data = await api<TextChunksResponse>(`/api/texts/${textId}/chunks/preview?page=${page}&page_size=50`, {
        method: "POST",
        body: JSON.stringify({ config }),
      });
      setChunks(data.chunks);
      setChunksTotal(data.total);
      setChunksPage(data.page);
      setSplitConfig(data.config);
    } catch (err) {
      console.error("Failed to load chunks:", err);
    } finally {
      setChunksLoading(false);
    }
  };

  const handleDoubleClick = async (text: TextItem) => {
    setSelectedTextId(text.id);
    setSelectedTextTitle(text.title);
    setShowChunks(true);
    const config = await api<SplitConfig>(`/api/texts/${text.id}/split-config`);
    setSplitConfig(config);
    loadChunks(text.id, 1, config);
  };

  const patchSplitConfig = (patch: Partial<SplitConfig>) => {
    setSplitConfig((current) => ({ ...current, ...patch }));
  };

  const updatePattern = (index: number, value: string) => {
    patchSplitConfig({
      chapter_rules: {
        ...splitConfig.chapter_rules,
        patterns: splitConfig.chapter_rules.patterns.map((pattern, currentIndex) =>
          currentIndex === index ? value : pattern,
        ),
      },
    });
  };

  const removePattern = (index: number) => {
    patchSplitConfig({
      chapter_rules: {
        ...splitConfig.chapter_rules,
        patterns: splitConfig.chapter_rules.patterns.filter((_, currentIndex) => currentIndex !== index),
      },
    });
  };

  const addTextPattern = async () => {
    const pattern = newPattern.trim();
    if (!pattern) return;
    if (addToGlobal) {
      await api("/api/chapter-rules", {
        method: "POST",
        body: JSON.stringify({ name: pattern.slice(0, 24), pattern, enabled: true }),
      });
      await onChanged();
    }
    const nextConfig = {
      ...splitConfig,
      chapter_rules: {
        ...splitConfig.chapter_rules,
        patterns: [...splitConfig.chapter_rules.patterns, pattern],
      },
    };
    setSplitConfig(nextConfig);
    setNewPattern("");
    if (selectedTextId) {
      await saveSplitConfig(nextConfig);
      await loadChunks(selectedTextId, 1, nextConfig);
    }
  };

  const saveSplitConfig = async (config = splitConfig) => {
    if (!selectedTextId) return;
    await api(`/api/texts/${selectedTextId}/split-config`, {
      method: "PUT",
      body: JSON.stringify({ config }),
    });
  };

  const upload = async () => {
    if (!file) return;
    setBusy(true);
    setError("");
    try {
      const body = new FormData();
      body.append("file", file);
      body.append("title", title);
      await api("/api/texts", { method: "POST", body });
      setFile(null);
      setTitle("");
      setError("");
      setShowUpload(false);
      await onUploaded();
    } catch (uploadError) {
      setError(uploadError instanceof Error ? uploadError.message : "上传失败");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="task-page">
      <div className="panel task-list-panel">
        <div className="panel-heading">
          <h2>文本库</h2>
          <div className="button-row">
            <button onClick={() => setShowRules(true)}>
              <Settings2 size={16} />
              <span>正则库</span>
            </button>
            <button className="primary" onClick={() => { setShowUpload(true); setError(""); }}>
              <Upload size={16} />
              <span>上传</span>
            </button>
          </div>
        </div>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>ID</th>
                <th>标题</th>
                <th>文件</th>
                <th>字符数</th>
                <th>哈希</th>
                <th>上传时间</th>
              </tr>
            </thead>
            <tbody>
              {texts.map((text) => (
                <tr key={text.id} onDoubleClick={() => handleDoubleClick(text)} style={{ cursor: "pointer" }}>
                  <td>{text.id}</td>
                  <td>{text.title}</td>
                  <td>{text.original_filename}</td>
                  <td>{text.char_count.toLocaleString()}</td>
                  <td className="mono">{text.content_hash.slice(0, 12)}</td>
                  <td>{text.created_at.slice(0, 19).replace("T", " ")}</td>
                </tr>
              ))}
              {texts.length === 0 && (
                <tr>
                  <td colSpan={6} style={{ textAlign: "center", color: "#999", padding: "24px" }}>
                    暂无文本，点击右上角"上传"添加
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

{showChunks && (
        <Overlay onClose={() => setShowChunks(false)}>
          <div className="modal-panel" style={{ maxWidth: "800px", maxHeight: "80vh" }}>
            <div className="panel-heading">
              <h2>文本分块 - {selectedTextTitle}</h2>
              <button className="icon-button" onClick={() => setShowChunks(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <div style={{ padding: "16px", overflowY: "auto", maxHeight: "calc(80vh - 120px)" }}>
              <div className="config-section">
                <div className="form-grid">
                  <NumberField
                    label="Chunk 字符数"
                    value={splitConfig.chunk_size_chars}
                    onChange={(value) => patchSplitConfig({ chunk_size_chars: value })}
                  />
                  <NumberField
                    label="Overlap 字符数"
                    value={splitConfig.chunk_overlap_chars}
                    onChange={(value) => patchSplitConfig({ chunk_overlap_chars: value })}
                  />
                </div>
                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={splitConfig.chapter_rules.enabled}
                    onChange={(event) =>
                      patchSplitConfig({
                        chapter_rules: { ...splitConfig.chapter_rules, enabled: event.target.checked },
                      })
                    }
                  />
                  启用章节正则
                </label>
                <div className="pattern-list">
                  {splitConfig.chapter_rules.patterns.map((pattern, index) => (
                    <div className="pattern-row" key={`${pattern}-${index}`}>
                      <input value={pattern} onChange={(event) => updatePattern(index, event.target.value)} />
                      <button className="danger compact" onClick={() => removePattern(index)}>
                        <Trash2 size={14} />
                        <span>删除</span>
                      </button>
                    </div>
                  ))}
                </div>
                <div className="pattern-row">
                  <input value={newPattern} placeholder="新增章节正则" onChange={(event) => setNewPattern(event.target.value)} />
                  <label className="checkbox-row">
                    <input type="checkbox" checked={addToGlobal} onChange={(event) => setAddToGlobal(event.target.checked)} />
                    加入全局
                  </label>
                  <button className="compact" onClick={addTextPattern}>
                    <Plus size={14} />
                    <span>添加</span>
                  </button>
                </div>
                <div className="button-row">
                  <button onClick={() => selectedTextId && loadChunks(selectedTextId, 1)}>
                    <Search size={16} />
                    <span>预览</span>
                  </button>
                  <button className="primary" onClick={() => saveSplitConfig()}>
                    <Save size={16} />
                    <span>保存到文本</span>
                  </button>
                </div>
              </div>
              {chunksLoading ? (
                <div style={{ textAlign: "center", padding: "24px", color: "#999" }}>加载中...</div>
              ) : chunks.length === 0 ? (
                <div style={{ textAlign: "center", padding: "24px", color: "#999" }}>暂无分块数据</div>
              ) : (
                <>
                  <div style={{ marginBottom: "16px", color: "#666", fontSize: "14px" }}>
                    共 {chunksTotal} 个分块，当前第 {chunksPage} 页，每页 50 个
                  </div>
                  <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
                    {chunks.map((chunk) => (
                      <div key={chunk.id} style={{ border: "1px solid #e0e0e0", borderRadius: "6px", overflow: "hidden" }}>
                        <div
                          style={{
                            padding: "12px 16px",
                            background: expandedChunkId === chunk.id ? "#f5f5f5" : "#fff",
                            cursor: "pointer",
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center"
                          }}
                          onClick={() => setExpandedChunkId(expandedChunkId === chunk.id ? null : chunk.id)}
                        >
                          <div>
                            <span style={{ fontWeight: "600" }}>Chunk #{chunk.chunk_index}</span>
                            <span style={{ marginLeft: "12px", color: "#666", fontSize: "13px" }}>
                              {chunk.chapter_hint}
                            </span>
                          </div>
                          <div style={{ color: "#999", fontSize: "13px" }}>
                            字符 {chunk.start_char}-{chunk.end_char} | {chunk.char_count} chars | {chunk.token_count} tokens
                          </div>
                        </div>
                        {expandedChunkId === chunk.id && (
                          <div style={{ padding: "12px 16px", borderTop: "1px solid #e0e0e0", background: "#fafafa", whiteSpace: "pre-wrap", fontSize: "14px", lineHeight: "1.6", maxHeight: "300px", overflowY: "auto" }}>
                            {chunk.content}
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                  <div style={{ display: "flex", justifyContent: "center", gap: "8px", marginTop: "16px" }}>
                    <button
                      disabled={chunksPage <= 1}
                      onClick={() => selectedTextId && loadChunks(selectedTextId, chunksPage - 1)}
                    >
                      上一页
                    </button>
                    <span style={{ padding: "8px 16px", color: "#666" }}>
                      第 {chunksPage} 页 / 共 {Math.ceil(chunksTotal / 50)} 页
                    </span>
                    <button
                      disabled={chunksPage * 50 >= chunksTotal}
                      onClick={() => selectedTextId && loadChunks(selectedTextId, chunksPage + 1)}
                    >
                      下一页
                    </button>
                  </div>
                </>
              )}
            </div>
          </div>
        </Overlay>
      )}

      {showRules && (
        <ChapterRulesModal
          rules={chapterRules}
          onClose={() => setShowRules(false)}
          onChanged={onChanged}
        />
      )}

      {showUpload && (
        <Overlay onClose={() => setShowUpload(false)}>
          <div className="modal-panel">
            <div className="panel-heading">
              <h2>上传 TXT</h2>
              <button className="icon-button" onClick={() => setShowUpload(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <label>
              文件
              <input type="file" accept=".txt,text/plain" onChange={(event) => setFile(event.target.files?.[0] ?? null)} />
            </label>
            <label>
              标题
              <input value={title} onChange={(event) => setTitle(event.target.value)} placeholder="默认使用文件名" />
            </label>
            {error && <p className="error-text">{error}</p>}
            <div className="button-row">
              <button onClick={() => setShowUpload(false)}>取消</button>
              <button className="primary" disabled={!file || busy} onClick={upload}>
                <Upload size={16} />
                <span>{busy ? "上传中" : "上传"}</span>
              </button>
            </div>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function ChapterRulesModal({
  rules,
  onClose,
  onChanged,
}: {
  rules: ChapterRule[];
  onClose: () => void;
  onChanged: () => Promise<void>;
}) {
  const [name, setName] = React.useState("");
  const [pattern, setPattern] = React.useState("");
  const [editing, setEditing] = React.useState<Record<number, ChapterRule>>({});

  const addRule = async () => {
    if (!name.trim() || !pattern.trim()) return;
    await api("/api/chapter-rules", {
      method: "POST",
      body: JSON.stringify({ name, pattern, enabled: true }),
    });
    setName("");
    setPattern("");
    await onChanged();
  };

  const saveRule = async (rule: ChapterRule) => {
    await api(`/api/chapter-rules/${rule.id}`, {
      method: "PUT",
      body: JSON.stringify(rule),
    });
    setEditing((current) => {
      const next = { ...current };
      delete next[rule.id];
      return next;
    });
    await onChanged();
  };

  const deleteRule = async (rule: ChapterRule) => {
    await api(`/api/chapter-rules/${rule.id}`, { method: "DELETE" });
    await onChanged();
  };

  return (
    <Overlay onClose={onClose}>
      <div className="modal-panel task-detail-modal">
        <div className="panel-heading">
          <h2>全局章节正则</h2>
          <button className="icon-button" onClick={onClose} title="关闭">
            <X size={18} />
          </button>
        </div>
        <div className="pattern-row">
          <input value={name} placeholder="名称" onChange={(event) => setName(event.target.value)} />
          <input value={pattern} placeholder="正则表达式" onChange={(event) => setPattern(event.target.value)} />
          <button className="primary compact" disabled={!name.trim() || !pattern.trim()} onClick={addRule}>
            <Plus size={14} />
            <span>新增</span>
          </button>
        </div>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>启用</th>
                <th>名称</th>
                <th>正则</th>
                <th>操作</th>
              </tr>
            </thead>
            <tbody>
              {rules.map((rule) => {
                const draft = editing[rule.id] ?? rule;
                const isEditing = Boolean(editing[rule.id]);
                return (
                  <tr key={rule.id}>
                    <td>
                      <input
                        type="checkbox"
                        checked={draft.enabled}
                        onChange={(event) =>
                          setEditing((current) => ({
                            ...current,
                            [rule.id]: { ...draft, enabled: event.target.checked },
                          }))
                        }
                      />
                    </td>
                    <td>
                      <input
                        value={draft.name}
                        onChange={(event) =>
                          setEditing((current) => ({
                            ...current,
                            [rule.id]: { ...draft, name: event.target.value },
                          }))
                        }
                      />
                    </td>
                    <td>
                      <input
                        value={draft.pattern}
                        onChange={(event) =>
                          setEditing((current) => ({
                            ...current,
                            [rule.id]: { ...draft, pattern: event.target.value },
                          }))
                        }
                      />
                    </td>
                    <td>
                      <div className="button-row">
                        <button className="compact" disabled={!isEditing} onClick={() => saveRule(draft)}>
                          <Save size={14} />
                          <span>保存</span>
                        </button>
                        <button className="danger compact" onClick={() => deleteRule(rule)}>
                          <Trash2 size={14} />
                          <span>删除</span>
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </Overlay>
  );
}

function JobsView(props: {
  texts: TextItem[];
  prompts: PromptVersion[];
  parameters: ParameterVersion[];
  providers: LlmProviderConfig[];
  chapterRules: ChapterRule[];
  jobs: Job[];
  selectedJob: Job | null;
  progress: JobProgress | null;
  selectedJobId: number | null;
  onSelectedJob: (id: number | null) => void;
  onChanged: () => Promise<void>;
}) {
  const [showCreate, setShowCreate] = React.useState(false);
  const [detailJobId, setDetailJobId] = React.useState<number | null>(null);
  const [textId, setTextId] = React.useState("");
  const [promptId, setPromptId] = React.useState("");
  const [parameterId, setParameterId] = React.useState("");
  const [modelRouteId, setModelRouteId] = React.useState("");
  const [inputTokenLimit, setInputTokenLimit] = React.useState(8192);
  const [splitConfig, setSplitConfig] = React.useState<SplitConfig>(defaultSplitConfig);
  const [previewChunks, setPreviewChunks] = React.useState<TextChunk[]>([]);
  const [previewTotal, setPreviewTotal] = React.useState(0);
  const [previewLoading, setPreviewLoading] = React.useState(false);
  const batchPrompts = props.prompts.filter((prompt) => prompt.task_kind === "batch_summary");
  const [expandedPreviewChunkId, setExpandedPreviewChunkId] = React.useState<number | null>(null);
  const enabledModels = props.providers.flatMap((provider) =>
    provider.models
      .filter((model) => provider.enabled && model.enabled && model.model_route_id)
      .map((model) => ({
        routeId: String(model.model_route_id),
        label: model.route_label ?? `${provider.name}:${model.model_id}`,
        defaultBatchSummary: model.default_batch_summary,
        maxContextSize: model.max_context_size,
      })),
  );
  const defaultBatchModel = enabledModels.find((model) => model.defaultBatchSummary);
  const preferredModelRouteId = defaultBatchModel?.routeId || enabledModels[0]?.routeId || "1";
  const defaultParameter = props.parameters.find((parameter) => parameter.is_default);
  const preferredParameterId = String(defaultParameter?.id ?? props.parameters[0]?.id ?? "");
  const selectedModel = enabledModels.find((model) => model.routeId === modelRouteId);
  const maxContextSize = selectedModel?.maxContextSize ?? 8192;

  React.useEffect(() => {
    setTextId((current) => current || String(props.texts[0]?.id ?? ""));
    setPromptId((current) => current || String(batchPrompts[0]?.id ?? ""));
    setParameterId((current) =>
      current && props.parameters.some((parameter) => String(parameter.id) === current)
        ? current
        : preferredParameterId,
    );
    setModelRouteId((current) =>
      current && (current === "1" || enabledModels.some((model) => model.routeId === current)) ? current : preferredModelRouteId,
    );
  }, [props.texts, batchPrompts, props.parameters, enabledModels, preferredModelRouteId, preferredParameterId]);

  React.useEffect(() => {
    setInputTokenLimit((current) => Math.min(current || maxContextSize, maxContextSize));
  }, [maxContextSize]);

  React.useEffect(() => {
    if (!showCreate || !textId) return;
    api<SplitConfig>(`/api/texts/${textId}/split-config`)
      .then((config) => {
        setSplitConfig(config);
        setPreviewChunks([]);
        setPreviewTotal(0);
      })
      .catch(() => setSplitConfig(defaultSplitConfig));
  }, [showCreate, textId]);

  const patchSplitConfig = (patch: Partial<SplitConfig>) => {
    setSplitConfig((current) => ({ ...current, ...patch }));
  };

  const previewTaskChunks = async () => {
    if (!textId) return;
    setPreviewLoading(true);
    try {
      const data = await api<TextChunksResponse>(`/api/texts/${textId}/chunks/preview?page=1&page_size=20`, {
        method: "POST",
        body: JSON.stringify({ config: splitConfig }),
      });
      setPreviewChunks(data.chunks);
      setPreviewTotal(data.total);
    } finally {
      setPreviewLoading(false);
    }
  };

  const createJob = async () => {
    const result = await api<{ id: number }>("/api/jobs", {
      method: "POST",
      body: JSON.stringify({
        text_id: Number(textId),
        prompt_version_id: promptId ? Number(promptId) : undefined,
        parameter_version_id: Number(parameterId),
        model_route_id: Number(modelRouteId),
        input_token_limit: inputTokenLimit,
        split_config: splitConfig,
      }),
    });
    props.onSelectedJob(result.id);
    setShowCreate(false);
    await props.onChanged();
  };

  const start = async (jobId: number) => {
    await api(`/api/jobs/${jobId}/start`, { method: "POST" });
    await props.onChanged();
  };

  const pause = async (jobId: number) => {
    await api(`/api/jobs/${jobId}/pause`, { method: "POST" });
    await props.onChanged();
  };

  const remove = async (job: Job) => {
    const ok = window.confirm(`删除任务 #${job.id}？这会删除该任务生成的摘要、事件和请求记录，但不会删除文本库中的输入文件。`);
    if (!ok) return;
    await api(`/api/jobs/${job.id}`, { method: "DELETE" });
    if (props.selectedJobId === job.id) {
      props.onSelectedJob(null);
    }
    if (detailJobId === job.id) {
      setDetailJobId(null);
    }
    await props.onChanged();
  };

  const openDetail = (job: Job) => {
    props.onSelectedJob(job.id);
    setDetailJobId(job.id);
  };

  const detailJob =
    props.progress?.job.id === detailJobId
      ? props.progress.job
      : props.jobs.find((job) => job.id === detailJobId) ?? null;
  const detailProgress =
    detailJob && props.progress?.job.id === detailJob.id ? props.progress : null;
  const detailPercent =
    detailJob && detailJob.total_batches > 0
      ? Math.round((detailJob.completed_batches / detailJob.total_batches) * 100)
      : 0;

  return (
    <section className="task-page">
      <div className="panel task-list-panel">
        <div className="panel-heading">
          <h2>任务列表</h2>
          <button
            className="primary"
            onClick={() => {
              setModelRouteId(preferredModelRouteId);
              setParameterId(preferredParameterId);
              const preferredModel = enabledModels.find((model) => model.routeId === preferredModelRouteId);
              setInputTokenLimit(preferredModel?.maxContextSize ?? 8192);
              setShowCreate(true);
            }}
          >
            <Plus size={16} />
            <span>新建</span>
          </button>
        </div>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>ID</th>
                <th>文本</th>
                <th>状态</th>
                <th>模型</th>
                <th>Prompt</th>
                <th>Batch</th>
                <th>更新</th>
                <th>操作</th>
              </tr>
            </thead>
            <tbody>
              {props.jobs.map((job) => (
                <tr
                  key={job.id}
                  className={job.id === props.selectedJobId ? "selected" : ""}
                  onClick={() => props.onSelectedJob(job.id)}
                  onDoubleClick={() => openDetail(job)}
                >
                  <td>{job.id}</td>
                  <td>{job.text_title}</td>
                  <td><span className={`status ${job.status}`}>{job.status}</span></td>
                  <td>{job.model_label}</td>
                  <td>{job.prompt_version_id}</td>
                  <td>{job.completed_batches}/{job.total_batches}</td>
                  <td>{job.updated_at}</td>
                  <td>
                    <div className="row-actions" onClick={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
                      <button
                        className="primary compact"
                        disabled={!canStartJob(job)}
                        onClick={() => start(job.id)}
                        title="启动或恢复"
                      >
                        <Play size={14} />
                        <span>启动/恢复</span>
                      </button>
                      <button
                        className="compact"
                        disabled={!canPauseJob(job)}
                        onClick={() => pause(job.id)}
                        title="暂停"
                      >
                        <Pause size={14} />
                        <span>暂停</span>
                      </button>
                      <button className="danger compact" onClick={() => remove(job)} title="删除任务及产物">
                        <Trash2 size={14} />
                        <span>删除</span>
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {props.jobs.length === 0 && <EmptyState text="暂无任务，点击右上角新建" />}
        </div>
      </div>

      {showCreate && (
        <Overlay onClose={() => setShowCreate(false)}>
          <div className="create-job-modal">
            <div className="panel-heading">
              <h2>新建任务</h2>
              <button className="icon-button" onClick={() => setShowCreate(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <div className="create-job-top-row">
              <label>
                文本
                <select value={textId} onChange={(event) => setTextId(event.target.value)}>
                  {props.texts.map((text) => (
                    <option key={text.id} value={text.id}>
                      #{text.id} {text.title}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Batch Prompt
                <select value={promptId} onChange={(event) => setPromptId(event.target.value)}>
                  {batchPrompts.map((prompt) => (
                    <option key={prompt.id} value={prompt.id}>
                      #{prompt.id} {prompt.name} v{prompt.version} [{prompt.source}]
                    </option>
                  ))}
                </select>
              </label>
              <label>
                模型
                <select value={modelRouteId} onChange={(event) => setModelRouteId(event.target.value)}>
                  <option value="1">mock-local</option>
                  {enabledModels.map((model) => (
                    <option key={model.routeId} value={model.routeId}>
                      {model.label}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                参数版本
                <select value={parameterId} onChange={(event) => setParameterId(event.target.value)}>
                  {props.parameters.map((parameter) => (
                    <option key={parameter.id} value={parameter.id}>
                      #{parameter.id} {parameter.name} v{parameter.version}{parameter.is_default ? " [默认]" : ""}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <div className="create-job-columns">
              <div className="create-job-col">
                <h3>LLM 参数</h3>
                <NumberField
                  label={`输入 token 上限，最大 ${maxContextSize}`}
                  value={inputTokenLimit}
                  onChange={(value) => setInputTokenLimit(Math.max(1, Math.min(value, maxContextSize)))}
                />
                <h3 style={{ marginTop: "16px" }}>任务分割</h3>
                <NumberField
                  label="Chunk 字符数"
                  value={splitConfig.chunk_size_chars}
                  onChange={(value) => patchSplitConfig({ chunk_size_chars: value })}
                />
                <NumberField
                  label="Overlap 字符数"
                  value={splitConfig.chunk_overlap_chars}
                  onChange={(value) => patchSplitConfig({ chunk_overlap_chars: value })}
                />
                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={splitConfig.chapter_rules.enabled}
                    onChange={(event) =>
                      patchSplitConfig({
                        chapter_rules: { ...splitConfig.chapter_rules, enabled: event.target.checked },
                      })
                    }
                  />
                  启用章节正则
                </label>
                <div className="pattern-list">
                  {splitConfig.chapter_rules.patterns.map((pattern, index) => (
                    <div className="pattern-row" key={`${pattern}-${index}`}>
                      <input
                        value={pattern}
                        onChange={(event) =>
                          patchSplitConfig({
                            chapter_rules: {
                              ...splitConfig.chapter_rules,
                              patterns: splitConfig.chapter_rules.patterns.map((item, currentIndex) =>
                                currentIndex === index ? event.target.value : item,
                              ),
                            },
                          })
                        }
                      />
                      <button
                        className="danger compact"
                        onClick={() =>
                          patchSplitConfig({
                            chapter_rules: {
                              ...splitConfig.chapter_rules,
                              patterns: splitConfig.chapter_rules.patterns.filter((_, currentIndex) => currentIndex !== index),
                            },
                          })
                        }
                      >
                        <Trash2 size={14} />
                      </button>
                    </div>
                  ))}
                </div>
                <div className="button-row">
                  <button
                    className="compact"
                    onClick={() =>
                      patchSplitConfig({
                        chapter_rules: {
                          ...splitConfig.chapter_rules,
                          patterns: [...splitConfig.chapter_rules.patterns, ""],
                        },
                      })
                    }
                  >
                    <Plus size={14} />
                    <span>新增正则</span>
                  </button>
                  <button className="compact" onClick={previewTaskChunks}>
                    <Search size={14} />
                    <span>{previewLoading ? "预览中" : "预览分割"}</span>
                  </button>
                </div>
              </div>
              <div className="create-job-col create-job-preview">
                <h3>分割结果</h3>
                {previewLoading ? (
                  <div className="empty-hint">加载中...</div>
                ) : previewChunks.length === 0 ? (
                  <div className="empty-hint">点击左侧"预览分割"查看结果</div>
                ) : (
                  <>
                    <div className="preview-summary">共 {previewTotal} 个 chunks，显示前 {previewChunks.length} 个</div>
                    <div className="preview-chunk-list">
                      {previewChunks.map((chunk) => (
                        <div key={chunk.id} className="preview-chunk-item">
                          <div
                            className="preview-chunk-header"
                            onClick={() => setExpandedPreviewChunkId(expandedPreviewChunkId === chunk.id ? null : chunk.id)}
                          >
                            <div>
                              <strong>Chunk #{chunk.chunk_index}</strong>
                              {chunk.chapter_hint && (
                                <span className="preview-chapter-hint">{chunk.chapter_hint}</span>
                              )}
                            </div>
                            <span className="preview-chunk-meta">
                              {chunk.start_char}-{chunk.end_char} | {chunk.char_count}c | {chunk.token_count}t
                            </span>
                          </div>
                          {expandedPreviewChunkId === chunk.id && (
                            <div className="preview-chunk-content">
                              {chunk.content}
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </div>
            </div>
            <div className="button-row">
              <button onClick={() => setShowCreate(false)}>取消</button>
              <button className="primary" disabled={!textId || !parameterId} onClick={createJob}>
                <Play size={16} />
                <span>创建任务</span>
              </button>
            </div>
          </div>
        </Overlay>
      )}

      {detailJob && (
        <Overlay onClose={() => setDetailJobId(null)}>
          <div className="modal-panel task-detail-modal">
            <div className="panel-heading">
              <h2>任务详情 #{detailJob.id}</h2>
              <button className="icon-button" onClick={() => setDetailJobId(null)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <div className="metric-row">
              <Metric label="文本" value={detailJob.text_title} />
              <Metric label="状态" value={detailJob.status} />
              <Metric label="模型" value={detailJob.model_label} />
              <Metric label="进度" value={`${detailPercent}%`} />
            </div>
            <div className="progress-track">
              <div style={{ width: `${detailPercent}%` }} />
            </div>
            <div className="metric-row">
              <Metric label="总 chunks" value={detailJob.total_chunks} />
              <Metric label="总 batches" value={detailJob.total_batches} />
              <Metric label="已完成 chunks" value={detailJob.processed_chunks} />
              <Metric label="已完成 batches" value={`${detailJob.completed_batches}/${detailJob.total_batches}`} />
              <Metric label="Prompt" value={detailJob.prompt_version_id} />
              <Metric label="输入 token 上限" value={detailJob.input_token_limit} />
              <Metric label="Chunk 字符数" value={detailJob.split_config.chunk_size_chars} />
            </div>
            {detailJob.current_error && <p className="error-text">{detailJob.current_error}</p>}
            <div className="button-row">
              <button className="primary" disabled={!canStartJob(detailJob)} onClick={() => start(detailJob.id)}>
                <Play size={16} />
                <span>启动/恢复</span>
              </button>
              <button disabled={!canPauseJob(detailJob)} onClick={() => pause(detailJob.id)}>
                <Pause size={16} />
                <span>暂停</span>
              </button>
            </div>
            <h3>事件</h3>
            <ul className="event-list task-event-list">
              {detailProgress?.latest_events.map((event) => (
                <li key={event.id}>
                  <span className={event.level}>{event.level}</span>
                  <strong>{event.message}</strong>
                  <time>{event.created_at}</time>
                </li>
              ))}
            </ul>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function BatchSummaryView(props: {
  texts: TextItem[];
  jobs: Job[];
  selectedJobId: number | null;
  summaries: BatchSummary[];
  selectedSummary: BatchSummary | null;
  onSelect: (summary: BatchSummary | null) => void;
  onSelectJob: (jobId: number | null) => void;
  onOpenJob: (jobId: number) => void;
}) {
  const selectedJob = props.jobs.find((job) => job.id === props.selectedJobId) ?? null;
  const selectedTextId = selectedJob?.text_id ?? props.texts[0]?.id ?? null;
  const jobsForText = props.jobs.filter((job) => job.text_id === selectedTextId);

  const chooseText = (textId: number) => {
    const latestJob = props.jobs.find((job) => job.text_id === textId);
    props.onSelectJob(latestJob?.id ?? null);
  };

  const chooseJob = (jobId: number) => {
    props.onSelectJob(jobId);
  };

  return (
    <section className="reader-layout">
      <div className="panel reader-toolbar">
        <label>
          文本
          <select value={selectedTextId ?? ""} onChange={(event) => chooseText(Number(event.target.value))}>
            {props.texts.map((text) => (
              <option key={text.id} value={text.id}>
                #{text.id} {text.title}
              </option>
            ))}
          </select>
        </label>
        <label>
          任务
          <select value={props.selectedJobId ?? ""} onChange={(event) => chooseJob(Number(event.target.value))}>
            {jobsForText.map((job) => (
              <option key={job.id} value={job.id}>
                #{job.id} {job.status} / {job.model_label}
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className="summary-reader">
        {props.summaries.length === 0 ? (
          <EmptyState text="当前文本还没有可阅读的 batch summary" />
        ) : (
          props.summaries.map((summary) => (
            <article
              key={summary.id}
              className="summary-card"
              onDoubleClick={() => props.onSelect(summary)}
              title="双击查看详情"
            >
              <header>
                <span>Batch {summary.batch_index}</span>
                <small>{formatChunkRange(summary)} · {summary.validation_status === "valid" ? "已完成" : summary.json_parse_status}</small>
              </header>
              <p>{formatSummary(summary.content) || "这个 batch 尚未生成 summary。"}</p>
            </article>
          ))
        )}
      </div>

      {props.selectedSummary && (
        <Overlay onClose={() => props.onSelect(null)}>
          <div className="modal-panel batch-detail-modal">
            <div className="panel-heading">
              <h2>Batch Summary 详情</h2>
              <button className="icon-button" onClick={() => props.onSelect(null)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <div
              className="jump-target"
              title="双击跳转到对应任务"
              onDoubleClick={() => props.onOpenJob(props.selectedSummary!.job_id)}
            >
              任务 #{props.selectedSummary.job_id} / Batch {props.selectedSummary.batch_index}
            </div>
          <div className="lineage-grid">
            <Metric label="模型" value={props.selectedSummary.model_label} />
            <Metric label="Prompt" value={props.selectedSummary.prompt_version_id} />
            <Metric label="Parameter" value={props.selectedSummary.parameter_version_id} />
            <Metric label="Schema" value={props.selectedSummary.schema_version} />
          </div>
          <DetailBlock title="summary" value={formatSummary(props.selectedSummary.content)} />
          <DetailBlock title="key_events" value={formatJsonField(props.selectedSummary.content.key_events)} />
          <DetailBlock title="character_state_changes" value={formatJsonField(props.selectedSummary.content.character_state_changes)} />
          <DetailBlock title="open_threads" value={formatJsonField(props.selectedSummary.content.open_threads)} />
          <DetailBlock title="resolved_threads" value={formatJsonField(props.selectedSummary.content.resolved_threads)} />
          <DetailBlock title="discarded_filler" value={formatJsonField(props.selectedSummary.content.discarded_filler)} />
          <DetailBlock title="_llm" value={formatJsonField(props.selectedSummary.content._llm)} />
          <pre>{JSON.stringify(props.selectedSummary.content, null, 2)}</pre>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function PromptsView({
  prompts,
  defaults,
  onChanged,
}: {
  prompts: PromptVersion[];
  defaults: PromptVersion[];
  onChanged: () => Promise<void>;
}) {
  const [showCreate, setShowCreate] = React.useState(false);
  const [taskKind, setTaskKind] = React.useState("batch_summary");
  const [copyFromId, setCopyFromId] = React.useState("");
  const [name, setName] = React.useState("");
  const [systemPrompt, setSystemPrompt] = React.useState("");
  const [userPrompt, setUserPrompt] = React.useState("");

  const resetForm = () => {
    setTaskKind("batch_summary");
    setCopyFromId("");
    setName("");
    setSystemPrompt("");
    setUserPrompt("");
  };

  const handleCopyFrom = (id: string) => {
    setCopyFromId(id);
    if (!id) {
      const def = defaults.find((d) => d.task_kind === taskKind);
      setName("");
      setSystemPrompt(def?.system_prompt || "");
      setUserPrompt(def?.user_prompt || "");
      return;
    }
    const src = prompts.find((p) => String(p.id) === id);
    if (src) {
      setName(`${src.name} 副本`);
      setSystemPrompt(src.system_prompt);
      setUserPrompt(src.user_prompt);
    }
  };

  const handleTaskKindChange = (kind: string) => {
    setTaskKind(kind);
    if (!copyFromId) {
      const def = defaults.find((d) => d.task_kind === kind);
      setSystemPrompt(def?.system_prompt || "");
      setUserPrompt(def?.user_prompt || "");
    }
  };

  const openCreate = () => {
    resetForm();
    const def = defaults.find((d) => d.task_kind === "batch_summary");
    setSystemPrompt(def?.system_prompt || "");
    setUserPrompt(def?.user_prompt || "");
    setShowCreate(true);
  };

  const create = async () => {
    await api("/api/prompts", {
      method: "POST",
      body: JSON.stringify({
        name,
        purpose: taskKind,
        task_kind: taskKind,
        system_prompt: systemPrompt,
        user_prompt: userPrompt,
      }),
    });
    setShowCreate(false);
    await onChanged();
  };

  const sameTaskPrompts = prompts.filter((p) => p.task_kind === taskKind);

  return (
    <section className="task-page">
      <div className="panel task-list-panel">
        <div className="panel-heading">
          <h2>任务 Prompt</h2>
          <button className="primary" onClick={openCreate}>
            <Plus size={16} />
            <span>新建</span>
          </button>
        </div>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th>ID</th>
                <th>名称</th>
                <th>任务</th>
                <th>来源</th>
                <th>引用</th>
              </tr>
            </thead>
            <tbody>
              {prompts.map((prompt) => (
                <tr key={prompt.id} onClick={() => {
                  setTaskKind(prompt.task_kind);
                  setCopyFromId(String(prompt.id));
                  setName(prompt.source === "system" ? `${prompt.name} 副本` : prompt.name);
                  setSystemPrompt(prompt.system_prompt);
                  setUserPrompt(prompt.user_prompt);
                  setShowCreate(true);
                }}>
                  <td>{prompt.id}</td>
                  <td>{prompt.name} v{prompt.version}</td>
                  <td>{prompt.task_kind}</td>
                  <td><span className={`status ${prompt.source}`}>{prompt.source === "system" ? "系统默认" : "用户自定义"}</span></td>
                  <td>{prompt.artifact_count}</td>
                </tr>
              ))}
              {prompts.length === 0 && (
                <tr>
                  <td colSpan={5} style={{ textAlign: "center", color: "#999", padding: "24px" }}>
                    暂无 Prompt，点击右上角"新建"添加
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      {showCreate && (
        <Overlay onClose={() => setShowCreate(false)}>
          <div className="modal-panel">
            <div className="panel-heading">
              <h2>新建 Prompt</h2>
              <button className="icon-button" onClick={() => setShowCreate(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <label>
              任务类型
              <select value={taskKind} onChange={(e) => handleTaskKindChange(e.target.value)}>
                <option value="batch_summary">batch_summary</option>
                <option value="state_delta">state_delta</option>
              </select>
            </label>
            {sameTaskPrompts.length > 0 && (
              <label>
                从已有 Prompt 复制（可选）
                <select value={copyFromId} onChange={(e) => handleCopyFrom(e.target.value)}>
                  <option value="">不复制，新建空白</option>
                  {sameTaskPrompts.map((p) => (
                    <option key={p.id} value={p.id}>{p.name} v{p.version} [{p.source === "system" ? "系统" : "用户"}]</option>
                  ))}
                </select>
              </label>
            )}
            <label>
              名称
              <input value={name} onChange={(e) => setName(e.target.value)} placeholder="输入 Prompt 名称" />
            </label>
            <label>
              System Prompt
              <textarea rows={10} value={systemPrompt} onChange={(e) => setSystemPrompt(e.target.value)} />
            </label>
            <label>
              User Prompt
              <textarea rows={12} value={userPrompt} onChange={(e) => setUserPrompt(e.target.value)} />
            </label>
            <div className="button-row">
              <button onClick={() => setShowCreate(false)}>取消</button>
              <button className="primary" disabled={!name} onClick={create}>
                <Save size={16} />
                <span>保存</span>
              </button>
            </div>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function ProvidersView({ providers, onChanged }: { providers: LlmProviderConfig[]; onChanged: () => Promise<void> }) {
  const NEW_PROVIDER_VALUE = "__new_provider__";
  const [showCreate, setShowCreate] = React.useState(false);
  const [name, setName] = React.useState("");
  const [baseUrl, setBaseUrl] = React.useState("https://api.openai.com/v1");
  const [apiKey, setApiKey] = React.useState("");
  const [modelId, setModelId] = React.useState("gpt-4.1-mini");
  const [maxTokens, setMaxTokens] = React.useState(4096);
  const [maxContextSize, setMaxContextSize] = React.useState(128000);
  const [providerChoice, setProviderChoice] = React.useState(NEW_PROVIDER_VALUE);
  const isCreatingProvider = providerChoice === NEW_PROVIDER_VALUE;

  const [selectedProviderIds, setSelectedProviderIds] = React.useState<Set<number>>(() => new Set(providers.map((p) => p.id)));
  const [providerSearch, setProviderSearch] = React.useState("");

  React.useEffect(() => {
    setSelectedProviderIds((prev) => {
      const next = new Set(prev);
      for (const p of providers) {
        if (!next.has(p.id)) next.add(p.id);
      }
      const validIds = new Set(providers.map((p) => p.id));
      for (const id of next) {
        if (!validIds.has(id)) next.delete(id);
      }
      return next;
    });
  }, [providers]);

  const filteredProviders = providers.filter(
    (p) => p.name.toLowerCase().includes(providerSearch.toLowerCase())
  );

  const allSelected = filteredProviders.length > 0 && filteredProviders.every((p) => selectedProviderIds.has(p.id));

  const toggleAll = () => {
    setSelectedProviderIds((prev) => {
      const next = new Set(prev);
      if (allSelected) {
        for (const p of filteredProviders) next.delete(p.id);
      } else {
        for (const p of filteredProviders) next.add(p.id);
      }
      return next;
    });
  };

  const toggleProvider = (id: number) => {
    setSelectedProviderIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const visibleProviders = providers.filter((p) => selectedProviderIds.has(p.id));

  const createProvider = async () => {
    await api("/api/llm-providers", {
      method: "POST",
      body: JSON.stringify({
        name,
        base_url: baseUrl,
        api_key: apiKey,
        enabled: true,
        models: [{ model_id: modelId, max_tokens: maxTokens, max_context_size: maxContextSize, enabled: true }],
      }),
    });
    setName("");
    setApiKey("");
    setShowCreate(false);
    await onChanged();
  };

  const updateProvider = async (provider: LlmProviderConfig, enabled = provider.enabled) => {
    await api(`/api/llm-providers/${provider.id}`, {
      method: "PUT",
      body: JSON.stringify({
        name: provider.name,
        base_url: provider.base_url,
        enabled,
      }),
    });
    await onChanged();
  };

  const addModel = async () => {
    if (isCreatingProvider) {
      await createProvider();
      return;
    }
    await api(`/api/llm-providers/${providerChoice}/models`, {
      method: "POST",
      body: JSON.stringify({ model_id: modelId, max_tokens: maxTokens, max_context_size: maxContextSize, enabled: true }),
    });
    setShowCreate(false);
    await onChanged();
  };

  const toggleModel = async (model: LlmModelConfig) => {
    await api(`/api/llm-models/${model.id}`, {
      method: "PUT",
      body: JSON.stringify({
        model_id: model.model_id,
        max_tokens: model.max_tokens,
        max_context_size: model.max_context_size,
        enabled: !model.enabled,
      }),
    });
    await onChanged();
  };


  const updateModel = async (model: LlmModelConfig, patch: Partial<Pick<LlmModelConfig, "max_tokens" | "max_context_size">>) => {
    await api(`/api/llm-models/${model.id}`, {
      method: "PUT",
      body: JSON.stringify({
        model_id: model.model_id,
        max_tokens: model.max_tokens,
        max_context_size: model.max_context_size,
        enabled: model.enabled,
        ...patch,
      }),
    });
    await onChanged();
  };
  const setDefaultModel = async (model: LlmModelConfig, taskKind: "batch_summary" | "state_delta") => {
    await api(`/api/llm-models/${model.id}/default`, {
      method: "POST",
      body: JSON.stringify({ task_kind: taskKind }),
    });
    await onChanged();
  };

  const removeModel = async (model: LlmModelConfig) => {
    const ok = window.confirm(`删除模型 ${model.model_id}？历史任务记录会保留，但这个模型配置会从列表中移除。`);
    if (!ok) return;
    await api(`/api/llm-models/${model.id}`, { method: "DELETE" });
    await onChanged();
  };

  const removeProvider = async (provider: LlmProviderConfig) => {
    const ok = window.confirm(`删除厂商 ${provider.name}？该厂商下的模型配置会一起删除，历史任务和输入文件不会删除。`);
    if (!ok) return;
    await api(`/api/llm-providers/${provider.id}`, { method: "DELETE" });
    if (providerChoice === String(provider.id)) {
      setProviderChoice(NEW_PROVIDER_VALUE);
    }
    await onChanged();
  };

  return (
    <section className="task-page">
      <div className="providers-layout">
        {/* Left: provider list */}
        <div className="providers-left">
          <h3>厂商</h3>
          <div className="providers-search">
            <Search size={14} />
            <input
              placeholder="搜索厂商..."
              value={providerSearch}
              onChange={(e) => setProviderSearch(e.target.value)}
            />
          </div>
          <label className="providers-check-all">
            <input
              type="checkbox"
              checked={allSelected}
              ref={(el) => { if (el) el.indeterminate = !allSelected && filteredProviders.some((p) => selectedProviderIds.has(p.id)); }}
              onChange={toggleAll}
            />
            全选 / 全不选
          </label>
          <div className="providers-list">
            {filteredProviders.map((provider) => (
              <div key={provider.id} className="providers-list-item">
                <input
                  type="checkbox"
                  checked={selectedProviderIds.has(provider.id)}
                  onChange={() => toggleProvider(provider.id)}
                />
                <span className="providers-list-name">{provider.name}</span>
                <button className="compact" style={{ padding: "1px 6px", fontSize: 11 }} onClick={() => updateProvider(provider, !provider.enabled)}>
                  {provider.enabled ? "禁用" : "启用"}
                </button>
                <button className="danger compact" style={{ padding: "1px 6px", fontSize: 11 }} onClick={() => {
                  if (window.confirm(`确定删除厂商 "${provider.name}"？该厂商下的所有模型配置会被一并删除，历史任务记录不受影响。`)) {
                    removeProvider(provider);
                  }
                }}>
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
            {filteredProviders.length === 0 && (
              <span style={{ fontSize: 13, color: "#999", padding: "4px 6px" }}>无匹配厂商</span>
            )}
          </div>
        </div>

        {/* Right: model table */}
        <div className="panel providers-right">
          <div className="panel-heading">
            <h2>模型列表</h2>
            <button className="primary" onClick={() => setShowCreate(true)}>
              <Plus size={16} />
              <span>新建</span>
            </button>
          </div>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>厂商</th>
                  <th>模型</th>
                  <th>输出上限</th>
                  <th>输入上下文</th>
                  <th>摘要默认</th>
                  <th>状态默认</th>
                  <th>操作</th>
                </tr>
              </thead>
              <tbody>
                {visibleProviders.flatMap((provider) =>
                  provider.models.map((model) => (
                    <tr key={model.id}>
                      <td>{provider.name}</td>
                      <td>{model.model_id}</td>
                      <td><input type="number" min={1} className="inline-edit" defaultValue={model.max_tokens} onBlur={(e) => { const v = Number(e.target.value); if (v > 0 && v !== model.max_tokens) updateModel(model, { max_tokens: v }); }} /></td>
                      <td><input type="number" min={1} className="inline-edit" defaultValue={model.max_context_size} onBlur={(e) => { const v = Number(e.target.value); if (v > 0 && v !== model.max_context_size) updateModel(model, { max_context_size: v }); }} /></td>
                      <td>
                        <button
                          className={`compact ${model.default_batch_summary ? "btn-default-active" : ""}`}
                          disabled={!provider.enabled || model.default_batch_summary}
                          onClick={() => setDefaultModel(model, "batch_summary")}
                        >
                          {model.default_batch_summary ? "默认" : "设为默认"}
                        </button>
                      </td>
                      <td>
                        <button
                          className={`compact ${model.default_state_delta ? "btn-default-active" : ""}`}
                          disabled={!provider.enabled || model.default_state_delta}
                          onClick={() => setDefaultModel(model, "state_delta")}
                        >
                          {model.default_state_delta ? "默认" : "设为默认"}
                        </button>
                      </td>
                      <td>
                        <button className="danger compact" onClick={() => removeModel(model)}>
                          删除
                        </button>
                      </td>
                    </tr>
                  )),
                )}
                {visibleProviders.length === 0 && (
                  <tr>
                    <td colSpan={7} style={{ textAlign: "center", color: "#999", padding: "24px" }}>
                      请在左侧选择要查看的厂商
                    </td>
                  </tr>
                )}
                {visibleProviders.length > 0 && visibleProviders.every((p) => p.models.length === 0) && (
                  <tr>
                    <td colSpan={7} style={{ textAlign: "center", color: "#999", padding: "24px" }}>
                      选中的厂商暂无模型，请点击上方"新建"添加
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>
      </div>

      {showCreate && (
        <Overlay onClose={() => setShowCreate(false)}>
          <div className="modal-panel">
            <div className="panel-heading">
              <h2>新增模型</h2>
              <button className="icon-button" onClick={() => setShowCreate(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <label>
              厂商
              <select value={providerChoice} onChange={(event) => setProviderChoice(event.target.value)}>
                <option value={NEW_PROVIDER_VALUE}>新建厂商</option>
                {providers.map((provider) => (
                  <option key={provider.id} value={provider.id}>
                    {provider.name}
                  </option>
                ))}
              </select>
            </label>
            {isCreatingProvider && (
              <>
                <label>
                  厂商名称
                  <input value={name} onChange={(event) => setName(event.target.value)} placeholder="OpenAI / OpenRouter / Local Proxy" />
                </label>
                <label>
                  Base URL
                  <input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} />
                </label>
                <label>
                  API Key
                  <input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} />
                </label>
              </>
            )}
            <label>
              模型 ID
              <input value={modelId} onChange={(event) => setModelId(event.target.value)} />
            </label>
            <label>
              输出 Max Tokens
              <input type="number" min={1} value={maxTokens} onChange={(event) => setMaxTokens(Number(event.target.value))} />
            </label>
            <label>
              输入 Max Context Size
              <input type="number" min={1} value={maxContextSize} onChange={(event) => setMaxContextSize(Number(event.target.value))} />
            </label>
            <div className="button-row">
              <button onClick={() => setShowCreate(false)}>取消</button>
              <button
                className="primary"
                disabled={!modelId || (isCreatingProvider && (!name || !baseUrl || !apiKey))}
                onClick={addModel}
              >
                <Save size={16} />
                <span>{isCreatingProvider ? "保存厂商和模型" : "添加模型"}</span>
              </button>
            </div>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function ParametersView({ parameters, onChanged }: { parameters: ParameterVersion[]; onChanged: () => Promise<void> }) {
  const [showCreate, setShowCreate] = React.useState(false);
  const [name, setName] = React.useState("默认处理参数");
  const [config, setConfig] = React.useState<ParameterConfig>(defaultConfig);
  const [editingId, setEditingId] = React.useState<number | null>(null);
  const [editingName, setEditingName] = React.useState("");

  const patchConfig = (patch: Partial<ParameterConfig>) => setConfig((current) => ({ ...current, ...patch }));

  const patchNested = <K extends keyof ParameterConfig>(key: K, value: Partial<ParameterConfig[K]>) => {
    setConfig((current) => ({
      ...current,
      [key]: { ...(current[key] as object), ...value },
    }));
  };

  const resetCreateForm = () => {
    setName("默认处理参数");
    setConfig(defaultConfig);
  };

  const create = async () => {
    const normalizedConfig = {
      ...config,
      chapter_rules: {
        ...config.chapter_rules,
        patterns: config.chapter_rules.patterns.map((pattern) => pattern.trim()).filter(Boolean),
      },
    };
    await api("/api/parameters", {
      method: "POST",
      body: JSON.stringify({ name, config: normalizedConfig, notes: "created from parameter form" }),
    });
    setShowCreate(false);
    resetCreateForm();
    await onChanged();
  };

  const startRename = (parameter: ParameterVersion) => {
    setEditingId(parameter.id);
    setEditingName(parameter.name);
  };

  const saveRename = async (parameter: ParameterVersion) => {
    await api(`/api/parameters/${parameter.id}`, {
      method: "PUT",
      body: JSON.stringify({ name: editingName }),
    });
    setEditingId(null);
    await onChanged();
  };

  const setDefault = async (parameter: ParameterVersion) => {
    await api(`/api/parameters/${parameter.id}/default`, { method: "POST" });
    await onChanged();
  };

  const updateChapterPattern = (index: number, value: string) => {
    patchNested("chapter_rules", {
      patterns: config.chapter_rules.patterns.map((pattern, currentIndex) =>
        currentIndex === index ? value : pattern,
      ),
    });
  };

  const addChapterPattern = () => {
    patchNested("chapter_rules", { patterns: [...config.chapter_rules.patterns, ""] });
  };

  const removeChapterPattern = (index: number) => {
    patchNested("chapter_rules", {
      patterns: config.chapter_rules.patterns.filter((_, currentIndex) => currentIndex !== index),
    });
  };

  return (
    <section className="task-page">
      <div className="panel task-list-panel">
        <div className="panel-heading">
          <h2>参数版本</h2>
          <button className="primary" onClick={() => setShowCreate(true)}>
            <Plus size={16} />
            <span>新建</span>
          </button>
        </div>
        <table>
          <thead>
            <tr>
              <th>ID</th>
              <th>名称</th>
              <th>默认</th>
              <th>Chunk</th>
              <th>Batch</th>
              <th>引用</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            {parameters.map((parameter) => (
              <tr key={parameter.id}>
                <td>{parameter.id}</td>
                <td>
                  {editingId === parameter.id ? (
                    <input value={editingName} onChange={(event) => setEditingName(event.target.value)} />
                  ) : (
                    `${parameter.name} v${parameter.version}`
                  )}
                </td>
                <td>{parameter.is_default ? <span className="status completed">默认</span> : "-"}</td>
                <td>{parameter.config.chunk_target_chars}</td>
                <td>{parameter.config.batch_size}</td>
                <td>{parameter.artifact_count}</td>
                <td>
                  <div className="button-row">
                    {editingId === parameter.id ? (
                      <>
                        <button className="primary compact" disabled={!editingName.trim()} onClick={() => saveRename(parameter)}>
                          <Save size={14} />
                          <span>保存</span>
                        </button>
                        <button className="compact" onClick={() => setEditingId(null)}>取消</button>
                      </>
                    ) : (
                      <button className="compact" onClick={() => startRename(parameter)}>改名称</button>
                    )}
                    <button className="compact" disabled={parameter.is_default} onClick={() => setDefault(parameter)}>
                      设为默认
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {showCreate && (
        <Overlay onClose={() => setShowCreate(false)}>
          <div className="modal-panel task-detail-modal">
            <div className="panel-heading">
              <h2>新建参数版本</h2>
              <button className="icon-button" onClick={() => setShowCreate(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <label>
              名称
              <input value={name} onChange={(event) => setName(event.target.value)} />
            </label>

            <div className="config-section">
              <h3>切块</h3>
              <div className="form-grid">
                <NumberField label="Schema 版本" value={config.schema_version} onChange={(value) => patchConfig({ schema_version: value })} />
                <NumberField label="单 chunk 目标字数" value={config.chunk_target_chars} onChange={(value) => patchConfig({ chunk_target_chars: value })} />
                <NumberField label="Chunk overlap 字数" value={config.chunk_overlap_chars} onChange={(value) => patchConfig({ chunk_overlap_chars: value })} />
                <NumberField label="每批 chunk 数" value={config.batch_size} onChange={(value) => patchConfig({ batch_size: value })} />
                <NumberField label="Batch overlap 字数" value={config.batch_overlap_chars} onChange={(value) => patchConfig({ batch_overlap_chars: value })} />
              </div>
            </div>

            <div className="config-section">
              <h3>Story State</h3>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={config.enable_story_state}
                  onChange={(event) => patchConfig({ enable_story_state: event.target.checked })}
                />
                启用全局 Story State
              </label>
              <NumberField label="每多少个 batch 合并一次 state delta" value={config.state_delta_batch_size} onChange={(value) => patchConfig({ state_delta_batch_size: value })} />
            </div>

            <div className="config-section">
              <h3>并发与限流</h3>
              <div className="form-grid">
                <NumberField label="批次摘要并发数" value={config.concurrency} onChange={(value) => patchConfig({ concurrency: value })} />
                <NumberField label="每分钟请求数" value={config.rate_limit.requests_per_minute} onChange={(value) => patchNested("rate_limit", { requests_per_minute: value })} />
              </div>
              <label className="checkbox-row">
                <input type="checkbox" checked={config.rate_limit.enabled} onChange={(event) => patchNested("rate_limit", { enabled: event.target.checked })} />
                启用全局限流
              </label>
            </div>

            <div className="config-section">
              <h3>重试与校验</h3>
              <div className="form-grid">
                <NumberField label="请求最大重试" value={config.retry.max_request_retries} onChange={(value) => patchNested("retry", { max_request_retries: value })} />
                <NumberField label="JSON 解析重试" value={config.retry.max_json_retries} onChange={(value) => patchNested("retry", { max_json_retries: value })} />
                <NumberField label="初始退避毫秒" value={config.retry.initial_backoff_ms} onChange={(value) => patchNested("retry", { initial_backoff_ms: value })} />
              </div>
              <label className="checkbox-row">
                <input type="checkbox" checked={config.validation.require_json} onChange={(event) => patchNested("validation", { require_json: event.target.checked })} />
                要求合法 JSON
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={config.validation.require_simplified_chinese_values}
                  onChange={(event) => patchNested("validation", { require_simplified_chinese_values: event.target.checked })}
                />
                字符串值要求简体中文
              </label>
            </div>

            <div className="config-section">
              <h3>章节识别</h3>
              <label className="checkbox-row">
                <input type="checkbox" checked={config.chapter_rules.enabled} onChange={(event) => patchNested("chapter_rules", { enabled: event.target.checked })} />
                启用章节识别
              </label>
              <div className="pattern-list">
                {config.chapter_rules.patterns.map((pattern, index) => (
                  <div className="pattern-row" key={index}>
                    <input value={pattern} aria-label={`章节正则 ${index + 1}`} onChange={(event) => updateChapterPattern(index, event.target.value)} />
                    <button className="danger compact" onClick={() => removeChapterPattern(index)}>
                      <Trash2 size={14} />
                      <span>删除</span>
                    </button>
                  </div>
                ))}
              </div>
              <button className="compact" onClick={addChapterPattern}>
                <Plus size={14} />
                <span>新增正则</span>
              </button>
            </div>

            <div className="config-section">
              <h3>输出</h3>
              <label>
                输出格式
                <select value={config.output_format} onChange={(event) => patchConfig({ output_format: event.target.value })}>
                  <option value="json">JSON</option>
                  <option value="markdown">Markdown</option>
                  <option value="json+markdown">JSON + Markdown</option>
                </select>
              </label>
            </div>

            <div className="button-row">
              <button onClick={() => setShowCreate(false)}>取消</button>
              <button className="primary" disabled={!name.trim()} onClick={create}>
                <Settings2 size={16} />
                <span>保存版本</span>
              </button>
            </div>
          </div>
        </Overlay>
      )}
    </section>
  );
}

function NumberField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <label>
      {label}
      <input
        type="number"
        min={0}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </label>
  );
}

function ExportsView({ jobs, selectedJobId }: { jobs: Job[]; selectedJobId: number | null }) {
  const jobId = selectedJobId ?? jobs[0]?.id;
  const [jsonExport, setJsonExport] = React.useState("");

  const loadJson = async () => {
    if (!jobId) return;
    const data = await api<unknown>(`/api/jobs/${jobId}/export/json`);
    setJsonExport(JSON.stringify(data, null, 2));
  };

  return (
    <section className="workspace-grid">
      <div className="panel">
        <div className="panel-heading">
          <h2>导出</h2>
          <Download size={18} />
        </div>
        <p className="muted">当前任务 ID：{jobId ?? "无"}</p>
        <div className="button-row">
          <button className="primary" disabled={!jobId} onClick={loadJson}>
            <Braces size={16} />
            <span>生成 JSON</span>
          </button>
          <a
            className="button-link"
            aria-disabled={!jobId}
            href={jobId ? apiUrl(`/api/jobs/${jobId}/export/markdown`) : undefined}
          >
            <Download size={16} />
            <span>下载 Markdown</span>
          </a>
        </div>
      </div>
      <div className="panel wide">
        <pre>{jsonExport || "JSON 导出会显示在这里"}</pre>
      </div>
    </section>
  );
}

function TablePanel({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="panel table-panel">
      <div className="panel-heading">
        <h2>{title}</h2>
      </div>
      <div className="table-wrap">{children}</div>
    </div>
  );
}

function Metric({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="metric">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function canStartJob(job: Job) {
  return ["pending", "paused", "failed"].includes(job.status);
}

function canPauseJob(job: Job) {
  return job.status === "running";
}

function DetailBlock({ title, value }: { title: string; value: string }) {
  return (
    <section className="detail-block">
      <h3>{title}</h3>
      <p>{value || "-"}</p>
    </section>
  );
}

function EmptyState({ text }: { text: string }) {
  return <div className="empty-state">{text}</div>;
}

function formatChunkRange(summary: BatchSummary) {
  const range = summary.content.chunk_range as { start?: number; end?: number } | undefined;
  return `${range?.start ?? summary.chunk_start}-${range?.end ?? summary.chunk_end}`;
}

function formatChapters(content: Record<string, unknown>) {
  return formatJsonField(content.chapters);
}

function formatSummary(content: Record<string, unknown>) {
  return String(content.summary ?? content.narrative_summary ?? "");
}

function formatJsonField(value: unknown) {
  if (value === null || value === undefined) return "";
  if (typeof value === "string") return value;
  return JSON.stringify(value, null, 2);
}

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && !(init.body instanceof FormData)) {
    headers.set("Content-Type", "application/json");
  }
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 5000);
  try {
    const response = await fetch(apiUrl(path), { ...init, headers, signal: controller.signal });
    if (!response.ok) {
      const text = await response.text();
      throw new Error(text || `${response.status} ${response.statusText}`);
    }
    return response.json();
  } finally {
    clearTimeout(timer);
  }
}
function apiUrl(path: string) {
  if (/^https?:\/\//.test(path)) {
    return path;
  }
  return `${API_BASE_URL}${path}`;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
