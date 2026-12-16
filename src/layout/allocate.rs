use std::fmt::Display;

use crate::diagnostic::Diagnostic;
use crate::hir::hir_types::Align;
use crate::hir::hir_types::Invoke;
use crate::hir::hir_types::Row;
use crate::hir::hir_types::Cell;
use crate::hir::hir_types::Paragraph;
use crate::layout::inscribe::GlyphRun;

#[derive(Debug, Clone)]
pub enum Alignment {
    Left,
    Center,
    Right,
}

#[derive(Debug)]
pub struct AllocatedField {
    pub glyph_run: Vec<GlyphRun>,
    pub content: Vec<Paragraph>,
    pub alignment: Alignment,
}

impl Display for AllocatedField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#?}", self.content)
    }
}

#[derive(Debug)]
pub enum ContentRow {
    Single(AllocatedField),
    Split {
        left: AllocatedField,
        right: AllocatedField,
    },
    Seperator,
    // Vertical whitespace between invokes, in points.
    Gap(f32),
}

impl Display for ContentRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContentRow::Single(field) => write!(f, "{}", field),
            ContentRow::Split { left, right } => {
                write!(f, "{} / {}", left, right)
            }
            ContentRow::Seperator => write!(f, "---Seperator---"),
            ContentRow::Gap(height) => write!(f, "---Gap {height}---"),
        }
    }
}

/// Where a content row came from: which invoke, and which of its rows. The
/// renderer uses this to rebuild the document's logical structure (sections,
/// entries) for PDF tagging and the outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowOrigin {
    pub invoke: usize,
    pub row: usize,
}

/// Returns the content rows plus, in parallel, each row's origin. Gaps have no
/// origin.
pub fn allocate(
    invokes: &Vec<Invoke>,
) -> Result<(Vec<ContentRow>, Vec<Option<RowOrigin>>), Diagnostic> {
    let mut content_rows = Vec::new();
    let mut origins = Vec::new();
    for (index, invoke) in invokes.iter().enumerate() {
        if index > 0 {
            content_rows.push(ContentRow::Gap(invoke.before));
            origins.push(None);
        }
        for (row_index, row) in invoke.rows.iter().enumerate() {
            origins.push(Some(RowOrigin {
                invoke: index,
                row: row_index,
            }));
            match row {
                Row::Cells(cells) => match cells.as_slice() {
                    [cell] => content_rows.push(ContentRow::Single(field(cell))),
                    [left, right] => content_rows.push(ContentRow::Split {
                        left: field(left),
                        right: field(right),
                    }),
                    _ => unreachable!("lowering only produces rows of 1 or 2 cells"),
                },
                Row::Rule => content_rows.push(ContentRow::Seperator),
            }
        }
        if invoke.after > 0.0 {
            content_rows.push(ContentRow::Gap(invoke.after));
            origins.push(None);
        }
    }

    Ok((content_rows, origins))
}

fn field(cell: &Cell) -> AllocatedField {
    AllocatedField {
        glyph_run: Vec::new(),
        content: cell.paragraphs.clone(),
        alignment: convert_layout(&cell.alignment),
    }
}

fn convert_layout(alignment: &Align) -> Alignment {
    match alignment {
        Align::Left => Alignment::Left,
        Align::Right => Alignment::Right,
        Align::Centre => Alignment::Center,
    }
}
