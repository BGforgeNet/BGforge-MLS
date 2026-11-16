//! TBAF block construction and byte-preserving BAF emission.
#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "statements outside the TBAF subset are refused"
)]

use crate::condition::{Atom, ClauseError, Condition};
use crate::eval::{EvalResult, Evaluator, Module, Site, call_expression, expression_kind};
use crate::{
    Artifact, DiagnosticLocation, LineIndex, LineOrigin, ParsedModule, PrepareResult, Request, Service,
    TransformResult, TranslationPolicy, Value,
};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    CallExpression, Declaration, ExportDefaultDeclarationKind, Expression, ImportDeclarationSpecifier,
    ModuleExportName, Statement,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
struct Action {
    name: String,
    args: Vec<String>,
    site: Site,
}
#[derive(Debug)]
struct Block {
    conditions: Vec<Vec<Atom>>,
    actions: Vec<Action>,
}
#[derive(Debug, Default)]
struct Builder {
    blocks: Vec<Block>,
}

impl Service {
    pub fn transform_tbaf(&mut self, request: Request) -> TransformResult {
        self.transform_tbaf_with_control(request, &crate::Control::default())
    }
    pub fn transform_tbaf_with_control(&mut self, request: Request, control: &crate::Control) -> TransformResult {
        if !bundling_needed(&request.entry.text) {
            return match crate::parse(&request.entry) {
                Ok(module) => match compile(&request, &[module], control) {
                    Ok(result) => result,
                    Err(diagnostic) => TransformResult::Refused {
                        diagnostics: vec![diagnostic],
                    },
                },
                Err(diagnostics) => TransformResult::Refused { diagnostics },
            };
        }
        match self.prepare(request.clone()) {
            PrepareResult::Pending { imports, .. } => TransformResult::Pending { imports },
            PrepareResult::Refused { diagnostics } => TransformResult::Refused { diagnostics },
            PrepareResult::Ready { modules, .. } => match compile(&request, &modules, control) {
                Ok(result) => result,
                Err(diagnostic) => TransformResult::Refused {
                    diagnostics: vec![diagnostic],
                },
            },
        }
    }
}

pub(crate) struct Linked<'a> {
    pub evaluator: Evaluator<'a>,
    pub scopes: Vec<usize>,
    pub exports: Vec<usize>,
    pub order: Vec<usize>,
}

