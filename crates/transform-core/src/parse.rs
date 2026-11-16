use crate::{Diagnostic, Import, LineIndex, ParsedModule, Snapshot};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType};

/// Validates both parser recovery diagnostics and semantic syntax diagnostics before exposing a module.
///
/// # Errors
/// Returns authored-source locations for malformed or semantically invalid syntax.
pub fn parse(source: &Snapshot) -> Result<ParsedModule, Vec<Diagnostic>> {
    let index = LineIndex::new(&source.text);
    let allocator = Allocator::default();
    let declarations = source.id.ends_with(".d.ts");
    let source_type = SourceType::ts().with_typescript_definition(declarations);
    let parsed = Parser::new(&allocator, &source.text, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(diagnostics(source, &index, &parsed.diagnostics));
    }
    let semantic = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .build(&parsed.program);
    if !semantic.diagnostics.is_empty() {
        return Err(diagnostics(source, &index, &semantic.diagnostics));
    }
    let mut imports = Vec::new();
    for (specifier, requests) in &parsed.module_record.requested_modules {
        for request in requests {
            let import_bindings: Vec<_> = parsed
                .module_record
                .import_entries
                .iter()
                .filter(|entry| entry.statement_span == request.statement_span)
                .collect();
            let export_bindings: Vec<_> = parsed
                .module_record
                .indirect_export_entries
                .iter()
                .filter(|entry| entry.statement_span == request.statement_span)
                .collect();
            let only_types = if request.is_import {
                // TypeScript erases unused bindings as well as bindings referenced only in type positions.
                let scoping = semantic.semantic.scoping();
                !import_bindings.is_empty()
                    && import_bindings.iter().all(|entry| {
                        entry.is_type
                            || !scoping
                                .get_bindings(scoping.root_scope_id())
                                .iter()
                                .find(|(name, _)| name.as_str() == entry.local_name.name.as_str())
                                .is_some_and(|(_, symbol)| {
                                    scoping
                                        .get_resolved_references(*symbol)
                                        .any(|reference| reference.is_value())
                                })
                    })
            } else {
                !export_bindings.is_empty() && export_bindings.iter().all(|entry| entry.is_type)
            };
            if !request.is_type && !only_types {
                imports.push(Import {
                    specifier: specifier.to_string(),
                    span: index.span(request.span.start, request.span.end),
                });
            }
        }
    }
    imports.sort_by_key(|item| item.span.start.byte);
    let mut statements: Vec<_> = parsed
        .program
        .body
        .iter()
        .map(|statement| {
            let span = statement.span();
            index.span(span.start, span.end)
        })
        .collect();
    statements.extend(
        parsed
            .program
            .directives
            .iter()
            .map(|directive| index.span(directive.span.start, directive.span.end)),
    );
    statements.sort_by_key(|span| span.start.byte);
    Ok(ParsedModule {
        source: source.clone(),
        declarations,
        imports,
        statements,
    })
}

fn diagnostics(source: &Snapshot, index: &LineIndex<'_>, errors: &oxc_diagnostics::Diagnostics) -> Vec<Diagnostic> {
    errors
        .iter()
        .map(|error| {
            let (start, end) = error
                .labels
                .first()
                .map_or((0, 0), |label| (label.offset(), label.offset() + label.len()));
            Diagnostic {
                unmapped: false,
                code: "syntax".into(),
                message: error.to_string(),
                file: source.id.clone(),
                span: index.span(start, end),
            }
        })
        .collect()
}
