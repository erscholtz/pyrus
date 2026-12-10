use std::collections::HashMap;

use crate::ast::Ast;
use crate::ast::Content;
use crate::ast::ContentBlock;
use crate::ast::ElemInvoke;
use crate::ast::Ident;
use crate::ast::Inline;
use crate::ast::Item;
use crate::ast::LayoutAlignment;
use crate::ast::LayoutDecl;
use crate::ast::LayoutRow;
use crate::diagnostic::Diagnostic;
use crate::diagnostic::Severity;
use crate::diagnostic::SourceLocation;
use crate::hir::hir_passes::collect_layouts;
use crate::hir::hir_types::Align;
use crate::hir::hir_types::Cell;
use crate::hir::hir_types::ENTRY_GAP;
use crate::hir::hir_types::Font;
use crate::hir::hir_types::Invoke;
use crate::hir::hir_types::Paragraph;
use crate::hir::hir_types::Row;
use crate::hir::hir_types::SECTION_GAP;
use crate::hir::hir_types::Sizing;
use crate::hir::hir_types::Span;
use crate::hir::hir_types::Style;

/// Name of the implicit field that holds an invoke's body.
const CONTENT_FIELD: &str = "content";

/// Expands every element invoke through its layout into an `Invoke` of rows.
///
/// All problems are collected, so one bad invoke doesn't hide errors in the
/// rest of the document.
pub fn collect_invokes(
    ast: &Ast,
    decls: &HashMap<String, Vec<String>>,
    layouts: &HashMap<String, LayoutDecl>,
) -> Result<Vec<Invoke>, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut invokes = Vec::new();

    for item in &ast.items {
        let Item::ElemInvoke(invoke) = &item.node else {
            continue;
        };
        let name = &invoke.name.text;

        if !decls.contains_key(name) {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                message: format!("element `@{name}` is not declared"),
                location: item.location.clone(),
                span: Some(invoke.name.span.clone()),
                help: Some(format!("try declaring it with `elem {name} {{ ... }}`")),
            });
            continue;
        }

        let Some(layout) = layouts.get(name) else {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                message: "layout for respective element invoke not found".to_string(),
                location: item.location.clone(),
                span: Some(invoke.name.span.clone()),
                help: Some(format!("try declaring the layout for type @{name}")),
            });
            continue;
        };

        let lowerer = Lowerer {
            invoke,
            sizes: layout_sizes(layout),
            location: &item.location,
        };

        let mut rows = Vec::with_capacity(layout.rows.len());
        let mut uses_content = false;
        for layout_row in &layout.rows {
            let row = match layout_row {
                LayoutRow::Single { field, alignment } => {
                    uses_content |= field.text == CONTENT_FIELD;
                    match lowerer.cell(field, alignment) {
                        Ok(cell) => Row::Cells(vec![cell]),
                        Err(diag) => {
                            diagnostics.push(diag);
                            continue;
                        }
                    }
                }
                LayoutRow::Split {
                    left,
                    right,
                    left_alignment,
                    right_alignment,
                } => {
                    uses_content |= left.text == CONTENT_FIELD || right.text == CONTENT_FIELD;
                    let left = lowerer.cell(left, left_alignment);
                    let right = lowerer.cell(right, right_alignment);
                    match (left, right) {
                        (Ok(left), Ok(right)) => Row::Cells(vec![left, right]),
                        (left, right) => {
                            diagnostics.extend(left.err());
                            diagnostics.extend(right.err());
                            continue;
                        }
                    }
                }
                LayoutRow::Separator => Row::Rule,
            };
            rows.push(row);
        }

        // A body the layout never places still has to go somewhere: put it
        // at the bottom, full width.
        if !uses_content {
            if let Some(content) = &invoke.content {
                rows.push(Row::Cells(vec![Cell {
                    alignment: Align::Left,
                    paragraphs: lower_content(content, lowerer.size_of(CONTENT_FIELD)),
                }]));
            }
        }

        let starts_section = layout
            .rows
            .iter()
            .any(|row| matches!(row, LayoutRow::Separator));

        invokes.push(Invoke {
            name: name.clone(),
            before: if starts_section {
                SECTION_GAP
            } else {
                ENTRY_GAP
            },
            after: 0.0,
            rows,
        });
    }

    if diagnostics.is_empty() {
        Ok(invokes)
    } else {
        Err(diagnostics)
    }
}

/// Field name → size, from the `field: size` lines of a layout.
fn layout_sizes(layout: &LayoutDecl) -> HashMap<&str, Sizing> {
    layout
        .props
        .iter()
        .filter_map(|prop| {
            let size = match prop.value.text.as_str() {
                "xl" => Sizing::Xl,
                "lg" => Sizing::Lg,
                "md" => Sizing::Md,
                "sm" => Sizing::Sm,
                // TODO: report unknown sizes once props carry a location
                _ => return None,
            };
            Some((prop.field.text.as_str(), size))
        })
        .collect()
}

struct Lowerer<'a> {
    invoke: &'a ElemInvoke,
    sizes: HashMap<&'a str, Sizing>,
    location: &'a SourceLocation,
}

