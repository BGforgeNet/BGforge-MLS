//! Unmodified TD source and dialog content with surgical edit anchors.
#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "the source view projects only recognized dialog syntax"
)]
use crate::{LineIndex, SourceSpan, dialog::*};
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_syntax::scope::ScopeFlags;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
pub mod wire;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionSource {
    pub text: String,
    pub range: SourceSpan,
}
pub type SourceTrigger = Trigger<Predicate<ExpressionSource>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTransition {
    pub content: Transition<String, (), String>,
    pub line: u32,
    pub range: SourceSpan,
    pub target_range: Option<SourceSpan>,
    pub target_call_range: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceState {
    pub content: State<ExpressionSource, SourceTrigger, SourceTransition>,
    pub range: SourceSpan,
    pub name_range: SourceSpan,
    pub enclosing_if_range: Option<SourceSpan>,
    pub forward_decl_range: Option<SourceSpan>,
    pub faithful: bool,
    pub line: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBlock {
    pub kind: BlockKind,
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Begin,
    Append,
    Chain,
    Interject,
    Extend,
    Replace,
    Modify,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateReference {
    List {
        name: String,
        range: SourceSpan,
    },
    Entry {
        name: String,
        range: SourceSpan,
        call_range: SourceSpan,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wiring {
    pub refs: Vec<StateReference>,
    pub list_insert: Option<(u32, String)>,
    pub new_function_anchor: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceDialog {
    pub text: String,
    pub states: Vec<SourceState>,
    pub blocks: Vec<SourceBlock>,
    pub wiring: Wiring,
}

/// Syntax recovery never supplies edit anchors. Invalid source returns an empty view.
pub fn parse_td_source(text: &str) -> SourceDialog {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, SourceType::ts())
        .with_options(ParseOptions {
            allow_return_outside_function: true,
            ..ParseOptions::default()
        })
        .parse();
    let mut model = SourceDialog {
        text: text.into(),
        ..SourceDialog::default()
    };
    if !parsed.diagnostics.is_empty() {
        return model;
    }
    let mut collector = Collector {
        text,
        index: SourceIndex::new(text),
        conditions: Vec::new(),
        declares: BTreeMap::new(),
        declaration_ranges: BTreeMap::new(),
        enclosing_if: BTreeMap::new(),
        model,
    };
    collector.visit_program(&parsed.program);
    model = collector.model;
    for state in &mut model.states {
        state.forward_decl_range = collector.declares.get(&state.content.label).copied();
    }
    let names = model.states.iter().map(|s| s.content.label.clone()).collect();
    let mut wiring = WireCollector {
        index: LineIndex::new(text),
        names,
        functions: 0,
        root_anchor: None,
        wiring: Wiring::default(),
    };
    wiring.visit_program(&parsed.program);
    model.wiring = wiring.wiring;
    model
}

struct Collector<'s> {
    text: &'s str,
    index: SourceIndex<'s>,
    conditions: Vec<Predicate<ExpressionSource>>,
    declares: BTreeMap<String, SourceSpan>,
    declaration_ranges: BTreeMap<u32, Span>,
    enclosing_if: BTreeMap<u32, Span>,
    model: SourceDialog,
}
impl Collector<'_> {
    fn expression(&self, node: &Expression<'_>) -> ExpressionSource {
        let span = node.span();
        ExpressionSource {
            text: expression_text(self.text, node).into(),
            range: self.index.span(span.start, span.end),
        }
    }
}
impl<'a> Visit<'a> for Collector<'_> {
    fn visit_export_declaration(&mut self, node: &ExportDeclaration<'a>) {
        if let Declaration::FunctionDeclaration(function) = &node.declaration {
            self.declaration_ranges.insert(function.span.start, node.span);
        }
        walk::walk_export_declaration(self, node);
    }
    fn visit_export_default_declaration(&mut self, node: &ExportDefaultDeclaration<'a>) {
        if let ExportDefaultDeclarationKind::FunctionDeclaration(function) = &node.declaration {
            self.declaration_ranges.insert(function.span.start, node.span);
        }
        walk::walk_export_default_declaration(self, node);
    }
    fn visit_if_statement(&mut self, node: &IfStatement<'a>) {
        self.visit_expression(&node.test);
        if node.alternate.is_none()
            && let Statement::BlockStatement(block) = &node.consequent
        {
            let meaningful: Vec<_> = block
                .body
                .iter()
                .filter(|s| !matches!(s, Statement::EmptyStatement(_)))
                .collect();
            if let [Statement::FunctionDeclaration(function)] = meaningful.as_slice() {
                self.enclosing_if.insert(function.span.start, node.span);
            }
        }
        self.conditions.push(Predicate {
            call: self.expression(&node.test),
            negated: false,
        });
        self.visit_statement(&node.consequent);
        if let Some(alternate) = &node.alternate {
            if let Some(condition) = self.conditions.last_mut() {
                condition.negated = true;
            }
            self.visit_statement(alternate);
        }
        self.conditions.pop();
    }
    fn visit_function(&mut self, node: &Function<'a>, flags: ScopeFlags) {
        let declaration = matches!(
            node.r#type,
            FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
        );
        if declaration
            && let Some(id) = &node.id
            && node.params.items.is_empty()
            && node.params.rest.is_none()
            && node.this_param.is_none()
        {
            let span = self
                .declaration_ranges
                .get(&node.span.start)
                .copied()
                .unwrap_or(node.span);
            let range = self.index.span(span.start, span.end);
            if let Some(body) = &node.body {
                let mut state = SourceState {
                    content: State {
                        label: id.name.to_string(),
                        trigger: Trigger(self.conditions.iter().cloned().map(|p| vec![p]).collect()),
                        ..State::default()
                    },
                    range,
                    name_range: self.index.span(id.span.start, id.span.end),
                    enclosing_if_range: self
                        .enclosing_if
                        .get(&node.span.start)
                        .map(|s| self.index.span(s.start, s.end)),
                    forward_decl_range: None,
                    faithful: true,
                    line: self.index.line(span.start),
                };
                let mut body_parser = Body {
                    text: self.text,
                    index: &self.index,
                    state: &mut state,
                    pending: Pending::default(),
                };
                body_parser.statements(&body.statements);
                self.model.states.push(state);
            } else {
                self.declares.insert(id.name.to_string(), range);
            }
        }
        walk::walk_function(self, node, flags);
    }
    fn visit_program(&mut self, node: &Program<'a>) {
        // Only direct variable declarations participate in file-name substitution.
        let mut consts = BTreeMap::new();
        for statement in &node.body {
            let declaration = match statement {
                Statement::VariableDeclaration(v) => Some(v.as_ref()),
                Statement::ExportDeclaration(e) => match &e.declaration {
                    Declaration::VariableDeclaration(v) => Some(v.as_ref()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(declaration) = declaration {
                for item in &declaration.declarations {
                    if let Some(Expression::StringLiteral(value)) = &item.init {
                        let name = if let BindingPattern::BindingIdentifier(id) = &item.id {
                            id.name.to_string()
                        } else {
                            raw(self.text, item.id.span()).into()
                        };
                        consts.insert(name, value.value.to_string());
                    }
                }
            }
        }
        let mut blocks = BlockCollector {
            text: self.text,
            index: &self.index,
            consts,
            blocks: Vec::new(),
        };
        blocks.visit_program(node);
        self.model.blocks = blocks.blocks;
        walk::walk_program(self, node);
    }
}

fn raw(text: &str, span: Span) -> &str {
    &text[span.start as usize..span.end as usize]
}
struct SourceIndex<'s> {
    positions: LineIndex<'s>,
    newlines: Vec<u32>,
}
impl<'s> SourceIndex<'s> {
    fn new(text: &'s str) -> Self {
        Self {
            positions: LineIndex::new(text),
            newlines: text
                .bytes()
                .enumerate()
                .filter_map(|(i, b)| (b == b'\n').then_some(i as u32))
                .collect(),
        }
    }
    fn span(&self, start: u32, end: u32) -> SourceSpan {
        self.positions.span(start, end)
    }
    fn line(&self, offset: u32) -> u32 {
        self.newlines.partition_point(|p| *p < offset) as u32 + 1
    }
}
fn expression_text<'a>(text: &'a str, expression: &'a Expression<'_>) -> &'a str {
    if let Expression::Identifier(id) = expression {
        id.name.as_str()
    } else {
        raw(text, expression.span())
    }
}
fn argument_text<'a>(text: &'a str, argument: &'a Argument<'_>) -> &'a str {
    if let Argument::Identifier(id) = argument {
        id.name.as_str()
    } else {
        raw(text, argument.span())
    }
}
fn strip_quotes(text: &str) -> String {
    let unquoted = text.strip_prefix(['\'', '"', '`']).unwrap_or(text);
    unquoted.strip_suffix(['\'', '"', '`']).unwrap_or(unquoted).into()
}
fn method<'a>(call: &'a CallExpression<'_>) -> Option<&'a str> {
    match &call.callee {
        Expression::Identifier(id) => Some(id.name.as_str()),
        Expression::StaticMemberExpression(member) => Some(member.property.name.as_str()),
        _ => None,
    }
}
fn arg(call: &CallExpression<'_>, index: usize) -> Option<Span> {
    call.arguments.get(index).map(GetSpan::span)
}
fn tra_text(text: &str, argument: &Argument<'_>) -> Option<String> {
    let call = match argument {
        Argument::CallExpression(c) => Some(c.as_ref()),
        Argument::ChainExpression(chain) => match &chain.expression {
            ChainElement::CallExpression(c) => Some(c.as_ref()),
            _ => None,
        },
        _ => None,
    };
    if let Some(call) = call
        && method(call) == Some("tra")
    {
        return call.arguments.first().map(|a| format!("@{}", argument_text(text, a)));
    }
    Some(argument_text(text, argument).into())
}

