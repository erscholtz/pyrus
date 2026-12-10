use std::collections::HashMap;

use crate::ast::Ast;
use crate::ast::Item;
use crate::diagnostic::Diagnostic;

pub fn collect_decls(ast: &Ast) -> Result<HashMap<String, Vec<String>>, Vec<Diagnostic>> {
    let mut decls = HashMap::new();
    for item in &ast.items {
        match &item.node {
            Item::ElemDecl(decl) => {
                let name = decl.name.text.clone();
                let mut fields: Vec<String> =
                    decl.clone().fields.into_iter().map(|f| f.text).collect();
                if decl.content {
                    fields.push("content".to_string());
                }
                decls.insert(name, fields);
            }
            _ => {}
        }
    }
    Ok(decls)
}
