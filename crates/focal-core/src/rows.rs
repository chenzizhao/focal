//! List rows derived from an analyzed document: source lines, tables, islands
//! and foldable blocks, plus per-row diff keys for incremental UI updates.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::{BuildHasher, DefaultHasher, Hash as _, Hasher as _};
use std::ops::Range;

use crate::analysis::{Analysis, LineKind};
use crate::blocks::{
    DiagramLanguage, block_image, diagram_blocks, folds as block_folds, front_matter, html_tables,
    math_blocks, toc_blocks,
};
use crate::display::LineView;
use crate::focus::Focus;

/// A list row: one source line, a whole table shown as a grid, or an island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    Line(usize),
    Table(usize),
    Island(Island),
}

/// A block drawn in place of its source lines while the caret is elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Island {
    pub kind: IslandKind,
    /// Its source lines, `start..end`.
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IslandKind {
    FrontMatter,
    /// An image alone on its line.
    Image,
    /// Display math alone on its lines.
    Math,
    /// A table-of-contents marker such as `[TOC]`.
    Toc,
    /// A table written in HTML.
    HtmlTable,
    /// A fenced diagram code block.
    Diagram,
}

/// A fold's title line as drawn: whether it is folded, the lines it hides,
/// and its key for remembering the state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FoldTitle {
    pub folded: bool,
    pub body: Range<usize>,
    pub key: String,
}

/// The derived list layout: rows, each source line's row index, and active
/// fold titles keyed by their title line.
#[derive(Clone, Debug, Default)]
pub struct RowLayout {
    pub rows: Vec<Row>,
    pub line_rows: Vec<usize>,
    pub folds: HashMap<usize, FoldTitle>,
}

/// The islands of this version of the text.
pub fn islands(
    analysis: &Analysis,
    text: &str,
    can_draw_diagram: impl Fn(DiagramLanguage) -> bool,
) -> Vec<Island> {
    let mut islands = Vec::new();
    if let Some(matter) = front_matter(analysis, text) {
        islands.push(Island {
            kind: IslandKind::FrontMatter,
            start: matter.lines.start,
            end: matter.lines.end,
        });
    }
    for block in diagram_blocks(analysis, text)
        .into_iter()
        .filter(|block| can_draw_diagram(block.language))
    {
        islands.push(Island {
            kind: IslandKind::Diagram,
            start: block.lines.start,
            end: block.lines.end,
        });
    }
    for block in math_blocks(analysis, text) {
        islands.push(Island {
            kind: IslandKind::Math,
            start: block.lines.start,
            end: block.lines.end,
        });
    }
    for table in html_tables(analysis, text) {
        islands.push(Island {
            kind: IslandKind::HtmlTable,
            start: table.lines.start,
            end: table.lines.end,
        });
    }
    for lines in toc_blocks(analysis, text) {
        islands.push(Island {
            kind: IslandKind::Toc,
            start: lines.start,
            end: lines.end,
        });
    }
    // Only lines that hold an image can be image islands.
    for line in analysis
        .images
        .iter()
        .map(|image| analysis.lines.line_of(image.range.start))
    {
        if block_image(analysis, text, line).is_some() {
            islands.push(Island {
                kind: IslandKind::Image,
                start: line,
                end: line + 1,
            });
        }
    }
    islands
}

/// The rows of the list: lines, tables and islands, and each line's row.
pub fn build_rows<S: BuildHasher>(
    analysis: &Analysis,
    text: &str,
    head: usize,
    fold_overrides: &HashMap<String, bool, S>,
    table_source: Option<usize>,
    can_draw_diagram: impl Fn(DiagramLanguage) -> bool,
) -> RowLayout {
    let line_count = analysis.line_count();
    let islands = islands(analysis, text, can_draw_diagram);
    let head_line = analysis.lines.line_of(head);
    let folds: HashMap<usize, FoldTitle> = block_folds(analysis, text)
        .into_iter()
        .map(|fold| {
            let folded = fold_overrides
                .get(&fold.key)
                .copied()
                .unwrap_or(fold.folded);
            let title = FoldTitle {
                folded,
                body: fold.body,
                key: fold.key,
            };
            (fold.title, title)
        })
        .collect();
    let mut rows = Vec::with_capacity(line_count);
    let mut line_rows = Vec::with_capacity(line_count);
    let mut line = 0;
    while line < line_count {
        // A folded body is hidden unless the caret is in it.
        if let Some((&title, fold)) = folds.iter().find(|(_, fold)| {
            fold.folded && fold.body.start == line && !fold.body.contains(&head_line)
        }) {
            let title_row = line_rows.get(title).copied().unwrap_or(rows.len());
            for _ in fold.body.clone() {
                line_rows.push(title_row);
            }
            line = fold.body.end;
            continue;
        }
        if let Some(island) = islands.iter().find(|island| island.start == line)
            && !(island.start..island.end).contains(&head_line)
        {
            for _ in island.start..island.end {
                line_rows.push(rows.len());
            }
            rows.push(Row::Island(*island));
            line = island.end;
        } else if let LineKind::Table(table) = analysis.info(line).kind
            && table_source != Some(table)
        {
            let lines = analysis.tables[table].lines.clone();
            for _ in lines.clone() {
                line_rows.push(rows.len());
            }
            rows.push(Row::Table(table));
            line = lines.end;
        } else {
            line_rows.push(rows.len());
            rows.push(Row::Line(line));
            line += 1;
        }
    }
    RowLayout {
        rows,
        line_rows,
        folds,
    }
}

