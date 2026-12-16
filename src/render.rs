use std::path::PathBuf;

use krilla::Document;
use krilla::action::LinkAction;
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::luma;
use krilla::paint::Fill;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::page::PageSettings;
use krilla::tagging::{Artifact, ContentTag, Identifier, ListNumbering, SpanTag, Tag};
use krilla::text::{Font, TextDirection};

mod tags;
use tags::{Node, Structure, heading_level};

use crate::hir::hir_types::{Font as HirFont, Sizing};
use crate::layout::allocate::Alignment;
use crate::layout::{BULLET_INDENT, BlockContentType, Page, RowStyle, font_size, text_content};

const TEXT_GREY: u8 = 40;
const RULE_GREY: u8 = 165;
const RULE_THICKNESS: f32 = 0.4;

const KEYWORDS: &[&str] = &["resume", "software engineer", "systems", "compilers"];

/// The current time in UTC, or `SOURCE_DATE_EPOCH` if set so builds can be
/// reproducible. krilla writes it as both the creation and modification date.
fn now() -> krilla::metadata::DateTime {
    let secs = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        });
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
    krilla::metadata::DateTime::new(year)
        .month(month)
        .day(day)
        .hour((rem / 3600) as u8)
        .minute((rem % 3600 / 60) as u8)
        .second((rem % 60) as u8)
        .utc_offset_hour(0)
}

fn fill(lightness: u8) -> Fill {
    Fill {
        paint: luma::Color::new(lightness).into(),
        ..Fill::default()
    }
}

/// Wrap one drawn run of text in its inline tag: links become `Link` (with
/// their annotation), bold `Strong`, italic `Em` and monospace `Code`. Inside
/// headings bold is the heading's own styling, so it isn't tagged `Strong`.
fn inline_node(font: &HirFont, id: Identifier, annot: Option<usize>, in_heading: bool) -> Node {
    let leaf = Node::Leaf(id);
    if let Some(index) = annot {
        return Node::group(Tag::Link, vec![leaf, Node::Annot(index)]);
    }
    match font {
        HirFont::Bold if !in_heading => Node::group(Tag::Strong, vec![leaf]),
        HirFont::Italic => Node::group(Tag::Em, vec![leaf]),
        HirFont::Nerd => Node::group(Tag::Code, vec![leaf]),
        _ => leaf,
    }
}

fn flush_paragraph(structure: &mut Structure, paragraph: &mut Option<Vec<Node>>) {
    if let Some(children) = paragraph.take() {
        structure.push(Node::group(Tag::P, children));
    }
}

fn flush_item(list: &mut Option<Vec<Node>>, item: &mut Option<(Vec<Node>, Vec<Node>)>) {
    if let Some((label, body)) = item.take() {
        let li = Node::group(
            Tag::LI,
            vec![Node::group(Tag::Lbl, label), Node::group(Tag::LBody, body)],
        );
        list.get_or_insert_with(Vec::new).push(li);
    }
}

fn flush_list(structure: &mut Structure, list: &mut Option<Vec<Node>>) {
    if let Some(items) = list.take() {
        structure.push(Node::group(Tag::L(ListNumbering::Disc), items));
    }
}

pub struct Renderer {}