#[derive(Default)]
struct Pending {
    reply: Option<String>,
    action: Option<String>,
    start: Option<u32>,
    line: Option<u32>,
}
struct Body<'s, 'i> {
    text: &'s str,
    index: &'i SourceIndex<'s>,
    state: &'i mut SourceState,
    pending: Pending,
}
impl Body<'_, '_> {
    fn statements(&mut self, statements: &[Statement<'_>]) {
        for statement in statements {
            self.statement(statement);
        }
    }
    fn statement(&mut self, statement: &Statement<'_>) {
        match statement {
            Statement::IfStatement(node) => {
                self.state.faithful = false;
                self.branch(&node.consequent);
                if let Some(alternate) = &node.alternate {
                    self.branch(alternate);
                }
            }
            Statement::ExpressionStatement(node) => self.chain(&node.expression, node.span),
            _ => {}
        }
    }
    fn branch(&mut self, statement: &Statement<'_>) {
        if let Statement::BlockStatement(block) = statement {
            self.statements(&block.body);
        } else {
            self.statement(statement);
        }
    }
    fn chain(&mut self, expression: &Expression<'_>, statement: Span) {
        let call = match expression {
            Expression::CallExpression(c) => Some(c.as_ref()),
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::CallExpression(c) => Some(c.as_ref()),
                _ => None,
            },
            _ => None,
        };
        if let Some(call) = call {
            if let Expression::StaticMemberExpression(member) = &call.callee {
                self.chain(&member.object, statement);
            }
            self.call(call, statement);
        }
    }
    fn call(&mut self, call: &CallExpression<'_>, statement: Span) {
        let name = method(call);
        let first = arg(call, 0);
        match name {
            Some("say") => {
                if let Some(text) = call.arguments.first().and_then(|a| tra_text(self.text, a)) {
                    self.state.content.texts.push(ExpressionSource {
                        text,
                        range: self.index.span(call.span.start, call.span.end),
                    });
                }
            }
            Some("reply") => {
                self.pending.reply = call.arguments.first().and_then(|a| tra_text(self.text, a));
                self.pending.start.get_or_insert(statement.start);
                self.pending.line = Some(self.index.line(call.span.start));
            }
            Some("action") => {
                self.pending.action = Some(strip_quotes(
                    call.arguments.first().map_or("", |a| argument_text(self.text, a)),
                ));
            }
            Some("goTo" | "exit" | "extern") => {
                let (destination, target) = match name {
                    Some("goTo") => match first {
                        Some(s) => (
                            Destination::Local(argument_text(self.text, &call.arguments[0]).into()),
                            Some(s),
                        ),
                        None => return,
                    },
                    Some("exit") => (Destination::Exit, None),
                    _ => match (first, arg(call, 1)) {
                        (Some(_), Some(label)) => (
                            Destination::External {
                                dialog: strip_quotes(argument_text(self.text, &call.arguments[0])),
                                state: argument_text(self.text, &call.arguments[1]).into(),
                                if_exists: false,
                            },
                            Some(label),
                        ),
                        _ => return,
                    },
                };
                let start = match &call.callee {
                    Expression::StaticMemberExpression(m) => m.property.span.start,
                    _ => call.span.start,
                };
                let pending = std::mem::take(&mut self.pending);
                self.state.content.transitions.push(SourceTransition {
                    content: Transition {
                        destination,
                        reply: pending.reply,
                        actions: pending.action.into_iter().collect(),
                        ..Transition::default()
                    },
                    line: pending.line.unwrap_or_else(|| self.index.line(call.span.start)),
                    range: self.index.span(pending.start.unwrap_or(statement.start), statement.end),
                    target_range: target.map(|s| self.index.span(s.start, s.end)),
                    target_call_range: self.index.span(start, call.span.end),
                });
            }
            _ => {}
        }
    }
}