/// Content-derived diff keys for each row, used to splice only changed rows.
pub fn row_keys<V: Borrow<LineView>, S: BuildHasher>(
    rows: &[Row],
    analysis: &Analysis,
    text: &str,
    views: &[V],
    focus: Option<&Focus>,
    folds: &HashMap<usize, FoldTitle, S>,
) -> Vec<u64> {
    rows.iter()
        .map(|row| {
            let mut hasher = DefaultHasher::new();
            row.hash(&mut hasher);
            match *row {
                Row::Line(line) => {
                    let view = views[line].borrow();
                    view.text.hash(&mut hasher);
                    view.runs.hash(&mut hasher);
                    analysis
                        .info(line)
                        .hash_from(analysis.lines.range(line).start, &mut hasher);
                    focus
                        .map(|f| f.lines.contains(&line).then_some(&f.sentence))
                        .hash(&mut hasher);
                    folds.get(&line).hash(&mut hasher);
                }
                Row::Table(table) => {
                    text[analysis.tables[table].range.clone()].hash(&mut hasher);
                }
                Row::Island(island) => {
                    let start = analysis.lines.range(island.start).start;
                    let end = analysis.lines.range(island.end - 1).end;
                    text[start..end].hash(&mut hasher);
                }
            }
            hasher.finish()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::analysis::analyze;
    use crate::display::{Caret, line_view};

    fn views_for(analysis: &Analysis, text: &str, head: usize) -> Vec<LineView> {
        let caret = Caret::new(analysis, head..head, head);
        (0..analysis.line_count())
            .map(|line| line_view(analysis, text, line, Some(&caret)))
            .collect()
    }

    #[test]
    fn plain_lines_map_one_to_one() {
        let text = "Alpha\nBeta\nGamma\n";
        let analysis = analyze(text);
        let layout = build_rows(&analysis, text, 0, &HashMap::new(), None, |_| true);
        assert_eq!(
            layout.rows,
            vec![Row::Line(0), Row::Line(1), Row::Line(2), Row::Line(3)]
        );
        assert_eq!(layout.line_rows, vec![0, 1, 2, 3]);
        assert!(layout.folds.is_empty());
    }

    #[test]
    fn folded_block_hides_body_unless_caret_is_inside() {
        let text = "> [!faq]- Why\n> line one\n> line two\n\nAfter\n";
        let analysis = analyze(text);

        // Caret on title line (outside body 1..3): body is hidden and maps to title row 0.
        let outside = build_rows(&analysis, text, 0, &HashMap::new(), None, |_| true);
        assert_eq!(
            outside.rows,
            vec![Row::Line(0), Row::Line(3), Row::Line(4), Row::Line(5)]
        );
        assert_eq!(outside.line_rows, vec![0, 0, 0, 1, 2, 3]);
        assert_eq!(
            outside.folds.get(&0),
            Some(&FoldTitle {
                folded: true,
                body: 1..3,
                key: "> [!faq]- Why".to_owned(),
            })
        );

        // Caret inside body (line 1): body lines are expanded.
        let inside_offset = analysis.lines.range(1).start;
        let inside = build_rows(
            &analysis,
            text,
            inside_offset,
            &HashMap::new(),
            None,
            |_| true,
        );
        assert_eq!(
            inside.rows,
            vec![
                Row::Line(0),
                Row::Line(1),
                Row::Line(2),
                Row::Line(3),
                Row::Line(4),
                Row::Line(5),
            ]
        );
        assert_eq!(inside.line_rows, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn fold_overrides_expand_or_collapse_by_key() {
        let text = "> [!faq]- Why\n> hidden\n\n> [!note]+ Open\n> visible\n";
        let analysis = analyze(text);

        let mut overrides = HashMap::new();
        overrides.insert("> [!faq]- Why".to_owned(), false);
        overrides.insert("> [!note]+ Open".to_owned(), true);

        let layout = build_rows(&analysis, text, 0, &overrides, None, |_| true);
        assert_eq!(
            layout.rows,
            vec![
                Row::Line(0),
                Row::Line(1),
                Row::Line(2),
                Row::Line(3),
                Row::Line(5),
            ]
        );
        assert_eq!(layout.line_rows, vec![0, 1, 2, 3, 3, 4]);
        assert_eq!(layout.folds.get(&0).map(|f| f.folded), Some(false));
        assert_eq!(layout.folds.get(&3).map(|f| f.folded), Some(true));
    }

    #[test]
    fn table_row_and_table_source_toggle() {
        let text = "Intro\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\nOutro\n";
        let analysis = analyze(text);

        let grid = build_rows(&analysis, text, 0, &HashMap::new(), None, |_| true);
        assert_eq!(
            grid.rows,
            vec![
                Row::Line(0),
                Row::Line(1),
                Row::Table(0),
                Row::Line(5),
                Row::Line(6),
                Row::Line(7),
            ]
        );
        assert_eq!(grid.line_rows, vec![0, 1, 2, 2, 2, 3, 4, 5]);

        let source = build_rows(&analysis, text, 0, &HashMap::new(), Some(0), |_| true);
        assert_eq!(
            source.rows,
            vec![
                Row::Line(0),
                Row::Line(1),
                Row::Line(2),
                Row::Line(3),
                Row::Line(4),
                Row::Line(5),
                Row::Line(6),
                Row::Line(7),
            ]
        );
        assert_eq!(source.line_rows, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn islands_detect_front_matter_math_image_and_diagram_capability() {
        let text = "---\ntitle: Hi\n---\n\n$$\nx^2\n$$\n\n![alt](pic.png)\n\n```vega-lite\n{}\n```\n\nEnd\n";
        let analysis = analyze(text);

        let with_diagrams = islands(&analysis, text, |_| true);
        assert!(with_diagrams.contains(&Island {
            kind: IslandKind::FrontMatter,
            start: 0,
            end: 3,
        }));
        assert!(with_diagrams.contains(&Island {
            kind: IslandKind::Math,
            start: 4,
            end: 7,
        }));
        assert!(with_diagrams.contains(&Island {
            kind: IslandKind::Image,
            start: 8,
            end: 9,
        }));
        assert!(with_diagrams.contains(&Island {
            kind: IslandKind::Diagram,
            start: 10,
            end: 13,
        }));

        // Caret on final line ("End"): all islands collapse.
        let end_offset = analysis.lines.range(14).start;
        let collapsed = build_rows(&analysis, text, end_offset, &HashMap::new(), None, |_| true);
        assert_eq!(
            collapsed.rows,
            vec![
                Row::Island(Island {
                    kind: IslandKind::FrontMatter,
                    start: 0,
                    end: 3,
                }),
                Row::Line(3),
                Row::Island(Island {
                    kind: IslandKind::Math,
                    start: 4,
                    end: 7,
                }),
                Row::Line(7),
                Row::Island(Island {
                    kind: IslandKind::Image,
                    start: 8,
                    end: 9,
                }),
                Row::Line(9),
                Row::Island(Island {
                    kind: IslandKind::Diagram,
                    start: 10,
                    end: 13,
                }),
                Row::Line(13),
                Row::Line(14),
                Row::Line(15),
            ]
        );
        assert_eq!(
            collapsed.line_rows,
            vec![0, 0, 0, 1, 2, 2, 2, 3, 4, 5, 6, 6, 6, 7, 8, 9]
        );

        // When can_draw_diagram returns false, the diagram stays as source lines.
        let no_diagrams = build_rows(&analysis, text, end_offset, &HashMap::new(), None, |_| {
            false
        });
        assert!(
            !no_diagrams
                .rows
                .iter()
                .any(|r| matches!(r, Row::Island(i) if i.kind == IslandKind::Diagram))
        );
        assert!(no_diagrams.rows.contains(&Row::Line(10)));
        assert!(no_diagrams.rows.contains(&Row::Line(11)));
        assert!(no_diagrams.rows.contains(&Row::Line(12)));

        // Caret inside the math island reveals its source lines while other islands stay collapsed.
        let math_offset = analysis.lines.range(5).start;
        let math_open = build_rows(&analysis, text, math_offset, &HashMap::new(), None, |_| {
            true
        });
        assert!(math_open.rows.contains(&Row::Line(4)));
        assert!(math_open.rows.contains(&Row::Line(5)));
        assert!(math_open.rows.contains(&Row::Line(6)));
        assert!(
            !math_open
                .rows
                .iter()
                .any(|r| matches!(r, Row::Island(i) if i.kind == IslandKind::Math))
        );
        assert!(
            math_open
                .rows
                .iter()
                .any(|r| matches!(r, Row::Island(i) if i.kind == IslandKind::FrontMatter))
        );
    }

    #[test]
    fn row_keys_reflect_view_focus_and_fold_changes() {
        let text = "**Bold** line\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n$$\nx\n$$\n\nPlain\n";
        let analysis = analyze(text);
        let plain_offset = analysis.lines.range(10).start;
        let layout = build_rows(&analysis, text, plain_offset, &HashMap::new(), None, |_| {
            true
        });
        let views = views_for(&analysis, text, plain_offset);

        let keys_a = row_keys(&layout.rows, &analysis, text, &views, None, &layout.folds);
        let rc_views: Vec<Rc<LineView>> = views.iter().cloned().map(Rc::new).collect();
        let keys_rc = row_keys(
            &layout.rows,
            &analysis,
            text,
            &rc_views,
            None,
            &layout.folds,
        );
        assert_eq!(
            keys_a, keys_rc,
            "Rc<LineView> hashes identically to LineView"
        );

        // Moving the caret into line 0 reveals `**`, changing line 0's key only.
        let views_caret0 = views_for(&analysis, text, 2);
        let keys_caret0 = row_keys(
            &layout.rows,
            &analysis,
            text,
            &views_caret0,
            None,
            &layout.folds,
        );
        assert_ne!(keys_a[0], keys_caret0[0]);
        assert_eq!(keys_a[1..], keys_caret0[1..]);

        // Enabling focus on line 0 invalidates line 0's key without touching the table/island rows.
        let focus = Focus::at(&analysis, text, 0, false);
        let keys_focused = row_keys(
            &layout.rows,
            &analysis,
            text,
            &views,
            Some(&focus),
            &layout.folds,
        );
        assert_ne!(keys_a[0], keys_focused[0]);
        assert_eq!(keys_a[2], keys_focused[2]); // Row::Table(0)
        assert_eq!(keys_a[4], keys_focused[4]); // Row::Island(Math)

        // Changing a fold state on a title line invalidates that line's key.
        let mut folds = layout.folds.clone();
        folds.insert(
            0,
            FoldTitle {
                folded: true,
                body: 1..2,
                key: "k".to_owned(),
            },
        );
        let keys_folded = row_keys(&layout.rows, &analysis, text, &views, None, &folds);
        assert_ne!(keys_a[0], keys_folded[0]);
        assert_eq!(keys_a[1..], keys_folded[1..]);
    }

    #[test]
    fn row_keys_invalidate_on_table_and_island_edits() {
        let keys_for = |text: &str| {
            let analysis = analyze(text);
            let plain_offset = analysis.lines.range(10).start;
            let layout = build_rows(&analysis, text, plain_offset, &HashMap::new(), None, |_| {
                true
            });
            let views = views_for(&analysis, text, plain_offset);
            row_keys(&layout.rows, &analysis, text, &views, None, &layout.folds)
        };

        let base =
            keys_for("**Bold** line\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n$$\nx\n$$\n\nPlain\n");
        let table_edited =
            keys_for("**Bold** line\n\n| A | B |\n| - | - |\n| 1 | 9 |\n\n$$\nx\n$$\n\nPlain\n");
        assert_eq!(base[0], table_edited[0]);
        assert_ne!(base[2], table_edited[2]);
        assert_eq!(base[4], table_edited[4]);

        let math_edited =
            keys_for("**Bold** line\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n$$\ny\n$$\n\nPlain\n");
        assert_eq!(base[0], math_edited[0]);
        assert_eq!(base[2], math_edited[2]);
        assert_ne!(base[4], math_edited[4]);
    }
}
