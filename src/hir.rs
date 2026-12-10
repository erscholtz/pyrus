pub mod hir_passes;
pub mod hir_types;

use crate::ast::Ast;
use crate::diagnostic::Diagnostic;
use crate::hir::hir_passes::collect_config::collect_config;
use crate::hir::hir_passes::collect_decls::collect_decls;
use crate::hir::hir_passes::collect_invokes::collect_invokes;
use crate::hir::hir_passes::collect_layouts::collect_layouts;
use crate::hir::hir_types::Hir;

pub fn lower(ast: &Ast) -> Result<Hir, Vec<Diagnostic>> {
    let mut hir = Hir::new(&ast.file);
    let mut errors = Vec::new();

    if let Err(e) = collect_config(&mut hir, ast) {
        errors.extend(e);
    }
    let decls = collect_decls(ast).unwrap_or_else(|e| {
        errors.extend(e);
        Default::default()
    });
    let layouts = collect_layouts(ast).unwrap_or_else(|e| {
        errors.extend(e);
        Default::default()
    });
    match collect_invokes(ast, &decls, &layouts) {
        Ok(invokes) => hir.invokes = invokes,
        Err(e) => errors.extend(e),
    }

    if errors.is_empty() { Ok(hir) } else { Err(errors) }
}
