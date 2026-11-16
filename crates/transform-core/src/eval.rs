//! Lexical, lazy compile-time evaluation over authored syntax.
#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "syntax outside the compile-time subset is refused"
)]

mod enums;
use crate::{Diagnostic, LineIndex, Snapshot, StringReference, Value};
use enums::EnumScalar;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrayExpression, ArrayExpressionElement, BinaryOperator, BindingPattern, CallExpression, ChainElement,
    ComputedMemberExpression, Declaration, Expression, Function, LogicalOperator, ObjectExpression, ObjectPropertyKind,
    Program, Statement, StaticMemberExpression, TemplateLiteral, UnaryOperator,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};
use oxc_syntax::number::ToJsString;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

type ScopeId = usize;
pub(crate) type EvalResult<T> = Result<T, Diagnostic>;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Site {
    pub module: usize,
    pub span: Span,
}
#[derive(Debug, Clone, Copy)]
struct ExpressionAt<'a> {
    expression: &'a Expression<'a>,
}
#[derive(Debug, Clone)]
enum Binding<'a> {
    Pending(ExpressionAt<'a>),
    Evaluating,
    Uninitialized,
    Done(Value),
    Alias { scope: ScopeId, name: String },
    Namespace(ScopeId),
    External(String),
    EnumMember { value: EnumScalar, at: Site },
    Unsupported { at: Site, kind: &'static str },
}
#[derive(Debug)]
struct Scope<'a> {
    parent: Option<ScopeId>,
    module: usize,
    bindings: BTreeMap<String, Binding<'a>>,
}
#[derive(Debug)]
pub(crate) struct Module<'a> {
    pub source: &'a Snapshot,
    pub program: &'a Program<'a>,
    pub index: LineIndex<'a>,
}
#[derive(Debug, Clone, Copy)]
pub(crate) struct FunctionAt<'a> {
    pub node: &'a Function<'a>,
    pub module: usize,
}

#[derive(Debug)]
pub(crate) struct Evaluator<'a> {
    pub modules: Vec<Module<'a>>,
    scopes: Vec<Scope<'a>>,
    pub functions: Vec<FunctionAt<'a>>,
    remaining: u64,
    depth: usize,
    control: &'a Control,
    pub bundled: bool,
}

/// Cooperative cancellation and a finite evaluation budget, shared by expressions and statement expansion.
#[derive(Debug)]
pub struct Control {
    cancelled: AtomicBool,
    steps: u64,
}
impl Default for Control {
    fn default() -> Self {
        Self::new(10_000_000)
    }
}
impl Control {
    pub const fn new(steps: u64) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            steps,
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}
static DEFAULT_CONTROL: Control = Control::new(10_000_000);

/// Evaluates one binding in an isolated authored module. Unused initializers remain unevaluated.
///
/// # Errors
/// Returns a positioned syntax, declaration or compile-time refusal.
pub fn evaluate(source: &Snapshot, binding: &str) -> EvalResult<Value> {
    evaluate_with_control(source, binding, &DEFAULT_CONTROL)
}

/// Evaluates a binding with cooperative cancellation and a caller-selected step budget.
///
/// # Errors
/// Returns syntax, declaration, evaluation, cancellation or resource-limit diagnostics.
pub fn evaluate_with_control(source: &Snapshot, binding: &str, control: &Control) -> EvalResult<Value> {
    crate::parse(source).map_err(|mut errors| errors.remove(0))?;
    let allocator = Allocator::default();
    let program = allocator.alloc(Parser::new(&allocator, &source.text, SourceType::ts()).parse().program);
    let mut evaluator = Evaluator::with_control(
        vec![Module {
            source,
            program,
            index: LineIndex::new(&source.text),
        }],
        control,
    );
    evaluator.check_declarations(0)?;
    let scope = evaluator.scope(None, 0);
    evaluator.declare(scope, &program.body)?;
    evaluator
        .lookup(
            scope,
            binding,
            Site {
                module: 0,
                span: program.span,
            },
        )?
        .ok_or_else(|| {
            evaluator.error(
                Site {
                    module: 0,
                    span: program.span,
                },
                format!("'{binding}' is not declared"),
            )
        })
}