impl Lowerer<'_> {
    fn size_of(&self, field: &str) -> Sizing {
        self.sizes.get(field).cloned().unwrap_or(Sizing::Sm)
    }

    /// Lowers the layout field `field` of this invoke into a cell.
    fn cell(&self, field: &Ident, alignment: &LayoutAlignment) -> Result<Cell, Diagnostic> {
        let size = self.size_of(&field.text);
        let alignment = collect_layouts::convert_layout(alignment);

        if field.text == CONTENT_FIELD {
            let paragraphs = match &self.invoke.content {
                Some(content) => lower_content(content, size),
                None => Vec::new(),
            };
            return Ok(Cell {
                alignment,
                paragraphs,
            });
        }

        let Some(value) = self
            .invoke
            .fields
            .iter()
            .find(|f| f.name.text == field.text)
        else {
            return Err(Diagnostic {
                severity: Severity::Error,
                message: format!(
                    "field `{}` is used by the layout but missing from `@{}`",
                    field.text, self.invoke.name.text
                ),
                location: self.location.clone(),
                span: Some(self.invoke.name.span.clone()),
                help: Some(format!("add `{}: ...` to the invoke", field.text)),
            });
        };

        Ok(Cell {
            alignment,
            paragraphs: vec![Paragraph {
                bulleted: false,
                content: value.value.raw.clone(),
                spans: lower_inlines(&value.value.parts, size),
            }],
        })
    }
}

fn lower_content(content: &Content, size: Sizing) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    for block in &content.blocks {
        match block {
            ContentBlock::Paragraph(text) => {
                paragraphs.push(Paragraph {
                    bulleted: false,
                    content: text.raw.clone(),
                    spans: lower_inlines(&text.parts, size.clone()),
                });
            }
            ContentBlock::BulletList(items) => {
                paragraphs.extend(items.iter().map(|item| Paragraph {
                    bulleted: true,
                    content: item.raw.clone(),
                    spans: lower_inlines(&item.parts, size.clone()),
                }));
            }
        }
    }
    paragraphs
}

fn lower_inlines(parts: &[Inline], size: Sizing) -> Vec<Span> {
    parts
        .iter()
        .map(|part| {
            let (text, font, link) = match part {
                Inline::Text(text) => (text, Font::Serif, None),
                Inline::Bold(text) => (text, Font::Bold, None),
                Inline::Italic(text) => (text, Font::Italic, None),
                Inline::NerdFont(text) => (text, Font::Nerd, None),
                Inline::Link { label, href } => (label, Font::Serif, Some(href.clone())),
            };
            Span {
                text: text.clone(),
                style: Style {
                    font,
                    size: size.clone(),
                    link,
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::ast::Ast;
    use crate::hir::hir_types::{Align, ENTRY_GAP, Font, Hir, Row, Sizing};
    use crate::hir::lower;
    use crate::parser::Parser;

    fn lower_src(src: &str) -> Hir {
        let mut parser = Parser::new("test.pyr".into(), src.into()).expect("lex");
        let ast = parser.parse::<Ast>().expect("parse");
        lower(&ast).expect("lower")
    }

    #[test]
    fn split_row_and_content_lower_into_cells() {
        let hir = lower_src(
            "elem entry { title, date, content }\n\
             layout entry {\n    < title | > date\n    content\n\n    title: md\n    date: sm\n}\n\
             @entry {\n    title: **Compiler**\n    date: *2026*\n\n    - Built with `Rust`\n    - Plain\n}\n",
        );

        assert_eq!(hir.invokes.len(), 1);
        let invoke = &hir.invokes[0];
        assert_eq!(invoke.before, ENTRY_GAP);
        assert_eq!(invoke.rows.len(), 2);

        let Row::Cells(split) = &invoke.rows[0] else {
            panic!("expected cells")
        };
        assert_eq!(split.len(), 2);
        assert_eq!(split[0].alignment, Align::Left);
        assert_eq!(split[1].alignment, Align::Right);
        let title = &split[0].paragraphs[0].spans[0];
        assert_eq!(title.text, "Compiler");
        assert_eq!(title.style.font, Font::Bold);
        assert_eq!(title.style.size, Sizing::Md);
        assert_eq!(split[1].paragraphs[0].spans[0].style.font, Font::Italic);

        let Row::Cells(body) = &invoke.rows[1] else {
            panic!("expected cells")
        };
        let paras = &body[0].paragraphs;
        assert_eq!(paras.len(), 2);
        assert!(paras.iter().all(|p| p.bulleted));
        assert!(paras[0].spans.iter().any(|s| s.style.font == Font::Nerd));
        assert_eq!(paras[0].spans[0].style.size, Sizing::Sm);
    }

    #[test]
    fn missing_field_is_an_error() {
        let mut parser = Parser::new(
            "test.pyr".into(),
            "elem h { title }\nlayout h {\n    <> title\n}\n@h {\n}\n".into(),
        )
        .expect("lex");
        let ast = parser.parse::<Ast>().expect("parse");
        let errors = lower(&ast).expect_err("should fail");
        assert!(errors[0].message.contains("title"));
    }
}
