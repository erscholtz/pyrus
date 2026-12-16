use std::collections::BTreeMap;
use std::ops::Range;

use krilla::text::GlyphId;
use krilla::text::KrillaGlyph;

use crate::hir::hir_types::Paragraph as HirParagraph;
use crate::hir::hir_types::Sizing;
use crate::hir::hir_types::Span;
use crate::layout::BULLET_INDENT;
use crate::layout::Line;
use crate::layout::Paragraph;
use crate::layout::RowStyle;
use crate::layout::allocate::AllocatedField;
use crate::layout::font_size;
use crate::layout::inscribe;
use crate::layout::line_height;

pub fn text_content(span: &Span) -> &str {
    &span.text
}

fn slice_text(span: &Span, range: Range<usize>) -> Span {
    Span {
        text: span.text[range].to_string(),
        style: span.style.clone(),
    }
}

/// Every span of a paragraph is lowered with its field's size, so the first
/// span speaks for the whole paragraph. Empty paragraphs fall back to the
/// lowering default.
fn paragraph_size(paragraph: &HirParagraph) -> Sizing {
    paragraph
        .spans
        .first()
        .map(|span| span.style.size.clone())
        .unwrap_or(Sizing::Sm)
}

struct Cluster {
    run: usize,
    range: Range<usize>,
    width: f32,
    whitespace: bool,
    newline: bool,
}

// Group all glyphs belonging to the same source cluster before measuring.
// Sorting source offsets also keeps UTF-8 slicing independent of glyph order.
fn run_clusters(
    run: usize,
    text: &str,
    glyphs: &inscribe::GlyphRun,
    font_size: f32,
) -> Vec<Cluster> {
    let mut advances = BTreeMap::<usize, f32>::new();
    for (info, pos) in glyphs
        .buffer
        .glyph_infos()
        .iter()
        .zip(glyphs.buffer.glyph_positions())
    {
        *advances.entry(info.cluster as usize).or_default() +=
            pos.x_advance as f32 * font_size / glyphs.units_per_em;
    }
    let mut starts: Vec<_> = advances.keys().copied().collect();
    starts.push(text.len());
    starts
        .windows(2)
        .map(|bounds| {
            let range = bounds[0]..bounds[1];
            let source = &text[range.clone()];
            Cluster {
                run,
                width: advances[&range.start],
                range,
                whitespace: source
                    .chars()
                    .all(|c| c.is_whitespace() && c != '\u{00a0}' && c != '\u{202f}'),
                newline: source.contains(['\n', '\r', '\u{2028}', '\u{2029}']),
            }
        })
        .collect()
}

fn wrapped_fragment(
    text: &Span,
    run: &inscribe::GlyphRun,
    range: Range<usize>,
    visible_end: usize,
    font_size: f32,
) -> Line {
    let mut boundaries: Vec<_> = run
        .buffer
        .glyph_infos()
        .iter()
        .map(|info| info.cluster as usize)
        .collect();
    boundaries.push(text_content(text).len());
    boundaries.sort_unstable();
    boundaries.dedup();
    let glyphs: Vec<_> = run
        .buffer
        .glyph_infos()
        .iter()
        .zip(run.buffer.glyph_positions())
        .filter(|(info, _)| range.contains(&(info.cluster as usize)))
        .map(|(info, pos)| {
            let start = info.cluster as usize;
            let index = boundaries.binary_search(&start).unwrap();
            let end = boundaries[index + 1];
            KrillaGlyph::new(
                GlyphId::new(info.glyph_id),
                pos.x_advance as f32 / run.units_per_em,
                pos.x_offset as f32 / run.units_per_em,
                pos.y_offset as f32 / run.units_per_em,
                pos.y_advance as f32 / run.units_per_em,
                start - range.start..end - range.start,
                None,
            )
        })
        .collect();
    // Glyphs past `visible_end` are a soft-wrap separator: they stay in the
    // text stream for extraction but take no room in the line.
    let width = glyphs
        .iter()
        .filter(|glyph| glyph.text_range.start + range.start < visible_end)
        .map(|glyph| glyph.x_advance * font_size)
        .sum();
    Line {
        content: slice_text(text, range),
        glyphs,
        width,
        height: font_size,
    }
}

