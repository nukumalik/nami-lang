use std::env;
use std::io::{self, IsTerminal};
use std::path::Path;

use nami_lexer::Span;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const BOLD_RED: &str = "\x1b[1;31m";
const BOLD_BLUE: &str = "\x1b[1;34m";

pub fn should_use_color() -> bool {
    env::var_os("NO_COLOR").is_none() && io::stderr().is_terminal()
}

pub fn format_diagnostic(kind: &str, path: &Path, src: &str, span: Span, message: &str) -> String {
    format_diagnostic_colored(kind, path, src, span, message, should_use_color())
}

pub fn format_diagnostic_colored(
    kind: &str,
    path: &Path,
    src: &str,
    span: Span,
    message: &str,
    use_color: bool,
) -> String {
    let paint = |code: &str, text: &str| {
        if use_color {
            format!("{code}{text}{RESET}")
        } else {
            text.to_string()
        }
    };

    let header_label = paint(BOLD_RED, &format!("error[{kind}]"));
    let header_msg = paint(BOLD, &format!(": {message}"));
    let arrow = paint(BOLD_BLUE, "-->");
    let mut out = format!(
        "{header_label}{header_msg}\n  {arrow} {}:{}:{}\n",
        path.display(),
        span.line,
        span.col
    );

    if span.line == 0 {
        return out;
    }
    let Some(line_text) = src.lines().nth(span.line - 1) else {
        return out;
    };

    let line_num = span.line.to_string();
    let gutter_pad = " ".repeat(line_num.len());
    let pipe = paint(BOLD_BLUE, "|");
    let line_num_styled = paint(BOLD_BLUE, &line_num);

    // Compute 0-based column index clamped to line length (in chars).
    let line_chars: Vec<char> = line_text.chars().collect();
    let col_idx = span.col.saturating_sub(1).min(line_chars.len());

    // Compute caret width from byte offsets when available, clamped to the current line.
    let byte_len = if span.end > span.start {
        span.end - span.start
    } else {
        1
    };
    let rest_bytes: usize = line_chars[col_idx..].iter().map(|c| c.len_utf8()).sum();
    let caret_bytes = byte_len.min(rest_bytes);
    let mut acc = 0usize;
    let mut caret_len = 0usize;
    for ch in &line_chars[col_idx..] {
        if acc >= caret_bytes {
            break;
        }
        acc += ch.len_utf8();
        caret_len += 1;
    }
    if caret_len == 0 {
        caret_len = 1;
    }

    // Preserve tabs in the marker prefix so alignment matches any terminal tabstop.
    let mut marker_pad = String::with_capacity(col_idx);
    for ch in &line_chars[..col_idx] {
        marker_pad.push(if *ch == '\t' { '\t' } else { ' ' });
    }
    let carets = paint(BOLD_RED, &"^".repeat(caret_len));

    out.push_str(&format!(" {gutter_pad} {pipe}\n"));
    out.push_str(&format!(" {line_num_styled} {pipe} {line_text}\n"));
    out.push_str(&format!(" {gutter_pad} {pipe} {marker_pad}{carets}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_single_line_diagnostic_with_carets() {
        let src = "function main(): void {\n  const x: int = \"bad\"\n}\n";
        let start = src.find("\"bad\"").unwrap();
        let end = start + "\"bad\"".len();
        let span = Span {
            line: 2,
            col: 18,
            start,
            end,
        };
        let rendered = format_diagnostic_colored(
            "type",
            Path::new("examples/bad.nm"),
            src,
            span,
            "type mismatch: expected `int`, got `string`",
            false,
        );
        let expected = "\
error[type]: type mismatch: expected `int`, got `string`
  --> examples/bad.nm:2:18
   |
 2 |   const x: int = \"bad\"
   |                  ^^^^^
";
        assert_eq!(rendered, expected);
    }

    #[test]
    fn emits_ansi_colors_when_enabled() {
        let src = "const x: int = \"bad\"\n";
        let span = Span {
            line: 1,
            col: 16,
            start: 15,
            end: 20,
        };
        let rendered =
            format_diagnostic_colored("type", Path::new("a.nm"), src, span, "boom", true);
        assert!(rendered.contains("\x1b[1;31merror[type]\x1b[0m"));
        assert!(rendered.contains("\x1b[1;34m-->\x1b[0m"));
        assert!(rendered.contains("\x1b[1;31m^^^^^\x1b[0m"));
    }

    #[test]
    fn clamps_zero_length_or_out_of_bounds_span() {
        let src = "let a = 1\n";
        let span = Span {
            line: 1,
            col: 10,
            start: 9,
            end: 9,
        };
        let rendered = format_diagnostic_colored(
            "parse",
            Path::new("t.nm"),
            src,
            span,
            "unexpected EOF",
            false,
        );
        assert!(rendered.contains("error[parse]: unexpected EOF"));
        assert!(rendered.contains(" 1 | let a = 1"));
        assert!(rendered.contains("   |          ^"));

        let oob = Span {
            line: 99,
            col: 1,
            start: 0,
            end: 0,
        };
        let rendered_oob =
            format_diagnostic_colored("type", Path::new("t.nm"), src, oob, "bad", false);
        assert_eq!(rendered_oob, "error[type]: bad\n  --> t.nm:99:1\n");
    }

    #[test]
    fn preserves_tab_indentation_for_alignment() {
        let src = "\tconst x = nope\n";
        let start = src.find("nope").unwrap();
        let span = Span {
            line: 1,
            col: 12,
            start,
            end: start + 4,
        };
        let rendered =
            format_diagnostic_colored("type", Path::new("tab.nm"), src, span, "unknown", false);
        assert!(rendered.contains(" 1 | \tconst x = nope\n"));
        assert!(rendered.contains("   | \t          ^^^^\n"));
    }
}