pub(crate) fn link<'a>(
    allocator: &'a Allocator,
    request: &Request,
    sources: &'a [ParsedModule],
    control: &'a crate::Control,
) -> EvalResult<Linked<'a>> {
    let modules: Vec<_> = sources
        .iter()
        .map(|module| {
            let source = &module.source;
            let program = allocator.alloc(
                Parser::new(
                    allocator,
                    &source.text,
                    SourceType::ts().with_typescript_definition(module.declarations),
                )
                .parse()
                .program,
            );
            Module {
                source,
                program: &*program,
                index: LineIndex::new(&source.text),
            }
        })
        .collect();
    let mut evaluator = Evaluator::with_control(modules, control);
    evaluator.bundled = bundling_needed(&request.entry.text);
    let scopes: Vec<_> = (0..sources.len()).map(|module| evaluator.scope(None, module)).collect();
    let exports: Vec<_> = (0..sources.len()).map(|module| evaluator.scope(None, module)).collect();
    for (module, &scope) in scopes.iter().enumerate() {
        if module == 0 || !sources[module].source.id.split('/').any(|part| part == "node_modules") {
            evaluator.check_declarations(module)?;
        }
        let program = evaluator.modules[module].program;
        evaluator.declare(scope, &program.body)?;
        for statement in &program.body {
            match statement {
                Statement::ExportDeclaration(export) => {
                    for name in declared_names(&export.declaration) {
                        evaluator.alias(exports[module], &name, scope, &name);
                    }
                }
                Statement::ExportNamedDeclaration(export)
                    if export.export_kind == oxc_ast::ast::ImportOrExportKind::Value =>
                {
                    for specifier in export
                        .specifiers
                        .iter()
                        .filter(|s| s.export_kind == oxc_ast::ast::ImportOrExportKind::Value)
                    {
                        evaluator.alias(
                            exports[module],
                            export_name(&specifier.exported),
                            scope,
                            export_name(&specifier.local),
                        );
                    }
                }
                Statement::ExportDefaultDeclaration(export) => match &export.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                        let value = evaluator.function_value(
                            scope,
                            function,
                            function.id.as_ref().map_or("default", |id| id.name.as_str()),
                        );
                        evaluator.bind(exports[module], "default", value);
                    }
                    _ => {
                        if let Some(expression) = export.declaration.as_expression() {
                            evaluator.declare_expression(exports[module], "default", expression);
                        }
                    }
                },
                _ => {}
            }
        }
    }
    let by_id: BTreeMap<_, _> = sources
        .iter()
        .enumerate()
        .map(|(index, module)| (module.source.id.as_str(), index))
        .collect();
    let target = |module: usize, specifier: &str| -> Option<usize> {
        request
            .resolutions
            .iter()
            .find(|edge| edge.importer == sources[module].source.id && edge.specifier == specifier)
            .and_then(|edge| edge.target.as_deref())
            .and_then(|id| by_id.get(id))
            .copied()
    };
    for (module, &scope) in scopes.iter().enumerate() {
        let program = evaluator.modules[module].program;
        evaluator.check_directives(scopes[module], &program.directives)?;
        for statement in &program.body {
            match statement {
                Statement::ImportDeclaration(import) => {
                    let Some(imported) = target(module, import.source.value.as_str()) else {
                        continue;
                    };
                    for specifier in import.specifiers.iter().flatten() {
                        match specifier {
                            ImportDeclarationSpecifier::ImportSpecifier(s) => {
                                let name = export_name(&s.imported);
                                if sources[imported].declarations {
                                    let value =
                                        evaluator.lookup(exports[imported], name, evaluator.site(scope, s.span))?;
                                    if let Some(value) = value {
                                        evaluator.bind(scope, s.local.name.as_str(), value);
                                    } else {
                                        evaluator.bind_external(scope, s.local.name.as_str(), name);
                                    }
                                } else {
                                    evaluator.alias(scope, s.local.name.as_str(), exports[imported], name);
                                }
                            }
                            ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                                evaluator.alias(scope, s.local.name.as_str(), exports[imported], "default")
                            }
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
                                evaluator.namespace(scope, s.local.name.as_str(), exports[imported])
                            }
                        }
                    }
                }
                Statement::ExportFromDeclaration(export)
                    if export.export_kind == oxc_ast::ast::ImportOrExportKind::Value =>
                {
                    if let Some(imported) = target(module, export.source.value.as_str()) {
                        for specifier in export
                            .specifiers
                            .iter()
                            .filter(|s| s.export_kind == oxc_ast::ast::ImportOrExportKind::Value)
                        {
                            evaluator.alias(
                                exports[module],
                                export_name(&specifier.exported),
                                exports[imported],
                                export_name(&specifier.local),
                            );
                        }
                    }
                }
                Statement::ExportAllDeclaration(export)
                    if export.export_kind == oxc_ast::ast::ImportOrExportKind::Value =>
                {
                    if let Some(imported) = target(module, export.source.value.as_str()) {
                        evaluator.export_all(
                            exports[module],
                            exports[imported],
                            export.exported.as_ref().map(export_name),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    for _ in 0..sources.len() {
        let mut changed = false;
        for module in 0..sources.len() {
            let program = evaluator.modules[module].program;
            evaluator.tick(evaluator.site(scopes[module], program.span))?;
            for statement in &program.body {
                if let Statement::ExportAllDeclaration(export) = statement
                    && export.export_kind == oxc_ast::ast::ImportOrExportKind::Value
                    && let Some(imported) = target(module, export.source.value.as_str())
                {
                    changed |= evaluator.export_all(
                        exports[module],
                        exports[imported],
                        export.exported.as_ref().map(export_name),
                    );
                }
            }
        }
        if !changed {
            break;
        }
    }
    // Execute dependencies before their importer. A visited set bounds cyclic and repeated edges.
    let mut order = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stack = vec![(0, false)];
    while let Some((module, exit)) = stack.pop() {
        if exit {
            order.push(module);
            continue;
        }
        if !visited.insert(module) {
            continue;
        }
        stack.push((module, true));
        for import in sources[module].imports.iter().rev() {
            if let Some(imported) = target(module, &import.specifier) {
                stack.push((imported, false));
            }
        }
    }
    Ok(Linked {
        evaluator,
        scopes,
        exports,
        order,
    })
}

fn compile(request: &Request, sources: &[ParsedModule], control: &crate::Control) -> EvalResult<TransformResult> {
    let allocator = Allocator::default();
    let Linked {
        mut evaluator,
        scopes,
        exports,
        order,
    } = link(&allocator, request, sources, control)?;
    let mut builder = Builder::default();
    for module in order {
        if sources[module].declarations {
            continue;
        }
        let program = evaluator.modules[module].program;
        for statement in &program.body {
            builder.statement(&mut evaluator, statement, scopes[module], None)?;
        }
    }
    if evaluator.bundled && evaluator.has_bindings(exports[0]) {
        let mut diagnostic = evaluator.error(
            Site {
                module: 0,
                span: evaluator.modules[0].program.span,
            },
            "ExportDeclaration is not supported",
        );
        diagnostic.unmapped = true;
        return Err(diagnostic);
    }
    emit(request, builder, &evaluator)
}

fn declared_names(declaration: &Declaration<'_>) -> Vec<String> {
    match declaration {
        Declaration::VariableDeclaration(v) => v
            .declarations
            .iter()
            .filter_map(|d| d.id.get_binding_identifier().map(|id| id.name.to_string()))
            .collect(),
        Declaration::FunctionDeclaration(f) => f.id.as_ref().map(|id| vec![id.name.to_string()]).unwrap_or_default(),
        Declaration::TSEnumDeclaration(e) => vec![e.id.name.to_string()],
        Declaration::ClassDeclaration(class) => class
            .id
            .as_ref()
            .map(|id| vec![id.name.to_string()])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}
pub(crate) fn export_name<'a>(name: &'a ModuleExportName<'a>) -> &'a str {
    match name {
        ModuleExportName::IdentifierName(id) => id.name.as_str(),
        ModuleExportName::IdentifierReference(id) => id.name.as_str(),
        ModuleExportName::StringLiteral(s) => s.value.as_str(),
    }
}

impl Builder {
    fn statement<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        statement: &'a Statement<'a>,
        scope: usize,
        condition: Option<Condition>,
    ) -> EvalResult<()> {
        let at = evaluator.site(scope, statement.span());
        evaluator.enter(at)?;
        let result = self.statement_inner(evaluator, statement, scope, condition);
        evaluator.leave();
        result
    }
    fn statement_inner<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        statement: &'a Statement<'a>,
        scope: usize,
        condition: Option<Condition>,
    ) -> EvalResult<()> {
        if declaration_only(statement, evaluator.bundled) {
            return Ok(());
        }
        match statement {
            Statement::IfStatement(branch) => {
                let parent = condition.unwrap_or(Condition::Constant(true));
                let own = evaluator.condition(&branch.test, scope)?;
                self.branch(
                    evaluator,
                    &branch.consequent,
                    scope,
                    Condition::all(vec![parent.clone(), own.clone()]),
                )?;
                if let Some(otherwise) = &branch.alternate {
                    let inverted = Condition::all(vec![parent, own.negate()]);
                    if matches!(otherwise, Statement::IfStatement(_)) {
                        self.statement(evaluator, otherwise, scope, Some(inverted))?;
                    } else {
                        self.branch(evaluator, otherwise, scope, inverted)?;
                    }
                }
                Ok(())
            }
            Statement::BlockStatement(block) => {
                let inner = evaluator.child(scope);
                evaluator.declare(inner, &block.body)?;
                for item in &block.body {
                    self.statement(evaluator, item, inner, condition.clone())?;
                }
                Ok(())
            }
            Statement::ForStatement(node) => evaluator.unroll_for(node, scope, |evaluator, inner| {
                self.statement(evaluator, &node.body, inner, condition.clone())
            }),
            Statement::ForOfStatement(node) => evaluator.unroll_for_of(node, scope, |evaluator, inner| {
                self.statement(evaluator, &node.body, inner, condition.clone())
            }),
            Statement::SwitchStatement(node) => {
                let parent = condition.unwrap_or(Condition::Constant(true));
                let subject = evaluator.eval(&node.discriminant, scope)?;
                let Value::Call { name, args } = subject else {
                    return Err(evaluator.error(evaluator.site(scope, node.discriminant.span()), format!("Switch expression \"{}\" is not supported. Only function call expressions (like Global()) are supported in switch statements.", evaluator.text(evaluator.site(scope, node.discriminant.span())))));
                };
                let mut pending = Vec::new();
                for (i, clause) in node.cases.iter().enumerate() {
                    let Some(test) = &clause.test else {
                        return Err(evaluator.error(evaluator.site(scope, clause.span), "Default case in switch statement is not supported. BAF cannot represent \"none of the above\" logic. Remove the default case or refactor to explicit case values."));
                    };
                    pending.push(evaluator.eval(test, scope)?);
                    if clause.consequent.is_empty() {
                        continue;
                    }
                    let break_at = clause
                        .consequent
                        .iter()
                        .position(|s| matches!(s, Statement::BreakStatement(_)));
                    if break_at.is_none() && i < node.cases.len() - 1 {
                        return Err(evaluator.error(
                            evaluator.site(scope, clause.span),
                            "a case that falls through into the next is not supported; end it with break",
                        ));
                    }
                    let body = &clause.consequent[..break_at.unwrap_or(clause.consequent.len())];
                    let atoms = pending
                        .drain(..)
                        .map(|value| {
                            let mut args = args.clone();
                            args.push(value);
                            Condition::Atom(Atom {
                                name: name.clone(),
                                args,
                                negated: false,
                                site: Some(evaluator.site(scope, node.discriminant.span())),
                            })
                        })
                        .collect();
                    let inner = evaluator.child(scope);
                    evaluator.declare(inner, body)?;
                    self.statements(
                        evaluator,
                        body,
                        inner,
                        Condition::all(vec![parent.clone(), Condition::any(atoms)]),
                    )?;
                }
                Ok(())
            }
            _ => {
                let Some(call) = statement_call(evaluator, statement, scope)? else {
                    return Ok(());
                };
                if let Some(helper) = helper(evaluator, call, scope)? {
                    let (body, function) = evaluator.bind_arguments(&helper, call, scope)?;
                    let block = function
                        .node
                        .body
                        .as_ref()
                        .ok_or_else(|| evaluator.error(evaluator.site(scope, call.span), "helper has no body"))?;
                    let statements = &block.statements;
                    evaluator.declare(body, statements)?;
                    evaluator.check_directives(body, &block.directives)?;
                    for item in statements {
                        self.statement(evaluator, item, body, condition.clone())?;
                    }
                    return Ok(());
                }
                let Some(condition) = condition else {
                    return Err(evaluator.error(evaluator.site(scope, call.span), "an action outside any if or switch is not supported: its block would match on every pass and no block after it would ever run; put it in an if with the condition it runs under"));
                };
                let action = action(evaluator, call, scope)?;
                let clauses = conditions(evaluator, &condition, evaluator.site(scope, call.span))?;
                self.blocks.push(Block {
                    conditions: clauses,
                    actions: vec![action],
                });
                Ok(())
            }
        }
    }
    fn branch<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        body: &'a Statement<'a>,
        scope: usize,
        condition: Condition,
    ) -> EvalResult<()> {
        let (statements, inner) = if let Statement::BlockStatement(block) = body {
            let inner = evaluator.child(scope);
            evaluator.declare(inner, &block.body)?;
            (block.body.as_slice(), inner)
        } else {
            (std::slice::from_ref(body), scope)
        };
        self.statements(evaluator, statements, inner, condition)
    }
    fn statements<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        statements: &'a [Statement<'a>],
        scope: usize,
        condition: Condition,
    ) -> EvalResult<()> {
        if matches!(condition, Condition::Constant(false)) {
            return Ok(());
        }
        let mut nested = false;
        for statement in statements {
            if needs_blocks(evaluator, statement, scope, &mut BTreeSet::new())? {
                nested = true;
                break;
            }
        }
        if nested {
            for statement in statements {
                self.statement(evaluator, statement, scope, Some(condition.clone()))?;
            }
        } else {
            let mut actions = Vec::new();
            for statement in statements {
                actions.extend(self.collect(evaluator, statement, scope)?);
            }
            if !actions.is_empty() {
                let clauses = conditions(evaluator, &condition, actions[0].site)?;
                self.blocks.push(Block {
                    conditions: clauses,
                    actions,
                });
            }
        }
        Ok(())
    }
    fn collect<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        statement: &'a Statement<'a>,
        scope: usize,
    ) -> EvalResult<Vec<Action>> {
        let at = evaluator.site(scope, statement.span());
        evaluator.enter(at)?;
        let result = self.collect_inner(evaluator, statement, scope);
        evaluator.leave();
        result
    }
    fn collect_inner<'a>(
        &mut self,
        evaluator: &mut Evaluator<'a>,
        statement: &'a Statement<'a>,
        scope: usize,
    ) -> EvalResult<Vec<Action>> {
        if declaration_only(statement, evaluator.bundled) {
            return Ok(Vec::new());
        }
        let mut actions = Vec::new();
        match statement {
            Statement::BlockStatement(block) => {
                let inner = evaluator.child(scope);
                evaluator.declare(inner, &block.body)?;
                for item in &block.body {
                    actions.extend(self.collect(evaluator, item, inner)?);
                }
            }
            Statement::ForStatement(node) => evaluator.unroll_for(node, scope, |evaluator, inner| {
                actions.extend(self.collect(evaluator, &node.body, inner)?);
                Ok(())
            })?,
            Statement::ForOfStatement(node) => evaluator.unroll_for_of(node, scope, |evaluator, inner| {
                actions.extend(self.collect(evaluator, &node.body, inner)?);
                Ok(())
            })?,
            _ => {
                if let Some(call) = statement_call(evaluator, statement, scope)? {
                    if let Some(helper) = helper(evaluator, call, scope)? {
                        let (inner, function) = evaluator.bind_arguments(&helper, call, scope)?;
                        let block =
                            function.node.body.as_ref().ok_or_else(|| {
                                evaluator.error(evaluator.site(scope, call.span), "helper has no body")
                            })?;
                        let statements = &block.statements;
                        evaluator.declare(inner, statements)?;
                        evaluator.check_directives(inner, &block.directives)?;
                        for item in statements {
                            actions.extend(self.collect(evaluator, item, inner)?);
                        }
                    } else {
                        actions.push(action(evaluator, call, scope)?);
                    }
                }
            }
        }
        Ok(actions)
    }
}

