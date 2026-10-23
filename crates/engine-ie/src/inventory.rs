//! What a script uses: every AST node kind, every method name called through a member (`x.name(...)`), every
//! constructor called with `new`, every static call on a global (`Name.method(...)`) and every import, each with
//! its count. Receivers are not typed here, so a method name stands for every type it is called on.

use std::collections::BTreeMap;

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{CallExpression, Expression, ImportDeclaration, ImportDeclarationSpecifier, NewExpression};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;

/// A script's constructs, by name, with how often each occurs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    /// AST node kinds.
    pub nodes: BTreeMap<String, usize>,
    /// Methods called on a member expression's object.
    pub methods: BTreeMap<String, usize>,
    /// Constructors called with `new`.
    pub constructors: BTreeMap<String, usize>,
    /// `Global.method` calls whose object is a plain identifier starting with a capital (`Math`, `Buffer`).
    pub statics: BTreeMap<String, usize>,
    /// Import specifier to the names imported from it.
    pub imports: BTreeMap<String, Vec<String>>,
}

impl Inventory {
    /// Adds another script's counts to these.
    pub fn merge(&mut self, other: &Self) {
        for (into, from) in [
            (&mut self.nodes, &other.nodes),
            (&mut self.methods, &other.methods),
            (&mut self.constructors, &other.constructors),
            (&mut self.statics, &other.statics),
        ] {
            for (name, count) in from {
                *into.entry(name.clone()).or_default() += count;
            }
        }
        for (specifier, names) in &other.imports {
            let list = self.imports.entry(specifier.clone()).or_default();
            for name in names {
                if !list.contains(name) {
                    list.push(name.clone());
                }
            }
        }
    }
}

struct Collector {
    inventory: Inventory,
}

fn bump(map: &mut BTreeMap<String, usize>, name: &str) {
    *map.entry(name.to_owned()).or_default() += 1;
}

impl<'a> Visit<'a> for Collector {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "every node kind but the operator-bearing ones is listed by its type, a later oxc kind included"
    )]
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let name = match kind {
            // An operator is part of what the subset admits; a name is not.
            AstKind::BinaryExpression(e) => format!("BinaryExpression({})", e.operator.as_str()),
            AstKind::LogicalExpression(e) => format!("LogicalExpression({})", e.operator.as_str()),
            AstKind::UnaryExpression(e) => format!("UnaryExpression({})", e.operator.as_str()),
            AstKind::AssignmentExpression(e) => format!("AssignmentExpression({})", e.operator.as_str()),
            AstKind::UpdateExpression(e) => format!("UpdateExpression({})", e.operator.as_str()),
            other => format!("{:?}", other.ty()),
        };
        bump(&mut self.inventory.nodes, &name);
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "any receiver other than a capitalised global is a method call, whatever expression kind it is"
    )]
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::StaticMemberExpression(member) = &call.callee {
            let name = member.property.name.as_str();
            match &member.object {
                Expression::Identifier(object) if object.name.starts_with(|c: char| c.is_ascii_uppercase()) => {
                    bump(&mut self.inventory.statics, &format!("{}.{name}", object.name));
                }
                _ => bump(&mut self.inventory.methods, name),
            }
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_new_expression(&mut self, new: &NewExpression<'a>) {
        if let Expression::Identifier(callee) = &new.callee {
            bump(&mut self.inventory.constructors, callee.name.as_str());
        }
        walk::walk_new_expression(self, new);
    }

    fn visit_import_declaration(&mut self, import: &ImportDeclaration<'a>) {
        let names = import
            .specifiers
            .iter()
            .flatten()
            .map(|s| match s {
                ImportDeclarationSpecifier::ImportSpecifier(s) => s.imported.name().to_string(),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => "default".to_owned(),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => "*".to_owned(),
            })
            .collect();
        self.inventory.imports.insert(import.source.value.to_string(), names);
        walk::walk_import_declaration(self, import);
    }
}

/// Parses `source` as TypeScript and lists its constructs; a parse error is returned with its message.
///
/// # Errors
/// The parser's diagnostics, joined, when the source does not parse.
pub fn inventory(path: &str, source: &str) -> Result<Inventory, String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::ts()).parse();
    if !parsed.diagnostics.is_empty() {
        let messages: Vec<String> = parsed.diagnostics.iter().map(|e| e.to_string()).collect();
        return Err(format!("{path}: {}", messages.join("; ")));
    }
    let mut collector = Collector {
        inventory: Inventory::default(),
    };
    collector.visit_program(&parsed.program);
    Ok(collector.inventory)
}
