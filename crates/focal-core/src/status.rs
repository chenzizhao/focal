//! Document status summary, active styles at the caret, and smart-paste
//! resolution, independent of the UI layer.

use std::ops::Range;

use crate::analysis::{Analysis, InlineStyle, LineKind, ListMarker, PrefixLevel};
use crate::display::LineView;
use crate::paste;
use crate::text_stats::{reading_minutes, word_count};

/// The kind of list item the caret is in, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveList {
    Bullets,
    Numbers,
    Task,
}

/// What is in effect at the caret, which the status bar buttons show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveStyles {
    pub styles: InlineStyle,
    /// The kind of list item the caret is in, if any.
    pub list: Option<ActiveList>,
    pub quote: bool,
    pub focus: bool,
}

/// What the bottom bar shows about the document and the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusSummary {
    /// How the file is stored, when it is not plain UTF-8.
    pub storage: Option<String>,
    /// The caret line's heading level, 0 for a paragraph.
    pub heading: u8,
    pub words: usize,
    pub selected_words: usize,
    pub minutes: usize,
    /// What is in effect at the caret, which the buttons show.
    pub active: ActiveStyles,
}

/// The inline styles and the block around `head`, plus focus mode.
pub fn active_at(analysis: &Analysis, head: usize, focus_mode: bool) -> ActiveStyles {
    let info = analysis.info(analysis.lines.line_of(head));
    let marker = info
        .prefix
        .levels
        .iter()
        .rev()
        .find_map(|level| match level {
            PrefixLevel::List(marker) => Some(marker),
            PrefixLevel::Quote(_) | PrefixLevel::Block(_) => None,
        });
    let list = match marker {
        Some(Some(ListMarker::Bullet)) => Some(ActiveList::Bullets),
        Some(Some(ListMarker::Ordered(_))) => Some(ActiveList::Numbers),
        Some(Some(ListMarker::Task { .. })) => Some(ActiveList::Task),
        Some(None) | None => None,
    };
    ActiveStyles {
        styles: analysis.styles_at(head),
        list,
        quote: info.quote_depth > 0,
        focus: focus_mode,
    }
}

/// Computes the status bar summary for `text` at `selection` / `head`.
pub fn status_summary(
    analysis: &Analysis,
    text: &str,
    selection: Range<usize>,
    head: usize,
    focus_mode: bool,
    storage: Option<String>,
    cached_words: Option<usize>,
) -> StatusSummary {
    let line = analysis.lines.line_of(head);
    let heading = match analysis.info(line).kind {
        LineKind::Heading(level) => level,
        _ => 0,
    };
    let words = cached_words.unwrap_or_else(|| word_count(text));
    StatusSummary {
        storage,
        heading,
        words,
        selected_words: word_count(&text[selection]),
        minutes: reading_minutes(words),
        active: active_at(analysis, head, focus_mode),
    }
}

/// Whether `head` is where Markdown would be taken literally: a table cell,
/// a code block, math, front matter, HTML, or inside inline code / math.
pub fn pastes_plain_at(analysis: &Analysis, view: &LineView, head: usize, in_grid: bool) -> bool {
    if in_grid {
        return true;
    }
    let line = analysis.lines.line_of(head);
    if !matches!(
        analysis.info(line).kind,
        LineKind::Text | LineKind::Heading(_)
    ) {
        return true;
    }
    let at = view.map.to_display(head);
    let style_at = |offset: usize| {
        let mut start = 0;
        view.runs.iter().find_map(|run| {
            let end = start + run.len;
            let found = (start <= offset && offset < end).then_some(run.style);
            start = end;
            found
        })
    };
    let literal = |style: Option<InlineStyle>| {
        style.is_some_and(|s| s.contains(InlineStyle::CODE) || s.contains(InlineStyle::MATH))
    };
    at > 0 && literal(style_at(at - 1)) && literal(style_at(at))
}