fn declaration_only(statement: &Statement<'_>, bundled: bool) -> bool {
    match statement {
        Statement::ClassDeclaration(_) => return bundled,
        Statement::ExportDeclaration(export) if matches!(export.declaration, Declaration::ClassDeclaration(_)) => {
            return bundled;
        }
        Statement::ExportDefaultDeclaration(export) => {
            return bundled || matches!(export.declaration, ExportDefaultDeclarationKind::FunctionDeclaration(_));
        }
        _ => {}
    }
    if matches!(
        statement,
        Statement::ImportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_)
            | Statement::ExportAllDeclaration(_)
    ) {
        return bundled;
    }
    matches!(
        statement,
        Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::EmptyStatement(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
    )
}
fn statement_call<'a>(
    evaluator: &Evaluator<'a>,
    statement: &'a Statement<'a>,
    scope: usize,
) -> EvalResult<Option<&'a CallExpression<'a>>> {
    let at = evaluator.site(scope, statement.span());
    if let Statement::ExpressionStatement(statement) = statement {
        if let Some(call) = call_expression(&statement.expression) {
            if matches!(&call.callee, Expression::Identifier(id) if matches!(id.name.as_str(), "__name" | "__defProp"))
            {
                return Ok(None);
            }
            return Ok(Some(call));
        }
        let message = if matches!(
            statement.expression,
            Expression::AssignmentExpression(_) | Expression::UpdateExpression(_)
        ) {
            "an assignment is not supported; a compile-time value cannot change".into()
        } else {
            format!(
                "{} is not supported as a statement; a statement is an action call",
                expression_kind(&statement.expression)
            )
        };
        return Err(evaluator.error(at, message));
    }
    Err(evaluator.error(at, format!("{} is not supported", statement_kind(statement))))
}
fn helper<'a>(evaluator: &mut Evaluator<'a>, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Option<Value>> {
    if let Expression::Identifier(id) = &call.callee {
        let value = evaluator.lookup(scope, id.name.as_str(), evaluator.site(scope, id.span))?;
        if matches!(value, Some(Value::Function { .. })) {
            return Ok(value);
        }
    }
    evaluator.namespace_helper(call, scope)
}
fn needs_blocks<'a>(
    evaluator: &mut Evaluator<'a>,
    statement: &'a Statement<'a>,
    scope: usize,
    visiting: &mut BTreeSet<usize>,
) -> EvalResult<bool> {
    evaluator.enter(evaluator.site(scope, statement.span()))?;
    let result = needs_blocks_inner(evaluator, statement, scope, visiting);
    evaluator.leave();
    result
}
fn needs_blocks_inner<'a>(
    evaluator: &mut Evaluator<'a>,
    statement: &'a Statement<'a>,
    scope: usize,
    visiting: &mut BTreeSet<usize>,
) -> EvalResult<bool> {
    match statement {
        Statement::IfStatement(_) | Statement::SwitchStatement(_) => Ok(true),
        Statement::BlockStatement(block) => {
            for item in &block.body {
                if needs_blocks(evaluator, item, scope, visiting)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Statement::ForStatement(node) => needs_blocks(evaluator, &node.body, scope, visiting),
        Statement::ForOfStatement(node) => needs_blocks(evaluator, &node.body, scope, visiting),
        Statement::ExpressionStatement(statement) => {
            if let Some(call) = call_expression(&statement.expression)
                && let Some(Value::Function { function, closure, .. }) = helper(evaluator, call, scope)?
                && visiting.insert(function)
                && let Some(body) = &evaluator.functions[function].node.body
            {
                for item in &body.statements {
                    if needs_blocks(evaluator, item, closure, visiting)? {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}
fn action<'a>(evaluator: &mut Evaluator<'a>, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Action> {
    let site = evaluator.site(scope, call.span);
    let value = evaluator.call(call, scope)?;
    let Value::Call { name, args } = value else {
        return Err(evaluator.error(site, format!("'{}' is a value, not an action", evaluator.text(site))));
    };
    let args = args
        .iter()
        .map(|arg| arg.argument(", ").map_err(|message| evaluator.error(site, message)))
        .collect::<Result<_, _>>()?;
    Ok(Action { name, args, site })
}
fn conditions(evaluator: &Evaluator<'_>, condition: &Condition, at: Site) -> EvalResult<Vec<Vec<Atom>>> {
    let mut clauses = condition.clauses().map_err(|error| match error {
        ClauseError::Distribution(message) => {
            let mut diagnostic = evaluator.error(
                Site {
                    module: 0,
                    span: evaluator.modules[0].program.span,
                },
                message,
            );
            diagnostic.unmapped = true;
            diagnostic
        }
        ClauseError::Argument { message, site } => evaluator.error(site.unwrap_or(at), message),
        ClauseError::False => evaluator.error(at, "a false condition has no clauses; its caller drops what it guards"),
    })?;
    if clauses.is_empty() {
        clauses.push(vec![Atom {
            name: "True".into(),
            args: Vec::new(),
            negated: false,
            site: None,
        }]);
    }
    Ok(clauses)
}
pub(crate) fn statement_kind(statement: &Statement<'_>) -> &'static str {
    match statement {
        Statement::IfStatement(_) => "IfStatement",
        Statement::ForStatement(_) => "ForStatement",
        Statement::ForOfStatement(_) => "ForOfStatement",
        Statement::BlockStatement(_) => "Block",
        Statement::WhileStatement(_) => "WhileStatement",
        Statement::DoWhileStatement(_) => "DoStatement",
        Statement::TryStatement(_) => "TryStatement",
        Statement::ReturnStatement(_) => "ReturnStatement",
        Statement::BreakStatement(_) => "BreakStatement",
        Statement::ContinueStatement(_) => "ContinueStatement",
        Statement::ForInStatement(_) => "ForInStatement",
        Statement::ThrowStatement(_) => "ThrowStatement",
        Statement::ClassDeclaration(_) => "ClassDeclaration",
        Statement::ExportDeclaration(export) if matches!(export.declaration, Declaration::ClassDeclaration(_)) => {
            "ClassDeclaration"
        }
        Statement::ExportDefaultDeclaration(export) => {
            if matches!(export.declaration, ExportDefaultDeclarationKind::ClassDeclaration(_)) {
                "ClassDeclaration"
            } else {
                "ExportAssignment"
            }
        }
        Statement::ImportDeclaration(_) => "ImportDeclaration",
        Statement::ExportNamedDeclaration(_)
        | Statement::ExportFromDeclaration(_)
        | Statement::ExportAllDeclaration(_) => "ExportDeclaration",
        _ => "Statement",
    }
}

pub(crate) fn bundling_needed(text: &str) -> bool {
    // The source contract detects import heads at line starts, including heads inside comments.
    let starts = std::iter::once(0).chain(text.char_indices().filter_map(|(offset, ch)| {
        matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}').then_some(offset + ch.len_utf8())
    }));
    for start in starts {
        let line =
            text[start..].trim_start_matches(|ch| js_space(ch) && !matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
        if line
            .strip_prefix("import")
            .and_then(|rest| rest.chars().next())
            .is_some_and(js_space)
        {
            return true;
        }
        if let Some(rest) = line.strip_prefix("export") {
            let Some(rest) = after_space(rest) else { continue };
            let Some(rest) = rest.strip_prefix('*').and_then(after_space) else {
                continue;
            };
            if rest.strip_prefix("from").and_then(after_space).is_some() {
                return true;
            }
        }
    }
    false
}
fn after_space(text: &str) -> Option<&str> {
    text.chars()
        .next()
        .is_some_and(js_space)
        .then(|| text.trim_start_matches(js_space))
}
fn js_space(ch: char) -> bool {
    matches!(ch, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn emit(request: &Request, builder: Builder, evaluator: &Evaluator<'_>) -> EvalResult<TransformResult> {
    let name = request.entry.id.rsplit('/').next().unwrap_or(&request.entry.id);
    let identity = request
        .entry
        .id
        .strip_suffix(".tbaf")
        .map_or_else(|| format!("{}.baf", request.entry.id), |stem| format!("{stem}.baf"));
    let mut lines: Vec<(String, Option<Site>)> = Vec::new();
    let tag = match &request.translation {
        TranslationPolicy::Override { tag } => tag.clone(),
        TranslationPolicy::Source => translation_tag(&request.entry.text),
    };
    if let Some(tag) = tag.filter(|s| !s.is_empty()) {
        lines.push((format!("/** @tra {tag} */"), None));
    }
    lines.push((
        format!(
            "/* Do not edit. This file is generated from {name}. Make your changes there and regenerate this file. */"
        ),
        None,
    ));
    lines.push((String::new(), None));
    for block in builder.blocks {
        lines.push(("IF".into(), None));
        for clause in block.conditions {
            if clause.len() > 1 {
                lines.push((format!("  OR({})", clause.len()), None));
            }
            let indent = if clause.len() > 1 { "    " } else { "  " };
            for atom in clause {
                let args = atom
                    .args
                    .iter()
                    .map(|arg| arg.argument(", "))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|message| {
                        evaluator.error(
                            atom.site.unwrap_or(Site {
                                module: 0,
                                span: evaluator.modules[0].program.span,
                            }),
                            message,
                        )
                    })?;
                lines.push((
                    format!(
                        "{indent}{}{}({})",
                        if atom.negated { "!" } else { "" },
                        atom.name,
                        args.join(", ")
                    ),
                    atom.site,
                ));
            }
        }
        lines.push(("THEN".into(), None));
        lines.push(("  RESPONSE #100".into(), None));
        for action in block.actions {
            lines.push((
                format!("    {}({})", action.name, action.args.join(", ")),
                Some(action.site),
            ));
        }
        lines.push(("END".into(), None));
        lines.push((String::new(), None));
    }
    while lines.last().is_some_and(|(line, _)| line.trim().is_empty()) {
        lines.pop();
    }
    let text = lines
        .iter()
        .map(|(line, _)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let provenance = lines
        .into_iter()
        .flat_map(|(text, site)| std::iter::repeat_n(site, 1 + text.bytes().filter(|byte| *byte == b'\n').count()))
        .enumerate()
        .map(|(line, site)| LineOrigin {
            artifact: identity.clone(),
            line: line as u32,
            source: site.map(|site| DiagnosticLocation {
                file: evaluator.modules[site.module].source.id.clone(),
                span: evaluator.modules[site.module]
                    .index
                    .span(site.span.start, site.span.end),
            }),
        })
        .collect();
    Ok(TransformResult::Success {
        artifacts: vec![Artifact {
            identity,
            format: "baf".into(),
            bytes: text.into_bytes(),
        }],
        warnings: Vec::new(),
        provenance,
    })
}

pub(crate) fn translation_tag(text: &str) -> Option<String> {
    for (start, _) in text.match_indices("@tra") {
        let rest = &text[start + 4..];
        if !rest.chars().next().is_some_and(js_space) {
            continue;
        }
        let rest = rest.trim_start_matches(js_space);
        let name = rest
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            .count();
        if name > 0 && (rest[name..].starts_with(".tra") || rest[name..].starts_with(".msg")) {
            return Some(rest[..name + 4].into());
        }
    }
    None
}