impl<'a> Evaluator<'a> {
    /// Follows lexical function references without evaluating unused initializers.
    pub(crate) fn function_references(&self, scope: usize, name: &str) -> BTreeSet<usize> {
        use oxc_ast_visit::Visit;
        #[derive(Default)]
        struct References(BTreeSet<String>);
        impl<'a> Visit<'a> for References {
            fn visit_identifier_reference(&mut self, node: &oxc_ast::ast::IdentifierReference<'a>) {
                self.0.insert(node.name.to_string());
            }
        }
        let mut pending = vec![(scope, name.to_string())];
        let mut seen = BTreeSet::new();
        let mut functions = BTreeSet::new();
        while let Some((scope, name)) = pending.pop() {
            if !seen.insert((scope, name.clone())) {
                continue;
            }
            match self.scopes[scope].bindings.get(&name) {
                Some(Binding::Done(value)) => {
                    let mut values = vec![value];
                    while let Some(value) = values.pop() {
                        match value {
                            Value::Function { function, .. } => {
                                functions.insert(*function);
                            }
                            Value::Array { items } => values.extend(items),
                            Value::Record { fields } => values.extend(fields.iter().map(|(_, value)| value)),
                            _ => {}
                        }
                    }
                }
                Some(Binding::Pending(initializer)) => {
                    let mut references = References::default();
                    references.visit_expression(initializer.expression);
                    pending.extend(references.0.into_iter().map(|name| (scope, name)));
                }
                Some(Binding::Alias { scope, name }) => pending.push((*scope, name.clone())),
                None => {
                    if let Some(parent) = self.scopes[scope].parent {
                        pending.push((parent, name));
                    }
                }
                _ => {}
            }
        }
        functions
    }
    pub fn with_control(modules: Vec<Module<'a>>, control: &'a Control) -> Self {
        Self {
            modules,
            scopes: Vec::new(),
            functions: Vec::new(),
            remaining: control.steps,
            depth: 0,
            control,
            bundled: false,
        }
    }
    pub fn error(&self, site: Site, message: impl Into<String>) -> Diagnostic {
        let module = &self.modules[site.module];
        Diagnostic {
            unmapped: false,
            code: "compile-time".into(),
            message: message.into(),
            file: module.source.id.clone(),
            span: module.index.span(site.span.start, site.span.end),
        }
    }
    pub fn site(&self, scope: ScopeId, span: Span) -> Site {
        Site {
            module: self.scopes[scope].module,
            span,
        }
    }
    pub fn text(&self, site: Site) -> &str {
        &self.modules[site.module].source.text[site.span.start as usize..site.span.end as usize]
    }
    pub fn scope(&mut self, parent: Option<ScopeId>, module: usize) -> ScopeId {
        let id = self.scopes.len();
        self.scopes.push(Scope {
            parent,
            module,
            bindings: BTreeMap::new(),
        });
        id
    }
    pub fn child(&mut self, parent: ScopeId) -> ScopeId {
        self.scope(Some(parent), self.scopes[parent].module)
    }
    pub fn bind(&mut self, scope: ScopeId, name: &str, value: Value) {
        self.scopes[scope].bindings.insert(name.into(), Binding::Done(value));
    }
    pub fn bind_unsupported(&mut self, scope: ScopeId, name: &str, at: Site, kind: &'static str) {
        self.scopes[scope]
            .bindings
            .insert(name.into(), Binding::Unsupported { at, kind });
    }
    pub fn check_directives(&self, scope: ScopeId, directives: &[oxc_ast::ast::Directive<'_>]) -> EvalResult<()> {
        if !self.bundled
            && let Some(directive) = directives.first()
        {
            return Err(self.error(
                self.site(scope, directive.span),
                "StringLiteral is not supported as a statement; a statement is an action call",
            ));
        }
        Ok(())
    }
    pub fn bind_external(&mut self, scope: ScopeId, local: &str, name: &str) {
        self.scopes[scope]
            .bindings
            .insert(local.into(), Binding::External(name.into()));
    }
    pub fn has_bindings(&self, scope: ScopeId) -> bool {
        !self.scopes[scope].bindings.is_empty()
    }
    pub fn external_name(&self, mut scope: ScopeId, name: &str) -> Option<String> {
        let mut name = name.to_owned();
        let mut visited = BTreeMap::new();
        loop {
            if visited.insert((scope, name.clone()), ()).is_some() {
                return None;
            }
            match self.scopes[scope].bindings.get(&name) {
                Some(Binding::External(name)) => return Some(name.clone()),
                Some(Binding::Alias {
                    scope: target,
                    name: imported,
                }) => {
                    scope = *target;
                    name = imported.clone();
                }
                Some(_) => return None,
                None => {
                    scope = self.scopes[scope].parent?;
                }
            }
        }
    }
    pub fn declare_expression(&mut self, scope: ScopeId, name: &str, expression: &'a Expression<'a>) {
        self.scopes[scope]
            .bindings
            .insert(name.into(), Binding::Pending(ExpressionAt { expression }));
    }
    pub fn namespace(&mut self, scope: ScopeId, name: &str, target: ScopeId) {
        self.scopes[scope]
            .bindings
            .insert(name.into(), Binding::Namespace(target));
    }
    pub fn export_all(&mut self, scope: ScopeId, target: ScopeId, name: Option<&str>) -> bool {
        let before = self.scopes[scope].bindings.len();
        if let Some(name) = name {
            if !self.scopes[scope].bindings.contains_key(name) {
                self.namespace(scope, name, target);
            }
        } else {
            let names: Vec<_> = self.scopes[target]
                .bindings
                .keys()
                .filter(|name| name.as_str() != "default")
                .cloned()
                .collect();
            for name in names {
                if !self.scopes[scope].bindings.contains_key(&name) {
                    self.alias(scope, &name, target, &name);
                }
            }
        }
        self.scopes[scope].bindings.len() != before
    }
    pub fn function_value(&mut self, scope: ScopeId, node: &'a Function<'a>, name: &str) -> Value {
        let function = self.functions.len();
        self.functions.push(FunctionAt {
            node,
            module: self.scopes[scope].module,
        });
        Value::Function {
            name: name.into(),
            function,
            closure: scope,
        }
    }
    pub fn alias(&mut self, scope: ScopeId, local: &str, target: ScopeId, name: &str) {
        self.scopes[scope].bindings.insert(
            local.into(),
            Binding::Alias {
                scope: target,
                name: name.into(),
            },
        );
    }
    pub fn lookup(&mut self, mut scope: ScopeId, name: &str, at: Site) -> EvalResult<Option<Value>> {
        loop {
            let cost = match self.scopes[scope].bindings.get(name) {
                Some(Binding::Done(value)) => Some(value.work()),
                Some(Binding::EnumMember { value, .. }) => Some(value.work()),
                _ => None,
            };
            if let Some(cost) = cost {
                self.charge(cost, at)?;
            }
            if let Some(binding) = self.scopes[scope].bindings.get(name).cloned() {
                return match binding {
                    Binding::Done(value) => Ok(Some(value)),
                    Binding::Unsupported { at, kind } => {
                        Err(self.error(at, format!("{kind} has no compile-time value")))
                    }
                    Binding::EnumMember { value, at } => self.enum_value(value, at).map(Some),
                    Binding::External(name) => Ok(Some(if matches!(name.as_str(), "GLOBAL" | "LOCALS" | "MYAREA") {
                        Value::string(name)
                    } else {
                        Value::Symbol { name }
                    })),
                    Binding::Namespace(target) => Ok(Some(Value::Namespace { scope: target })),
                    Binding::Uninitialized => Err(self.error(at, format!("'{name}' is declared without a value"))),
                    Binding::Evaluating => Err(self.error(at, format!("'{name}' is defined in terms of itself"))),
                    Binding::Alias {
                        scope: target,
                        name: imported,
                    } => {
                        self.enter(at)?;
                        self.scopes[scope].bindings.insert(name.into(), Binding::Evaluating);
                        let result = self.lookup(target, &imported, at);
                        self.scopes[scope].bindings.insert(
                            name.into(),
                            Binding::Alias {
                                scope: target,
                                name: imported,
                            },
                        );
                        self.leave();
                        result
                    }
                    Binding::Pending(initializer) => {
                        self.scopes[scope].bindings.insert(name.into(), Binding::Evaluating);
                        let result = self.eval(initializer.expression, scope).and_then(|value| {
                            self.charge(value.work(), at)?;
                            Ok(value)
                        });
                        self.scopes[scope].bindings.insert(
                            name.into(),
                            match &result {
                                Ok(value) => Binding::Done(value.clone()),
                                Err(_) => Binding::Pending(initializer),
                            },
                        );
                        result.map(Some)
                    }
                };
            }
            let Some(parent) = self.scopes[scope].parent else {
                return Ok(None);
            };
            scope = parent;
        }
    }
    pub fn declare(&mut self, scope: ScopeId, statements: &'a [Statement<'a>]) -> EvalResult<()> {
        let mut enums = Vec::new();
        for statement in statements {
            if let Statement::ExportDefaultDeclaration(export) = statement
                && let oxc_ast::ast::ExportDefaultDeclarationKind::FunctionDeclaration(function) = &export.declaration
                && let Some(id) = &function.id
            {
                let value = self.function_value(scope, function, id.name.as_str());
                self.bind(scope, id.name.as_str(), value);
            }
            let declaration = match statement {
                Statement::ExportDeclaration(export) => Some(&export.declaration),
                _ => statement.as_declaration(),
            };
            let Some(declaration) = declaration else { continue };
            match declaration {
                Declaration::VariableDeclaration(declaration) if !declaration.declare => {
                    for item in &declaration.declarations {
                        let BindingPattern::BindingIdentifier(id) = &item.id else {
                            return Err(self.error(
                                self.site(scope, item.span),
                                "destructuring is not supported here; declare each constant separately",
                            ));
                        };
                        self.scopes[scope].bindings.insert(
                            id.name.to_string(),
                            item.init.as_ref().map_or(Binding::Uninitialized, |expression| {
                                Binding::Pending(ExpressionAt { expression })
                            }),
                        );
                    }
                }
                Declaration::FunctionDeclaration(function) if function.body.is_some() => {
                    if let Some(id) = &function.id {
                        let value = self.function_value(scope, function, id.name.as_str());
                        self.bind(scope, id.name.as_str(), value);
                    }
                }
                Declaration::TSEnumDeclaration(enumeration) => enums.push(enumeration.as_ref()),
                Declaration::ClassDeclaration(class)
                    if self.bundled && !self.modules[self.scopes[scope].module].source.id.ends_with(".d.ts") =>
                {
                    if let Some(id) = &class.id {
                        self.bind_unsupported(scope, id.name.as_str(), self.site(scope, class.span), "ClassExpression");
                    }
                }
                _ => {}
            }
        }
        for enumeration in enums {
            self.declare_enum(scope, enumeration)?;
        }
        Ok(())
    }
    pub fn tick(&mut self, at: Site) -> EvalResult<()> {
        self.charge(1, at)
    }
    pub fn charge(&mut self, amount: u64, at: Site) -> EvalResult<()> {
        if self.control.cancelled.load(Ordering::Relaxed) {
            let mut error = self.error(at, "compile-time evaluation cancelled");
            error.code = "cancelled".into();
            return Err(error);
        }
        if self.remaining < amount {
            let mut error = self.error(at, "compile-time resource limit exceeded");
            error.code = "resource-limit".into();
            return Err(error);
        }
        self.remaining -= amount;
        Ok(())
    }
    pub fn enter(&mut self, at: Site) -> EvalResult<()> {
        self.tick(at)?;
        if self.depth >= 128 {
            let mut error = self.error(at, "compile-time recursion limit exceeded");
            error.code = "resource-limit".into();
            return Err(error);
        }
        self.depth += 1;
        Ok(())
    }
    pub fn leave(&mut self) {
        self.depth -= 1;
    }
    pub fn eval(&mut self, expression: &'a Expression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, expression.span());
        self.enter(at)?;
        // Dispatch calls directly so recursive helpers do not retain unrelated expression-frame storage.
        let expression = unwrap(expression);
        let result = if let Some(call) = call_expression(expression) {
            self.call(call, scope)
        } else {
            self.eval_inner(expression, scope)
        };
        self.leave();
        result
    }
    fn eval_inner(&mut self, expression: &'a Expression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, expression.span());
        match expression {
            Expression::NumericLiteral(n) => self.literal(n.value, at),
            Expression::StringLiteral(s) => {
                self.charge(s.value.as_str().len() as u64, at)?;
                Ok(Value::string(s.value.as_str()))
            }
            Expression::BooleanLiteral(b) => Ok(Value::Bool { value: b.value }),
            Expression::Identifier(id) => {
                if let Some(value) = self.lookup(scope, id.name.as_str(), at)? {
                    return Ok(value);
                }
                let name = id.name.as_str();
                self.charge(name.len() as u64, at)?;
                if matches!(name, "undefined" | "NaN" | "Infinity" | "globalThis") {
                    return Err(self.error(at, format!("'{name}' has no compile-time value")));
                }
                if matches!(name, "GLOBAL" | "LOCALS" | "MYAREA") {
                    Ok(Value::string(name))
                } else {
                    Ok(Value::Symbol { name: name.into() })
                }
            }
            Expression::TemplateLiteral(t) => self.template(t, scope),
            Expression::UnaryExpression(unary) => {
                if !matches!(
                    unary.operator,
                    UnaryOperator::UnaryNegation
                        | UnaryOperator::UnaryPlus
                        | UnaryOperator::LogicalNot
                        | UnaryOperator::BitwiseNot
                ) {
                    return Err(self.error(at, format!("{} has no compile-time value", expression_kind(expression))));
                }
                if unary.operator == UnaryOperator::UnaryNegation
                    && let Expression::NumericLiteral(literal) = unwrap(&unary.argument)
                {
                    if literal.value.fract() != 0.0 {
                        return self.literal(literal.value, at);
                    }
                    return self.checked(-literal.value, at);
                }
                let value = self.eval(&unary.argument, scope)?;
                if unary.operator == UnaryOperator::LogicalNot {
                    let Value::Bool { value } = value else {
                        return Err(self.error(
                            at,
                            format!("'!' needs a compile-time boolean, not {}", value.describe()),
                        ));
                    };
                    return Ok(Value::Bool { value: !value });
                }
                let n = self.integer(&value, self.site(scope, unary.argument.span()))?;
                match unary.operator {
                    UnaryOperator::UnaryNegation => self.checked(-f64::from(n), at),
                    UnaryOperator::UnaryPlus => Ok(Value::int(n)),
                    UnaryOperator::BitwiseNot => Ok(Value::int(!n)),
                    _ => Err(self.error(at, format!("{} has no compile-time value", expression_kind(expression)))),
                }
            }
            Expression::BinaryExpression(binary) => {
                let left = self.eval(&binary.left, scope)?;
                let right = self.eval(&binary.right, scope)?;
                self.binary(
                    binary.operator,
                    left,
                    right,
                    self.site(scope, binary.left.span()),
                    self.site(scope, binary.right.span()),
                    at,
                )
            }
            Expression::LogicalExpression(logical) => {
                let op = match logical.operator {
                    LogicalOperator::And => "&&",
                    LogicalOperator::Or => "||",
                    _ => return Err(self.error(at, "'??' is not supported; a compile-time value is never null")),
                };
                let left = self.eval(&logical.left, scope)?;
                let l = self.boolean(&left, self.site(scope, logical.left.span()), op)?;
                if (op == "&&" && !l) || (op == "||" && l) {
                    return Ok(Value::Bool { value: l });
                }
                let right = self.eval(&logical.right, scope)?;
                Ok(Value::Bool {
                    value: self.boolean(&right, self.site(scope, logical.right.span()), op)?,
                })
            }
            Expression::ConditionalExpression(c) => {
                let test = self.eval(&c.test, scope)?;
                let Value::Bool { value } = test else {
                    return Err(self.error(
                        self.site(scope, c.test.span()),
                        format!("a ternary needs a compile-time boolean, not {}", test.describe()),
                    ));
                };
                self.eval(if value { &c.consequent } else { &c.alternate }, scope)
            }
            Expression::ArrayExpression(array) => self.array(array, scope),
            Expression::ObjectExpression(object) => self.record(object, scope),
            Expression::StaticMemberExpression(member) => self.static_member(member, scope),
            Expression::ComputedMemberExpression(member) => self.computed_member(member, scope),
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::StaticMemberExpression(member) => self.static_member(member, scope),
                ChainElement::ComputedMemberExpression(member) => self.computed_member(member, scope),
                ChainElement::CallExpression(call) => self.call(call, scope),
                ChainElement::TSNonNullExpression(inner) => self.eval(&inner.expression, scope),
                _ => Err(self.error(at, "PropertyAccessExpression has no compile-time value")),
            },
            Expression::CallExpression(call) => self.call(call, scope),
            Expression::SequenceExpression(sequence) => {
                if let Some((left, rest)) = sequence.expressions.split_first()
                    && let Some(right) = rest.first()
                {
                    let a = self.eval(left, scope)?;
                    let b = self.eval(right, scope)?;
                    self.integer(&a, self.site(scope, left.span()))?;
                    self.integer(&b, self.site(scope, right.span()))?;
                }
                Err(self.error(at, "',' has no compile-time meaning"))
            }
            Expression::ImportExpression(_) => {
                Err(self.error(at, "only a named function is called at compile time, not 'import'"))
            }
            Expression::UpdateExpression(update) if !update.prefix => {
                Err(self.error(at, "PostfixUnaryExpression has no compile-time value"))
            }
            Expression::AssignmentExpression(_) | Expression::UpdateExpression(_) => Err(self.error(
                at,
                "a compile-time value cannot change; only a loop's incrementor updates its counter",
            )),
            _ => Err(self.error(at, format!("{} has no compile-time value", expression_kind(expression)))),
        }
    }
    fn static_member(&mut self, member: &'a StaticMemberExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, member.span);
        if member.optional {
            return Err(self.error(at, "'?.' is not supported; a compile-time value is never null"));
        }
        let target = self.eval(&member.object, scope)?;
        self.field(target, member.property.name.as_str(), at)
    }
    fn computed_member(&mut self, member: &'a ComputedMemberExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, member.span);
        if member.optional {
            return Err(self.error(at, "'?.' is not supported; a compile-time value is never null"));
        }
        let target = self.eval(&member.object, scope)?;
        let index = self.eval(&member.expression, scope)?;
        match (&target, &index) {
            (Value::Array { items }, Value::Int { value, .. }) => usize::try_from(*value)
                .ok()
                .and_then(|i| items.get(i))
                .cloned()
                .ok_or_else(|| {
                    self.error(
                        at,
                        format!("index {value} is outside the array, which has {} elements", items.len()),
                    )
                }),
            (Value::Record { .. } | Value::Namespace { .. }, Value::String { value }) => {
                self.field(target.clone(), value, at)
            }
            _ => Err(self.error(
                at,
                format!("{} cannot be indexed by {}", target.describe(), index.describe()),
            )),
        }
    }
    fn template(&mut self, t: &'a TemplateLiteral<'a>, scope: ScopeId) -> EvalResult<Value> {
        let mut text = String::new();
        for (i, quasi) in t.quasis.iter().enumerate() {
            self.charge(
                quasi.value.cooked.as_ref().map_or(0, |s| s.as_str().len()) as u64,
                self.site(scope, quasi.span),
            )?;
            text.push_str(quasi.value.cooked.as_ref().map_or("", |s| s.as_str()));
            if let Some(expr) = t.expressions.get(i) {
                let part = self.eval(expr, scope)?;
                match part {
                    Value::String { value } => text.push_str(&value),
                    Value::Int { value, .. } => text.push_str(&value.to_string()),
                    other => {
                        return Err(self.error(
                            self.site(scope, expr.span()),
                            format!(
                                "a template literal joins strings and integers, not {}",
                                other.describe()
                            ),
                        ));
                    }
                }
            }
        }
        Ok(Value::string(text))
    }
    fn array(&mut self, array: &'a ArrayExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let mut items = Vec::new();
        for element in &array.elements {
            match element {
                ArrayExpressionElement::SpreadElement(spread) => {
                    let value = self.eval(&spread.argument, scope)?;
                    let Value::Array { items: more } = value else {
                        return Err(self.error(
                            self.site(scope, spread.span),
                            format!("only an array spreads, not {}", value.describe()),
                        ));
                    };
                    items.extend(more);
                }
                ArrayExpressionElement::Elision(elision) => {
                    return Err(self.error(
                        self.site(scope, elision.span),
                        "OmittedExpression has no compile-time value",
                    ));
                }
                _ => items.push(self.eval(element.to_expression(), scope)?),
            }
        }
        Ok(Value::Array { items })
    }
    fn record(&mut self, object: &'a ObjectExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, object.span);
        let mut fields: Vec<(String, Value)> = Vec::new();
        for property in &object.properties {
            match property {
                ObjectPropertyKind::ObjectProperty(p) => {
                    let kind = match p.kind {
                        oxc_ast::ast::PropertyKind::Get => Some("GetAccessor"),
                        oxc_ast::ast::PropertyKind::Set => Some("SetAccessor"),
                        oxc_ast::ast::PropertyKind::Init => {
                            if p.method {
                                Some("MethodDeclaration")
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(kind) = kind {
                        return Err(self.error(self.site(scope, p.span), format!("{kind} has no compile-time value")));
                    }
                    if p.computed {
                        return Err(self.error(
                            self.site(scope, p.span),
                            "a computed property name is not supported; name the field",
                        ));
                    }
                    let name = p
                        .key
                        .static_name()
                        .map(|s| s.into_owned())
                        .ok_or_else(|| self.error(at, "a field needs a name"))?;
                    let value = self.eval(&p.value, scope)?;
                    set_field(&mut fields, name, value);
                }
                ObjectPropertyKind::SpreadProperty(p) => {
                    let value = self.eval(&p.argument, scope)?;
                    let Value::Record { fields: more } = value else {
                        return Err(self.error(
                            self.site(scope, p.span),
                            format!("only an object spreads here, not {}", value.describe()),
                        ));
                    };
                    for (name, value) in more {
                        set_field(&mut fields, name, value);
                    }
                }
            }
        }
        Ok(Value::Record { fields })
    }
    fn field(&mut self, target: Value, name: &str, at: Site) -> EvalResult<Value> {
        match &target {
            Value::Namespace { scope } => self
                .lookup(*scope, name, at)?
                .ok_or_else(|| self.error(at, format!("the object has no field '{name}'"))),
            Value::Record { fields } => fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| self.error(at, format!("the object has no field '{name}'"))),
            Value::Array { items } if name == "length" => self.checked(items.len() as f64, at),
            Value::String { value } if name == "length" => self.checked(value.encode_utf16().count() as f64, at),
            _ => Err(self.error(
                at,
                format!(
                    "'{}': {} has no field '{name}' at compile time",
                    self.text(at),
                    target.describe()
                ),
            )),
        }
    }
    fn literal(&self, value: f64, at: Site) -> EvalResult<Value> {
        let text = self.text(at);
        if self.bundled {
            if value.fract() != 0.0 {
                return Err(self.error(
                    at,
                    format!("{} is not an integer; WeiDU reads integers only", number(value)),
                ));
            }
            if value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
                return Err(self.error(at, format!("{} does not fit in 32 bits", number(value))));
            }
            return self.checked(value, at);
        }
        if value.fract() != 0.0 {
            return Err(self.error(at, format!("{text} is not an integer; WeiDU reads integers only")));
        }
        if (text.starts_with("0x") || text.starts_with("0X"))
            && text[2..].chars().all(|c| c.is_ascii_hexdigit())
            && value <= f64::from(u32::MAX)
        {
            return Ok(Value::Int {
                value: (value as u32).cast_signed(),
                text: Some(text.into()),
            });
        }
        self.checked(value, at)
    }
    pub fn checked(&self, value: f64, at: Site) -> EvalResult<Value> {
        if !value.is_finite() || value.fract() != 0.0 || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
            let computed = number(value);
            let text = self.text(at);
            return Err(self.error(
                at,
                format!(
                    "{} does not fit in 32 bits",
                    if text == computed {
                        text.into()
                    } else {
                        format!("{text} is {computed}, which")
                    }
                ),
            ));
        }
        Ok(Value::int(value as i32))
    }
    pub fn integer(&self, value: &Value, at: Site) -> EvalResult<i32> {
        if let Value::Int { value, .. } = value {
            Ok(*value)
        } else {
            Err(self.error(at, format!("an integer was expected, not {}", value.describe())))
        }
    }
    fn boolean(&self, value: &Value, at: Site, op: &str) -> EvalResult<bool> {
        if let Value::Bool { value } = value {
            Ok(*value)
        } else {
            Err(self.error(
                at,
                format!("'{op}' needs compile-time booleans, not {}", value.describe()),
            ))
        }
    }
    fn binary(
        &self,
        op: BinaryOperator,
        left: Value,
        right: Value,
        left_at: Site,
        right_at: Site,
        at: Site,
    ) -> EvalResult<Value> {
        let op_text = op.as_str();
        if op == BinaryOperator::Addition
            && (matches!(left, Value::String { .. }) || matches!(right, Value::String { .. }))
        {
            let part = |v: &Value, at| match v {
                Value::String { value } => Ok(value.clone()),
                Value::Int { value, .. } => Ok(value.to_string()),
                _ => Err(self.error(at, format!("'+' joins strings and integers, not {}", v.describe()))),
            };
            return Ok(Value::string(part(&left, left_at)? + &part(&right, right_at)?));
        }
        if matches!(
            op,
            BinaryOperator::Equality
                | BinaryOperator::StrictEquality
                | BinaryOperator::Inequality
                | BinaryOperator::StrictInequality
        ) {
            for side in [&left, &right] {
                if matches!(side, Value::Symbol { .. } | Value::Call { .. }) {
                    return Err(self.error(
                        at,
                        format!(
                            "'{op_text}' compares compile-time values, and one side is {}",
                            side.describe()
                        ),
                    ));
                }
            }
            let equal = match (&left, &right) {
                (Value::Int { value: a, .. }, Value::Int { value: b, .. }) => a == b,
                (Value::String { value: a }, Value::String { value: b }) => a == b,
                (Value::Bool { value: a }, Value::Bool { value: b }) => a == b,
                _ => {
                    return Err(self.error(
                        at,
                        format!("'{op_text}' compares {} with {}", left.describe(), right.describe()),
                    ));
                }
            };
            return Ok(Value::Bool {
                value: if matches!(op, BinaryOperator::Inequality | BinaryOperator::StrictInequality) {
                    !equal
                } else {
                    equal
                },
            });
        }
        let a = self.integer(&left, left_at)?;
        let b = self.integer(&right, right_at)?;
        let n = f64::from(a);
        let m = f64::from(b);
        let comparison = match op {
            BinaryOperator::LessThan => Some(a < b),
            BinaryOperator::LessEqualThan => Some(a <= b),
            BinaryOperator::GreaterThan => Some(a > b),
            BinaryOperator::GreaterEqualThan => Some(a >= b),
            _ => None,
        };
        if let Some(value) = comparison {
            return Ok(Value::Bool { value });
        }
        match op {
            BinaryOperator::Addition => self.checked(n + m, at),
            BinaryOperator::Subtraction => self.checked(n - m, at),
            BinaryOperator::Multiplication => self.checked(n * m, at),
            BinaryOperator::Exponential => self.checked(n.powf(m), at),
            BinaryOperator::Division | BinaryOperator::Remainder => {
                if b == 0 {
                    return Err(self.error(at, "division by zero"));
                }
                if op == BinaryOperator::Remainder {
                    return self.checked(n % m, at);
                }
                if n % m != 0.0 {
                    let text = self.text(at);
                    return Err(self.error(at, format!("{text} is {}, not an integer; write Math.trunc({text}) or Math.floor({text}) for integer division", number(n/m))));
                }
                self.checked(n / m, at)
            }
            BinaryOperator::BitwiseOR => Ok(Value::int(a | b)),
            BinaryOperator::BitwiseAnd => Ok(Value::int(a & b)),
            BinaryOperator::BitwiseXOR => Ok(Value::int(a ^ b)),
            BinaryOperator::ShiftLeft => Ok(Value::int(a.wrapping_shl(b.cast_unsigned() & 31))),
            BinaryOperator::ShiftRight => Ok(Value::int(a.wrapping_shr(b.cast_unsigned() & 31))),
            BinaryOperator::ShiftRightZeroFill => {
                self.checked(f64::from(a.cast_unsigned() >> (b.cast_unsigned() & 31)), at)
            }
            _ => Err(self.error(at, format!("'{op_text}' has no compile-time meaning"))),
        }
    }
    pub fn arguments(&mut self, call: &'a CallExpression<'a>, scope: ScopeId) -> EvalResult<Vec<Value>> {
        let mut args = Vec::new();
        for argument in &call.arguments {
            if let Argument::SpreadElement(spread) = argument {
                let value = self.eval(&spread.argument, scope)?;
                let Value::Array { items } = value else {
                    return Err(self.error(
                        self.site(scope, spread.span),
                        format!("only an array spreads, not {}", value.describe()),
                    ));
                };
                args.extend(items);
            } else {
                args.push(self.eval(argument.to_expression(), scope)?);
            }
        }
        Ok(args)
    }
    pub fn call(&mut self, call: &'a CallExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, call.span);
        if let Expression::Identifier(id) = &call.callee {
            let name = id.name.as_str();
            if intrinsic(name) {
                return self.intrinsic(name, call, scope);
            }
            if let Some(name) = self.external_name(scope, name) {
                if intrinsic(&name) {
                    return self.intrinsic(&name, call, scope);
                }
                self.charge(name.len() as u64, at)?;
                return Ok(Value::Call {
                    name,
                    args: self.arguments(call, scope)?,
                });
            }
            if let Some(bound) = self.lookup(scope, name, self.site(scope, id.span))? {
                if let Value::Function { .. } = bound {
                    let (result, body) = self.value_body(&bound, call, scope)?;
                    return self.eval(result, body);
                }
                return Err(self.error(
                    self.site(scope, id.span),
                    format!("'{name}' is {}, not a function", bound.describe()),
                ));
            }
            self.charge(name.len() as u64, at)?;
            return Ok(Value::Call {
                name: name.into(),
                args: self.arguments(call, scope)?,
            });
        }
        if let Expression::StaticMemberExpression(member) = &call.callee
            && self.text(self.site(scope, member.object.span())) == "Math"
        {
            return self.math(member.property.name.as_str(), call, scope);
        }
        if let Some(bound) = self.namespace_helper(call, scope)? {
            let (result, body) = self.value_body(&bound, call, scope)?;
            return self.eval(result, body);
        }
        Err(self.error(
            at,
            format!(
                "only a named function is called at compile time, not '{}'",
                self.text(self.site(scope, call.callee.span()))
            ),
        ))
    }
    pub fn namespace_helper(&mut self, call: &'a CallExpression<'a>, scope: ScopeId) -> EvalResult<Option<Value>> {
        let (object, name) = match &call.callee {
            Expression::StaticMemberExpression(member) => (&member.object, member.property.name.to_string()),
            Expression::ComputedMemberExpression(member) => {
                let key = self.eval(&member.expression, scope)?;
                let Value::String { value } = key else { return Ok(None) };
                (&member.object, value)
            }
            _ => return Ok(None),
        };
        let value = self.eval(object, scope)?;
        if let Value::Namespace { scope: exports } = value {
            let value = self.lookup(exports, &name, self.site(scope, call.callee.span()))?;
            if matches!(value, Some(Value::Function { .. })) {
                return Ok(value);
            }
        }
        Ok(None)
    }
    fn call_count(&self, call: &CallExpression<'_>, min: usize, max: usize, scope: ScopeId) -> EvalResult<()> {
        if call.arguments.len() < min || call.arguments.len() > max {
            let at = self.site(scope, call.span);
            let expected = if min == max {
                min.to_string()
            } else {
                format!("{min} to {max}")
            };
            return Err(self.error(
                at,
                format!(
                    "{}() takes {expected} argument{}, not {}",
                    self.text(self.site(scope, call.callee.span())),
                    if max == 1 { "" } else { "s" },
                    call.arguments.len()
                ),
            ));
        }
        Ok(())
    }
    fn arg(&mut self, call: &'a CallExpression<'a>, index: usize, scope: ScopeId) -> EvalResult<Value> {
        let argument = &call.arguments[index];
        if let Argument::SpreadElement(_) = argument {
            return Err(self.error(
                self.site(scope, argument.span()),
                "SpreadElement has no compile-time value",
            ));
        }
        self.eval(argument.to_expression(), scope)
    }
    fn intrinsic(&mut self, name: &str, call: &'a CallExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, call.span);
        let bare = name.trim_start_matches('$');
        if bare == "obj" {
            self.call_count(call, 1, 1, scope)?;
            let spec = self.arg(call, 0, scope)?;
            let Value::String { value } = spec else {
                return Err(self.error(
                    self.site(scope, call.arguments[0].span()),
                    format!("obj() takes a string, not {}", spec.describe()),
                ));
            };
            return Ok(Value::Object { spec: value });
        }
        self.call_count(call, if bare == "tlkForced" { 2 } else { 1 }, 2, scope)?;
        // Forced text is checked before its id, as it is in authored-source evaluation.
        let forced = if bare == "tlkForced" {
            let value = self.arg(call, 1, scope)?;
            let Value::String { value: text } = value else {
                return Err(self.error(
                    at,
                    format!("tlkForced() takes its text as a string, not {}", value.describe()),
                ));
            };
            Some(text)
        } else {
            None
        };
        let id_value = self.arg(call, 0, scope)?;
        let id = match id_value {
            Value::Int { value, .. } if value >= 0 => value,
            _ => {
                return Err(self.error(
                    self.site(scope, call.arguments[0].span()),
                    format!(
                        "a string reference is a non-negative integer, not {}",
                        id_value.describe()
                    ),
                ));
            }
        };
        if let Some(text) = forced {
            return Ok(Value::Strref {
                r#ref: StringReference::TlkForced { id, text },
            });
        }
        let mut sound = None;
        if call.arguments.len() == 2 {
            let options = self.arg(call, 1, scope)?;
            let options_at = self.site(scope, call.arguments[1].span());
            let Value::Record { fields } = options else {
                return Err(self.error(options_at, format!("{name}() takes its options as an object")));
            };
            for (key, _) in &fields {
                if key != "sound" {
                    return Err(self.error(
                        options_at,
                        format!("{name}() has no option '{key}'; it takes {{ sound }}"),
                    ));
                }
            }
            if let Some((_, value)) = fields.into_iter().find(|(key, _)| key == "sound") {
                let Value::String { value: text } = value else {
                    return Err(self.error(
                        options_at,
                        format!("a sound is a resource name string, not {}", value.describe()),
                    ));
                };
                sound = Some(text);
            }
        }
        Ok(Value::Strref {
            r#ref: if bare == "tra" {
                StringReference::Tra { id, sound }
            } else {
                StringReference::Tlk { id, sound }
            },
        })
    }
    fn math(&mut self, name: &str, call: &'a CallExpression<'a>, scope: ScopeId) -> EvalResult<Value> {
        let at = self.site(scope, call.span);
        if matches!(name, "trunc" | "floor" | "ceil") {
            self.call_count(call, 1, 1, scope)?;
            let argument = call.arguments[0]
                .as_expression()
                .ok_or_else(|| self.error(at, "SpreadElement has no compile-time value"))?;
            if let Expression::BinaryExpression(binary) = unwrap(argument)
                && binary.operator == BinaryOperator::Division
            {
                let left = self.eval(&binary.left, scope)?;
                let right = self.eval(&binary.right, scope)?;
                let a = self.integer(&left, self.site(scope, binary.left.span()))?;
                let b = self.integer(&right, self.site(scope, binary.right.span()))?;
                if b == 0 {
                    return Err(self.error(self.site(scope, binary.span), "division by zero"));
                }
                let quotient = f64::from(a) / f64::from(b);
                return self.checked(
                    match name {
                        "trunc" => quotient.trunc(),
                        "floor" => quotient.floor(),
                        _ => quotient.ceil(),
                    },
                    at,
                );
            }
            let value = self.eval(argument, scope)?;
            return Ok(Value::int(self.integer(&value, self.site(scope, argument.span()))?));
        }
        if name == "abs" {
            self.call_count(call, 1, 1, scope)?;
            let value = self.arg(call, 0, scope)?;
            return self.checked(
                f64::from(self.integer(&value, self.site(scope, call.arguments[0].span()))?).abs(),
                at,
            );
        }
        if matches!(name, "min" | "max") {
            if call.arguments.is_empty() {
                return Err(self.error(at, format!("Math.{name}() needs at least one argument")));
            }
            let mut values = Vec::new();
            for i in 0..call.arguments.len() {
                let value = self.arg(call, i, scope)?;
                values.push(self.integer(&value, self.site(scope, call.arguments[i].span()))?);
            }
            let value = if name == "min" {
                values.into_iter().min()
            } else {
                values.into_iter().max()
            };
            return value
                .map(Value::int)
                .ok_or_else(|| self.error(at, "Math call has no arguments"));
        }
        Err(self.error(at, format!("Math.{name}() is not supported at compile time")))
    }
    pub fn bind_arguments(
        &mut self,
        value: &Value,
        call: &'a CallExpression<'a>,
        caller: ScopeId,
    ) -> EvalResult<(ScopeId, FunctionAt<'a>)> {
        let Value::Function {
            name,
            function,
            closure,
        } = value
        else {
            return Err(self.error(self.site(caller, call.span), "a helper must be a function"));
        };
        let function = self.functions[*function];
        let at = self.site(caller, call.span);
        let body = self.scope(Some(*closure), function.module);
        if call
            .arguments
            .iter()
            .any(|arg| matches!(arg, Argument::SpreadElement(_)))
        {
            return Err(self.error(
                at,
                "a spread argument is not supported in a call to a function the source declares",
            ));
        }
        let params = &function.node.params;
        if call.arguments.len() > params.items.len() + usize::from(params.rest.is_some()) {
            return Err(self.error(
                at,
                format!(
                    "'{name}' takes {} arguments, not {}",
                    params.items.len() + usize::from(params.rest.is_some()),
                    call.arguments.len()
                ),
            ));
        }
        for (i, parameter) in params.items.iter().enumerate() {
            let BindingPattern::BindingIdentifier(id) = &parameter.pattern else {
                return Err(self.error(
                    Site {
                        module: function.module,
                        span: parameter.span,
                    },
                    "a destructured parameter is not supported",
                ));
            };
            if i < call.arguments.len() {
                let value = self.arg(call, i, caller)?;
                self.bind(body, id.name.as_str(), value);
            } else if let Some(initializer) = &parameter.initializer {
                self.scopes[body].bindings.insert(
                    id.name.to_string(),
                    Binding::Pending(ExpressionAt {
                        expression: initializer,
                    }),
                );
            } else {
                return Err(self.error(at, format!("'{name}' needs an argument for '{}'", id.name)));
            }
        }
        if let Some(rest) = &params.rest {
            return Err(self.error(
                Site {
                    module: function.module,
                    span: rest.span,
                },
                "a rest parameter is not supported",
            ));
        }
        Ok((body, function))
    }
    pub fn value_body(
        &mut self,
        value: &Value,
        call: &'a CallExpression<'a>,
        caller: ScopeId,
    ) -> EvalResult<(&'a Expression<'a>, ScopeId)> {
        let (scope, function) = self.bind_arguments(value, call, caller)?;
        let statements = function
            .node
            .body
            .as_ref()
            .map_or(&[][..], |body| body.statements.as_slice());
        if let Some((Statement::ReturnStatement(returned), leading)) = statements.split_last()
            && (self.bundled
                || function
                    .node
                    .body
                    .as_ref()
                    .is_none_or(|body| body.directives.is_empty()))
            && let Some(result) = &returned.argument
            && leading.iter().all(|s| matches!(s, Statement::VariableDeclaration(_)))
        {
            self.declare(scope, leading)?;
            return Ok((result, scope));
        }
        let Value::Function { name, .. } = value else {
            unreachable!("bind_arguments validated the function")
        };
        Err(self.error(
            self.site(caller, call.span),
            format!(
                "'{name}' is called for its value, so its body must be constants followed by one return of a value"
            ),
        ))
    }
}