/// What pasting `plain` (and optional `html`) inserts here: plain text when
/// pasting into literal contexts, a Markdown link over a single-line selection
/// when `plain` is a URL, HTML converted to Markdown in prose, or `plain`.
#[allow(clippy::too_many_arguments)]
pub fn resolve_paste(
    analysis: &Analysis,
    view: &LineView,
    text: &str,
    selection: Range<usize>,
    head: usize,
    in_grid: bool,
    plain: &str,
    html: Option<&str>,
) -> String {
    if pastes_plain_at(analysis, view, head, in_grid) {
        return plain.to_owned();
    }
    let selected = &text[selection];
    if !selected.is_empty() && !selected.contains('\n') && paste::is_url(plain) {
        return paste::link_over(selected, plain);
    }
    html.and_then(|html| paste::html_to_markdown(html, plain))
        .unwrap_or_else(|| plain.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Caret, analyze, line_view};

    fn view_at(text: &str, analysis: &Analysis, selection: Range<usize>, head: usize) -> LineView {
        let line = analysis.lines.line_of(head);
        let caret = Caret::new(analysis, selection, head);
        line_view(analysis, text, line, Some(&caret))
    }

    #[test]
    fn active_at_detects_inline_styles_lists_quotes_and_focus() {
        let text = "# Title\n\nSome **bold** and *italic* text\n- bullet\n1. ordered\n- [ ] task\n> quoted **bold**\n";
        let analysis = analyze(text);

        let bold_pos = text.find("bold").unwrap_or(0) + 2;
        let active = active_at(&analysis, bold_pos, false);
        assert!(active.styles.contains(InlineStyle::STRONG));
        assert!(!active.styles.contains(InlineStyle::EMPHASIS));
        assert_eq!(active.list, None);
        assert!(!active.quote);
        assert!(!active.focus);

        let italic_pos = text.find("italic").unwrap_or(0) + 2;
        let active = active_at(&analysis, italic_pos, true);
        assert!(active.styles.contains(InlineStyle::EMPHASIS));
        assert!(!active.styles.contains(InlineStyle::STRONG));
        assert!(active.focus);

        let bullet_pos = text.find("bullet").unwrap_or(0);
        assert_eq!(
            active_at(&analysis, bullet_pos, false).list,
            Some(ActiveList::Bullets)
        );

        let ordered_pos = text.find("ordered").unwrap_or(0);
        assert_eq!(
            active_at(&analysis, ordered_pos, false).list,
            Some(ActiveList::Numbers)
        );

        let task_pos = text.find("task").unwrap_or(0);
        assert_eq!(
            active_at(&analysis, task_pos, false).list,
            Some(ActiveList::Task)
        );

        let quoted_pos = text.find("quoted").unwrap_or(0);
        let quoted_active = active_at(&analysis, quoted_pos, false);
        assert!(quoted_active.quote);
        assert_eq!(quoted_active.list, None);
    }

    #[test]
    fn status_summary_reports_heading_words_selection_and_cache() {
        let text = "## Section Two\n\nHello **world** here.\n";
        let analysis = analyze(text);

        let head = text.find("Section").unwrap_or(0);
        let sel_start = text.find("Hello").unwrap_or(0);
        let sel_end = text.find(" here").unwrap_or(0);
        let summary = status_summary(
            &analysis,
            text,
            sel_start..sel_end,
            head,
            true,
            Some("UTF-16".to_owned()),
            None,
        );
        assert_eq!(summary.storage.as_deref(), Some("UTF-16"));
        assert_eq!(summary.heading, 2);
        assert_eq!(summary.words, 5);
        assert_eq!(summary.selected_words, 2);
        assert_eq!(summary.minutes, 1);
        assert!(summary.active.focus);

        let paragraph_head = sel_start;
        let cached = status_summary(
            &analysis,
            text,
            paragraph_head..paragraph_head,
            paragraph_head,
            false,
            None,
            Some(461),
        );
        assert_eq!(cached.heading, 0);
        assert_eq!(cached.words, 461);
        assert_eq!(cached.selected_words, 0);
        assert_eq!(cached.minutes, 3);
        assert!(!cached.active.focus);
    }

    #[test]
    fn pastes_plain_at_distinguishes_prose_and_literal_contexts() {
        let text = "Hello world\n\n```rust\nlet x = 1;\n```\n\nInline `code` and $x + y$ math.\n";
        let analysis = analyze(text);

        // Prose
        let prose_head = text.find("world").unwrap_or(0);
        let prose_view = view_at(text, &analysis, prose_head..prose_head, prose_head);
        assert!(!pastes_plain_at(&analysis, &prose_view, prose_head, false));

        // Grid / table cell always pastes plain
        assert!(pastes_plain_at(&analysis, &prose_view, prose_head, true));

        // Fenced code block
        let code_block_head = text.find("let x").unwrap_or(0);
        let code_block_view = view_at(
            text,
            &analysis,
            code_block_head..code_block_head,
            code_block_head,
        );
        assert!(pastes_plain_at(
            &analysis,
            &code_block_view,
            code_block_head,
            false
        ));

        // Inside inline code
        let inline_code_head = text.find("code").unwrap_or(0) + 2;
        let inline_code_view = view_at(
            text,
            &analysis,
            inline_code_head..inline_code_head,
            inline_code_head,
        );
        assert!(pastes_plain_at(
            &analysis,
            &inline_code_view,
            inline_code_head,
            false
        ));

        // Inside inline math
        let math_head = text.find("x + y").unwrap_or(0) + 2;
        let math_view = view_at(text, &analysis, math_head..math_head, math_head);
        assert!(pastes_plain_at(&analysis, &math_view, math_head, false));
    }

    #[test]
    fn resolve_paste_handles_url_html_and_plain_in_code() {
        let text = "Read the docs\n\nInline `code` here.\n";
        let analysis = analyze(text);

        // URL over a single-line selection turns into a Markdown link.
        let sel_start = text.find("the docs").unwrap_or(0);
        let sel_end = sel_start + "the docs".len();
        let view = view_at(text, &analysis, sel_start..sel_end, sel_end);
        assert_eq!(
            resolve_paste(
                &analysis,
                &view,
                text,
                sel_start..sel_end,
                sel_end,
                false,
                "https://example.com",
                None,
            ),
            "[the docs](https://example.com)"
        );

        // Rich HTML in prose converts to Markdown.
        let prose_head = sel_start;
        let prose_view = view_at(text, &analysis, prose_head..prose_head, prose_head);
        assert_eq!(
            resolve_paste(
                &analysis,
                &prose_view,
                text,
                prose_head..prose_head,
                prose_head,
                false,
                "Hello bold",
                Some("<p>Hello <b>bold</b></p>"),
            ),
            "Hello **bold**"
        );

        // Inside inline code, both URL-over-selection and HTML paste plain.
        let code_start = text.find("code").unwrap_or(0) + 1;
        let code_end = code_start + 2;
        let code_view = view_at(text, &analysis, code_start..code_end, code_end);
        assert_eq!(
            resolve_paste(
                &analysis,
                &code_view,
                text,
                code_start..code_end,
                code_end,
                false,
                "https://example.com",
                Some("<p><b>ignored</b></p>"),
            ),
            "https://example.com"
        );
    }
}