pub fn wrap_lines(field: &AllocatedField, split: f32) -> Vec<Paragraph> {
    let mut wrapped_contents = Vec::new();
    // Buffers are flattened across ALL TextOps, not indexed per paragraph.
    let mut runs = field.glyph_run.iter();
    for item in &field.content {
        let size = paragraph_size(item);
        let font_size = font_size(&size);
        let font_spacing = line_height(&size);

        let paragraph_runs: Vec<_> = item
            .spans
            .iter()
            .map(|text| {
                (
                    text,
                    runs.next().expect("text must have a matching glyph run"),
                )
            })
            .collect();
        let clusters: Vec<_> = paragraph_runs
            .iter()
            .enumerate()
            .flat_map(|(index, (text, run))| {
                run_clusters(index, text_content(text), run, font_size)
            })
            .collect();
        let mut row_style = if item.bulleted {
            RowStyle::BulletRow
        } else {
            RowStyle::None
        };
        // FIXME ?? strange looking code I dont like it
        let available = (split
            - if row_style == RowStyle::BulletRow {
                BULLET_INDENT
            } else {
                0.0
            })
        .max(0.0);
        let mut start = 0;
        // An empty paragraph still occupies a line.
        loop {
            let mut end = start;
            let mut width = 0.0;
            let mut last_break = None;
            while end < clusters.len() && !clusters[end].newline {
                let cluster = &clusters[end];
                // A whitespace cluster can end a line even if its own advance
                // exceeds the width; trailing whitespace is removed below.
                if width + cluster.width > available && !cluster.whitespace {
                    break;
                }
                width += cluster.width;
                end += 1;
                if cluster.whitespace {
                    last_break = Some(end);
                }
            }
            let newline = end < clusters.len() && clusters[end].newline;
            let cut = if end == clusters.len() || newline {
                end
            } else {
                // Oversized clusters get their own line, ensuring progress.
                last_break.unwrap_or(end.max(start + 1))
            };
            let mut visible_end = cut;
            while visible_end > start && clusters[visible_end - 1].whitespace {
                visible_end -= 1;
            }
            // On a soft wrap, keep the whitespace the line broke at so text
            // extraction sees `word next`, not `wordnext`. It is emitted with
            // zero width, so alignment still uses the visible text only.
            let soft_wrap = !newline && end < clusters.len() && visible_end < cut;
            let emit_end = if soft_wrap { cut } else { visible_end };
            let mut row = Vec::new();
            let mut index = start;
            while index < emit_end {
                let first = &clusters[index];
                let mut end_index = index + 1;
                while end_index < emit_end && clusters[end_index].run == first.run {
                    end_index += 1;
                }
                let visible = (index..end_index.min(visible_end))
                    .last()
                    .map_or(first.range.start, |last| clusters[last].range.end);
                let (text, run) = paragraph_runs[first.run];
                row.push(wrapped_fragment(
                    text,
                    &run,
                    first.range.start..clusters[end_index - 1].range.end,
                    visible,
                    font_size,
                ));
                index = end_index;
            }

            // A paragraph here is one visual row; its fragments sit side by side,
            // so the row is one line-height tall regardless of fragment count.
            let height = font_spacing;

            let mut width = 0 as f32;
            for line in &mut row {
                if line.width > width {
                    width = line.width;
                }
            }

            wrapped_contents.push(Paragraph {
                lines: row,
                row_style: row_style.clone(),
                alignment: field.alignment.clone(),
                size: size.clone(),
                height, // TODO: n_lines * (line_height + spacing)
                width,  // TODO: max(row.iter.width)
            });
            if row_style == RowStyle::BulletRow {
                row_style = RowStyle::TrailingBullet;
            }
            start = if newline { cut + 1 } else { cut };
            // CRLF represents one break, including across styled runs.
            if newline && start < clusters.len() {
                let previous = &clusters[cut];
                let next = &clusters[start];
                let previous_text = text_content(paragraph_runs[previous.run].0);
                let next_text = text_content(paragraph_runs[next.run].0);
                if previous_text[previous.range.clone()].ends_with('\r')
                    && &next_text[next.range.clone()] == "\n"
                {
                    start += 1;
                }
            }
            // Do not carry separator whitespace onto continuation lines.
            while start < clusters.len() && clusters[start].whitespace && !clusters[start].newline {
                start += 1;
            }
            if start >= clusters.len() && !newline {
                break;
            }
        }
    }
    wrapped_contents
}

