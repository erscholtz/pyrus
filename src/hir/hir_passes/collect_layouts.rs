use std::collections::HashMap;

use crate::ast::Ast;
use crate::ast::Item;
use crate::ast::LayoutAlignment;
use crate::ast::LayoutDecl;
use crate::diagnostic::Diagnostic;
use crate::hir::hir_types::Align;

pub fn collect_layouts(ast: &Ast) -> Result<HashMap<String, LayoutDecl>, Vec<Diagnostic>> {
    let mut layouts = HashMap::new();
    let diagnostics = Vec::new();
    for item in &ast.items {
        match &item.node {
            Item::LayoutDecl(layout) => {
                layouts.insert(layout.element.text.clone(), layout.clone());
            }
            _ => {}
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    Ok(layouts)
}

pub fn convert_layout(alignment: &LayoutAlignment) -> Align {
    match alignment {
        LayoutAlignment::Left => Align::Left,
        LayoutAlignment::Right => Align::Right,
        LayoutAlignment::Centre => Align::Center,
    }
}
