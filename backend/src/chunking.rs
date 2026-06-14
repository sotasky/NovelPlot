use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct NewChunk {
    pub chunk_index: i64,
    pub start_char: i64,
    pub end_char: i64,
    pub chapter_hint: String,
    pub estimated_tokens: i64,
    pub content: String,
}

#[derive(Debug, Clone)]
struct ChapterMarker {
    char_pos: usize,
    title: String,
}

pub fn split_text(content: &str, target_chars: usize, overlap_chars: usize) -> Vec<NewChunk> {
    let chars: Vec<char> = content.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }

    let target_chars = target_chars.max(500);
    let overlap_chars = overlap_chars.min(target_chars.saturating_sub(1));
    let chapters = detect_chapters(content);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    let mut index = 0i64;

    while start < chars.len() {
        let mut end = (start + target_chars).min(chars.len());
        if end < chars.len() {
            if let Some(boundary) = find_nearby_boundary(&chars, start, end) {
                end = boundary;
            }
        }
        if end <= start {
            end = (start + target_chars).min(chars.len());
        }

        let text: String = chars[start..end].iter().collect();
        chunks.push(NewChunk {
            chunk_index: index,
            start_char: start as i64,
            end_char: end as i64,
            chapter_hint: chapter_for(&chapters, start),
            estimated_tokens: estimate_tokens(&text),
            content: text,
        });

        if end == chars.len() {
            break;
        }
        start = end.saturating_sub(overlap_chars);
        index += 1;
    }

    chunks
}

fn find_nearby_boundary(chars: &[char], start: usize, preferred_end: usize) -> Option<usize> {
    let min = start + ((preferred_end - start) * 7 / 10);
    for pos in (min..preferred_end).rev() {
        if matches!(chars[pos], '\n' | '。' | '！' | '？') {
            return Some(pos + 1);
        }
    }
    None
}

fn detect_chapters(content: &str) -> Vec<ChapterMarker> {
    let mut markers = Vec::new();
    let mut char_pos = 0usize;
    for line in content.lines() {
        let trimmed = line.trim();
        if looks_like_chapter(trimmed) {
            markers.push(ChapterMarker {
                char_pos,
                title: trimmed.chars().take(80).collect(),
            });
        }
        char_pos += line.chars().count() + 1;
    }
    markers
}

fn looks_like_chapter(line: &str) -> bool {
    if line.is_empty() || line.chars().count() > 80 {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    (line.starts_with('第') && (line.contains('章') || line.contains('回') || line.contains('节')))
        || lower.starts_with("chapter ")
        || lower.starts_with("part ")
}

fn chapter_for(markers: &[ChapterMarker], start: usize) -> String {
    markers
        .iter()
        .take_while(|marker| marker.char_pos <= start)
        .last()
        .map(|marker| marker.title.clone())
        .unwrap_or_else(|| "未识别章节".to_string())
}

pub fn estimate_tokens(text: &str) -> i64 {
    let chars = text.chars().count() as i64;
    ((chars as f64) / 1.8).ceil() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_with_stable_ranges() {
        let text = "第一章 起始\n".to_string()
            + &"甲".repeat(1200)
            + "\n第二章 转折\n"
            + &"乙".repeat(1200);
        let chunks = split_text(&text, 800, 20);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks[0].chunk_index, 0);
        assert_eq!(chunks[0].start_char, 0);
        assert!(chunks[1].start_char < chunks[0].end_char);
    }

    #[test]
    fn detects_chapter_heading() {
        let chunks = split_text("第一章 风起\n正文", 500, 0);
        assert_eq!(chunks[0].chapter_hint, "第一章 风起");
    }
}