pub(super) fn field_width(field: &AllocatedField) -> f32 {
    let mut runs = field.glyph_run.iter();
    let mut width = 0.0;

    // FIXME: see if this can be one loop, have a feeling it can somehow
    for text_op in &field.content {
        let font_size = font_size(&paragraph_size(text_op));
        let mut run_width = 0.0;
        for _ in &text_op.spans {
            let run = runs.next().expect("text must have a matching glyph run");
            run_width += run
                .buffer
                .glyph_positions()
                .iter()
                .map(|pos| pos.x_advance as f32 * font_size / run.units_per_em)
                .sum::<f32>();
        }
        width += run_width;
        if text_op.bulleted {
            width += BULLET_INDENT;
        }
    }

    width
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hir::hir_types::{Font, Style};
    use crate::layout::allocate::{Alignment, ContentRow};

    const SIZE: Sizing = Sizing::Sm;

    fn shaped_field(content: Vec<HirParagraph>) -> AllocatedField {
        let mut rows = vec![ContentRow::Single(AllocatedField {
            content,
            glyph_run: Vec::new(),
            alignment: Alignment::Left,
        })];
        inscribe::inscribe(&mut rows).unwrap();
        match rows.pop().unwrap() {
            ContentRow::Single(field) => field,
            _ => unreachable!(),
        }
    }

    fn span(text: &str, font: Font) -> Span {
        Span {
            text: text.into(),
            style: Style {
                font,
                size: SIZE,
                link: None,
            },
        }
    }

    fn text(s: &str) -> Span {
        span(s, Font::Serif)
    }

    fn paragraph(spans: Vec<Span>) -> HirParagraph {
        HirParagraph {
            bulleted: false,
            content: spans.iter().map(|s| s.text.as_str()).collect(),
            spans,
        }
    }

    fn line_text(row: &Paragraph) -> String {
        row.lines
            .iter()
            .map(|part| text_content(&part.content))
            .collect()
    }

    fn line_width(row: &Paragraph) -> f32 {
        row.lines.iter().map(|part| part.width).sum()
    }

    #[test]
    fn wrapping_uses_the_correct_run_across_paragraphs_and_duplicates() {
        let field = shaped_field(vec![
            paragraph(vec![
                text("iiii"),
                text("iiii"),
            ]),
            paragraph(vec![span("WWWW", Font::Bold)]),
        ]);
        let lines = wrap_lines(&field, 1000.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(line_text(&lines[0]), "iiiiiiii");
        assert_eq!(line_text(&lines[1]), "WWWW");
        let font_size = font_size(&SIZE);
        let expected: f32 = field.glyph_run[2]
            .buffer
            .glyph_positions()
            .iter()
            .map(|pos| pos.x_advance as f32 * font_size / field.glyph_run[2].units_per_em)
            .sum();
        assert!((line_width(&lines[1]) - expected).abs() < 0.001);
        assert!(line_width(&lines[1]) > line_width(&lines[0]));
    }

    #[test]
    fn whitespace_breaks_work_across_style_changes_and_preserve_links() {
        let field = shaped_field(vec![paragraph(vec![
            text("one "),
            span("two", Font::Bold),
            Span {
                text: " three".into(),
                style: Style {
                    link: Some("https://example.com".into()),
                    ..text("").style
                },
            },
        ])]);
        let all = wrap_lines(&field, 1000.0);
        let width = all[0].lines[0].width + all[0].lines[1].width + 0.01;
        let lines = wrap_lines(&field, width);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            ["one two ", "three"]
        );
        let two = &lines[0].lines[1].content;
        assert_eq!((two.text.as_str(), &two.style.font), ("two", &Font::Bold));
        let three = &lines[1].lines[0].content;
        assert_eq!(three.text, "three");
        assert_eq!(three.style.link.as_deref(), Some("https://example.com"));
        assert!(lines.iter().all(|line| line_width(line) <= width + 0.001));
    }

    #[test]
    fn long_unicode_words_keep_clusters_and_glyph_text_ranges_intact() {
        let source = "éofficee\u{301}officeé";
        let field = shaped_field(vec![paragraph(vec![text(source)])]);
        let font_size = font_size(&SIZE);
        let clusters = run_clusters(0, source, &field.glyph_run[0], font_size);
        let width = clusters
            .iter()
            .map(|cluster| cluster.width)
            .fold(0.0, f32::max)
            + 0.01;
        let lines = wrap_lines(&field, width);
        assert!(lines.len() > 1);
        assert_eq!(lines.iter().map(line_text).collect::<String>(), source);
        let boundaries: Vec<_> = clusters.iter().map(|cluster| cluster.range.end).collect();
        let mut end = 0;
        for line in &lines {
            end += line_text(line).len();
            assert!(boundaries.contains(&end));
            assert!(line_width(line) <= width + 0.001);
            for part in &line.lines {
                let text = text_content(&part.content);
                for glyph in &part.glyphs {
                    assert!(text.get(glyph.text_range.clone()).is_some());
                }
            }
        }
    }

    #[test]
    fn empty_lines_newlines_and_zero_width_make_progress() {
        let field = shaped_field(vec![paragraph(vec![text("a\n\nb\n")])]);
        let lines = wrap_lines(&field, 1000.0);
        assert_eq!(
            lines.iter().map(line_text).collect::<Vec<_>>(),
            ["a", "", "b", ""]
        );
        let tiny = field.glyph_run[0].buffer.glyph_infos().len();
        assert!(wrap_lines(&field, 0.0).len() <= tiny + 1);
        let empty = shaped_field(vec![paragraph(Vec::new())]);
        assert_eq!(wrap_lines(&empty, 0.0).len(), 1);
    }

    #[test]
    fn bullets_keep_their_indent_on_continuation_lines() {
        let mut item = paragraph(vec![text("one two three four")]);
        item.bulleted = true;
        let field = shaped_field(vec![item]);
        let lines = wrap_lines(&field, 35.0);
        assert!(lines.len() > 1);
        assert_eq!(lines[0].row_style, RowStyle::BulletRow);
        for line in &lines[1..] {
            assert_eq!(line.row_style, RowStyle::TrailingBullet);
        }
        assert!(
            lines
                .iter()
                .all(|line| line_width(line) <= 35.0 - BULLET_INDENT + 0.001)
        );
    }

    #[test]
    fn split_fields_are_shaped_and_wrapped() {
        let mut rows = vec![ContentRow::Split {
            left: shaped_field(vec![paragraph(vec![text("left side")])]),
            right: shaped_field(vec![paragraph(vec![span("right side", Font::Italic)])]),
        }];
        inscribe::inscribe(&mut rows).unwrap();
        let ContentRow::Split { left, right } = &rows[0] else {
            unreachable!()
        };
        for field in [left, right] {
            assert_eq!(field.glyph_run.len(), 1);
            let lines = wrap_lines(field, 25.0);
            assert!(lines.len() > 1);
            assert!(lines.iter().all(|line| line_width(line) <= 25.001));
        }
    }

    #[test]
    fn soft_wraps_keep_the_separator_for_text_extraction() {
        let source = "one two three four";
        let field = shaped_field(vec![paragraph(vec![text(source)])]);
        let lines = wrap_lines(&field, 35.0);
        assert!(lines.len() > 1);
        // Joining the drawn text reproduces the source, so a scraper reading
        // the content stream never fuses the words around a wrap.
        assert_eq!(lines.iter().map(line_text).collect::<String>(), source);
        for line in &lines[..lines.len() - 1] {
            assert!(line_text(line).ends_with(' '));
            let trimmed = shaped_field(vec![paragraph(vec![text(line_text(line).trim_end())])]);
            let expected = line_width(&wrap_lines(&trimmed, 1000.0)[0]);
            assert!((line_width(line) - expected).abs() < 0.001);
        }
    }

    #[test]
    fn crlf_is_a_single_line_break() {
        let field = shaped_field(vec![paragraph(vec![text("a\r\nb")])]);
        let lines = wrap_lines(&field, 1000.0);
        assert_eq!(lines.iter().map(line_text).collect::<Vec<_>>(), ["a", "b"]);
    }
}
