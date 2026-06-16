use regex::Regex;
use serde::Serialize;

use crate::models::ChapterRuleConfig;

#[derive(Debug, Clone, Serialize)]
pub struct NewChunk {
    pub chunk_index: i64,
    pub start_char: i64,
    pub end_char: i64,
    pub chapter_hint: String,
    pub token_count: i64,
    pub content: String,
}

#[derive(Debug, Clone)]
struct ChapterMarker {
    char_pos: usize,
    title: String,
}

pub fn split_text(
    content: &str,
    target_chars: usize,
    overlap_chars: usize,
    chapter_rules: Option<&ChapterRuleConfig>,
) -> Vec<NewChunk> {
    let chars: Vec<char> = content.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }

    let target_chars = target_chars.max(500);
    let overlap_chars = overlap_chars.min(target_chars.saturating_sub(1));
    let chapters = detect_chapters(content, chapter_rules);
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
        let token_count = count_input_tokens(&text);
        chunks.push(NewChunk {
            chunk_index: index,
            start_char: start as i64,
            end_char: end as i64,
            chapter_hint: chapter_for(&chapters, start),
            token_count,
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

fn detect_chapters(content: &str, chapter_rules: Option<&ChapterRuleConfig>) -> Vec<ChapterMarker> {
    let regexes = chapter_regexes(chapter_rules);
    if regexes.is_empty() {
        return Vec::new();
    }

    let mut markers = Vec::new();
    let mut char_pos = 0usize;
    for line in content.lines() {
        let trimmed = line.trim();
        if looks_like_chapter(trimmed, &regexes) {
            markers.push(ChapterMarker {
                char_pos,
                title: trimmed.chars().take(80).collect(),
            });
        }
        char_pos += line.chars().count() + 1;
    }
    markers
}

fn chapter_regexes(chapter_rules: Option<&ChapterRuleConfig>) -> Vec<Regex> {
    let Some(chapter_rules) = chapter_rules else {
        return default_chapter_patterns();
    };
    if !chapter_rules.enabled {
        return Vec::new();
    }
    let patterns: Vec<&str> = chapter_rules
        .patterns
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .collect();
    if patterns.is_empty() {
        return default_chapter_patterns();
    }
    patterns
        .into_iter()
        .filter_map(|pattern| Regex::new(pattern).ok())
        .collect()
}

fn default_chapter_patterns() -> Vec<Regex> {
    [
        r"第[零一二三四五六七八九十百千万\d]+章",
        r"第[零一二三四五六七八九十百千万\d]+节",
        r"Chapter\s+\d+",
        r"CHAPTER\s+\d+",
        "开篇",
        "开头",
    ]
    .into_iter()
    .filter_map(|pattern| Regex::new(pattern).ok())
    .collect()
}

fn looks_like_chapter(line: &str, regexes: &[Regex]) -> bool {
    if line.is_empty() || line.chars().count() > 80 {
        return false;
    }
    regexes.iter().any(|regex| regex.is_match(line))
}

fn chapter_for(markers: &[ChapterMarker], start: usize) -> String {
    markers
        .iter()
        .take_while(|marker| marker.char_pos <= start)
        .last()
        .map(|marker| marker.title.clone())
        .unwrap_or_else(|| "未识别章节".to_string())
}

pub fn count_input_tokens(text: &str) -> i64 {
    let mut tokens = 0i64;
    let mut in_ascii_word = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if !in_ascii_word {
                tokens += 1;
                in_ascii_word = true;
            }
            continue;
        }
        in_ascii_word = false;
        if ch.is_whitespace() {
            continue;
        }
        tokens += 1;
    }
    tokens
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
        let chunks = split_text(&text, 800, 20, None);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks[0].chunk_index, 0);
        assert_eq!(chunks[0].start_char, 0);
        assert!(chunks[1].start_char < chunks[0].end_char);
    }

    #[test]
    fn detects_chapter_heading() {
        let chunks = split_text("第一章 风起\n正文", 500, 0, None);
        assert_eq!(chunks[0].chapter_hint, "第一章 风起");
    }

    #[test]
    fn detects_configured_chapter_regex() {
        let rules = ChapterRuleConfig {
            enabled: true,
            patterns: vec![r"卷首".to_string()],
        };
        let chunks = split_text("卷首\n正文", 500, 0, Some(&rules));
        assert_eq!(chunks[0].chapter_hint, "卷首");
    }
}
