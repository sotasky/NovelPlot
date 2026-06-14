import React from "react";
import ReactDOM from "react-dom/client";
import {
  Archive,
  BookOpen,
  Braces,
  ClipboardList,
  Database,
  Download,
  FileText,
  Pause,
  Play,
  RefreshCw,
  Settings2,
  Upload,
} from "lucide-react";
import "./styles.css";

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
  content: string;
  artifact_count: number;
};

type ParameterVersion = {
  id: number;
  set_id: number;
  version: number;
  name: string;
  config: ParameterConfig;
  artifact_count: number;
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

type Job = {
  id: number;
  text_id: number;
  text_title: string;
  prompt_version_id: number;
  parameter_version_id: number;
  model_route_id: number;
  status: string;
  total_chunks: number;
  processed_chunks: number;
  total_batches: number;
  completed_batches: number;
  current_error?: string | null;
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
  schema_version: number;
  json_parse_status: string;
  validation_status: string;
  total_tokens?: number | null;
  content_hash: string;
  content: Record<string, unknown>;
};

const defaultPrompt = `你是长篇叙事文本整理助手。
请仅基于输入原文生成合法 JSON。
JSON key 使用英文，字符串值使用简体中文。
不要编造原文没有的信息，低价值内容应压缩或丢弃。
输出字段必须包含 schema_version、batch_index、chunk_range、chapters、narrative_summary、key_events、character_changes、new_foreshadowing、resolved_foreshadowing、compressed_low_value_content。`;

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
    patterns: ["第*章", "第*回", "Chapter *"],
  },
};

const tabs = [
  { id: "texts", label: "文本库", icon: BookOpen },
  { id: "jobs", label: "任务", icon: ClipboardList },
  { id: "summaries", label: "摘要", icon: Braces },
  { id: "prompts", label: "提示词", icon: FileText },
  { id: "parameters", label: "参数", icon: Settings2 },
  { id: "exports", label: "导出", icon: Archive },
] as const;

type TabId = (typeof tabs)[number]["id"];

function App() {
  const [activeTab, setActiveTab] = React.useState<TabId>("texts");
  const [texts, setTexts] = React.useState<TextItem[]>([]);
  const [prompts, setPrompts] = React.useState<PromptVersion[]>([]);
  const [parameters, setParameters] = React.useState<ParameterVersion[]>([]);
  const [jobs, setJobs] = React.useState<Job[]>([]);
  const [selectedJobId, setSelectedJobId] = React.useState<number | null>(null);
  const [progress, setProgress] = React.useState<JobProgress | null>(null);
  const [summaries, setSummaries] = React.useState<BatchSummary[]>([]);
  const [selectedSummary, setSelectedSummary] = React.useState<BatchSummary | null>(null);
  const [status, setStatus] = React.useState("未连接");

  const refreshAll = React.useCallback(async () => {
    const [textsData, promptsData, parametersData, jobsData] = await Promise.all([
      api<TextItem[]>("/api/texts"),
      api<PromptVersion[]>("/api/prompts"),
      api<ParameterVersion[]>("/api/parameters"),
      api<Job[]>("/api/jobs"),
    ]);
    setTexts(textsData);
    setPrompts(promptsData);
    setParameters(parametersData);
    setJobs(jobsData);
    if (!selectedJobId && jobsData.length > 0) {
      setSelectedJobId(jobsData[0].id);
    }
    setStatus("已同步");
  }, [selectedJobId]);

  React.useEffect(() => {
    refreshAll().catch((error) => setStatus(error.message));
  }, [refreshAll]);

  React.useEffect(() => {
    if (!selectedJobId) {
      setProgress(null);
      setSummaries([]);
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
        setSummaries(summaryData);
        setSelectedSummary((current) => current ?? summaryData[0] ?? null);
      }
    };
    load().catch((error) => setStatus(error.message));
    const timer = window.setInterval(() => {
      load().catch((error) => setStatus(error.message));
    }, 2500);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [selectedJobId]);

  const selectedJob = progress?.job ?? jobs.find((job) => job.id === selectedJobId) ?? null;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <Database size={24} />
          <div>
            <strong>NovelPlot</strong>
            <span>故事线工作台</span>
          </div>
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
                <span>{tab.label}</span>
              </button>
            );
          })}
        </nav>
      </aside>

      <main>
        <header className="topbar">
          <div>
            <h1>{tabs.find((tab) => tab.id === activeTab)?.label}</h1>
            <p>{status}</p>
          </div>
          <button className="icon-button" onClick={() => refreshAll()} title="刷新">
            <RefreshCw size={18} />
          </button>
        </header>

        {activeTab === "texts" && (
          <TextsView texts={texts} onUploaded={refreshAll} />
        )}
        {activeTab === "jobs" && (
          <JobsView
            texts={texts}
            prompts={prompts}
            parameters={parameters}
            jobs={jobs}
            selectedJob={selectedJob}
            progress={progress}
            selectedJobId={selectedJobId}
            onSelectedJob={setSelectedJobId}
            onChanged={refreshAll}
          />
        )}
        {activeTab === "summaries" && (
          <SummariesView
            summaries={summaries}
            selectedSummary={selectedSummary}
            onSelect={setSelectedSummary}
          />
        )}
        {activeTab === "prompts" && (
          <PromptsView prompts={prompts} onChanged={refreshAll} />
        )}
        {activeTab === "parameters" && (
          <ParametersView parameters={parameters} onChanged={refreshAll} />
        )}
        {activeTab === "exports" && <ExportsView jobs={jobs} selectedJobId={selectedJobId} />}
      </main>
    </div>
  );
}

