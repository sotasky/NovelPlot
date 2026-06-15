# -*- coding: utf-8 -*-
import re

with open(r'D:\projects\NovelPlot\src\main.tsx', 'r', encoding='utf-8') as f:
    content = f.read()

# Add TextChunk type
old_type = 'type TextItem = {'
new_type = '''type TextChunk = {
  id: number;
  chunk_index: number;
  start_char: number;
  end_char: number;
  chapter_hint: string;
  estimated_tokens: number;
  content: string;
};

type TextChunksResponse = {
  chunks: TextChunk[];
  total: number;
  page: number;
  page_size: number;
};

type TextItem = {'''
content = content.replace(old_type, new_type)

# Add state for chunks modal
old_state = 'const [busy, setBusy] = React.useState(false);\n  const [error, setError] = React.useState("");'
new_state = '''const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState("");
  const [showChunks, setShowChunks] = React.useState(false);
  const [selectedTextId, setSelectedTextId] = React.useState<number | null>(null);
  const [selectedTextTitle, setSelectedTextTitle] = React.useState("");
  const [chunks, setChunks] = React.useState<TextChunk[]>([]);
  const [chunksTotal, setChunksTotal] = React.useState(0);
  const [chunksPage, setChunksPage] = React.useState(1);
  const [chunksLoading, setChunksLoading] = React.useState(false);
  const [expandedChunkId, setExpandedChunkId] = React.useState<number | null>(null);'''
content = content.replace(old_state, new_state)

# Add loadChunks function
old_upload = 'const upload = async () => {'
new_upload = '''const loadChunks = async (textId: number, page: number = 1) => {
    setChunksLoading(true);
    try {
      const data = await api<TextChunksResponse>(
        `/api/texts/${textId}/chunks?page=${page}&page_size=50`
      );
      setChunks(data.chunks);
      setChunksTotal(data.total);
      setChunksPage(data.page);
    } catch (err) {
      console.error("Failed to load chunks:", err);
    } finally {
      setChunksLoading(false);
    }
  };

  const handleDoubleClick = (text: TextItem) => {
    setSelectedTextId(text.id);
    setSelectedTextTitle(text.title);
    setShowChunks(true);
    loadChunks(text.id, 1);
  };

  const upload = async () => {'''
content = content.replace(old_upload, new_upload)

# Add onDoubleClick to table rows
old_row = '                <tr key={text.id}>\n                  <td>{text.id}</td>'
new_row = '                <tr key={text.id} onDoubleClick={() => handleDoubleClick(text)} style={{ cursor: "pointer" }}>\n                  <td>{text.id}</td>'
content = content.replace(old_row, new_row)

# Add chunks modal
old_modal = '      {showUpload && ('
new_modal = '''{showChunks && (
        <div className="modal-backdrop" role="presentation" onClick={() => setShowChunks(false)}>
          <div className="modal-panel" style={{ maxWidth: "800px", maxHeight: "80vh" }} onClick={(e) => e.stopPropagation()}>
            <div className="panel-heading">
              <h2>文本分块 - {selectedTextTitle}</h2>
              <button className="icon-button" onClick={() => setShowChunks(false)} title="关闭">
                <X size={18} />
              </button>
            </div>
            <div style={{ padding: "16px", overflowY: "auto", maxHeight: "calc(80vh - 120px)" }}>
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
                            字符 {chunk.start_char}-{chunk.end_char} | ~{chunk.estimated_tokens} tokens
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
        </div>
      )}

      {showUpload && ('''
content = content.replace(old_modal, new_modal)

with open(r'D:\projects\NovelPlot\src\main.tsx', 'w', encoding='utf-8') as f:
    f.write(content)

print('Frontend updated successfully')
