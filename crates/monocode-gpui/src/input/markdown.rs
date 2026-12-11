use std::ops::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SpanKind {
    Marker,
    CodeMarker,
    Heading,
    Quote,
    Bold,
    Italic,
    Strike,
    Code,
    CodeBlock,
    Link,
}

/// Tokenizes raw Markdown source into non-overlapping UTF-8 byte ranges for
/// live inline styling in `Input`.
pub(super) fn spans(text: &str) -> Vec<(Range<usize>, SpanKind)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut fence_char = b'\0';
    let mut fence_len = 0usize;

    let mut pos = 0;
    while pos < text.len() {
        let nl = text[pos..]
            .find('\n')
            .map(|n| pos + n)
            .unwrap_or(text.len());
        let line = &text[pos..nl];

        if let Some((indent, ticks_end, is_blank_info)) = fence_line(line) {
            let tick = line.as_bytes()[indent];
            let len = ticks_end - indent;
            if !in_fence {
                in_fence = true;
                fence_char = tick;
                fence_len = len;
                if pos + indent < nl {
                    out.push((pos + indent..nl, SpanKind::Marker));
                }
            } else if tick == fence_char && len >= fence_len && is_blank_info {
                in_fence = false;
                fence_char = b'\0';
                fence_len = 0;
                if pos + indent < nl {
                    out.push((pos + indent..nl, SpanKind::Marker));
                }
            } else if pos < nl {
                out.push((pos..nl, SpanKind::CodeBlock));
            }
        } else if in_fence {
            if pos < nl {
                out.push((pos..nl, SpanKind::CodeBlock));
            }
        } else {
            tokenize_line(line, pos, &mut out);
        }

        pos = if nl < text.len() { nl + 1 } else { text.len() };
    }

    out
}

fn fence_line(line: &str) -> Option<(usize, usize, bool)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let ch = *bytes.get(i)?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let start = i;
    while i < bytes.len() && bytes[i] == ch {
        i += 1;
    }
    if i - start < 3 {
        return None;
    }
    let rest = &line[i..];
    Some((start, i, rest.trim().is_empty()))
}

fn tokenize_line(line: &str, base: usize, out: &mut Vec<(Range<usize>, SpanKind)>) {
    let bytes = line.as_bytes();
    let mut indent = 0;
    while indent < bytes.len() && indent < 3 && bytes[indent] == b' ' {
        indent += 1;
    }

    // ATX heading: `# ` .. `###### `
    if indent < bytes.len() && bytes[indent] == b'#' {
        let mut h = indent;
        while h < bytes.len() && h - indent < 6 && bytes[h] == b'#' {
            h += 1;
        }
        if h < bytes.len() && (bytes[h] == b' ' || bytes[h] == b'\t') {
            let mut body = h;
            while body < bytes.len() && (bytes[body] == b' ' || bytes[body] == b'\t') {
                body += 1;
            }
            out.push((base + indent..base + body, SpanKind::Marker));
            tokenize_inline(&line[body..], base + body, Some(SpanKind::Heading), out);
            return;
        }
    }

    // Blockquote: `> `
    if indent < bytes.len() && bytes[indent] == b'>' {
        let mut q = indent;
        while q < bytes.len() && bytes[q] == b'>' {
            q += 1;
            if q < bytes.len() && (bytes[q] == b' ' || bytes[q] == b'\t') {
                q += 1;
            }
        }
        out.push((base + indent..base + q, SpanKind::Marker));
        tokenize_inline(&line[q..], base + q, Some(SpanKind::Quote), out);
        return;
    }

    // Unordered or ordered list marker (with optional task checkbox)
    if let Some(marker_end) = list_marker_end(line) {
        out.push((base..base + marker_end, SpanKind::Marker));
        tokenize_inline(&line[marker_end..], base + marker_end, None, out);
        return;
    }

    tokenize_inline(line, base, None, out);
}

fn list_marker_end(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    if matches!(bytes[i], b'-' | b'*' | b'+') {
        i += 1;
    } else if bytes[i].is_ascii_digit() {
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i >= bytes.len() || !matches!(bytes[i], b'.' | b')') {
            return None;
        }
        i += 1;
    } else {
        return None;
    }
    if i >= bytes.len() || !matches!(bytes[i], b' ' | b'\t') {
        return None;
    }
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    // Optional task checkbox: `[ ] ` or `[x] ` / `[X] `
    if i + 4 <= bytes.len()
        && bytes[i] == b'['
        && matches!(bytes[i + 1], b' ' | b'x' | b'X')
        && bytes[i + 2] == b']'
        && matches!(bytes[i + 3], b' ' | b'\t')
    {
        i += 4;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
    }
    Some(i)
}