struct BlockCollector<'s, 'i> {
    text: &'s str,
    index: &'i SourceIndex<'s>,
    consts: BTreeMap<String, String>,
    blocks: Vec<SourceBlock>,
}
impl<'a> Visit<'a> for BlockCollector<'_, '_> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        let kind = match method(call) {
            Some("begin") => Some(BlockKind::Begin),
            Some("append" | "appendEarly") => Some(BlockKind::Append),
            Some("chain") => Some(BlockKind::Chain),
            Some("interject" | "interjectBottom") => Some(BlockKind::Interject),
            Some("extendTop" | "extendBottom") => Some(BlockKind::Extend),
            Some("replaceState") => Some(BlockKind::Replace),
            Some("replaceSay") => Some(BlockKind::Modify),
            _ => None,
        };
        if let Some(kind) = kind {
            let file = match call.arguments.first() {
                Some(Argument::StringLiteral(s)) => s.value.to_string(),
                Some(Argument::Identifier(id)) => self
                    .consts
                    .get(id.name.as_str())
                    .cloned()
                    .unwrap_or_else(|| id.name.to_string()),
                Some(argument) => strip_quotes(raw(self.text, argument.span())),
                None => "dialog".into(),
            };
            self.blocks.push(SourceBlock {
                kind,
                file,
                line: self.index.line(call.span.start),
            });
        }
        walk::walk_call_expression(self, call);
    }
}

