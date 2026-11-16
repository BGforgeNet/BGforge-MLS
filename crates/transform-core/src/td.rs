//! TD lowering from immutable module snapshots to evaluated dialog edits.
#![expect(clippy::wildcard_enum_match_arm, reason = "syntax outside the TD subset is refused")]
use crate::condition::{ClauseError, Condition};
use crate::dialog::*;
use crate::eval::{EvalResult, Evaluator, Site, expression_kind};
use crate::{
    Diagnostic, DiagnosticLocation, ParsedModule, PrepareResult, Request, Service, StringReference, TransformResult,
    Value,
};
use oxc_allocator::Allocator;
use oxc_ast::{AstKind, ast::*};
use oxc_ast_visit::Visit;
use oxc_ecmascript::StringToNumber;
use oxc_span::GetSpan;
use std::collections::{BTreeMap, BTreeSet};

impl Service {
    pub fn transform_td(&mut self, request: Request) -> TransformResult {
        self.transform_td_with_control(request, &crate::Control::default())
    }
    pub fn transform_td_with_control(&mut self, request: Request, control: &crate::Control) -> TransformResult {
        let result = if crate::tbaf::bundling_needed(&request.entry.text) {
            match self.prepare(request.clone()) {
                PrepareResult::Pending { imports, .. } => return TransformResult::Pending { imports },
                PrepareResult::Refused { diagnostics } => return TransformResult::Refused { diagnostics },
                PrepareResult::Ready { modules, .. } => compile(&request, &modules, control),
            }
        } else {
            match crate::parse(&request.entry) {
                Ok(module) => compile(&request, &[module], control),
                Err(diagnostics) => return TransformResult::Refused { diagnostics },
            }
        };
        result.unwrap_or_else(|diagnostic| TransformResult::Refused {
            diagnostics: vec![diagnostic],
        })
    }
}
fn compile(request: &Request, sources: &[ParsedModule], control: &crate::Control) -> EvalResult<TransformResult> {
    let allocator = Allocator::default();
    let crate::tbaf::Linked {
        mut evaluator,
        scopes,
        order,
        ..
    } = crate::tbaf::link(&allocator, request, sources, control)?;
    let mut context = Context::default();
    let mut lower = Lower {
        e: &mut evaluator,
        context: &mut context,
    };
    lower.inventory(&scopes, &order)?;
    let mut program = DialogProgram::default();
    for &module in &order {
        if sources[module].declarations {
            continue;
        }
        let body = &lower.e.modules[module].program.body;
        for statement in body {
            lower.top(statement, scopes[module], &mut program)?;
        }
    }
    lower.discover(&mut program)?;
    let warnings = lower.warnings(&program);
    crate::d_writer::write_d(request, &program, warnings)
}
#[derive(Debug, Clone)]
struct Registered<'a> {
    node: &'a Function<'a>,
    module: usize,
    closure: Option<usize>,
    trigger: Trigger,
}
#[derive(Debug, Default)]
struct Inventory<'a> {
    functions: Vec<&'a Function<'a>>,
    called: BTreeSet<String>,
    owners: Vec<u32>,
    references: BTreeMap<Option<u32>, BTreeSet<String>>,
}
impl<'a> Visit<'a> for Inventory<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        match kind {
            AstKind::Function(f)
                if matches!(
                    f.r#type,
                    FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
                ) =>
            {
                self.functions.push(f)
            }
            AstKind::CallExpression(call) => {
                if let Expression::Identifier(id) = &call.callee {
                    self.called.insert(id.name.to_string());
                }
            }
            _ => {}
        }
        match kind {
            AstKind::Function(node) => self.owners.push(node.span.start),
            AstKind::VariableDeclarator(node) => self.owners.push(node.span.start),
            AstKind::IdentifierReference(node) => {
                self.references
                    .entry(self.owners.last().copied())
                    .or_default()
                    .insert(node.name.to_string());
            }
            _ => {}
        }
    }
    fn leave_node(&mut self, kind: AstKind<'a>) {
        if matches!(kind, AstKind::Function(_) | AstKind::VariableDeclarator(_)) {
            self.owners.pop();
        }
    }
}
struct Lower<'e, 'a> {
    e: &'e mut Evaluator<'a>,
    context: &'e mut Context<'a>,
}
#[derive(Debug, Default)]
struct Context<'a> {
    registry: Vec<Registered<'a>>,
    called: BTreeSet<String>,
    names: BTreeMap<(usize, u32), String>,
}
impl<'a> Lower<'_, 'a> {
    fn inventory(&mut self, scopes: &[usize], order: &[usize]) -> EvalResult<()> {
        let mut references = BTreeMap::new();
        for &module in order {
            if self.e.modules[module].source.id.ends_with(".d.ts") {
                continue;
            }
            let mut inventory = Inventory::default();
            inventory.visit_program(self.e.modules[module].program);
            self.context.called.extend(inventory.called);
            for (owner, names) in inventory.references {
                references.insert((module, owner), names);
            }
            for node in inventory.functions {
                let Some(id) = &node.id else { continue };
                let top_level = self.e.modules[module]
                    .program
                    .body
                    .iter()
                    .any(|s| matches!(s,Statement::FunctionDeclaration(f) if f.span==node.span));
                let closure = (top_level
                    || self
                        .e
                        .functions
                        .iter()
                        .any(|f| f.module == module && f.node.span == node.span))
                .then_some(scopes[module]);
                let item = Registered {
                    node,
                    module,
                    closure,
                    trigger: Trigger::default(),
                };
                if let Some(index) = self
                    .context
                    .registry
                    .iter()
                    .position(|f| f.module == module && f.node.id.as_ref().is_some_and(|n| n.name == id.name))
                {
                    if node.body.is_some() {
                        self.context.registry[index] = item;
                    }
                } else {
                    self.context.registry.push(item);
                }
            }
            for statement in &self.e.modules[module].program.body {
                if let Statement::IfStatement(branch) = statement {
                    let statements = statements(&branch.consequent);
                    if statements
                        .iter()
                        .any(|s| matches!(s, Statement::FunctionDeclaration(_)))
                    {
                        let trigger = self.required(
                            &branch.test,
                            scopes[module],
                            "the state's entry trigger",
                            "the state is never entered",
                        )?;
                        let inner = self.block(scopes[module], statements)?;
                        for statement in statements {
                            if let Statement::FunctionDeclaration(node) = statement
                                && node.body.is_some()
                                && let Some(item) = self
                                    .context
                                    .registry
                                    .iter_mut()
                                    .find(|r| r.module == module && r.node.span == node.span)
                            {
                                item.closure = Some(inner);
                                item.trigger = trigger.clone();
                            }
                        }
                    }
                }
            }
        }
        if self.e.bundled {
            let mut pending: Vec<_> = order.iter().map(|&module| (module, None)).collect();
            let mut live = BTreeSet::new();
            let mut visited = BTreeSet::new();
            while let Some((module, owner)) = pending.pop() {
                if !visited.insert((module, owner)) {
                    continue;
                }
                if let Some(names) = references.get(&(module, owner)) {
                    for name in names {
                        for index in self.e.function_references(scopes[module], name) {
                            let function = self.e.functions[index];
                            let key = (function.module, function.node.span.start);
                            if live.insert(key) {
                                pending.push((key.0, Some(key.1)));
                            }
                        }
                    }
                }
            }
            let mut reserved: BTreeSet<_> = self
                .context
                .registry
                .iter()
                .filter(|r| live.contains(&(r.module, r.node.span.start)))
                .filter_map(|r| r.node.id.as_ref().map(|id| id.name.to_string()))
                .collect();
            let mut assigned = BTreeSet::new();
            for registered in &self.context.registry {
                let key = (registered.module, registered.node.span.start);
                if !live.contains(&key) {
                    continue;
                }
                let Some(id) = &registered.node.id else {
                    continue;
                };
                let mut name = id.name.to_string();
                if !assigned.insert(name.clone()) {
                    let mut suffix = 2_u32;
                    loop {
                        name = format!("{}{suffix}", id.name);
                        if !reserved.contains(&name) {
                            break;
                        }
                        suffix = suffix.checked_add(1).ok_or_else(|| {
                            self.e.error(
                                Site {
                                    module: registered.module,
                                    span: registered.node.span,
                                },
                                "too many colliding state names",
                            )
                        })?;
                    }
                    assigned.insert(name.clone());
                    reserved.insert(name.clone());
                }
                self.context.names.insert(key, name);
            }
        }
        Ok(())
    }
    fn function_name(&self, module: usize, node: &Function<'_>, name: &str) -> String {
        self.context
            .names
            .get(&(module, node.span.start))
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }
    fn block(&mut self, scope: usize, body: &'a [Statement<'a>]) -> EvalResult<usize> {
        let inner = self.e.child(scope);
        self.e.declare(inner, body)?;
        Ok(inner)
    }
    fn property_name(&self, scope: usize, property: &ObjectProperty<'_>) -> String {
        let text = self.e.text(self.at(scope, &property.key));
        if property.computed {
            format!("[{text}]")
        } else {
            text.to_string()
        }
    }
    fn at(&self, scope: usize, node: &impl GetSpan) -> Site {
        self.e.site(scope, node.span())
    }
    fn origin(&self, at: Site) -> DiagnosticLocation {
        let module = &self.e.modules[at.module];
        DiagnosticLocation {
            file: module.source.id.clone(),
            span: module.index.span(at.span.start, at.span.end),
        }
    }
    fn arg(&self, call: &'a CallExpression<'a>, index: usize, scope: usize) -> EvalResult<&'a Expression<'a>> {
        call.arguments
            .get(index)
            .and_then(Argument::as_expression)
            .ok_or_else(|| {
                self.e
                    .error(self.at(scope, call), format!("Expected argument at index {index}"))
            })
    }
    fn min(&self, call: &CallExpression<'_>, scope: usize, name: &str, n: usize) -> EvalResult<()> {
        if call.arguments.len() < n {
            return Err(self.e.error(
                self.at(scope, call),
                format!(
                    "{name}() requires at least {n} {}",
                    if n == 1 { "argument" } else { "arguments" }
                ),
            ));
        }
        Ok(())
    }
    fn name(&mut self, expr: &'a Expression<'a>, scope: usize, what: &str) -> EvalResult<String> {
        match self.e.eval(expr, scope)? {
            Value::String { value } => Ok(value),
            Value::Symbol { name } => Ok(name),
            v => Err(self.e.error(
                self.at(scope, expr),
                format!("{what} is a string, not {}", v.describe()),
            )),
        }
    }
    fn label(&mut self, expr: &'a Expression<'a>, scope: usize) -> EvalResult<String> {
        let v = self.e.eval(expr, scope)?;
        self.label_value(v, self.at(scope, expr))
    }
    fn label_value(&self, v: Value, at: Site) -> EvalResult<String> {
        match v {
            Value::Function { name, function, .. } => {
                let function = self.e.functions[function];
                Ok(self.function_name(function.module, function.node, &name))
            }
            Value::Symbol { name } => Ok(name),
            Value::String { value } => Ok(value),
            Value::Int { value, .. } => Ok(value.to_string()),
            v => Err(self.e.error(
                at,
                format!(
                    "a state is named by a function, a label string or a state number, not {}",
                    v.describe()
                ),
            )),
        }
    }
    fn integer(&mut self, expr: &'a Expression<'a>, scope: usize, what: &str) -> EvalResult<i32> {
        match self.e.eval(expr, scope)? {
            Value::Int { value, .. } => Ok(value),
            v => Err(self.e.error(
                self.at(scope, expr),
                format!("{what} is an integer, not {}", v.describe()),
            )),
        }
    }
    fn string(&mut self, expr: &'a Expression<'a>, scope: usize, what: &str) -> EvalResult<String> {
        match self.e.eval(expr, scope)? {
            Value::String { value } => Ok(value),
            v => Err(self.e.error(
                self.at(scope, expr),
                format!("{what} is a string, not {}", v.describe()),
            )),
        }
    }
    fn options(
        &mut self,
        expr: Option<&'a Expression<'a>>,
        scope: usize,
        allowed: &[&str],
        name: &str,
    ) -> EvalResult<Vec<(String, Value)>> {
        let Some(expr) = expr else { return Ok(Vec::new()) };
        let Value::Record { fields } = self.e.eval(expr, scope)? else {
            return Err(self
                .e
                .error(self.at(scope, expr), format!("{name}() takes its options as an object")));
        };
        for (key, _) in &fields {
            if !allowed.contains(&key.as_str()) {
                return Err(self.e.error(
                    self.at(scope, expr),
                    format!("{name}() has no option '{key}'; it takes {}", allowed.join(", ")),
                ));
            }
        }
        Ok(fields)
    }
    fn boolean(&self, options: &[(String, Value)], key: &str, at: Site) -> EvalResult<bool> {
        match field(options, key) {
            None => Ok(false),
            Some(Value::Bool { value }) => Ok(*value),
            Some(v) => Err(self
                .e
                .error(at, format!("the option '{key}' is a boolean, not {}", v.describe()))),
        }
    }
    fn trigger(&self, condition: &Condition, at: Site) -> EvalResult<Trigger> {
        let clauses = condition.clauses().map_err(|error| match error {
            ClauseError::Distribution(message) => {
                let mut d = self.e.error(at, message);
                d.unmapped = true;
                d
            }
            ClauseError::Argument { message, site } => self.e.error(site.unwrap_or(at), message),
            ClauseError::False => self.e.error(at, "a false condition has no trigger"),
        })?;
        Ok(Trigger(
            clauses
                .into_iter()
                .map(|clause| {
                    clause
                        .into_iter()
                        .map(|atom| Predicate {
                            call: EngineCall {
                                name: atom.name,
                                arguments: atom.args,
                            },
                            negated: atom.negated,
                        })
                        .collect()
                })
                .collect(),
        ))
    }
    fn required(&mut self, expr: &'a Expression<'a>, scope: usize, what: &str, if_false: &str) -> EvalResult<Trigger> {
        let condition = self.e.condition(expr, scope)?;
        if let Condition::Constant(value) = condition {
            return Err(self.e.error(
                self.at(scope, expr),
                if value {
                    format!("{what} is true at compile time, so it decides nothing; remove the condition")
                } else {
                    format!("{what} is false at compile time, so {if_false}; remove it, or test a trigger call")
                },
            ));
        }
        self.trigger(&condition, self.at(scope, expr))
    }
    fn text(&mut self, expr: &'a Expression<'a>, scope: usize) -> EvalResult<Text> {
        let v = self.e.eval(expr, scope)?;
        self.text_value(v, self.at(scope, expr))
    }
    fn text_value(&self, v: Value, at: Site) -> EvalResult<Text> {
        match v {
            Value::String { value } => Ok(Text::Literal {
                text: value,
                sound: None,
            }),
            Value::Strref { r#ref } => Ok(match r#ref {
                StringReference::Tra { id, sound } => Text::Translation { id, sound },
                StringReference::Tlk { id, sound } => Text::StringTable { id, sound },
                StringReference::TlkForced { id, text } => Text::Assigned { id, text, sound: None },
            }),
            Value::Record { fields } => {
                for (key, _) in &fields {
                    if !["male", "female", "maleSound", "femaleSound"].contains(&key.as_str()) {
                        return Err(self.e.error(
                            at,
                            format!(
                                "gendered text has no field '{key}'; it takes male, female, maleSound, femaleSound"
                            ),
                        ));
                    }
                }
                let (Some(male), Some(female)) = (field(&fields, "male"), field(&fields, "female")) else {
                    return Err(self.e.error(at, "gendered text needs both a male and a female text"));
                };
                let male = self.sound(self.plain_text(male.clone(), at)?, field(&fields, "maleSound"), at)?;
                let female = self.sound(self.plain_text(female.clone(), at)?, field(&fields, "femaleSound"), at)?;
                Ok(Text::Gendered {
                    male: Box::new(male),
                    female: Box::new(female),
                })
            }
            v => Err(self.text_error(&v, at)),
        }
    }
    fn plain_text(&self, v: Value, at: Site) -> EvalResult<Text> {
        if matches!(v, Value::String { .. } | Value::Strref { .. }) {
            self.text_value(v, at)
        } else {
            Err(self.text_error(&v, at))
        }
    }
    fn text_error(&self, v: &Value, at: Site) -> Diagnostic {
        self.e.error(
            at,
            format!(
                "dialog text is tra(), tlk(), tlkForced() or a string, not {}",
                v.describe()
            ),
        )
    }
    fn sound(&self, mut text: Text, sound: Option<&Value>, at: Site) -> EvalResult<Text> {
        if let Some(sound) = sound {
            let Value::String { value } = sound else {
                return Err(self.e.error(
                    at,
                    format!("a sound is a resource name string, not {}", sound.describe()),
                ));
            };
            match &mut text {
                Text::Translation { sound, .. }
                | Text::StringTable { sound, .. }
                | Text::Literal { sound, .. }
                | Text::Assigned { sound, .. } => *sound = Some(value.clone()),
                Text::Gendered { .. } => {}
            }
        }
        Ok(text)
    }
    fn actions(&mut self, args: &[&'a Expression<'a>], scope: usize) -> EvalResult<Vec<EngineCall>> {
        args.iter()
            .map(|expr| {
                let at = self.at(scope, *expr);
                let value = self.e.eval(expr, scope)?;
                let Value::Call { name, args } = value else {
                    return Err(self
                        .e
                        .error(at, format!("'{}' is a value, not an action", self.e.text(at))));
                };
                for arg in &args {
                    arg.argument(",").map_err(|m| self.e.error(at, m))?;
                }
                Ok(EngineCall { name, arguments: args })
            })
            .collect()
    }
    fn call_args(&self, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Vec<&'a Expression<'a>>> {
        (0..call.arguments.len()).map(|i| self.arg(call, i, scope)).collect()
    }
    fn helper(&mut self, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Option<Value>> {
        if let Expression::Identifier(id) = &call.callee {
            let value = self.e.lookup(scope, id.name.as_str(), self.at(scope, id.as_ref()))?;
            if matches!(value, Some(Value::Function { .. })) {
                return Ok(value);
            }
        }
        Ok(None)
    }
    fn top(&mut self, statement: &'a Statement<'a>, scope: usize, program: &mut DialogProgram) -> EvalResult<()> {
        let at = self.at(scope, statement);
        self.e.enter(at)?;
        let result = self.top_inner(statement, scope, program);
        self.e.leave();
        result
    }
    fn top_inner(&mut self, statement: &'a Statement<'a>, scope: usize, program: &mut DialogProgram) -> EvalResult<()> {
        match statement {
            Statement::ExportDefaultDeclaration(export) => {
                if let Some(expr) = export.declaration.as_expression() {
                    self.top_expr(expr, scope, program)
                } else {
                    Ok(())
                }
            }
            Statement::VariableDeclaration(v) => {
                // A default export list names the initializer that supplies the construct.
                let module = self.at(scope, statement).module;
                for statement in &self.e.modules[module].program.body {
                    if let Statement::ExportNamedDeclaration(export) = statement {
                        for specifier in &export.specifiers {
                            if crate::tbaf::export_name(&specifier.exported) == "default" && v.declarations.len() == 1 {
                                let item = &v.declarations[0];
                                if item
                                    .id
                                    .get_binding_identifier()
                                    .is_some_and(|id| id.name.as_str() == crate::tbaf::export_name(&specifier.local))
                                    && let Some(expr) = &item.init
                                {
                                    self.top_expr(expr, scope, program)?;
                                }
                            }
                        }
                    }
                }
                Ok(())
            }
            Statement::ExpressionStatement(s) => self.top_expr(&s.expression, scope, program),
            Statement::BlockStatement(block) => {
                let inner = self.block(scope, &block.body)?;
                for s in &block.body {
                    self.top(s, inner, program)?;
                }
                Ok(())
            }
            Statement::ForStatement(node) => self.e.unroll_for(node, scope, |e, inner| {
                let mut nested = Lower {
                    e,
                    context: self.context,
                };
                nested.top(&node.body, inner, program)
            }),
            Statement::ForOfStatement(node) => self.e.unroll_for_of(node, scope, |e, inner| {
                let mut nested = Lower {
                    e,
                    context: self.context,
                };
                nested.top(&node.body, inner, program)
            }),
            Statement::IfStatement(branch) => {
                if branch.alternate.is_some() {
                    return Err(self.e.error(
                        self.at(scope, statement),
                        "a module-level if wraps state functions, and takes no else",
                    ));
                }
                for s in statements(&branch.consequent) {
                    if !declaration(s) {
                        return Err(self.e.error(self.at(scope,s),format!("a module-level if wraps state functions, giving them its trigger; {} is not supported in it",crate::tbaf::statement_kind(s))));
                    }
                }
                Ok(())
            }
            _ if declaration(statement)
                || matches!(
                    statement,
                    Statement::ExportNamedDeclaration(_)
                        | Statement::ExportFromDeclaration(_)
                        | Statement::ExportAllDeclaration(_)
                ) =>
            {
                Ok(())
            }
            _ => Err(self.e.error(
                self.at(scope, statement),
                format!(
                    "{} is not supported at the top level of a TD file",
                    crate::tbaf::statement_kind(statement)
                ),
            )),
        }
    }
    fn top_expr(&mut self, expr: &'a Expression<'a>, scope: usize, program: &mut DialogProgram) -> EvalResult<()> {
        let Some(call) = call_expression(expr) else {
            return Err(self.e.error(
                self.at(scope, expr),
                format!("{} is not a TD construct", expression_kind(expr)),
            ));
        };
        let name = self.e.text(self.at(scope, &call.callee)).to_string();
        let name = name.as_str();
        if matches!(name, "__name" | "__defProp") {
            return Ok(());
        }
        let edit = match name {
            "begin" | "append" | "appendEarly" => {
                self.min(call, scope, name, 2)?;
                let dialog = self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?;
                let mut args = self.call_args(call, scope)?;
                args.remove(0);
                let has_options=args.last().is_some_and(|expr|matches!(*expr,Expression::ObjectExpression(o) if !o.properties.iter().any(|p|matches!(p,ObjectPropertyKind::ObjectProperty(p) if p.method))));
                let options = if has_options {
                    self.options(
                        args.pop(),
                        scope,
                        if name == "begin" {
                            &["nonPausing"]
                        } else {
                            &["ifFileExists"]
                        },
                        name,
                    )?
                } else {
                    Vec::new()
                };
                let mut states = Vec::new();
                for arg in args {
                    self.collect_states(arg, scope, name, &mut states)?;
                }
                if name == "begin" {
                    if states.is_empty() {
                        return Ok(());
                    }
                    Edit::Create {
                        dialog,
                        non_pausing: self.boolean(&options, "nonPausing", self.at(scope, call))?,
                        states,
                    }
                } else {
                    Edit::Append {
                        dialog,
                        timing: if name == "appendEarly" {
                            AppendTiming::Early
                        } else {
                            AppendTiming::Normal
                        },
                        if_exists: self.boolean(&options, "ifFileExists", self.at(scope, call))?,
                        states,
                    }
                }
            }
            "extendTop" | "extendBottom" => {
                self.min(call, scope, name, 3)?;
                let dialog = self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?;
                let state = self.label(self.arg(call, 1, scope)?, scope)?;
                let (body, position) = match call.arguments.len() {
                    3 => (self.arg(call, 2, scope)?, None),
                    4 => {
                        let expr = self.arg(call, 2, scope)?;
                        let options = self.options(Some(expr), scope, &["position"], name)?;
                        let position = match field(&options, "position") {
                            None => None,
                            Some(Value::Int { value, .. }) => Some(*value),
                            Some(v) => {
                                return Err(self.e.error(
                                    self.at(scope, expr),
                                    format!("a position is an integer, not {}", v.describe()),
                                ));
                            }
                        };
                        (self.arg(call, 3, scope)?, position)
                    }
                    _ => {
                        return Err(self
                            .e
                            .error(self.at(scope, call), format!("{name}() takes 3 or 4 arguments")));
                    }
                };
                if !matches!(body, Expression::ArrowFunctionExpression(_)) {
                    return Err(self.e.error(
                        self.at(scope, call),
                        format!("{name}() transitions argument must be an arrow function"),
                    ));
                }
                let mut state_builder = State::default();
                if let Some(body) = function_body(body) {
                    let inner = self.block(scope, body)?;
                    let mut pending = None;
                    self.state_body(body, inner, &mut state_builder, &mut pending, Mode::Extend, false)?;
                }
                Edit::Extend {
                    dialog,
                    state,
                    placement: if name == "extendTop" {
                        Placement::First
                    } else {
                        Placement::Last
                    },
                    position,
                    transitions: state_builder.transitions,
                }
            }
            "replaceState" => {
                if call.arguments.len() < 3 {
                    return Err(self.e.error(
                        self.at(scope, call),
                        "replaceState() requires 3 arguments (dialog, stateNum, body)",
                    ));
                }
                let dialog = self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?;
                let num = self.integer(self.arg(call, 1, scope)?, scope, "replaceState()'s state number")?;
                let body = self.body_argument(call, 2, scope, "replaceState")?;
                let mut state = State {
                    label: num.to_string(),
                    origin: Some(self.origin(self.at(scope, call))),
                    ..State::default()
                };
                let inner = self.block(scope, body)?;
                // Each source statement has its own pending reply in inline state bodies.
                for s in body {
                    self.state_statement(s, inner, &mut state, &mut None, Mode::State, false)?;
                }
                Edit::Patch(Patch::ReplaceStates {
                    dialog,
                    states: vec![(num.into(), state)],
                })
            }
            "chain" => match self.chain(call, scope)? {
                Some(edit) => edit,
                None => return Ok(()),
            },
            "interject" | "interjectCopyTrans" | "interjectCopyTrans2" => self.interject(call, scope, name)?,
            "alterTrans"
            | "addStateTrigger"
            | "addTransTrigger"
            | "addTransAction"
            | "replaceTransTrigger"
            | "replaceTransAction"
            | "replaceTriggerText"
            | "replaceActionText"
            | "setWeight"
            | "replaceSay"
            | "replaceStateTrigger"
            | "replace" => Edit::Patch(self.patch(call, scope, name)?),
            _ => {
                return Err(self
                    .e
                    .error(self.at(scope, call), format!("'{name}()' is not a TD construct")));
            }
        };
        program.edits.push(edit);
        Ok(())
    }
    fn body_argument(
        &self,
        call: &'a CallExpression<'a>,
        index: usize,
        scope: usize,
        name: &str,
    ) -> EvalResult<&'a [Statement<'a>]> {
        let expr = self.arg(call, index, scope)?;
        if !matches!(
            expr,
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
        ) {
            return Err(self
                .e
                .error(self.at(scope, call), format!("{name}() body must be a function")));
        }
        function_body(expr).ok_or_else(|| {
            self.e
                .error(self.at(scope, call), format!("{name}() body must be a block"))
        })
    }
    fn collect_states(
        &mut self,
        expr: &'a Expression<'a>,
        scope: usize,
        name: &str,
        out: &mut Vec<State>,
    ) -> EvalResult<()> {
        if let Expression::ArrayExpression(array) = expr {
            for element in &array.elements {
                if let Some(expr) = element.as_expression() {
                    if call_expression(expr)
                        .is_some_and(|call| matches!(&call.callee,Expression::Identifier(id) if id.name=="state"))
                    {
                        self.collect_states(expr, scope, name, out)?;
                    } else {
                        let value = self.e.eval(expr, scope)?;
                        self.collect_values(value, self.at(scope, expr), name, out)?;
                    }
                } else if let ArrayExpressionElement::SpreadElement(spread) = element {
                    return Err(self.e.error(
                        self.at(scope, spread.as_ref()),
                        "SpreadElement has no compile-time value",
                    ));
                } else {
                    return Err(self
                        .e
                        .error(self.at(scope, expr), "OmittedExpression is not a state reference"));
                }
            }
            return Ok(());
        }
        if let Some(call) = call_expression(expr)
            && matches!(&call.callee, Expression::Identifier(id) if id.name=="state")
        {
            if call.arguments.len() < 2 {
                return Err(self
                    .e
                    .error(self.at(scope, call), "state() requires 2 arguments (label, body)"));
            }
            let label = self.label(self.arg(call, 0, scope)?, scope)?;
            let body = self.body_argument(call, 1, scope, "state")?;
            let mut state = State {
                label,
                ..State::default()
            };
            let inner = self.block(scope, body)?;
            for s in body {
                self.state_statement(s, inner, &mut state, &mut None, Mode::State, false)?;
            }
            out.push(state);
            return Ok(());
        }
        if let Expression::ObjectExpression(object) = expr {
            for property in &object.properties {
                let ObjectPropertyKind::ObjectProperty(property) = property else {
                    return Err(self.e.error(
                        self.at(scope, property),
                        "an object of states holds methods, one per state",
                    ));
                };
                if !property.method {
                    return Err(self.e.error(
                        self.at(scope, property.as_ref()),
                        "an object of states holds methods, one per state",
                    ));
                }
                if let Some(body) = function_body(&property.value) {
                    let mut state = State {
                        label: self.property_name(scope, property),
                        ..State::default()
                    };
                    let inner = self.block(scope, body)?;
                    for s in body {
                        self.state_statement(s, inner, &mut state, &mut None, Mode::State, false)?;
                    }
                    out.push(state);
                }
            }
            return Ok(());
        }
        let v = self.e.eval(expr, scope)?;
        self.collect_values(v, self.at(scope, expr), name, out)
    }
    fn collect_values(&mut self, value: Value, at: Site, name: &str, out: &mut Vec<State>) -> EvalResult<()> {
        let values = if let Value::Array { items } = value {
            items
        } else {
            vec![value]
        };
        for value in values {
            let (node, closure, trigger) = match value {
                Value::Function { function, closure, .. } => {
                    let f = self.e.functions[function];
                    let trigger = self
                        .context
                        .registry
                        .iter()
                        .find(|r| r.module == f.module && r.node.span == f.node.span)
                        .map_or_else(Trigger::default, |r| r.trigger.clone());
                    (f.node, closure, trigger)
                }
                Value::Symbol { name: ref_name } => {
                    let Some(registered) = self
                        .context
                        .registry
                        .iter()
                        .find(|r| r.node.id.as_ref().is_some_and(|n| n.name.as_str() == ref_name))
                    else {
                        return Err(self
                            .e
                            .error(at, format!("Function \"{ref_name}\" not found in {name}()")));
                    };
                    let Some(closure) = registered.closure else {
                        return Err(self.e.error(at,format!("the state '{ref_name}' is declared inside another function or block; declare it at module level")));
                    };
                    (registered.node, closure, registered.trigger.clone())
                }
                v => {
                    return Err(self
                        .e
                        .error(at, format!("{name}() takes state functions, not {}", v.describe())));
                }
            };
            if let Some(state) = self.function_state(node, closure, trigger)? {
                out.push(state);
            }
        }
        Ok(())
    }
    fn function_state(
        &mut self,
        node: &'a Function<'a>,
        closure: usize,
        trigger: Trigger,
    ) -> EvalResult<Option<State>> {
        let (Some(id), Some(body)) = (&node.id, &node.body) else {
            return Ok(None);
        };
        let mut state = State {
            label: self.function_name(self.at(closure, node).module, node, id.name.as_str()),
            trigger,
            origin: Some(self.origin(self.at(closure, node))),
            ..State::default()
        };
        let inner = self.block(closure, &body.statements)?;
        self.e.check_directives(inner, &body.directives)?;
        self.state_body(&body.statements, inner, &mut state, &mut None, Mode::State, false)?;
        Ok(Some(state))
    }
    fn state_body(
        &mut self,
        body: &'a [Statement<'a>],
        scope: usize,
        state: &mut State,
        pending: &mut Option<usize>,
        mode: Mode,
        nested: bool,
    ) -> EvalResult<()> {
        for s in body {
            self.state_statement(s, scope, state, pending, mode, nested)?;
        }
        Ok(())
    }
    fn state_statement(
        &mut self,
        s: &'a Statement<'a>,
        scope: usize,
        state: &mut State,
        pending: &mut Option<usize>,
        mode: Mode,
        nested: bool,
    ) -> EvalResult<()> {
        let at = self.at(scope, s);
        self.e.enter(at)?;
        let result = self.state_inner(s, scope, state, pending, mode, nested);
        self.e.leave();
        result
    }
    fn state_inner(
        &mut self,
        s: &'a Statement<'a>,
        scope: usize,
        state: &mut State,
        pending: &mut Option<usize>,
        mode: Mode,
        nested: bool,
    ) -> EvalResult<()> {
        if declaration(s) {
            return Ok(());
        }
        match s {
            Statement::ExpressionStatement(statement) => {
                let expr = &statement.expression;
                if let Some(call) = call_expression(expr).filter(|_| is_chain(expr)) {
                    state.transitions.push(self.transition_chain(call, scope)?);
                    *pending = None;
                    return Ok(());
                }
                let Some(call) = call_expression(expr) else {
                    return Err(self.e.error(
                        self.at(scope, s),
                        format!("{} is not supported as a statement in a state", expression_kind(expr)),
                    ));
                };
                let name = self.e.text(self.at(scope, &call.callee)).to_string();
                let name = name.as_str();
                if mode == Mode::State && name == "say" {
                    self.min(call, scope, name, 1)?;
                    for expr in self.call_args(call, scope)? {
                        state.texts.push(self.text(expr, scope)?);
                    }
                    return Ok(());
                }
                if mode == Mode::State && name == "weight" {
                    self.min(call, scope, name, 1)?;
                    state.weight = Some(self.integer(self.arg(call, 0, scope)?, scope, "a state's weight")?);
                    return Ok(());
                }
                if mode == Mode::State && name == "copyTrans" {
                    self.min(call, scope, name, 2)?;
                    let options = self.options(
                        call.arguments.get(2).and_then(Argument::as_expression),
                        scope,
                        &["safe"],
                        name,
                    )?;
                    state.transitions.push(Transition {
                        destination: Destination::Copy {
                            dialog: self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?,
                            state: self.label(self.arg(call, 1, scope)?, scope)?,
                            safe: self.boolean(&options, "safe", self.at(scope, call))?,
                            late: false,
                        },
                        ..Transition::default()
                    });
                    return Ok(());
                }
                let last = if mode == Mode::Extend {
                    state.transitions.len().checked_sub(1)
                } else {
                    *pending
                };
                if name == "reply" {
                    self.min(call, scope, name, 1)?;
                    let t = Transition {
                        reply: Some(self.text(self.arg(call, 0, scope)?, scope)?),
                        ..Transition::default()
                    };
                    state.transitions.push(t);
                    *pending = Some(state.transitions.len() - 1);
                    return Ok(());
                }
                if transition_name(name) {
                    let index = if let Some(last) = last {
                        last
                    } else {
                        if matches!(name, "journal" | "solvedJournal" | "unsolvedJournal" | "flags") {
                            self.min(call, scope, name, 1)?;
                            return Err(self
                                .e
                                .error(self.at(scope, call), format!("{name}() must come after a transition")));
                        }
                        state.transitions.push(Transition::default());
                        let index = state.transitions.len() - 1;
                        *pending = Some(index);
                        index
                    };
                    return self.transition_step(call, name, scope, &mut state.transitions[index], false);
                }
                if mode == Mode::State
                    && let Some(helper) = self.helper(call, scope)?
                {
                    *pending = None;
                    let (inner, function) = self.e.bind_arguments(&helper, call, scope)?;
                    if let Some(body) = &function.node.body {
                        self.e.declare(inner, &body.statements)?;
                        self.e.check_directives(inner, &body.directives)?;
                        self.state_body(&body.statements, inner, state, &mut None, mode, nested)?;
                    }
                    return Ok(());
                }
                Err(self.e.error(
                    self.at(scope, call),
                    format!(
                        "'{name}()' is not a TD {} statement",
                        if mode == Mode::State { "state" } else { "transition" }
                    ),
                ))
            }
            Statement::IfStatement(branch) => {
                *pending = None;
                if mode == Mode::Extend && branch.alternate.is_some() {
                    return Err(self
                        .e
                        .error(self.at(scope, s), "else is not supported in an extend block"));
                }
                let body = statements(&branch.consequent);
                if mode==Mode::State && !nested && state.texts.is_empty() && state.transitions.is_empty() && branch.alternate.is_none() && body.iter().any(|s|matches!(s,Statement::ExpressionStatement(e) if call_expression(&e.expression).is_some_and(|c|call_name(c)=="say"))) {
                    let own=self.required(&branch.test,scope,"the state's entry trigger","the state is never entered")?;state.trigger.0.extend(own.0);
                    let inner=self.block(scope,body)?;self.state_body(body,inner,state,&mut None,mode,false)
                } else {self.branches(branch,scope,state,mode,Condition::Constant(true))}
            }
            Statement::BlockStatement(block) => {
                let inner = self.block(scope, &block.body)?;
                self.state_body(&block.body, inner, state, pending, mode, nested)
            }
            Statement::ForStatement(node) => self.e.unroll_for(node, scope, |e, inner| {
                let mut lower = Lower {
                    e,
                    context: self.context,
                };
                lower.state_statement(&node.body, inner, state, pending, mode, nested)
            }),
            Statement::ForOfStatement(node) => self.e.unroll_for_of(node, scope, |e, inner| {
                let mut lower = Lower {
                    e,
                    context: self.context,
                };
                lower.state_statement(&node.body, inner, state, pending, mode, nested)
            }),
            _ => Err(self.e.error(
                self.at(scope, s),
                format!(
                    "{} is not supported in {}",
                    crate::tbaf::statement_kind(s),
                    if mode == Mode::State {
                        "a state"
                    } else {
                        "an extend block"
                    }
                ),
            )),
        }
    }
    fn branches(
        &mut self,
        branch: &'a IfStatement<'a>,
        scope: usize,
        state: &mut State,
        mode: Mode,
        inherited: Condition,
    ) -> EvalResult<()> {
        self.e.enter(self.at(scope, branch))?;
        let result = self.branches_inner(branch, scope, state, mode, inherited);
        self.e.leave();
        result
    }
    fn branches_inner(
        &mut self,
        branch: &'a IfStatement<'a>,
        scope: usize,
        state: &mut State,
        mode: Mode,
        inherited: Condition,
    ) -> EvalResult<()> {
        let own = self.e.condition(&branch.test, scope)?;
        self.guarded(
            statements(&branch.consequent),
            scope,
            state,
            mode,
            Condition::all(vec![inherited.clone(), own.clone()]),
            self.at(scope, &branch.test),
        )?;
        if let Some(otherwise) = &branch.alternate {
            let inverted = Condition::all(vec![inherited, own.negate()]);
            if let Statement::IfStatement(next) = otherwise {
                self.branches(next, scope, state, mode, inverted)?;
            } else {
                self.guarded(
                    statements(otherwise),
                    scope,
                    state,
                    mode,
                    inverted,
                    self.at(scope, otherwise),
                )?;
            }
        }
        Ok(())
    }
    fn guarded(
        &mut self,
        body: &'a [Statement<'a>],
        scope: usize,
        state: &mut State,
        mode: Mode,
        condition: Condition,
        at: Site,
    ) -> EvalResult<()> {
        if matches!(condition, Condition::Constant(false)) {
            return Ok(());
        }
        let trigger = self.trigger(&condition, at)?;
        let inner = self.block(scope, body)?;
        let mut whole = false;
        let mut effective = 0;
        for s in body.iter().filter(|s| !declaration(s)) {
            effective += 1;
            let complete = match s {
                Statement::IfStatement(_)
                | Statement::ForStatement(_)
                | Statement::ForOfStatement(_)
                | Statement::BlockStatement(_) => true,
                Statement::ExpressionStatement(s) => {
                    is_chain(&s.expression)
                        || (mode == Mode::State
                            && if let Some(call) = call_expression(&s.expression) {
                                self.helper(call, inner)?.is_some()
                            } else {
                                false
                            })
                }
                _ => false,
            };
            if effective == 1 {
                whole = complete;
            } else {
                whole &= complete;
            }
        }
        if whole && effective > 0 {
            let start = state.transitions.len();
            self.state_body(body, inner, state, &mut None, mode, true)?;
            for t in &mut state.transitions[start..] {
                let mut own = trigger.clone();
                own.0.append(&mut t.trigger.0);
                t.trigger = own;
            }
        } else {
            let mut t = Transition {
                trigger,
                ..Transition::default()
            };
            for s in body {
                self.single_transition(s, inner, &mut t, state, mode)?;
            }
            state.transitions.push(t);
        }
        Ok(())
    }
    fn single_transition(
        &mut self,
        s: &'a Statement<'a>,
        scope: usize,
        t: &mut Transition,
        state: &mut State,
        mode: Mode,
    ) -> EvalResult<()> {
        if declaration(s) {
            return Ok(());
        }
        let Statement::ExpressionStatement(s) = s else {
            return Err(self.e.error(
                self.at(scope, s),
                format!(
                    "{} is not supported in a transition block",
                    crate::tbaf::statement_kind(s)
                ),
            ));
        };
        if let Some(call) = call_expression(&s.expression).filter(|_| is_chain(&s.expression)) {
            let trigger = t.trigger.clone();
            *t = self.transition_chain(call, scope)?;
            t.trigger = trigger;
            return Ok(());
        }
        let Some(call) = call_expression(&s.expression) else {
            return Err(self.e.error(
                self.at(scope, s.as_ref()),
                format!(
                    "{} is not supported as a transition statement",
                    expression_kind(&s.expression)
                ),
            ));
        };
        let name = self.e.text(self.at(scope, &call.callee)).to_string();
        let name = name.as_str();
        if transition_name(name) || name == "reply" {
            return self.transition_step(call, name, scope, t, false);
        }
        if mode == Mode::State
            && let Some(helper) = self.helper(call, scope)?
        {
            let start = state.transitions.len();
            let (inner, function) = self.e.bind_arguments(&helper, call, scope)?;
            if let Some(body) = &function.node.body {
                self.e.declare(inner, &body.statements)?;
                self.state_body(&body.statements, inner, state, &mut None, mode, true)?;
            }
            let mut added = state.transitions.split_off(start);
            if added.len() != 1 {
                return Err(self.e.error(self.at(scope,call),format!("'{name}()' adds {} transitions to the one this block builds; call it on its own in the if body, or build that transition in the helper",added.len())));
            }
            let trigger = t.trigger.clone();
            *t = added.remove(0);
            t.trigger = trigger;
            return Ok(());
        }
        Err(self.e.error(
            self.at(scope, call),
            format!("'{name}()' is not a TD transition statement"),
        ))
    }
    fn transition_chain(&mut self, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Transition> {
        let mut steps = Vec::new();
        let mut current = call;
        loop {
            if let Expression::StaticMemberExpression(member) = &current.callee {
                steps.push((member.property.name.as_str(), current));
                if let Some(inner) = call_expression(&member.object) {
                    current = inner;
                } else {
                    break;
                }
            } else {
                steps.push((call_name(current), current));
                break;
            }
        }
        let mut t = Transition::default();
        for (name, call) in steps.into_iter().rev() {
            self.transition_step(call, name, scope, &mut t, true)?;
        }
        Ok(t)
    }
    fn transition_step(
        &mut self,
        call: &'a CallExpression<'a>,
        name: &str,
        scope: usize,
        t: &mut Transition,
        chain: bool,
    ) -> EvalResult<()> {
        match name {
            "reply" => {
                self.min(call, scope, name, 1)?;
                t.reply = Some(self.text(self.arg(call, 0, scope)?, scope)?);
            }
            "action" => {
                self.min(call, scope, name, 1)?;
                t.actions = self.actions(&self.call_args(call, scope)?, scope)?;
            }
            "goTo" => {
                self.min(call, scope, name, 1)?;
                t.destination = Destination::Local(self.label(self.arg(call, 0, scope)?, scope)?);
            }
            "exit" => t.destination = Destination::Exit,
            "extern" => {
                self.min(call, scope, name, 2)?;
                let options = if chain {
                    self.options(
                        call.arguments.get(2).and_then(Argument::as_expression),
                        scope,
                        &["ifFileExists"],
                        name,
                    )?
                } else {
                    Vec::new()
                };
                t.destination = Destination::External {
                    dialog: self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?,
                    state: self.label(self.arg(call, 1, scope)?, scope)?,
                    if_exists: self.boolean(&options, "ifFileExists", self.at(scope, call))?,
                };
            }
            "copyTransLate" if chain => {
                self.min(call, scope, name, 2)?;
                let options = self.options(
                    call.arguments.get(2).and_then(Argument::as_expression),
                    scope,
                    &["safe"],
                    name,
                )?;
                t.destination = Destination::Copy {
                    dialog: self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?,
                    state: self.label(self.arg(call, 1, scope)?, scope)?,
                    safe: self.boolean(&options, "safe", self.at(scope, call))?,
                    late: true,
                };
            }
            "journal" | "solvedJournal" | "unsolvedJournal" => {
                self.min(call, scope, name, 1)?;
                let text = self.text(self.arg(call, 0, scope)?, scope)?;
                match name {
                    "journal" => t.journal = Some(text),
                    "solvedJournal" => t.solved_journal = Some(text),
                    _ => t.unsolved_journal = Some(text),
                }
            }
            "flags" => {
                self.min(call, scope, name, 1)?;
                t.flags = Some(self.integer(self.arg(call, 0, scope)?, scope, "a transition's flags")?);
            }
            _ => {
                return Err(self
                    .e
                    .error(self.at(scope, call), format!("Unknown chain method \"{name}\"")));
            }
        }
        Ok(())
    }
    fn chain(&mut self, call: &'a CallExpression<'a>, scope: usize) -> EvalResult<Option<Edit>> {
        self.min(call, scope, "chain", 1)?;
        let arrow_at = if call
            .arguments
            .get(2)
            .and_then(Argument::as_expression)
            .is_some_and(|e| matches!(e, Expression::ArrowFunctionExpression(_)))
        {
            Some(2)
        } else if call
            .arguments
            .get(3)
            .and_then(Argument::as_expression)
            .is_some_and(|e| matches!(e, Expression::ArrowFunctionExpression(_)))
        {
            Some(3)
        } else {
            None
        };
        if let Some(index) = arrow_at {
            let offset = index - 2;
            let trigger = if offset == 1 {
                self.required(
                    self.arg(call, 0, scope)?,
                    scope,
                    "the chain's entry trigger",
                    "the chain never starts",
                )?
            } else {
                Trigger::default()
            };
            let dialog = self.name(self.arg(call, offset, scope)?, scope, "a dialog file name")?;
            let label = self.label(self.arg(call, offset + 1, scope)?, scope)?;
            let mut speeches = Vec::new();
            let mut next = Continuation::Exit;
            if let Some(body) = function_body(self.arg(call, index, scope)?) {
                let inner = self.block(scope, body)?;
                self.speeches(
                    body,
                    inner,
                    &dialog,
                    (SpeechMode::New, Trigger::default()),
                    &mut speeches,
                    &mut next,
                )?;
            }
            return Ok(Some(Edit::Conversation {
                dialog,
                label,
                trigger,
                weight: None,
                speeches,
                continuation: next,
            }));
        }
        let offset = usize::from(call.arguments.len() != 1);
        let trigger = if offset == 1 {
            self.required(
                self.arg(call, 0, scope)?,
                scope,
                "the chain's entry trigger",
                "the chain never starts",
            )?
        } else {
            Trigger::default()
        };
        let expr = self.arg(call, offset, scope)?;
        let (function, closure) = if let Expression::FunctionExpression(f) = expr {
            (f.as_ref(), scope)
        } else {
            match self.e.eval(expr, scope)? {
                Value::Function { function, closure, .. } => (self.e.functions[function].node, closure),
                Value::Symbol { name } => {
                    return Err(self.e.error(
                        self.at(scope, expr),
                        format!("Function \"{name}\" not found in chain()"),
                    ));
                }
                _ => {
                    return Err(self.e.error(
                        self.at(scope, call),
                        "chain() argument must be a function reference or expression",
                    ));
                }
            }
        };
        if function.id.is_none() || function.body.is_none() {
            return Ok(None);
        }
        let label = function.id.as_ref().map_or_else(String::new, |n| {
            self.function_name(self.at(closure, function).module, function, n.name.as_str())
        });
        let mut speeches = Vec::new();
        let mut next = Continuation::Exit;
        if let Some(body) = &function.body {
            let inner = self.block(closure, &body.statements)?;
            self.speeches(
                &body.statements,
                inner,
                "",
                (SpeechMode::Old, Trigger::default()),
                &mut speeches,
                &mut next,
            )?;
        }
        let dialog = speeches.first().and_then(|s| s.speaker.clone()).unwrap_or_default();
        Ok(Some(Edit::Conversation {
            dialog,
            label,
            trigger,
            weight: None,
            speeches,
            continuation: next,
        }))
    }
    fn interject(&mut self, call: &'a CallExpression<'a>, scope: usize, name: &str) -> EvalResult<Edit> {
        self.min(call, scope, name, if name == "interject" { 6 } else { 4 })?;
        let dialog = self.name(self.arg(call, 0, scope)?, scope, "a dialog file name")?;
        let state = self.label(self.arg(call, 1, scope)?, scope)?;
        let variable = self.name(self.arg(call, 2, scope)?, scope, "an interjection's variable name")?;
        let safe = if name == "interjectCopyTrans" {
            let options = self.options(
                call.arguments.get(4).and_then(Argument::as_expression),
                scope,
                &["safe"],
                name,
            )?;
            self.boolean(&options, "safe", self.at(scope, call))?
        } else {
            false
        };
        let mut speeches = Vec::new();
        let mut next = Continuation::Exit;
        let expr = self.arg(call, 3, scope)?;
        if matches!(expr, Expression::ArrowFunctionExpression(_))
            && let Some(body) = function_body(expr)
        {
            let inner = self.block(scope, body)?;
            self.speeches(
                body,
                inner,
                "",
                (SpeechMode::Interject, Trigger::default()),
                &mut speeches,
                &mut next,
            )?;
        }
        if speeches.is_empty() {
            return Err(self.e.error(
                self.at(scope, call),
                format!("{name}() chain function must have at least one say()"),
            ));
        }
        let continuation = if name == "interject" {
            Some(Continuation::State {
                dialog: self.name(self.arg(call, 4, scope)?, scope, "a dialog file name")?,
                state: self.label(self.arg(call, 5, scope)?, scope)?,
            })
        } else {
            None
        };
        Ok(Edit::Interjection {
            dialog,
            state,
            variable,
            mode: match name {
                "interject" => InterjectionMode::Return,
                "interjectCopyTrans" => InterjectionMode::Copy,
                _ => InterjectionMode::CopyPreservingSpeakerActions,
            },
            safe,
            speeches,
            continuation,
        })
    }
    fn speeches(
        &mut self,
        body: &'a [Statement<'a>],
        scope: usize,
        dialog: &str,
        context: (SpeechMode, Trigger),
        out: &mut Vec<Speech>,
        next: &mut Continuation,
    ) -> EvalResult<()> {
        let Some(first) = body.first() else {
            return Ok(());
        };
        self.e.enter(self.at(scope, first))?;
        let result = self.speeches_inner(body, scope, dialog, context, out, next);
        self.e.leave();
        result
    }
    fn speeches_inner(
        &mut self,
        body: &'a [Statement<'a>],
        scope: usize,
        dialog: &str,
        context: (SpeechMode, Trigger),
        out: &mut Vec<Speech>,
        next: &mut Continuation,
    ) -> EvalResult<()> {
        let (mode, own) = context;
        let mut current: Option<Speech> = None;
        let mut speaker = dialog.to_string();
        for s in body {
            if declaration(s) {
                continue;
            }
            if mode != SpeechMode::New
                && let Statement::IfStatement(branch) = s
            {
                if branch.alternate.is_some() {
                    return Err(self.e.error(self.at(scope, s), "else is not supported in a chain body"));
                }
                if let Some(s) = current.take() {
                    out.push(s);
                }
                let own = self.required(&branch.test, scope, "the entry trigger", "the lines are never spoken")?;
                let body = statements(&branch.consequent);
                let inner = self.block(scope, body)?;
                self.speeches(body, inner, dialog, (SpeechMode::Interject, own), out, next)?;
                continue;
            }
            let Statement::ExpressionStatement(s) = s else {
                return Err(self.e.error(
                    self.at(scope, s),
                    format!("{} is not supported in a chain body", crate::tbaf::statement_kind(s)),
                ));
            };
            let Some(call) = call_expression(&s.expression) else {
                return Err(self.e.error(
                    self.at(scope, s.as_ref()),
                    format!("{} is not supported in a chain body", expression_kind(&s.expression)),
                ));
            };
            let name = self.e.text(self.at(scope, &call.callee)).to_string();
            let name = name.as_str();
            match name {
                "from" | "fromWhen" if mode == SpeechMode::New => {
                    self.min(call, scope, name, if name == "from" { 1 } else { 2 })?;
                    if let Some(s) = current.take() {
                        out.push(s);
                    }
                    speaker = self.name(self.arg(call, 0, scope)?, scope, "a speaker")?;
                    let trigger = if name == "fromWhen" {
                        self.required(
                            self.arg(call, 1, scope)?,
                            scope,
                            "the entry trigger",
                            "the lines are never spoken",
                        )?
                    } else {
                        Trigger::default()
                    };
                    current = Some(Speech {
                        speaker: Some(speaker.clone()),
                        trigger,
                        ..Speech::default()
                    });
                }
                "say" => {
                    self.min(call, scope, name, 1)?;
                    if call.arguments.len() >= 2 {
                        if let Some(s) = current.take() {
                            out.push(s);
                        }
                        speaker = self.name(self.arg(call, 0, scope)?, scope, "a speaker")?;
                        current = Some(Speech {
                            speaker: Some(speaker.clone()),
                            texts: vec![self.text(self.arg(call, 1, scope)?, scope)?],
                            trigger: own.clone(),
                            ..Speech::default()
                        });
                    } else {
                        if current.is_none() {
                            if mode != SpeechMode::New {
                                return Err(self.e.error(
                                    self.at(scope, call),
                                    "say(text) without speaker - must use say(speaker, text) first",
                                ));
                            }
                            current = Some(Speech {
                                speaker: Some(speaker.clone()),
                                ..Speech::default()
                            });
                        }
                        if let Some(s) = &mut current {
                            s.texts.push(self.text(self.arg(call, 0, scope)?, scope)?);
                        }
                    }
                }
                "action" if mode != SpeechMode::Interject => {
                    self.min(call, scope, name, 1)?;
                    let Some(current) = &mut current else {
                        return Err(self.e.error(
                            self.at(scope, call),
                            if mode == SpeechMode::New {
                                "action() must come after say()"
                            } else {
                                "action() must come after a say() statement"
                            },
                        ));
                    };
                    current.actions = self.actions(&self.call_args(call, scope)?, scope)?;
                }
                "exit" if mode != SpeechMode::Interject => *next = Continuation::Exit,
                "goTo" if mode != SpeechMode::Interject => {
                    self.min(call, scope, name, 1)?;
                    *next = Continuation::State {
                        dialog: if dialog.is_empty() {
                            out.first()
                                .and_then(|s| s.speaker.clone())
                                .or_else(|| current.as_ref().and_then(|s| s.speaker.clone()))
                                .unwrap_or_default()
                        } else {
                            dialog.to_string()
                        },
                        state: self.label(self.arg(call, 0, scope)?, scope)?,
                    };
                }
                _ => {
                    return Err(self
                        .e
                        .error(self.at(scope, call), format!("'{name}()' is not a TD chain statement")));
                }
            }
        }
        if let Some(s) = current {
            out.push(s);
        }
        Ok(())
    }
    fn state_list(&mut self, expr: &'a Expression<'a>, scope: usize) -> EvalResult<Vec<String>> {
        let value = self.e.eval(expr, scope)?;
        let items = if let Value::Array { items } = value {
            items
        } else {
            vec![value]
        };
        items
            .into_iter()
            .map(|v| self.label_value(v, self.at(scope, expr)))
            .collect()
    }
    fn int_list(&mut self, expr: &'a Expression<'a>, scope: usize, what: &str) -> EvalResult<Vec<i32>> {
        let value = self.e.eval(expr, scope)?;
        self.int_values(value, self.at(scope, expr), what)
    }
    fn int_values(&self, value: Value, at: Site, what: &str) -> EvalResult<Vec<i32>> {
        let Value::Array { items } = value else {
            return Err(self
                .e
                .error(at, format!("{what} is an array of integers, not {}", value.describe())));
        };
        items
            .into_iter()
            .map(|v| match v {
                Value::Int { value, .. } => Ok(value),
                v => Err(self.e.error(at, format!("{what} holds integers, not {}", v.describe()))),
            })
            .collect()
    }
    fn unless(&mut self, expr: Option<&'a Expression<'a>>, scope: usize, name: &str) -> EvalResult<Option<String>> {
        let Some(expr) = expr else { return Ok(None) };
        let v = self.e.eval(expr, scope)?;
        let v = if matches!(v, Value::Record { .. }) {
            field(&self.options(Some(expr), scope, &["unless"], name)?, "unless").cloned()
        } else {
            Some(v)
        };
        self.unless_value(v.as_ref(), self.at(scope, expr))
    }
    fn unless_value(&self, v: Option<&Value>, at: Site) -> EvalResult<Option<String>> {
        match v {
            None => Ok(None),
            Some(Value::String { value }) => Ok(Some(value.clone())),
            Some(v) => Err(self
                .e
                .error(at, format!("an UNLESS condition is a string, not {}", v.describe()))),
        }
    }
    fn patch(&mut self, call: &'a CallExpression<'a>, scope: usize, name: &str) -> EvalResult<Patch> {
        let minimum = match name {
            "alterTrans" | "addTransAction" => 4,
            "replaceTransTrigger" | "replaceTransAction" => 5,
            "replace" => 2,
            _ => 3,
        };
        if call.arguments.len() < minimum {
            let exact = matches!(name, "alterTrans" | "setWeight" | "replaceSay" | "replace");
            return Err(self.e.error(
                self.at(scope, call),
                format!(
                    "{name}() requires {}{minimum} arguments",
                    if exact { "" } else { "at least " }
                ),
            ));
        }
        let first = self.arg(call, 0, scope)?;
        if matches!(name, "replaceTriggerText" | "replaceActionText") {
            let v = self.e.eval(first, scope)?;
            let values = match v {
                Value::String { value } => vec![Value::String { value }],
                Value::Array { items } => items,
                _ => {
                    return Err(self.e.error(
                        self.at(scope, call),
                        format!("{name}() first argument must be a string or array of strings"),
                    ));
                }
            };
            let dialogs = values
                .into_iter()
                .map(|v| match v {
                    Value::String { value } => Ok(value),
                    v => Err(self.e.error(
                        self.at(scope, first),
                        format!("a dialog file name is a string, not {}", v.describe()),
                    )),
                })
                .collect::<EvalResult<Vec<_>>>()?;
            return Ok(Patch::ReplaceScriptText {
                dialogs,
                field: if name == "replaceTriggerText" {
                    ScriptField::Trigger
                } else {
                    ScriptField::Action
                },
                search: self.string(self.arg(call, 1, scope)?, scope, &format!("{name}()'s search text"))?,
                replacement: self.string(
                    self.arg(call, 2, scope)?,
                    scope,
                    &format!("{name}()'s replacement text"),
                )?,
                unless: self.unless(call.arguments.get(3).and_then(Argument::as_expression), scope, name)?,
            });
        }
        let dialog = self.name(first, scope, "a dialog file name")?;
        if name == "replace" {
            let Expression::ObjectExpression(object) = self.arg(call, 1, scope)? else {
                return Err(self.e.error(
                    self.at(scope, call),
                    "replace() second argument must be an object literal",
                ));
            };
            let mut states = Vec::new();
            for prop in &object.properties {
                let ObjectPropertyKind::ObjectProperty(p) = prop else {
                    return Err(self.e.error(
                        self.at(scope, prop),
                        "replace() maps state numbers to functions: 0: function name() {...}",
                    ));
                };
                let key = self.property_name(scope, p);
                let num = StateNumber::new(key.as_str().string_to_number()).ok_or_else(|| {
                    self.e.error(
                        self.at(scope, p.as_ref()),
                        format!("replace() keys are state numbers, not '{key}'"),
                    )
                })?;
                let Expression::FunctionExpression(function) = &p.value else {
                    return Err(self.e.error(
                        self.at(scope, call),
                        format!("replace() state {num} must be a function"),
                    ));
                };
                let Some(mut state) = self.function_state(function, scope, Trigger::default())? else {
                    return Err(self
                        .e
                        .error(self.at(scope, call), format!("replace() failed to parse state {num}")));
                };
                state.label = num.to_string();
                if let Some(existing) = states.iter_mut().find(|(n, _)| *n == num) {
                    *existing = (num, state);
                } else {
                    states.push((num, state));
                }
            }
            return Ok(Patch::ReplaceStates { dialog, states });
        }
        if name == "setWeight" {
            return Ok(Patch::SetWeight {
                dialog,
                state: self.label(self.arg(call, 1, scope)?, scope)?,
                weight: self.integer(self.arg(call, 2, scope)?, scope, "a state's weight")?,
            });
        }
        if name == "replaceSay" {
            return Ok(Patch::ReplaceText {
                dialog,
                state: self.label(self.arg(call, 1, scope)?, scope)?,
                text: self.text(self.arg(call, 2, scope)?, scope)?,
            });
        }
        let states = self.state_list(self.arg(call, 1, scope)?, scope)?;
        if matches!(name, "addStateTrigger" | "addTransTrigger" | "replaceStateTrigger") {
            let keyword = match name {
                "addStateTrigger" => "ADD_STATE_TRIGGER",
                "addTransTrigger" => "ADD_TRANS_TRIGGER",
                _ => "REPLACE_STATE_TRIGGER",
            };
            let trigger = self.required(
                self.arg(call, 2, scope)?,
                scope,
                &format!("the {keyword} trigger"),
                "what it patches is never available",
            )?;
            let opt = call.arguments.get(3).and_then(Argument::as_expression);
            if name == "addTransTrigger" {
                let options = self.options(opt, scope, &["trans", "unless"], name)?;
                let transitions = field(&options, "trans")
                    .map(|v| self.int_values(v.clone(), self.at(scope, call), "addTransTrigger()'s trans"))
                    .transpose()?;
                return Ok(Patch::AddTransitionTrigger {
                    dialog,
                    states,
                    transitions,
                    trigger,
                    unless: self.unless_value(field(&options, "unless"), self.at(scope, call))?,
                });
            }
            let unless = self.unless(opt, scope, name)?;
            return Ok(if name == "addStateTrigger" {
                Patch::AddStateTrigger {
                    dialog,
                    states,
                    trigger,
                    unless,
                }
            } else {
                Patch::ReplaceStateTrigger {
                    dialog,
                    states,
                    trigger,
                    unless,
                }
            });
        }
        let transitions = self.int_list(self.arg(call, 2, scope)?, scope, &format!("{name}()'s transitions"))?;
        if name == "addTransAction" {
            return Ok(Patch::AddTransitionActions {
                dialog,
                states,
                transitions,
                actions: self.actions(&[self.arg(call, 3, scope)?], scope)?,
                unless: self.unless(call.arguments.get(4).and_then(Argument::as_expression), scope, name)?,
            });
        }
        if matches!(name, "replaceTransTrigger" | "replaceTransAction") {
            return Ok(Patch::ReplaceTransitionText {
                dialog,
                states,
                transitions,
                field: if name == "replaceTransTrigger" {
                    ScriptField::Trigger
                } else {
                    ScriptField::Action
                },
                search: self.string(self.arg(call, 3, scope)?, scope, &format!("{name}()'s search text"))?,
                replacement: self.string(
                    self.arg(call, 4, scope)?,
                    scope,
                    &format!("{name}()'s replacement text"),
                )?,
                unless: self.unless(call.arguments.get(5).and_then(Argument::as_expression), scope, name)?,
            });
        }
        let Expression::ObjectExpression(changes) = self.arg(call, 3, scope)? else {
            return Err(self
                .e
                .error(self.at(scope, call), "alterTrans() fourth argument must be an object"));
        };
        let mut trigger = None;
        let mut actions = None;
        let mut reply = None;
        for prop in &changes.properties {
            let ObjectPropertyKind::ObjectProperty(p) = prop else {
                return Err(self.e.error(
                    self.at(scope, prop),
                    "alterTrans() changes are written as trigger:, action: or reply:",
                ));
            };
            if p.method || p.shorthand {
                return Err(self.e.error(
                    self.at(scope, p.as_ref()),
                    "alterTrans() changes are written as trigger:, action: or reply:",
                ));
            }
            let name = self.property_name(scope, p);
            match name.as_str() {
                "trigger" => {
                    trigger = Some(if matches!(&p.value,Expression::BooleanLiteral(v) if !v.value) {
                        Trigger::default()
                    } else {
                        self.required(
                            &p.value,
                            scope,
                            "the ALTER_TRANS trigger",
                            "what it patches is never available",
                        )?
                    })
                }
                "action" => actions = Some(self.actions(&[&p.value], scope)?),
                "reply" => reply = Some(self.text(&p.value, scope)?),
                _ => {
                    return Err(self.e.error(
                        self.at(scope, p.as_ref()),
                        format!("alterTrans() has no change '{name}'; it takes trigger, action, reply"),
                    ));
                }
            }
        }
        Ok(Patch::AlterTransitions {
            dialog,
            states,
            transitions,
            trigger,
            actions,
            reply,
        })
    }
    fn discover(&mut self, program: &mut DialogProgram) -> EvalResult<()> {
        let mut explicit = labels(program);
        for edit in &mut program.edits {
            let states = match edit {
                Edit::Create { states, .. } | Edit::Append { states, .. } => states,
                _ => continue,
            };
            let mut queue: Vec<_> = states.iter().flat_map(targets).collect();
            let mut i = 0;
            while i < queue.len() {
                let name = queue[i].clone();
                i += 1;
                if explicit.contains(&name) {
                    continue;
                }
                let Some(info) = self
                    .context
                    .registry
                    .iter()
                    .find(|r| {
                        r.node
                            .id
                            .as_ref()
                            .is_some_and(|n| self.function_name(r.module, r.node, n.name.as_str()) == name)
                    })
                    .cloned()
                else {
                    continue;
                };
                if !info.node.params.items.is_empty() || info.node.params.rest.is_some() {
                    continue;
                }
                explicit.insert(name.clone());
                let Some(closure) = info.closure else {
                    return Err(self.e.error(Site {module:info.module,span:info.node.span},format!("the state '{name}' a goTo() reaches is declared inside another function or block; declare it at module level")));
                };
                self.e.tick(Site {
                    module: info.module,
                    span: info.node.span,
                })?;
                if let Some(state) = self.function_state(info.node, closure, info.trigger)? {
                    queue.extend(targets(&state));
                    states.push(state);
                }
            }
        }
        Ok(())
    }
    fn warnings(&self, program: &DialogProgram) -> Vec<Diagnostic> {
        let explicit = labels(program);
        let mut seen = BTreeSet::new();
        let mut warnings = Vec::new();
        // Original entry declarations lead the merged warning order, including dead functions.
        let items = self
            .context
            .registry
            .iter()
            .filter(|r| r.module == 0)
            .chain(self.context.registry.iter().filter(|r| r.module != 0));
        for item in items {
            let Some(id) = &item.node.id else { continue };
            let name = id.name.as_str();
            if !item.node.params.items.is_empty()
                || item.node.params.rest.is_some()
                || explicit.contains(name)
                || self.context.called.contains(name)
                || !seen.insert(name.to_string())
            {
                continue;
            }
            if item.module != 0 {
                continue;
            }
            let mut warning=self.e.error(Site {module:item.module,span:id.span},format!("Function \"{name}\" looks like an orphan state (not collected by any begin/append and not called as a helper)"));
            warning.code = "orphan-state".into();
            warnings.push(warning);
        }
        warnings
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    State,
    Extend,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpeechMode {
    New,
    Old,
    Interject,
}
fn field<'v>(fields: &'v [(String, Value)], name: &str) -> Option<&'v Value> {
    fields.iter().find(|(key, _)| key == name).map(|(_, v)| v)
}
fn statements<'a>(s: &'a Statement<'a>) -> &'a [Statement<'a>] {
    if let Statement::BlockStatement(b) = s {
        &b.body
    } else {
        std::slice::from_ref(s)
    }
}
fn function_body<'a>(expr: &'a Expression<'a>) -> Option<&'a [Statement<'a>]> {
    match expr {
        Expression::FunctionExpression(f) => f.body.as_ref().map(|b| b.statements.as_slice()),
        Expression::ArrowFunctionExpression(f) => f.body.as_function_body().map(|b| b.statements.as_slice()),
        _ => None,
    }
}
fn call_expression<'a>(expr: &'a Expression<'a>) -> Option<&'a CallExpression<'a>> {
    if let Expression::CallExpression(call) = expr {
        Some(call)
    } else {
        None
    }
}
fn call_name<'a>(call: &'a CallExpression<'a>) -> &'a str {
    match &call.callee {
        Expression::Identifier(id) => id.name.as_str(),
        _ => "",
    }
}
fn is_chain(expr: &Expression<'_>) -> bool {
    let Some(mut call) = call_expression(expr) else {
        return false;
    };
    let mut member = false;
    while let Expression::StaticMemberExpression(m) = &call.callee {
        member = true;
        let Some(inner) = call_expression(&m.object) else {
            return false;
        };
        call = inner;
    }
    member && matches!(call_name(call), "reply" | "action")
}
fn transition_name(name: &str) -> bool {
    matches!(
        name,
        "goTo" | "exit" | "action" | "extern" | "journal" | "solvedJournal" | "unsolvedJournal" | "flags"
    )
}
fn declaration(s: &Statement<'_>) -> bool {
    matches!(
        s,
        Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::EmptyStatement(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSExternalModuleDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportDeclaration(_)
    )
}
fn labels(program: &DialogProgram) -> BTreeSet<String> {
    program
        .edits
        .iter()
        .flat_map(|edit| match edit {
            Edit::Create { states, .. } | Edit::Append { states, .. } => {
                states.iter().map(|s| s.label.clone()).collect::<Vec<_>>()
            }
            _ => Vec::new(),
        })
        .collect()
}
fn targets(state: &State) -> Vec<String> {
    state
        .transitions
        .iter()
        .filter_map(|t| match &t.destination {
            Destination::Local(name) if !name.bytes().all(|b| b.is_ascii_digit()) => Some(name.clone()),
            _ => None,
        })
        .collect()
}
