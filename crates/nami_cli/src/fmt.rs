/// Deterministic, comment-preserving formatter for Nami (`.nm`) source files.
///
/// - Normalizes CRLF to LF and strips trailing horizontal whitespace.
/// - Collapses consecutive blank lines to at most one.
/// - Applies consistent 2-space indentation tracking `{ }`, `( )`, and `[ ]`
///   outside strings, template literals, and `//` / `/* ... */` comments.
/// - Always ends non-empty files with a single trailing newline.
pub fn format_source(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len() + 1);
    let mut indent: usize = 0;
    let mut in_block_comment = false;
    let mut prev_blank = true;

    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;

        // Dedent lines starting with closing delimiters (or continuation `|` in union defs if already indented).
        let leading_closes = if in_block_comment {
            0
        } else {
            count_leading_closes(trimmed)
        };
        let line_indent = indent.saturating_sub(leading_closes);
        for _ in 0..line_indent {
            out.push_str("  ");
        }
        out.push_str(trimmed);
        out.push('\n');

        let (opens, closes, next_in_block) = scan_delims(trimmed, in_block_comment);
        in_block_comment = next_in_block;
        // Adjust indent for the *next* line: net change of braces/parens/brackets.
        indent = indent.saturating_add(opens).saturating_sub(closes);
    }

    // Trim trailing blank line if file ended with blank lines.
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

fn count_leading_closes(line: &str) -> usize {
    let mut n = 0;
    for ch in line.chars() {
        if matches!(ch, '}' | ')' | ']') {
            n += 1;
        } else {
            break;
        }
    }
    n
}

fn scan_delims(line: &str, mut in_block_comment: bool) -> (usize, usize, bool) {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut opens = 0usize;
    let mut closes = 0usize;
    let mut in_str: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if in_block_comment {
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                break; // rest of line is comment
            }
            if bytes[i + 1] == b'*' {
                in_block_comment = true;
                i += 2;
                continue;
            }
        }
        match b {
            b'"' | b'\'' | b'`' => in_str = Some(b),
            b'{' | b'(' | b'[' => opens += 1,
            b'}' | b')' | b']' => closes += 1,
            _ => {}
        }
        i += 1;
    }

    (opens, closes, in_block_comment)
}

#[cfg(test)]
mod tests {
    use super::format_source;

    #[test]
    fn formats_indentation_comments_and_blank_lines() {
        let src = "function main(): void {\r\n\tconst x = 1   \r\n\r\n\r\n  // keep comment\r\n  if (x == 1) {\r\n      println(\"hi { }\")\r\n}\r\n}\r\n";
        let expected = "function main(): void {\n  const x = 1\n\n  // keep comment\n  if (x == 1) {\n    println(\"hi { }\")\n  }\n}\n";
        assert_eq!(format_source(src), expected);
    }

    #[test]
    fn handles_block_comments_and_idempotence() {
        let src = "/* {\n  ignore\n*/\nfunction add(a: int, b: int): int {\nreturn a + b\n}\n";
        let once = format_source(src);
        let twice = format_source(&once);
        assert_eq!(once, twice);
        assert!(once.contains("  return a + b\n"));
    }
}