struct WireCollector<'s> {
    index: LineIndex<'s>,
    names: BTreeSet<String>,
    functions: usize,
    root_anchor: Option<u32>,
    wiring: Wiring,
}
impl<'a> Visit<'a> for WireCollector<'_> {
    fn visit_statement(&mut self, statement: &Statement<'a>) {
        let old = self.root_anchor;
        self.root_anchor.get_or_insert(statement.span().start);
        walk::walk_statement(self, statement);
        self.root_anchor = old;
    }
    fn visit_function(&mut self, node: &Function<'a>, flags: ScopeFlags) {
        let is_declaration = matches!(
            node.r#type,
            FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
        );
        self.functions += usize::from(is_declaration);
        walk::walk_function(self, node, flags);
        self.functions -= usize::from(is_declaration);
    }
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        match method(call) {
            Some("goTo") if self.functions == 0 => {
                if let Some(Argument::Identifier(id)) = call.arguments.first()
                    && self.names.contains(id.name.as_str())
                {
                    self.wiring.refs.push(StateReference::Entry {
                        name: id.name.to_string(),
                        range: self.index.span(id.span.start, id.span.end),
                        call_range: self.index.span(call.span.start, call.span.end),
                    });
                }
            }
            Some("begin" | "append" | "appendEarly") => {
                let (elements, close): (Vec<(&str, Span)>, u32) =
                    if let Some(Argument::ArrayExpression(array)) = call.arguments.get(1) {
                        (
                            array
                                .elements
                                .iter()
                                .filter_map(|e| {
                                    if let ArrayExpressionElement::Identifier(id) = e {
                                        Some((id.name.as_str(), id.span))
                                    } else {
                                        None
                                    }
                                })
                                .collect(),
                            array.span.end - 1,
                        )
                    } else {
                        (
                            call.arguments
                                .iter()
                                .skip(1)
                                .filter_map(|a| {
                                    if let Argument::Identifier(id) = a {
                                        Some((id.name.as_str(), id.span))
                                    } else {
                                        None
                                    }
                                })
                                .collect(),
                            call.span.end - 1,
                        )
                    };
                for (name, element) in &elements {
                    if self.names.contains(*name) {
                        self.wiring.refs.push(StateReference::List {
                            name: (*name).into(),
                            range: self.index.span(element.start, element.end),
                        });
                    }
                }
                if self.wiring.list_insert.is_none() {
                    self.wiring.list_insert = Some(
                        elements
                            .last()
                            .map_or((close, String::new()), |(_, s)| (s.end, ", ".into())),
                    );
                    self.wiring.new_function_anchor = self.root_anchor.or(Some(call.span.start));
                }
            }
            _ => {}
        }
        walk::walk_call_expression(self, call);
    }
}
