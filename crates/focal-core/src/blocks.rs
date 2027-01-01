//! Blocks Focal draws in place of their source while the caret is
//! elsewhere: front matter, images on their own line and display math.

use std::ops::Range;

use crate::analysis::{Analysis, LineKind};

/// YAML front matter at the top of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontMatter {
    /// Its lines, fences included.
    pub lines: Range<usize>,
    /// Top-level `key: value` pairs; list items join with commas.
    pub fields: Vec<(String, String)>,
}

/// The document's front matter, if it starts with one.
pub fn front_matter(analysis: &Analysis, text: &str) -> Option<FrontMatter> {
    if analysis.line_count() == 0 || analysis.info(0).kind != LineKind::FrontMatterFence {
        return None;
    }
    let end = (1..analysis.line_count())
        .find(|&line| analysis.info(line).kind == LineKind::FrontMatterFence)?;
    let mut fields: Vec<(String, String)> = Vec::new();
    let fence = text[analysis.lines.range(0)].trim();
    for line in 1..end {
        let source = &text[analysis.lines.range(line)];
        let item = source.trim_start();
        // JSON (GitLab's `;;;`): `"key": value,` lines inside braces.
        if fence == ";;;" {
            let item = item.trim_end().trim_end_matches(',');
            if let Some((key, value)) = item.split_once("\":") {
                let key = key.trim_start_matches(['{', ' ']).trim_matches('"');
                let value = value.trim().trim_end_matches('}').trim();
                fields.push((key.to_owned(), unquote(value)));
            }
            continue;
        }
        // TOML (`+++`): `key = value`.
        if fence == "+++" {
            if let Some((key, value)) = item.split_once('=') {
                fields.push((key.trim().to_owned(), list_or_value(value.trim())));
            }
            continue;
        }
        let indented = item.len() < source.len();
        if indented {
            // A list item adds to the last key; other nested lines are skipped.
            if let (Some(value), Some((_, joined))) = (item.strip_prefix("- "), fields.last_mut()) {
                if !joined.is_empty() {
                    joined.push_str(", ");
                }
                joined.push_str(&unquote(value.trim()));
            }
            continue;
        }
        if let Some((key, value)) = item.split_once(':') {
            fields.push((key.trim().to_owned(), list_or_value(value.trim())));
        }
    }
    Some(FrontMatter {
        lines: 0..end + 1,
        fields,
    })
}

/// A `[a, b]` list joined with commas, or the value unquoted.
fn list_or_value(value: &str) -> String {
    value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .map_or_else(
            || unquote(value),
            |list| {
                list.split(',')
                    .map(|v| unquote(v.trim()))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        )
}

fn unquote(value: &str) -> String {
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        value[1..value.len() - 1].to_owned()
    } else {
        value.to_owned()
    }
}

/// An image alone on its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub alt: String,
    pub destination: String,
    /// An Obsidian embed, found anywhere in the folder.
    pub wiki: bool,
    /// The width asked for, in points.
    pub width: Option<u32>,
    /// Inside a centered HTML wrapper, `<p align="center">` and the like.
    pub centered: bool,
}

/// The image on `line` if nothing else is (beyond quote or list markers).
pub fn block_image(analysis: &Analysis, text: &str, line: usize) -> Option<ImageRef> {
    let content = analysis.content_range(line);
    let source = &text[content.clone()];
    let start = content.start + (source.len() - source.trim_start().len());
    let end = start + source.trim().len();
    analysis
        .images
        .iter()
        .find(|image| image.range == (start..end))
        .map(|image| ImageRef {
            alt: image.alt.clone(),
            destination: image.destination.clone(),
            wiki: image.wiki,
            width: image.width,
            centered: line > 0 && {
                let above = text[analysis.lines.range(line - 1)]
                    .trim()
                    .to_ascii_lowercase();
                above == "<center>"
                    || ((above.starts_with("<p ") || above.starts_with("<div "))
                        && above.contains("align=\"center\""))
            },
        })
}

/// Display math (`$$ … $$`) that stands alone in its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathBlock {
    pub lines: Range<usize>,
    /// The TeX between the dollar signs.
    pub tex: String,
}