pub(crate) fn call_expression<'a>(expression: &'a Expression<'a>) -> Option<&'a CallExpression<'a>> {
    match expression {
        Expression::CallExpression(call) => Some(call),
        Expression::ChainExpression(chain) => match &chain.expression {
            ChainElement::CallExpression(call) => Some(call),
            _ => None,
        },
        _ => None,
    }
}
pub(crate) fn intrinsic(name: &str) -> bool {
    matches!(name, "obj" | "$obj" | "tra" | "$tra" | "tlk" | "$tlk" | "tlkForced")
}
pub(crate) fn unwrap<'a>(mut expression: &'a Expression<'a>) -> &'a Expression<'a> {
    loop {
        expression = match expression {
            Expression::ParenthesizedExpression(e) => &e.expression,
            Expression::TSAsExpression(e) => &e.expression,
            Expression::TSSatisfiesExpression(e) => &e.expression,
            Expression::TSNonNullExpression(e) => &e.expression,
            Expression::TSTypeAssertion(e) => &e.expression,
            _ => return expression,
        }
    }
}
fn set_field(fields: &mut Vec<(String, Value)>, name: String, value: Value) {
    if let Some((_, old)) = fields.iter_mut().find(|(key, _)| key == &name) {
        *old = value;
    } else {
        fields.push((name, value));
    }
}
fn number(value: f64) -> String {
    value.to_js_string().to_string()
}
pub(crate) fn expression_kind(e: &Expression<'_>) -> &'static str {
    match e {
        Expression::StringLiteral(_) => "StringLiteral",
        Expression::NumericLiteral(_) => "NumericLiteral",
        Expression::BooleanLiteral(value) => {
            if value.value {
                "TrueKeyword"
            } else {
                "FalseKeyword"
            }
        }
        Expression::Identifier(_) => "Identifier",
        Expression::TemplateLiteral(template) => {
            if template.expressions.is_empty() {
                "NoSubstitutionTemplateLiteral"
            } else {
                "TemplateExpression"
            }
        }
        Expression::UnaryExpression(unary) => match unary.operator.as_str() {
            "typeof" => "TypeOfExpression",
            "void" => "VoidExpression",
            "delete" => "DeleteExpression",
            _ => "PrefixUnaryExpression",
        },
        Expression::ThisExpression(_) => "ThisKeyword",
        Expression::Super(_) => "SuperKeyword",
        Expression::ImportMeta(_) | Expression::NewTarget(_) => "MetaProperty",
        Expression::TaggedTemplateExpression(_) => "TaggedTemplateExpression",
        Expression::YieldExpression(_) => "YieldExpression",
        Expression::ClassExpression(_) => "ClassExpression",
        Expression::ParenthesizedExpression(_) => "ParenthesizedExpression",
        Expression::TSAsExpression(_) => "AsExpression",
        Expression::TSSatisfiesExpression(_) => "SatisfiesExpression",
        Expression::TSNonNullExpression(_) => "NonNullExpression",
        Expression::TSTypeAssertion(_) => "TypeAssertionExpression",
        Expression::ArrayExpression(_) => "ArrayLiteralExpression",
        Expression::ObjectExpression(_) => "ObjectLiteralExpression",
        Expression::StaticMemberExpression(_) => "PropertyAccessExpression",
        Expression::ComputedMemberExpression(_) => "ElementAccessExpression",
        Expression::ConditionalExpression(_) => "ConditionalExpression",
        Expression::BinaryExpression(_) | Expression::LogicalExpression(_) | Expression::AssignmentExpression(_) => {
            "BinaryExpression"
        }
        Expression::NewExpression(_) => "NewExpression",
        Expression::NullLiteral(_) => "NullKeyword",
        Expression::ArrowFunctionExpression(_) => "ArrowFunction",
        Expression::FunctionExpression(_) => "FunctionExpression",
        Expression::AwaitExpression(_) => "AwaitExpression",
        Expression::RegExpLiteral(_) => "RegularExpressionLiteral",
        Expression::BigIntLiteral(_) => "BigIntLiteral",
        Expression::SequenceExpression(_) => "BinaryExpression",
        Expression::ChainExpression(_) => "PropertyAccessExpression",
        _ => "Expression",
    }
}