impl Renderer {
    pub fn render_pdf(page_layout: &Page, output_path: &str) {
        let mut document = Document::new();
        // FIXME super inefficient importing the fonts again, use the warm versions in shaping
        let serif_font_reg = {
            let path = PathBuf::from("fonts/newsreader/static/Newsreader_9pt-Regular.ttf");
            let data = std::fs::read(&path).unwrap();
            Font::new(data.into(), 0).unwrap()
        };
        let serif_font_bold = {
            let path = PathBuf::from("fonts/newsreader/static/Newsreader_9pt-Medium.ttf");
            let data = std::fs::read(&path).unwrap();
            Font::new(data.into(), 0).unwrap()
        };
        let serif_font_italic = {
            let path = PathBuf::from("fonts/newsreader/static/Newsreader_9pt-Italic.ttf");
            let data = std::fs::read(&path).unwrap();
            Font::new(data.into(), 0).unwrap()
        };
        let nerd_font_reg = {
            let path = PathBuf::from(
                "fonts/inconsolata-nerd-font-mono/InconsolataNerdFontMono-Regular.ttf",
            );
            let data = std::fs::read(&path).unwrap();
            Font::new(data.into(), 0).unwrap()
        };

        let (width, height) = crate::layout::calculate_grid(
            &page_layout.config.page_type,
            &page_layout.config.orientation,
        )
        .unwrap();
        let mut page = document.start_page_with(PageSettings::from_wh(width, height).unwrap());
        let mut surface = page.surface();
        surface.set_fill(Some(fill(TEXT_GREY)));
        let mut annotations: Vec<Annotation> = Vec::new();
        let mut structure = Structure::default();
        let mut current_invoke = None;

        for content in &page_layout.content {
            let (x, y) = content.coord;
            let left = page_layout.config.left_margin + x;
            let top = page_layout.config.top_margin + y;
            let rows = match &content.content {
                BlockContentType::Text(rows) => rows,
                BlockContentType::Seperator(width) => {
                    if *width > 0.0 {
                        let mut path = PathBuilder::new();
                        path.move_to(left, top);
                        path.line_to(left + width, top);
                        path.line_to(left + width, top + RULE_THICKNESS);
                        path.line_to(left, top + RULE_THICKNESS);
                        path.close();
                        if let Some(path) = path.finish() {
                            // Decoration only: keep it out of the tag tree.
                            surface.start_tagged(ContentTag::Artifact(Artifact::default()));
                            surface.set_fill(Some(fill(RULE_GREY)));
                            surface.draw_path(&path);
                            surface.set_fill(Some(fill(TEXT_GREY)));
                            surface.end_tagged();
                        }
                    }
                    continue;
                }
            };

            let origin = content.origin.expect("text blocks always come from an invoke");
            let role = page_layout.roles[origin.invoke];
            if current_invoke != Some(origin.invoke) {
                current_invoke = Some(origin.invoke);
                structure.begin_invoke(role);
            }
            let heading = heading_level(role, origin.row, content.cell);

            // Block-level grouping. A heading takes the whole block; otherwise
            // plain lines gather into a `P` and bullet lines into `L > LI`.
            let mut heading_children = Vec::new();
            let mut heading_text = String::new();
            let mut paragraph: Option<Vec<Node>> = None;
            let mut list: Option<Vec<Node>> = None;
            let mut item: Option<(Vec<Node>, Vec<Node>)> = None;

            for (row_count, row) in rows.iter().enumerate() {
                let row_format_padding = match row.row_style {
                    RowStyle::BulletRow | RowStyle::TrailingBullet => BULLET_INDENT,
                    RowStyle::None => 0.0,
                };
                let text_width: f32 = row.lines.iter().map(|text| text.width).sum();
                let remaining = (content.width - row_format_padding - text_width).max(0.0);
                let alignment_padding = match row.alignment {
                    Alignment::Right => remaining,
                    Alignment::Center => remaining / 2.0,
                    Alignment::Left => 0.0,
                };
                let font_size = font_size(&row.size);
                let mut render_x = left + row_format_padding + alignment_padding;
                let render_y = top + row_count as f32 * row.height + font_size;

                if heading.is_none() {
                    match row.row_style {
                        RowStyle::BulletRow => {
                            flush_paragraph(&mut structure, &mut paragraph);
                            flush_item(&mut list, &mut item);
                            let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
                            surface.draw_text(
                                Point::from_xy(render_x - BULLET_INDENT, render_y),
                                nerd_font_reg.clone(),
                                font_size,
                                "•",
                                false,
                                TextDirection::Auto,
                            );
                            surface.end_tagged();
                            item = Some((vec![Node::Leaf(id)], Vec::new()));
                        }
                        RowStyle::TrailingBullet => {
                            item.get_or_insert_with(Default::default);
                        }
                        RowStyle::None => {
                            flush_item(&mut list, &mut item);
                            flush_list(&mut structure, &mut list);
                            paragraph.get_or_insert_with(Vec::new);
                        }
                    }
                } else if !heading_text.is_empty() {
                    heading_text.push(' ');
                }

                for text in &row.lines {
                    let style = &text.content.style;
                    let font = match style.font {
                        HirFont::Serif => &serif_font_reg,
                        HirFont::Bold => &serif_font_bold,
                        HirFont::Italic => &serif_font_italic,
                        HirFont::Nerd => &nerd_font_reg,
                    };
                    let text_string = &text.content.text;
                    if heading.is_some() {
                        heading_text.push_str(text_string);
                    }
                    if text.glyphs.is_empty() {
                        render_x += text.width;
                        continue;
                    }
                    let annot = match &style.link {
                        Some(href) if text.width > 0.0 => {
                            let target = Target::Action(LinkAction::new(href.clone()).into());
                            let annotation = LinkAnnotation::new(
                                Rect::from_xywh(
                                    render_x,
                                    render_y - font_size,
                                    text.width,
                                    font_size,
                                )
                                .unwrap(),
                                target,
                            );
                            annotations.push(annotation.into());
                            Some(annotations.len() - 1)
                        }
                        _ => None,
                    };
                    let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
                    surface.draw_glyphs(
                        Point::from_xy(render_x, render_y),
                        &text.glyphs,
                        font.to_owned(),
                        text_string,
                        font_size,
                        false,
                    );
                    surface.end_tagged();
                    render_x += text.width;

                    let node = inline_node(&style.font, id, annot, heading.is_some());
                    if heading.is_some() {
                        heading_children.push(node);
                    } else if let Some((_, body)) = &mut item {
                        body.push(node);
                    } else if let Some(p) = &mut paragraph {
                        p.push(node);
                    }
                }
            }

            if let Some(level) = heading {
                let title = heading_text.split_whitespace().collect::<Vec<_>>().join(" ");
                structure.push_heading(level, title, heading_children, Point::from_xy(left, top));
            } else {
                flush_paragraph(&mut structure, &mut paragraph);
                flush_item(&mut list, &mut item);
                flush_list(&mut structure, &mut list);
            }
        }
        surface.finish();
        let annotation_ids: Vec<_> = annotations
            .into_iter()
            .map(|annotation| page.add_tagged_annotation(annotation))
            .collect();
        page.finish();
        let (tag_tree, outline) = structure.finish(&annotation_ids);
        document.set_tag_tree(tag_tree);
        document.set_outline(outline);

        let mut title = None;
        let mut subtitle = None;
        for content in &page_layout.content {
            let BlockContentType::Text(rows) = &content.content else {
                continue;
            };
            for row in rows {
                let text: String = row
                    .lines
                    .iter()
                    .map(|line| text_content(&line.content))
                    .collect::<String>()
                    .trim_end()
                    .to_string();
                match row.size {
                    Sizing::Xl if title.is_none() => title = Some(text),
                    Sizing::Lg if subtitle.is_none() => subtitle = Some(text),
                    _ => {}
                }
            }
        }

        let metadata = krilla::metadata::Metadata::new()
            .title(title.unwrap_or_else(|| "todo".to_string())) // FIXME: add metadata to the AST and pass it through to the layout
            .description(subtitle.unwrap_or_else(|| "Erik Scholtz's resume".to_string()))
            .authors(vec!["Erik Scholtz".to_string()])
            .creator("Pyrus".to_string())
            .producer("Pyrus".to_string())
            // FIXME: like authors, these belong in the document block.
            .language("en".to_string())
            .keywords(KEYWORDS.iter().map(|k| k.to_string()).collect())
            .text_direction(krilla::metadata::TextDirection::LeftToRight)
            .creation_date(now());
        document.set_metadata(metadata);

        let pdf_bytes = document.finish().unwrap();
        std::fs::write(output_path, pdf_bytes).unwrap();
    }
}