/// The display math that fills whole lines (beyond quote or list markers).
pub fn math_blocks(analysis: &Analysis, text: &str) -> Vec<MathBlock> {
    analysis
        .display_math
        .iter()
        .filter_map(|(range, tex)| {
            let lines = analysis.lines.lines_of(range);
            let first = analysis.content_range(lines.start);
            let last = analysis.lines.range(lines.end - 1);
            let before = &text[first.start..range.start];
            let after = &text[range.end..last.end];
            (before.trim().is_empty() && after.trim().is_empty()).then(|| MathBlock {
                lines,
                tex: tex.trim().to_owned(),
            })
        })
        .collect()
}

/// A language that fenced code blocks draw diagrams in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagramLanguage {
    Vega,
    VegaLite,
}

impl DiagramLanguage {
    /// The language a code block's info string names, by its first word.
    pub fn from_info(info: &str) -> Option<Self> {
        let word = info.split_whitespace().next()?.to_ascii_lowercase();
        Some(match word.as_str() {
            "vega" => Self::Vega,
            "vega-lite" | "vegalite" => Self::VegaLite,
            _ => return None,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Vega => "Vega",
            Self::VegaLite => "Vega-Lite",
        }
    }
}

/// A fenced code block in a diagram language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramBlock {
    /// Its lines, fences included.
    pub lines: Range<usize>,
    pub language: DiagramLanguage,
    /// The diagram's source between the fences.
    pub source: String,
}

/// The fenced code blocks in a diagram language.
pub fn diagram_blocks(analysis: &Analysis, text: &str) -> Vec<DiagramBlock> {
    analysis
        .code_blocks
        .iter()
        .filter_map(|block| {
            let language = DiagramLanguage::from_info(block.language.as_deref()?)?;
            Some((block, language))
        })
        .map(|(block, language)| {
            let lines = block.lines.clone();
            let closed = lines.len() > 1
                && analysis.info(lines.end - 1).kind == (LineKind::CodeFence { opening: false });
            let inner = lines.start + 1..if closed { lines.end - 1 } else { lines.end };
            let source = inner
                .clone()
                .map(|line| &text[analysis.lines.range(line)])
                .collect::<Vec<_>>()
                .join("\n");
            DiagramBlock {
                lines,
                language,
                source: source.trim_end().to_owned(),
            }
        })
        .collect()
}

/// The lines of each table-of-contents marker: `[TOC]` (Markdown Extra,
/// GitLab), `[[_TOC_]]` (GitLab), `[[toc]]` (VitePress), and kramdown's
/// `{:toc}` with its `* TOC` line above.
pub fn toc_blocks(analysis: &Analysis, text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for line in 0..analysis.line_count() {
        if !matches!(analysis.info(line).kind, LineKind::Text) {
            continue;
        }
        let content = text[analysis.lines.range(line)].trim();
        let marker = matches!(
            content.to_ascii_lowercase().as_str(),
            "[toc]" | "[[_toc_]]" | "[[toc]]" | "{:toc}"
        );
        if !marker {
            continue;
        }
        let kramdown_list = content == "{:toc}"
            && line > 0
            && matches!(
                text[analysis.lines.range(line - 1)].trim(),
                "* TOC" | "- TOC" | "1. TOC"
            );
        found.push(if kramdown_list { line - 1 } else { line }..line + 1);
    }
    found
}

/// A block that folds: its title line, the lines it hides, whether it
/// starts folded, and a key that names it across edits (its title line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fold {
    pub title: usize,
    pub body: Range<usize>,
    pub folded: bool,
    pub key: String,
}