function TextsView({ texts, onUploaded }: { texts: TextItem[]; onUploaded: () => Promise<void> }) {
  const [file, setFile] = React.useState<File | null>(null);
  const [title, setTitle] = React.useState("");
  const [busy, setBusy] = React.useState(false);

  const upload = async () => {
    if (!file) return;
    setBusy(true);
    const body = new FormData();
    body.append("file", file);
    body.append("title", title);
    await api("/api/texts", { method: "POST", body });
    setFile(null);
    setTitle("");
    setBusy(false);
    await onUploaded();
  };

  return (
    <section className="workspace-grid">
      <div className="panel">
        <div className="panel-heading">
          <h2>上传 TXT</h2>
          <Upload size={18} />
        </div>
        <label>
          文件
          <input type="file" accept=".txt,text/plain" onChange={(event) => setFile(event.target.files?.[0] ?? null)} />
        </label>
        <label>
          标题
          <input value={title} onChange={(event) => setTitle(event.target.value)} placeholder="默认使用文件名" />
        </label>
        <button className="primary" disabled={!file || busy} onClick={upload}>
          <Upload size={16} />
          <span>{busy ? "上传中" : "上传"}</span>
        </button>
      </div>
      <TablePanel title="已上传文本">
        <table>
          <thead>
            <tr>
              <th>ID</th>
              <th>标题</th>
              <th>文件</th>
              <th>字符数</th>
              <th>哈希</th>
            </tr>
          </thead>
          <tbody>
            {texts.map((text) => (
              <tr key={text.id}>
                <td>{text.id}</td>
                <td>{text.title}</td>
                <td>{text.original_filename}</td>
                <td>{text.char_count.toLocaleString()}</td>
                <td className="mono">{text.content_hash.slice(0, 12)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TablePanel>
    </section>
  );
}

function JobsView(props: {
  texts: TextItem[];
  prompts: PromptVersion[];
  parameters: ParameterVersion[];
  jobs: Job[];
  selectedJob: Job | null;
  progress: JobProgress | null;
  selectedJobId: number | null;
  onSelectedJob: (id: number) => void;
  onChanged: () => Promise<void>;
}) {
  const [textId, setTextId] = React.useState("");
  const [promptId, setPromptId] = React.useState("");
  const [parameterId, setParameterId] = React.useState("");

  React.useEffect(() => {
    setTextId((current) => current || String(props.texts[0]?.id ?? ""));
    setPromptId((current) => current || String(props.prompts[0]?.id ?? ""));
    setParameterId((current) => current || String(props.parameters[0]?.id ?? ""));
  }, [props.texts, props.prompts, props.parameters]);

  const createJob = async () => {
    const result = await api<{ id: number }>("/api/jobs", {
      method: "POST",
      body: JSON.stringify({
        text_id: Number(textId),
        prompt_version_id: Number(promptId),
        parameter_version_id: Number(parameterId),
      }),
    });
    props.onSelectedJob(result.id);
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

  const percent = Math.round((props.progress?.percent_batches ?? 0) * 100);

  return (
    <section className="workspace-grid">
      <div className="panel">
        <div className="panel-heading">
          <h2>创建任务</h2>
          <ClipboardList size={18} />
        </div>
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
          提示词版本
          <select value={promptId} onChange={(event) => setPromptId(event.target.value)}>
            {props.prompts.map((prompt) => (
              <option key={prompt.id} value={prompt.id}>
                #{prompt.id} {prompt.name} v{prompt.version}
              </option>
            ))}
          </select>
        </label>
        <label>
          参数版本
          <select value={parameterId} onChange={(event) => setParameterId(event.target.value)}>
            {props.parameters.map((parameter) => (
              <option key={parameter.id} value={parameter.id}>
                #{parameter.id} {parameter.name} v{parameter.version}
              </option>
            ))}
          </select>
        </label>
        <button className="primary" disabled={!textId || !promptId || !parameterId} onClick={createJob}>
          <Play size={16} />
          <span>创建任务</span>
        </button>
      </div>

      <div className="panel wide">
        <div className="panel-heading">
          <h2>任务进度</h2>
          <span className={`status ${props.selectedJob?.status ?? "pending"}`}>{props.selectedJob?.status ?? "未选择"}</span>
        </div>
        {props.selectedJob ? (
          <>
            <div className="metric-row">
              <Metric label="总 chunks" value={props.selectedJob.total_chunks} />
              <Metric label="总 batches" value={props.selectedJob.total_batches} />
              <Metric label="已完成" value={props.selectedJob.completed_batches} />
              <Metric label="进度" value={`${percent}%`} />
            </div>
            <div className="progress-track">
              <div style={{ width: `${percent}%` }} />
            </div>
            <div className="button-row">
              <button className="primary" onClick={() => start(props.selectedJob!.id)}>
                <Play size={16} />
                <span>启动/恢复</span>
              </button>
              <button onClick={() => pause(props.selectedJob!.id)}>
                <Pause size={16} />
                <span>暂停</span>
              </button>
            </div>
            {props.selectedJob.current_error && <p className="error-text">{props.selectedJob.current_error}</p>}
            <h3>事件</h3>
            <ul className="event-list">
              {props.progress?.latest_events.map((event) => (
                <li key={event.id}>
                  <span className={event.level}>{event.level}</span>
                  <strong>{event.message}</strong>
                  <time>{event.created_at}</time>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <EmptyState text="暂无任务" />
        )}
      </div>

      <TablePanel title="任务列表">
        <table>
          <thead>
            <tr>
              <th>ID</th>
              <th>文本</th>
              <th>状态</th>
              <th>Prompt</th>
              <th>Param</th>
              <th>Batch</th>
            </tr>
          </thead>
          <tbody>
            {props.jobs.map((job) => (
              <tr
                key={job.id}
                className={job.id === props.selectedJobId ? "selected" : ""}
                onClick={() => props.onSelectedJob(job.id)}
              >
                <td>{job.id}</td>
                <td>{job.text_title}</td>
                <td><span className={`status ${job.status}`}>{job.status}</span></td>
                <td>{job.prompt_version_id}</td>
                <td>{job.parameter_version_id}</td>
                <td>{job.completed_batches}/{job.total_batches}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TablePanel>
    </section>
  );
}

function SummariesView(props: {
  summaries: BatchSummary[];
  selectedSummary: BatchSummary | null;
  onSelect: (summary: BatchSummary) => void;
}) {
  return (
    <section className="split-view">
      <TablePanel title="批次摘要">
        <table>
          <thead>
            <tr>
              <th>Batch</th>
              <th>Chunk</th>
              <th>校验</th>
              <th>Tokens</th>
            </tr>
          </thead>
          <tbody>
            {props.summaries.map((summary) => (
              <tr
                key={summary.id}
                className={summary.id === props.selectedSummary?.id ? "selected" : ""}
                onClick={() => props.onSelect(summary)}
              >
                <td>{summary.batch_index}</td>
                <td>{summary.chunk_start}-{summary.chunk_end}</td>
                <td>{summary.validation_status}</td>
                <td>{summary.total_tokens ?? "-"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TablePanel>
      <div className="panel detail-panel">
        <div className="panel-heading">
          <h2>生成物详情</h2>
          <Braces size={18} />
        </div>
        {props.selectedSummary ? (
          <>
            <div className="lineage-grid">
              <Metric label="Prompt" value={props.selectedSummary.prompt_version_id} />
              <Metric label="Parameter" value={props.selectedSummary.parameter_version_id} />
              <Metric label="Model Route" value={props.selectedSummary.model_route_id} />
              <Metric label="Hash" value={props.selectedSummary.content_hash.slice(0, 12)} />
            </div>
            <pre>{JSON.stringify(props.selectedSummary.content, null, 2)}</pre>
          </>
        ) : (
          <EmptyState text="选择一个摘要查看详情" />
        )}
      </div>
    </section>
  );
}

function PromptsView({ prompts, onChanged }: { prompts: PromptVersion[]; onChanged: () => Promise<void> }) {
  const [name, setName] = React.useState("批次摘要默认提示词");
  const [content, setContent] = React.useState(defaultPrompt);

  const create = async () => {
    await api("/api/prompts", {
      method: "POST",
      body: JSON.stringify({
        name,
        purpose: "batch_summary",
        content,
        author_note: "phase-1 default",
      }),
    });
    await onChanged();
  };

  return (
    <section className="workspace-grid">
      <div className="panel">
        <div className="panel-heading">
          <h2>新建提示词版本</h2>
          <FileText size={18} />
        </div>
        <label>
          名称
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label>
          内容
          <textarea rows={12} value={content} onChange={(event) => setContent(event.target.value)} />
        </label>
        <button className="primary" onClick={create}>
          <FileText size={16} />
          <span>保存版本</span>
        </button>
      </div>
      <TablePanel title="提示词版本">
        <table>
          <thead>
            <tr>
              <th>ID</th>
              <th>名称</th>
              <th>用途</th>
              <th>引用</th>
            </tr>
          </thead>
          <tbody>
            {prompts.map((prompt) => (
              <tr key={prompt.id}>
                <td>{prompt.id}</td>
                <td>{prompt.name} v{prompt.version}</td>
                <td>{prompt.purpose}</td>
                <td>{prompt.artifact_count}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TablePanel>
    </section>
  );
}

function ParametersView({ parameters, onChanged }: { parameters: ParameterVersion[]; onChanged: () => Promise<void> }) {
  const [name, setName] = React.useState("默认处理参数");
  const [configText, setConfigText] = React.useState(JSON.stringify(defaultConfig, null, 2));

  const create = async () => {
    await api("/api/parameters", {
      method: "POST",
      body: JSON.stringify({
        name,
        config: JSON.parse(configText),
        notes: "phase-1 default",
      }),
    });
    await onChanged();
  };

  return (
    <section className="workspace-grid">
      <div className="panel">
        <div className="panel-heading">
          <h2>新建参数版本</h2>
          <Settings2 size={18} />
        </div>
        <label>
          名称
          <input value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <label>
          JSON
          <textarea rows={16} className="mono-input" value={configText} onChange={(event) => setConfigText(event.target.value)} />
        </label>
        <button className="primary" onClick={create}>
          <Settings2 size={16} />
          <span>保存版本</span>
        </button>
      </div>
      <TablePanel title="参数版本">
        <table>
          <thead>
            <tr>
              <th>ID</th>
              <th>名称</th>
              <th>Chunk</th>
              <th>Batch</th>
              <th>引用</th>
            </tr>
          </thead>
          <tbody>
            {parameters.map((parameter) => (
              <tr key={parameter.id}>
                <td>{parameter.id}</td>
                <td>{parameter.name} v{parameter.version}</td>
                <td>{parameter.config.chunk_target_chars}</td>
                <td>{parameter.config.batch_size}</td>
                <td>{parameter.artifact_count}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TablePanel>
    </section>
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
          <a className="button-link" aria-disabled={!jobId} href={jobId ? `/api/jobs/${jobId}/export/markdown` : undefined}>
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

function EmptyState({ text }: { text: string }) {
  return <div className="empty-state">{text}</div>;
}

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && !(init.body instanceof FormData)) {
    headers.set("Content-Type", "application/json");
  }
  const response = await fetch(path, { ...init, headers });
  if (!response.ok) {
    const text = await response.text();
    throw new Error(text || `${response.status} ${response.statusText}`);
  }
  return response.json();
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