fn tokenize_inline(
    text: &str,
    base: usize,
    default_kind: Option<SpanKind>,
    out: &mut Vec<(Range<usize>, SpanKind)>,
) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut plain_start = 0;

    let flush_default = |start: usize, end: usize, out: &mut Vec<(Range<usize>, SpanKind)>| {
        if let Some(kind) = default_kind
            && start < end
        {
            out.push((base + start..base + end, kind));
        }
    };

    while i < len {
        let ch = bytes[i];

        // Escaped character
        if ch == b'\\' && i + 1 < len {
            let next_len = text[i + 1..].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }

        // Inline code: `` `...` ``
        if ch == b'`' {
            let mut tick_end = i;
            while tick_end < len && bytes[tick_end] == b'`' {
                tick_end += 1;
            }
            let ticks = &text[i..tick_end];
            if let Some(rel_close) = text[tick_end..].find(ticks) {
                let close = tick_end + rel_close;
                if close > tick_end {
                    flush_default(plain_start, i, out);
                    out.push((base + i..base + tick_end, SpanKind::CodeMarker));
                    out.push((base + tick_end..base + close, SpanKind::Code));
                    out.push((
                        base + close..base + close + ticks.len(),
                        SpanKind::CodeMarker,
                    ));
                    i = close + ticks.len();
                    plain_start = i;
                    continue;
                }
            }
            i = tick_end;
            continue;
        }

        // Link: `[label](url)`
        if ch == b'['
            && let Some(rel_bracket) = text[i + 1..].find(']')
        {
            let close_bracket = i + 1 + rel_bracket;
            if close_bracket > i + 1
                && bytes.get(close_bracket + 1) == Some(&b'(')
                && let Some(rel_paren) = text[close_bracket + 2..].find(')')
            {
                let close_paren = close_bracket + 2 + rel_paren;
                flush_default(plain_start, i, out);
                out.push((base + i..base + i + 1, SpanKind::Marker));
                out.push((base + i + 1..base + close_bracket, SpanKind::Link));
                out.push((
                    base + close_bracket..base + close_paren + 1,
                    SpanKind::Marker,
                ));
                i = close_paren + 1;
                plain_start = i;
                continue;
            }
        }

        // Bold: `**...**` or `__...__`
        if (ch == b'*' && bytes.get(i + 1) == Some(&b'*'))
            || (ch == b'_' && bytes.get(i + 1) == Some(&b'_'))
        {
            let delim = &text[i..i + 2];
            if let Some(rel_close) = text[i + 2..].find(delim) {
                let close = i + 2 + rel_close;
                if close > i + 2 && bytes[i + 2] != b' ' {
                    flush_default(plain_start, i, out);
                    out.push((base + i..base + i + 2, SpanKind::Marker));
                    out.push((base + i + 2..base + close, SpanKind::Bold));
                    out.push((base + close..base + close + 2, SpanKind::Marker));
                    i = close + 2;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Strikethrough: `~~...~~`
        if ch == b'~'
            && bytes.get(i + 1) == Some(&b'~')
            && let Some(rel_close) = text[i + 2..].find("~~")
        {
            let close = i + 2 + rel_close;
            if close > i + 2 && bytes[i + 2] != b' ' {
                flush_default(plain_start, i, out);
                out.push((base + i..base + i + 2, SpanKind::Marker));
                out.push((base + i + 2..base + close, SpanKind::Strike));
                out.push((base + close..base + close + 2, SpanKind::Marker));
                i = close + 2;
                plain_start = i;
                continue;
            }
        }

        // Italic: `*...*`
        if ch == b'*'
            && bytes.get(i + 1) != Some(&b'*')
            && bytes.get(i + 1) != Some(&b' ')
            && let Some(rel_close) = text[i + 1..].find('*')
        {
            let close = i + 1 + rel_close;
            if close > i + 1 && bytes[close - 1] != b' ' && bytes.get(close + 1) != Some(&b'*') {
                flush_default(plain_start, i, out);
                out.push((base + i..base + i + 1, SpanKind::Marker));
                out.push((base + i + 1..base + close, SpanKind::Italic));
                out.push((base + close..base + close + 1, SpanKind::Marker));
                i = close + 1;
                plain_start = i;
                continue;
            }
        }

        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }

    flush_default(plain_start, len, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_headings_inline_styles_lists_links_and_fences() {
        let sample = "# Title with **bold** and `code`\n> quote *em* ~~no~~\n- [x] [site](https://usemono.dev)\n```rs\nlet x = **raw**;\n```";
        let result = spans(sample);
        let texts: Vec<(&str, SpanKind)> = result
            .iter()
            .map(|(range, kind)| (&sample[range.clone()], *kind))
            .collect();
        assert!(texts.contains(&("# ", SpanKind::Marker)));
        assert!(texts.contains(&("Title with ", SpanKind::Heading)));
        assert!(texts.contains(&("bold", SpanKind::Bold)));
        assert!(texts.contains(&("code", SpanKind::Code)));
        assert!(texts.contains(&("em", SpanKind::Italic)));
        assert!(texts.contains(&("no", SpanKind::Strike)));
        assert!(texts.contains(&("site", SpanKind::Link)));
        assert!(texts.contains(&("let x = **raw**;", SpanKind::CodeBlock)));
    }

    #[test]
    fn handles_multibyte_unicode_without_panicking() {
        let sample = "Hello café **über** `日本語` *élan*";
        let result = spans(sample);
        for (range, _) in &result {
            assert!(sample.is_char_boundary(range.start));
            assert!(sample.is_char_boundary(range.end));
        }
    }
}