/// The blocks that fold: heading sections, callouts written to fold (Obsidian's
/// `-` and `+`, MkDocs' `???`, VitePress' `details`), and HTML `<details>` with
/// their `<summary>`.
pub fn folds(analysis: &Analysis, text: &str) -> Vec<Fold> {
    let line = |ix: usize| text[analysis.lines.range(ix)].trim_end();
    let count = analysis.line_count();
    let mut found: Vec<Fold> = crate::callouts::callouts(text)
        .into_iter()
        .filter_map(|callout| {
            let folded = callout.folded?;
            let title = callout.lines.start;
            (callout.lines.end > title + 1).then(|| Fold {
                title,
                body: title + 1..callout.lines.end,
                folded,
                key: line(title).to_owned(),
            })
        })
        .collect();
    let top_headings: Vec<_> = analysis
        .headings
        .iter()
        .filter(|h| {
            let info = analysis.info(h.lines.start);
            info.quote_depth == 0 && info.prefix.levels.is_empty()
        })
        .collect();
    for (ix, heading) in top_headings.iter().enumerate() {
        let mut end = top_headings[ix + 1..]
            .iter()
            .find(|next| next.level <= heading.level)
            .map_or(count, |next| next.lines.start);
        if end == count && end > 1 && text[analysis.lines.range(end - 1)].is_empty() {
            end -= 1;
        }
        let has_content = (heading.lines.end..end).any(|l| !line(l).trim().is_empty());
        if has_content {
            let title = heading.lines.start;
            found.push(Fold {
                title,
                body: title + 1..end,
                folded: false,
                key: line(title).to_owned(),
            });
        }
    }
    for start in 0..count {
        let opening = line(start).trim_start().to_ascii_lowercase();
        if !(opening.starts_with("<details") && opening.ends_with('>'))
            || matches!(
                analysis.info(start).kind,
                LineKind::Code | LineKind::CodeFence { .. }
            )
        {
            continue;
        }
        let Some(close) = (start + 1..count).find(|&ix| line(ix).trim() == "</details>") else {
            continue;
        };
        // The title is the `<summary>` line, else the `<details>` line.
        let title = (start + 1..close)
            .find(|&ix| line(ix).trim_start().starts_with("<summary"))
            .unwrap_or(start);
        if close > title {
            found.push(Fold {
                title,
                body: title + 1..close + 1,
                folded: !opening.contains(" open"),
                key: line(title).to_owned(),
            });
        }
    }
    found.sort_by_key(|fold| fold.title);
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for fold in &mut found {
        let n = seen.entry(fold.key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            fold.key = format!("{}#{n}", fold.key);
        }
    }
    found
}

/// A table written in HTML (`<table>` … `</table>`), read for drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlTable {
    /// Its lines, from `<table>` to `</table>`.
    pub lines: Range<usize>,
    /// Each row's cells as plain text.
    pub rows: Vec<Vec<String>>,
    /// Whether the first row is a header (`<th>` cells).
    pub header: bool,
}

/// The HTML tables of the text, outside code.
pub fn html_tables(analysis: &Analysis, text: &str) -> Vec<HtmlTable> {
    let count = analysis.line_count();
    let line = |ix: usize| &text[analysis.lines.range(ix)];
    let mut found = Vec::new();
    let mut start = 0;
    while start < count {
        let code = matches!(
            analysis.info(start).kind,
            LineKind::Code | LineKind::CodeFence { .. }
        );
        if code
            || !line(start)
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("<table")
        {
            start += 1;
            continue;
        }
        let Some(end) =
            (start..count).find(|&ix| line(ix).to_ascii_lowercase().contains("</table>"))
        else {
            break;
        };
        let source = &text[analysis.lines.range(start).start..analysis.lines.range(end).end];
        let (rows, header) = table_rows(source);
        if !rows.is_empty() {
            found.push(HtmlTable {
                lines: start..end + 1,
                rows,
                header,
            });
        }
        start = end + 1;
    }
    found
}

/// The rows of an HTML table's source, and whether the first is a header.
fn table_rows(source: &str) -> (Vec<Vec<String>>, bool) {
    let lower = source.to_ascii_lowercase();
    let mut rows = Vec::new();
    let mut header = false;
    let mut at = 0;
    while let Some(row_start) = lower[at..].find("<tr").map(|ix| ix + at) {
        let row_end = lower[row_start..]
            .find("</tr>")
            .map_or(lower.len(), |ix| ix + row_start);
        let mut cells = Vec::new();
        let mut cell_at = row_start;
        while let Some(open) =
            find_cell(&lower[cell_at..row_end]).map(|(ix, th)| (ix + cell_at, th))
        {
            let (open, th) = open;
            let content_start = lower[open..].find('>').map_or(row_end, |ix| ix + open + 1);
            let close = lower[content_start..row_end]
                .find(if th { "</th>" } else { "</td>" })
                .map_or(row_end, |ix| ix + content_start);
            if rows.is_empty() && th {
                header = true;
            }
            cells.push(plain(&source[content_start.min(close)..close]));
            cell_at = close.max(content_start);
            if cell_at >= row_end {
                break;
            }
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        at = row_end.max(row_start + 3);
    }
    (rows, header)
}

/// The next `<td` or `<th` in `lower`, and whether it is a header cell.
fn find_cell(lower: &str) -> Option<(usize, bool)> {
    let td = lower.find("<td");
    let th = lower.find("<th");
    match (td, th) {
        (Some(td), Some(th)) if th < td => Some((th, true)),
        (Some(td), _) => Some((td, false)),
        (None, Some(th)) => Some((th, true)),
        (None, None) => None,
    }
}

/// HTML as plain text: tags left out, common entities read, whitespace
/// collapsed.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyze;

    #[test]
    fn an_image_alone_on_its_line_is_a_block() {
        let text = "![A cat](cat%20one.png \"title\")\ntext ![b](b.png)\n[![c](c.png)](https://x)\n> ![d](https://e.com/d.jpg)\n";
        let analysis = analyze(text);
        assert_eq!(
            block_image(&analysis, text, 0),
            Some(ImageRef {
                alt: "A cat".into(),
                destination: "cat%20one.png".into(),
                wiki: false,
                width: None,
                centered: false,
            })
        );
        assert_eq!(block_image(&analysis, text, 1), None, "inside text");
        assert_eq!(block_image(&analysis, text, 2), None, "inside a link");
        assert_eq!(
            block_image(&analysis, text, 3).map(|i| i.destination),
            Some("https://e.com/d.jpg".into()),
            "inside a quote"
        );
    }

    #[test]
    fn display_math_alone_on_its_lines_is_a_block() {
        let text = "$$\n\\frac{a}{b}\n$$\n\nInline $$x$$ here.\n\n$$E = mc^2$$\n";
        let blocks = math_blocks(&analyze(text), text);
        assert_eq!(
            blocks,
            [
                MathBlock {
                    lines: 0..3,
                    tex: "\\frac{a}{b}".into()
                },
                MathBlock {
                    lines: 6..7,
                    tex: "E = mc^2".into()
                },
            ]
        );
    }

    #[test]
    fn vega_code_blocks_are_diagrams() {
        let text =
            "```vega-lite\n{\"mark\":\"bar\"}\n```\n\n```rust\nfn x() {}\n```\n\n```Vega\n{}\n";
        let blocks = diagram_blocks(&analyze(text), text);
        assert_eq!(
            blocks,
            [
                DiagramBlock {
                    lines: 0..3,
                    language: DiagramLanguage::VegaLite,
                    source: "{\"mark\":\"bar\"}".into()
                },
                DiagramBlock {
                    lines: 8..10,
                    language: DiagramLanguage::Vega,
                    source: "{}".into()
                },
            ]
        );
    }

    #[test]
    fn front_matter_fields_are_read_plainly() {
        let text = "---\ntitle: \"Focal: a showcase\"\ntags: [markdown, spike]\nauthors:\n  - Ann\n  - Bo\nnested:\n  key: skipped\n---\n\nBody\n";
        let matter = front_matter(&analyze(text), text).unwrap();
        assert_eq!(matter.lines, 0..9);
        assert_eq!(
            matter.fields,
            [
                ("title".to_owned(), "Focal: a showcase".to_owned()),
                ("tags".to_owned(), "markdown, spike".to_owned()),
                ("authors".to_owned(), "Ann, Bo".to_owned()),
                ("nested".to_owned(), String::new()),
            ]
        );
        assert!(front_matter(&analyze("# No matter\n"), "# No matter\n").is_none());
    }

    #[test]
    fn toml_and_json_front_matter_fields() {
        let text = "+++\ntitle = \"Hi\"\ntags = [\"a\", \"b\"]\n+++\n";
        let fields = front_matter(&analyze(text), text).unwrap().fields;
        assert_eq!(
            fields,
            [
                ("title".into(), "Hi".into()),
                ("tags".into(), "a, b".into())
            ]
        );
        let text = ";;;\n{\n  \"title\": \"Hi\",\n  \"draft\": false\n}\n;;;\n";
        let fields = front_matter(&analyze(text), text).unwrap().fields;
        assert_eq!(
            fields,
            [
                ("title".into(), "Hi".into()),
                ("draft".into(), "false".into())
            ]
        );
    }

    #[test]
    fn table_of_contents_markers() {
        let text = "[TOC]\n\n[[_TOC_]]\n\n[[toc]]\n\n* TOC\n{:toc}\n\n```\n[TOC]\n```\n";
        let found = toc_blocks(&analyze(text), text);
        assert_eq!(found, [0..1, 2..3, 4..5, 6..8]);
    }

    #[test]
    fn images_in_a_centered_wrapper_are_centered() {
        let text = "<p align=\"center\">\n  <img src=\"logo.png\">\n</p>\n\n![a](b.png)\n";
        let analysis = analyze(text);
        assert!(block_image(&analysis, text, 1).unwrap().centered);
        assert!(!block_image(&analysis, text, 4).unwrap().centered);
    }

    #[test]
    fn diagram_languages_and_their_aliases() {
        for (info, language) in [
            ("vega", DiagramLanguage::Vega),
            ("vega-lite", DiagramLanguage::VegaLite),
        ] {
            assert_eq!(DiagramLanguage::from_info(info), Some(language), "{info}");
        }
        assert_eq!(DiagramLanguage::from_info("rust"), None);
    }

    #[test]
    fn diagram_blocks_carry_their_language() {
        let text = "```vega\n{\"mark\":\"bar\"}\n```\n\n```rust\nfn main() {}\n```\n";
        let blocks = diagram_blocks(&analyze(text), text);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].language, DiagramLanguage::Vega);
        assert_eq!(blocks[0].source, "{\"mark\":\"bar\"}");
    }

    #[test]
    fn foldable_callouts_and_details_fold() {
        let fold = |text: &str| folds(&analyze(text), text);
        assert_eq!(
            fold("> [!faq]- Why\n> a\n> b\n"),
            [Fold {
                title: 0,
                body: 1..3,
                folded: true,
                key: "> [!faq]- Why".into()
            }]
        );
        assert_eq!(fold("???+ note\n    x\n")[0].body, 1..2);
        assert!(!fold("???+ note\n    x\n")[0].folded);
        assert_eq!(
            fold("::: details More\nx\n:::\n")[0].body,
            1..3,
            "the closing fence folds too"
        );
        let details = fold("<details>\n<summary>More</summary>\n\nHidden\n\n</details>\n");
        assert_eq!(
            (details[0].title, details[0].body.clone(), details[0].folded),
            (1, 2..6, true)
        );
        assert!(!fold("<details open>\n<summary>More</summary>\nx\n</details>\n")[0].folded);
        assert!(fold("> [!note] Plain\n> x\n").is_empty(), "not foldable");
    }

    #[test]
    fn heading_sections_fold_nested_and_disambiguate_duplicates() {
        let text = "\
# One
intro

## Sub
body

# Two
### Notes
first

## Sibling
### Notes
second

# Empty

# End
";
        let got = folds(&analyze(text), text);
        assert_eq!(
            got,
            [
                Fold {
                    title: 0,
                    body: 1..6,
                    folded: false,
                    key: "# One".into(),
                },
                Fold {
                    title: 3,
                    body: 4..6,
                    folded: false,
                    key: "## Sub".into(),
                },
                Fold {
                    title: 6,
                    body: 7..14,
                    folded: false,
                    key: "# Two".into(),
                },
                Fold {
                    title: 7,
                    body: 8..10,
                    folded: false,
                    key: "### Notes".into(),
                },
                Fold {
                    title: 10,
                    body: 11..14,
                    folded: false,
                    key: "## Sibling".into(),
                },
                Fold {
                    title: 11,
                    body: 12..14,
                    folded: false,
                    key: "### Notes#2".into(),
                },
            ]
        );
    }

    #[test]
    fn setext_and_quoted_headings_fold_rules() {
        let setext = "Title\n=====\n\nBody\n";
        assert_eq!(
            folds(&analyze(setext), setext),
            [Fold {
                title: 0,
                body: 1..4,
                folded: false,
                key: "Title".into(),
            }]
        );
        // A setext heading with no body does not fold its own underline.
        assert!(folds(&analyze("Title\n=====\n"), "Title\n=====\n").is_empty());
        // Headings inside blockquotes do not fold document sections.
        assert!(folds(&analyze("> # Quoted\n\nBody\n"), "> # Quoted\n\nBody\n").is_empty());
    }

    #[test]
    fn html_tables_read_as_rows_of_cells() {
        let text = "Before\n\n<table>\n  <tr><th>Name</th><th>Role</th></tr>\n  <tr>\n    <td><b>Ada</b></td>\n    <td>Math &amp; code</td>\n  </tr>\n</table>\n\nAfter\n";
        let tables = html_tables(&analyze(text), text);
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert_eq!(table.lines, 2..9);
        assert!(table.header);
        assert_eq!(
            table.rows,
            [vec!["Name", "Role"], vec!["Ada", "Math & code"]]
        );
    }

    #[test]
    fn html_tables_in_code_or_unclosed_are_not_tables() {
        let text =
            "```\n<table><tr><td>x</td></tr></table>\n```\n\n<table>\n<tr><td>open</td></tr>\n";
        assert!(html_tables(&analyze(text), text).is_empty());
    }
}
