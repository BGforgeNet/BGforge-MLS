//! The front end: parses a mod and the modules it imports with oxc, resolves names and types, type-checks every
//! expression and lowers it to the IR. Function and method bodies are compiled when the program first reaches
//! them, so a construct outside the subset in a member nothing calls costs nothing; one that is reached is a
//! positioned error.
//!
//! Modules are of two kinds. A source module (the mod, the generated API) is compiled. A host module (the core
//! binding, the mod host, the WeiDU helpers) is read for its declarations only: its interfaces and classes with
//! methods become host object types, its exported functions host functions, its other interfaces plain shapes.
//! Every host member the program reaches is named in [`ir::Program::host`] as `<prefix>.<owner>.<member>` or
//! `<prefix>.<function>`, for the host to bind.

// The front end accepts the subset and refuses everything else, so a match over the AST or over the front end's own
// types ends in one refusal or pass-through arm; a variant added later lands there and fails to compile a mod.
#![expect(clippy::wildcard_enum_match_arm, reason = "every form outside the subset is one arm")]

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrowFunctionBody, AssignmentOperator, AssignmentTarget, BinaryOperator,
    BindingPattern, ChainElement, Class, ClassElement, Declaration, ExportDefaultDeclarationKind, Expression,
    ForStatementInit, ForStatementLeft, FormalParameters, Function, ImportDeclarationSpecifier, LogicalOperator,
    MethodDefinitionKind, ModuleExportName, ObjectPropertyKind, PropertyKey, SimpleAssignmentTarget, Statement,
    TSInterfaceDeclaration, TSLiteral, TSSignature, TSTupleElement, TSType, TSTypeAliasDeclaration, TSTypeName,
    TSTypeOperatorOperator, UnaryOperator, UpdateOperator, VariableDeclarationKind, VariableDeclarator,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};

use crate::ir::{self, BinOp, Builtin, Expr, Item, Part, Pattern, Stmt, Target, UnOp, Var};
use crate::ty::{Shape, Sig, Ty, assignable};
use crate::value::Value;

/// A positioned compile error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}: {}", self.path, self.line, self.column, self.message)
    }
}

/// A module the engine implements: its path and the prefix its members are named by.
#[derive(Debug, Clone)]
pub struct HostModule {
    pub path: PathBuf,
    pub prefix: String,
}

/// What a compile is given: the mod, the generated API module, and the host modules.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub entry: PathBuf,
    pub api: PathBuf,
    pub hosts: Vec<HostModule>,
}

/// A failure inside the lowering of one construct: its span and message, and the module the span is in when that
/// is not the one being compiled.
#[derive(Debug, Clone)]
struct Fail {
    module: Option<usize>,
    span: Span,
    message: String,
}

type Lower<T> = Result<T, Fail>;

fn fail<T>(span: Span, message: impl Into<String>) -> Lower<T> {
    Err(Fail {
        module: None,
        span,
        message: message.into(),
    })
}

/// Places a failure in `module` unless an inner step already placed it.
const AFTER_OPTIONAL: &str = "a member access or call after `?.` in the same chain is outside the subset";

/// Whether `e` holds a `?.` link of its own chain. `?.` short-circuits only its own link here, while JavaScript
/// skips the rest of the chain, so a later link would fail on `undefined` at run time.
fn after_optional(e: &Expression<'_>) -> bool {
    match e {
        Expression::StaticMemberExpression(m) => m.optional || after_optional(&m.object),
        Expression::ComputedMemberExpression(m) => m.optional || after_optional(&m.object),
        Expression::CallExpression(c) => c.optional || after_optional(&c.callee),
        _ => false,
    }
}

/// The construct a refused expression is, for its diagnostic.
fn expression_kind(e: &Expression<'_>) -> &'static str {
    match e {
        Expression::RegExpLiteral(_) => "a regular expression literal",
        Expression::BigIntLiteral(_) => "a bigint literal",
        Expression::AwaitExpression(_) => "await",
        Expression::YieldExpression(_) => "yield",
        Expression::SequenceExpression(_) => "a comma sequence",
        Expression::TaggedTemplateExpression(_) => "a tagged template",
        Expression::ClassExpression(_) => "a class expression",
        Expression::FunctionExpression(_) => "a function expression",
        Expression::ImportExpression(_) | Expression::ImportMeta(_) => "a dynamic import",
        Expression::Super(_) => "super",
        Expression::PrivateInExpression(_) | Expression::PrivateFieldExpression(_) => "a private name",
        _ => "this expression form",
    }
}

/// The construct a refused statement is, for its diagnostic.
fn statement_kind(s: &Statement<'_>) -> &'static str {
    match s {
        Statement::WhileStatement(_) => "while",
        Statement::DoWhileStatement(_) => "do-while",
        Statement::ForInStatement(_) => "for-in",
        Statement::WithStatement(_) => "with",
        Statement::DebuggerStatement(_) => "debugger",
        Statement::TSEnumDeclaration(_) => "an enum",
        Statement::TSNamespaceDeclaration(_) | Statement::TSExternalModuleDeclaration(_) => "a namespace",
        _ => "this statement form",
    }
}

/// Refuses a generator or async function before its signature is read, so the refusal names the construct rather
/// than its `Generator` return type or a missing annotation.
fn plain_function(f: &Function<'_>) -> Lower<()> {
    if f.generator || f.r#async {
        return fail(f.span, "generator and async functions are outside the subset");
    }
    Ok(())
}

fn within(module: usize) -> impl Fn(Fail) -> Fail {
    move |f| Fail {
        module: f.module.or(Some(module)),
        ..f
    }
}

#[derive(Clone, Copy)]
enum Decl<'a> {
    /// `name` is `default` for a default import and `*` for a namespace import; `at` is the import statement.
    Import {
        specifier: &'a str,
        name: &'a str,
        at: Span,
    },
    Function(&'a Function<'a>),
    Class(&'a Class<'a>),
    Interface(&'a TSInterfaceDeclaration<'a>),
    Alias(&'a TSTypeAliasDeclaration<'a>),
    Const(&'a VariableDeclarator<'a>),
}

struct Module<'a> {
    path: PathBuf,
    source: &'a str,
    host: Option<String>,
    decls: HashMap<String, Decl<'a>>,
    default_export: Option<&'a Function<'a>>,
    /// Top-level constants in source order, for the initialization.
    consts: Vec<&'a VariableDeclarator<'a>>,
}

impl Module<'_> {
    fn position(&self, offset: u32) -> (usize, usize) {
        let before = &self.source[..(offset as usize).min(self.source.len())];
        let line = before.matches('\n').count() + 1;
        let column = before.rfind('\n').map_or(before.len(), |nl| before.len() - nl - 1) + 1;
        (line, column)
    }
}

#[derive(Clone)]
enum Member<'a> {
    Field {
        slot: u32,
        ty: Ty,
    },
    Method {
        ast: &'a Function<'a>,
        sig: Rc<Sig>,
    },
    Accessor {
        ty: Ty,
        get: Option<&'a Function<'a>>,
        set: Option<&'a Function<'a>>,
    },
    /// A static method: declared, and refused where the program calls it.
    Static,
    /// A member whose declared types are outside the subset: the failure, raised where the program uses it.
    Unavailable(Fail),
}

struct ClassInfo<'a> {
    name: String,
    module: usize,
    parent: Option<usize>,
    members: HashMap<String, Member<'a>>,
    field_count: u32,
    ast: &'a Class<'a>,
}

#[derive(Clone)]
enum HostMember {
    Method(Rc<Sig>),
    Prop(Ty),
}

struct HostType {
    name: String,
    prefix: String,
    members: HashMap<String, HostMember>,
}

/// One piece of code waiting to be compiled into a function slot.
enum Pending<'a> {
    Body {
        module: usize,
        ast: &'a Function<'a>,
        this: Option<Ty>,
        sig: Rc<Sig>,
    },
    Initializers {
        class: usize,
    },
    Init,
}

/// A local variable: its frame slot, type and whether it may be assigned.
#[derive(Clone)]
struct Local {
    slot: u32,
    ty: Ty,
    mutable: bool,
}

struct FnCtx {
    module: usize,
    scopes: Vec<HashMap<String, Local>>,
    slots: u32,
    this: Option<Ty>,
    /// The declared return type, or `None` while an arrow's is inferred.
    ret: Option<Ty>,
    inferred: Option<Ty>,
}

impl FnCtx {
    fn new(module: usize, this: Option<Ty>, ret: Option<Ty>) -> Self {
        Self {
            module,
            scopes: vec![HashMap::new()],
            slots: 0,
            this,
            ret,
            inferred: None,
        }
    }

    fn slot(&mut self) -> u32 {
        self.slots += 1;
        self.slots - 1
    }

    fn declare(&mut self, name: &str, ty: Ty, mutable: bool) -> u32 {
        let slot = self.slot();
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_owned(), Local { slot, ty, mutable });
        }
        slot
    }
}

/// How a name resolves where it is used.
enum Name<'a> {
    Local(Var, Local),
    Global(u32, Ty),
    Function(usize, &'a Function<'a>),
    Class(usize),
    HostFunction(String, Rc<Sig>),
    Undefined,
}

struct Compiler<'a> {
    allocator: &'a Allocator,
    inputs: Inputs,
    modules: Vec<Module<'a>>,
    by_path: HashMap<PathBuf, usize>,
    classes: Vec<ClassInfo<'a>>,
    class_ids: HashMap<(usize, String), usize>,
    host_types: Vec<HostType>,
    host_type_ids: HashMap<(usize, String), usize>,
    host_names: Vec<String>,
    host_ids: HashMap<String, usize>,
    globals: HashMap<(usize, String), (u32, Ty)>,
    global_count: u32,
    functions: Vec<Option<ir::Function>>,
    function_ids: HashMap<(usize, usize), usize>,
    pending: Vec<(usize, Pending<'a>)>,
    diagnostics: Vec<Diagnostic>,
    stack: Vec<FnCtx>,
    class_ir: Vec<ir::Class>,
}

fn key_name(key: &PropertyKey<'_>) -> Option<String> {
    key.static_name().map(|n| n.into_owned())
}

fn binding_name<'a>(pattern: &BindingPattern<'a>) -> Option<&'a str> {
    match pattern {
        BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
        BindingPattern::ObjectPattern(_) | BindingPattern::ArrayPattern(_) | BindingPattern::AssignmentPattern(_) => {
            None
        }
    }
}

impl<'a> Compiler<'a> {
    fn new(allocator: &'a Allocator, inputs: Inputs) -> Self {
        Self {
            allocator,
            inputs,
            modules: Vec::new(),
            by_path: HashMap::new(),
            classes: Vec::new(),
            class_ids: HashMap::new(),
            host_types: Vec::new(),
            host_type_ids: HashMap::new(),
            host_names: Vec::new(),
            host_ids: HashMap::new(),
            globals: HashMap::new(),
            global_count: 0,
            functions: Vec::new(),
            function_ids: HashMap::new(),
            pending: Vec::new(),
            diagnostics: Vec::new(),
            stack: Vec::new(),
            class_ir: Vec::new(),
        }
    }

    fn diagnostic(&self, module: usize, span: Span, message: impl Into<String>) -> Diagnostic {
        let m = &self.modules[module];
        let (line, column) = m.position(span.start);
        Diagnostic {
            path: m.path.display().to_string(),
            line,
            column,
            message: message.into(),
        }
    }

    fn report(&mut self, module: usize, f: Fail) {
        let d = self.diagnostic(f.module.unwrap_or(module), f.span, f.message);
        self.diagnostics.push(d);
    }

    // ---- modules -------------------------------------------------------------------------------------------

    fn load(&mut self, path: &Path) -> Result<usize, String> {
        let path = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(&id) = self.by_path.get(&path) {
            return Ok(id);
        }
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let source: &'a str = self.allocator.alloc_str(&text);
        let parsed = Parser::new(self.allocator, source, SourceType::ts()).parse();
        if let Some(first) = parsed.diagnostics.first() {
            return Err(format!("{}: {first}", path.display()));
        }
        let program = self.allocator.alloc(parsed.program);
        let host = self
            .inputs
            .hosts
            .iter()
            .find(|h| h.path.canonicalize().is_ok_and(|p| p == path))
            .map(|h| h.prefix.clone());
        let mut module = Module {
            path: path.clone(),
            source,
            host,
            decls: HashMap::new(),
            default_export: None,
            consts: Vec::new(),
        };
        for stmt in &program.body {
            Self::collect(stmt, &mut module);
        }
        let id = self.modules.len();
        self.modules.push(module);
        self.by_path.insert(path, id);
        Ok(id)
    }

    fn collect_declaration(decl: &'a Declaration<'a>, module: &mut Module<'a>) {
        match decl {
            Declaration::FunctionDeclaration(f) => {
                if let Some(name) = f.name() {
                    module.decls.insert(name.as_str().to_owned(), Decl::Function(f));
                }
            }
            Declaration::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    module.decls.insert(id.name.as_str().to_owned(), Decl::Class(c));
                }
            }
            Declaration::TSInterfaceDeclaration(i) => {
                module.decls.insert(i.id.name.as_str().to_owned(), Decl::Interface(i));
            }
            Declaration::TSTypeAliasDeclaration(t) => {
                module.decls.insert(t.id.name.as_str().to_owned(), Decl::Alias(t));
            }
            Declaration::VariableDeclaration(v) => {
                for d in &v.declarations {
                    if let Some(name) = binding_name(&d.id) {
                        module.decls.insert(name.to_owned(), Decl::Const(d));
                        module.consts.push(d);
                    }
                }
            }
            Declaration::TSEnumDeclaration(_)
            | Declaration::TSExternalModuleDeclaration(_)
            | Declaration::TSNamespaceDeclaration(_)
            | Declaration::TSGlobalDeclaration(_)
            | Declaration::TSImportEqualsDeclaration(_) => {}
        }
    }

    fn collect(stmt: &'a Statement<'a>, module: &mut Module<'a>) {
        match stmt {
            Statement::ImportDeclaration(import) => {
                for spec in import.specifiers.iter().flatten() {
                    let (local, name) = match spec {
                        ImportDeclarationSpecifier::ImportSpecifier(s) => (
                            &s.local,
                            match &s.imported {
                                ModuleExportName::IdentifierName(n) => n.name.as_str(),
                                ModuleExportName::IdentifierReference(n) => n.name.as_str(),
                                ModuleExportName::StringLiteral(n) => n.value.as_str(),
                            },
                        ),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => (&s.local, "default"),
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => (&s.local, "*"),
                    };
                    module.decls.insert(
                        local.name.as_str().to_owned(),
                        Decl::Import {
                            specifier: import.source.value.as_str(),
                            name,
                            at: import.span,
                        },
                    );
                }
            }
            Statement::ExportDeclaration(e) => Self::collect_declaration(&e.declaration, module),
            Statement::ExportDefaultDeclaration(e) => {
                if let ExportDefaultDeclarationKind::FunctionDeclaration(f) = &e.declaration {
                    module.default_export = Some(f);
                    if let Some(name) = f.name() {
                        module.decls.insert(name.as_str().to_owned(), Decl::Function(f));
                    }
                }
            }
            Statement::VariableDeclaration(v) => {
                for d in &v.declarations {
                    if let Some(name) = binding_name(&d.id) {
                        module.decls.insert(name.to_owned(), Decl::Const(d));
                        module.consts.push(d);
                    }
                }
            }
            Statement::FunctionDeclaration(f) => {
                if let Some(name) = f.name() {
                    module.decls.insert(name.as_str().to_owned(), Decl::Function(f));
                }
            }
            Statement::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    module.decls.insert(id.name.as_str().to_owned(), Decl::Class(c));
                }
            }
            Statement::TSInterfaceDeclaration(i) => {
                module.decls.insert(i.id.name.as_str().to_owned(), Decl::Interface(i));
            }
            Statement::TSTypeAliasDeclaration(t) => {
                module.decls.insert(t.id.name.as_str().to_owned(), Decl::Alias(t));
            }
            _ => {}
        }
    }

    /// The module an import specifier names, relative to `from`; only the API and the host modules may be
    /// imported.
    fn import_target(&mut self, from: usize, specifier: &str, span: Span) -> Lower<usize> {
        if !specifier.starts_with('.') {
            return fail(
                span,
                format!("import of {specifier}: only the API and the host modules can be imported"),
            );
        }
        let base = self.modules[from]
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let path = base.join(specifier);
        let canonical = path.canonicalize().ok();
        let api = self.inputs.api.canonicalize().ok();
        let allowed = canonical.is_some()
            && (canonical == api
                || self
                    .inputs
                    .hosts
                    .iter()
                    .any(|h| h.path.canonicalize().ok() == canonical));
        if !allowed {
            return fail(
                span,
                format!("import of {specifier}: only the API and the host modules can be imported"),
            );
        }
        self.load(&path).or_else(|e| fail(span, e))
    }

    /// A name declared in a module, following imports to the declaring module; a refused import is reported at the
    /// import statement.
    fn declared(&mut self, module: usize, name: &str) -> Lower<Option<(usize, Decl<'a>)>> {
        let Some(decl) = self.modules[module].decls.get(name).copied() else {
            return Ok(None);
        };
        match decl {
            Decl::Import { specifier, name, at } => {
                let target = self.import_target(module, specifier, at)?;
                self.declared(target, name)
            }
            other => Ok(Some((module, other))),
        }
    }

    // ---- types ---------------------------------------------------------------------------------------------

    fn resolve(&mut self, module: usize, ty: &'a TSType<'a>) -> Lower<Ty> {
        self.resolve_in(module, ty).map_err(within(module))
    }

    fn resolve_in(&mut self, module: usize, ty: &'a TSType<'a>) -> Lower<Ty> {
        let span = ty.span();
        Ok(match ty {
            TSType::TSNumberKeyword(_) => Ty::Num,
            TSType::TSStringKeyword(_) => Ty::Str,
            TSType::TSBooleanKeyword(_) => Ty::Bool,
            TSType::TSVoidKeyword(_) => Ty::Void,
            TSType::TSUndefinedKeyword(_) => Ty::Undef,
            TSType::TSNullKeyword(_) => Ty::Null,
            TSType::TSNeverKeyword(_) => Ty::Never,
            TSType::TSArrayType(a) => Ty::array(self.resolve(module, &a.element_type)?),
            TSType::TSParenthesizedType(p) => self.resolve(module, &p.type_annotation)?,
            TSType::TSTypeOperatorType(op) => match op.operator {
                TSTypeOperatorOperator::Readonly => self.resolve(module, &op.type_annotation)?,
                TSTypeOperatorOperator::Keyof | TSTypeOperatorOperator::Unique => {
                    return fail(span, "keyof and unique types are outside the subset");
                }
            },
            TSType::TSLiteralType(l) => match &l.literal {
                TSLiteral::BooleanLiteral(_) => Ty::Bool,
                TSLiteral::NumericLiteral(_) | TSLiteral::UnaryExpression(_) => Ty::Num,
                TSLiteral::StringLiteral(_) | TSLiteral::TemplateLiteral(_) => Ty::Str,
                TSLiteral::BigIntLiteral(_) => return fail(span, "bigint is outside the subset"),
            },
            TSType::TSUnionType(u) => {
                let mut optional = false;
                let mut base: Option<Ty> = None;
                for member in &u.types {
                    let t = self.resolve(module, member)?;
                    match t {
                        Ty::Undef | Ty::Null => optional = true,
                        Ty::Opt(inner) => {
                            optional = true;
                            base = Some(Self::unite(base, (*inner).clone(), span)?);
                        }
                        other => base = Some(Self::unite(base, other, span)?),
                    }
                }
                let base = base.unwrap_or(Ty::Undef);
                if optional { Ty::opt(base) } else { base }
            }
            TSType::TSTupleType(t) => {
                let mut items = Vec::new();
                for e in &t.element_types {
                    items.push(match e {
                        TSTupleElement::TSOptionalType(_) | TSTupleElement::TSRestType(_) => {
                            return fail(span, "optional and rest tuple elements are outside the subset");
                        }
                        other => match other.as_ts_type() {
                            Some(t) => self.resolve(module, t)?,
                            None => return fail(span, "a tuple element type outside the subset"),
                        },
                    });
                }
                Ty::Tuple(Rc::from(items))
            }
            TSType::TSFunctionType(f) => {
                let sig = self.params_sig(module, &f.params, Some(&f.return_type.type_annotation))?;
                Ty::Fn(Rc::new(sig))
            }
            TSType::TSTypeLiteral(l) => Ty::Obj(Rc::new(self.shape(module, &l.members)?)),
            TSType::TSTypeReference(r) => {
                let TSTypeName::IdentifierReference(id) = &r.type_name else {
                    return fail(span, "qualified type names are outside the subset");
                };
                let args: Vec<Ty> = match &r.type_arguments {
                    Some(a) => a.params.iter().map(|t| self.resolve(module, t)).collect::<Lower<_>>()?,
                    None => Vec::new(),
                };
                let arg = |i: usize| args.get(i).cloned();
                match (id.name.as_str(), args.len()) {
                    ("Map" | "ReadonlyMap", 2) => Ty::Map(
                        Rc::new(arg(0).unwrap_or(Ty::Undef)),
                        Rc::new(arg(1).unwrap_or(Ty::Undef)),
                    ),
                    ("Set" | "ReadonlySet", 1) => Ty::Set(Rc::new(arg(0).unwrap_or(Ty::Undef))),
                    ("Array" | "ReadonlyArray", 1) => Ty::array(arg(0).unwrap_or(Ty::Undef)),
                    ("Record", 2) => match arg(0) {
                        Some(Ty::Str) => Ty::Record(Rc::new(arg(1).unwrap_or(Ty::Undef))),
                        _ => return fail(span, "only Record<string, T> is in the subset"),
                    },
                    ("Readonly", 1) => arg(0).unwrap_or(Ty::Undef),
                    ("Uint8Array" | "Buffer", 0) => Ty::Bytes,
                    ("Error", 0) => Ty::Error,
                    // The match a regexp replacement callback receives: the groups by index.
                    ("RegExpExecArray", 0) => Ty::array(Ty::Str),
                    (name, 0) => self.named_type(module, name, span)?,
                    (name, _) => return fail(span, format!("generic type {name} is outside the subset")),
                }
            }
            other => return fail(other.span(), "a type form outside the subset"),
        })
    }

    fn unite(base: Option<Ty>, next: Ty, span: Span) -> Lower<Ty> {
        match base {
            None => Ok(next),
            Some(b) if b == next => Ok(b),
            Some(b) => fail(span, format!("a union of {b} and {next} is outside the subset")),
        }
    }

    fn named_type(&mut self, module: usize, name: &str, span: Span) -> Lower<Ty> {
        let Some((owner, decl)) = self.declared(module, name)? else {
            return fail(span, format!("unknown type {name}"));
        };
        match decl {
            Decl::Alias(a) => self.resolve(owner, &a.type_annotation),
            Decl::Interface(i) => {
                let has_methods = i
                    .body
                    .body
                    .iter()
                    .any(|s| matches!(s, TSSignature::TSMethodSignature(_)));
                if has_methods {
                    self.host_type(owner, name, span)
                } else {
                    Ok(Ty::Obj(Rc::new(self.shape(owner, &i.body.body)?)))
                }
            }
            Decl::Class(_) => {
                if self.modules[owner].host.is_some() {
                    self.host_type(owner, name, span)
                } else {
                    Ok(Ty::Class(self.class(owner, name, span)?))
                }
            }
            Decl::Function(_) | Decl::Const(_) | Decl::Import { .. } => fail(span, format!("{name} is not a type")),
        }
    }

    fn shape(&mut self, module: usize, members: &'a [TSSignature<'a>]) -> Lower<Shape> {
        self.shape_in(module, members).map_err(within(module))
    }

    fn shape_in(&mut self, module: usize, members: &'a [TSSignature<'a>]) -> Lower<Shape> {
        let mut fields = Vec::new();
        for m in members {
            match m {
                TSSignature::TSPropertySignature(p) => {
                    let Some(name) = key_name(&p.key) else {
                        return fail(p.span, "a computed property is outside the subset");
                    };
                    let ty = match &p.type_annotation {
                        Some(t) => self.resolve(module, &t.type_annotation)?,
                        None => return fail(p.span, format!("{name} needs a type")),
                    };
                    fields.push((Rc::from(name.as_str()), ty, p.optional));
                }
                other => return fail(other.span(), "only properties belong in a data interface"),
            }
        }
        Ok(Shape { fields })
    }

    fn params_sig(
        &mut self,
        module: usize,
        params: &'a FormalParameters<'a>,
        ret: Option<&'a TSType<'a>>,
    ) -> Lower<Sig> {
        self.params_sig_in(module, params, ret).map_err(within(module))
    }

    fn params_sig_in(
        &mut self,
        module: usize,
        params: &'a FormalParameters<'a>,
        ret: Option<&'a TSType<'a>>,
    ) -> Lower<Sig> {
        let mut out: Vec<(Ty, bool)> = Vec::new();
        for p in &params.items {
            let ty = match &p.type_annotation {
                Some(t) => self.resolve(module, &t.type_annotation)?,
                None => match &p.initializer {
                    Some(init) => match self.literal_type(init) {
                        Some(t) => t,
                        None => self.default_type(module, params, &out, init)?,
                    },
                    None => return fail(p.span, "annotate this parameter"),
                },
            };
            out.push((ty, p.optional || p.initializer.is_some()));
        }
        if params.rest.is_some() {
            return fail(params.span, "rest parameters are outside the subset");
        }
        let ret = match ret {
            Some(t) => self.resolve(module, t)?,
            None => return fail(params.span, "annotate the return type"),
        };
        Ok(Sig { params: out, ret })
    }

    /// The type of an unannotated parameter's non-literal default: the default lowered once, for its type, with the
    /// parameters before it in scope (as the function evaluates it).
    fn default_type(
        &mut self,
        module: usize,
        params: &'a FormalParameters<'a>,
        before: &[(Ty, bool)],
        init: &'a Expression<'a>,
    ) -> Lower<Ty> {
        self.stack.push(FnCtx::new(module, None, None));
        let result = (|| {
            for (p, (ty, _)) in params.items.iter().zip(before) {
                self.pattern(&p.pattern, ty, true)?;
            }
            self.expr(init, None).map(|(_, t)| t)
        })();
        self.stack.pop();
        result
    }

    /// The type of a literal default value, read off its face.
    fn literal_type(&self, e: &Expression<'_>) -> Option<Ty> {
        match e {
            Expression::NumericLiteral(_) => Some(Ty::Num),
            Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => Some(Ty::Str),
            Expression::BooleanLiteral(_) => Some(Ty::Bool),
            _ => None,
        }
    }

    // ---- host declarations ---------------------------------------------------------------------------------

    fn host_type(&mut self, module: usize, name: &str, span: Span) -> Lower<Ty> {
        self.host_type_in(module, name, span).map_err(within(module))
    }

    fn host_type_in(&mut self, module: usize, name: &str, span: Span) -> Lower<Ty> {
        if let Some(&id) = self.host_type_ids.get(&(module, name.to_owned())) {
            return Ok(Ty::Host(id));
        }
        let Some(prefix) = self.modules[module].host.clone() else {
            return fail(
                span,
                format!("{name} is an interface with methods, which only a host module may declare"),
            );
        };
        let id = self.host_types.len();
        self.host_type_ids.insert((module, name.to_owned()), id);
        self.host_types.push(HostType {
            name: name.to_owned(),
            prefix,
            members: HashMap::new(),
        });
        let mut members = HashMap::new();
        match self.modules[module].decls.get(name).copied() {
            Some(Decl::Interface(i)) => {
                for m in &i.body.body {
                    match m {
                        TSSignature::TSMethodSignature(ms) => {
                            if let Some(n) = key_name(&ms.key) {
                                let ret = ms.return_type.as_ref().map(|r| &r.type_annotation);
                                // A member whose types are outside the subset is unavailable, not an error,
                                // until the program uses it.
                                if let Ok(sig) = self.params_sig(module, &ms.params, ret) {
                                    members.insert(n, HostMember::Method(Rc::new(sig)));
                                }
                            }
                        }
                        TSSignature::TSPropertySignature(p) => {
                            if let (Some(n), Some(t)) = (key_name(&p.key), &p.type_annotation)
                                && let Ok(ty) = self.resolve(module, &t.type_annotation)
                            {
                                members.insert(n, HostMember::Prop(ty));
                            }
                        }
                        TSSignature::TSIndexSignature(_)
                        | TSSignature::TSCallSignatureDeclaration(_)
                        | TSSignature::TSConstructSignatureDeclaration(_) => {}
                    }
                }
            }
            Some(Decl::Class(c)) => {
                for element in &c.body.body {
                    match element {
                        ClassElement::MethodDefinition(m) if !m.r#static && m.kind == MethodDefinitionKind::Method => {
                            if m.accessibility
                                .is_some_and(|a| a != oxc_ast::ast::TSAccessibility::Public)
                            {
                                continue;
                            }
                            if let Some(n) = key_name(&m.key) {
                                let ret = m.value.return_type.as_ref().map(|r| &r.type_annotation);
                                if let Ok(sig) = self.params_sig(module, &m.value.params, ret) {
                                    members.insert(n, HostMember::Method(Rc::new(sig)));
                                }
                            }
                        }
                        ClassElement::PropertyDefinition(p) if !p.r#static => {
                            if p.accessibility
                                .is_some_and(|a| a != oxc_ast::ast::TSAccessibility::Public)
                            {
                                continue;
                            }
                            if let (Some(n), Some(t)) = (key_name(&p.key), &p.type_annotation)
                                && let Ok(ty) = self.resolve(module, &t.type_annotation)
                            {
                                members.insert(n, HostMember::Prop(ty));
                            }
                        }
                        ClassElement::MethodDefinition(_)
                        | ClassElement::PropertyDefinition(_)
                        | ClassElement::StaticBlock(_)
                        | ClassElement::AccessorProperty(_)
                        | ClassElement::TSIndexSignature(_) => {}
                    }
                }
            }
            Some(_) | None => return fail(span, format!("{name} is not a host type")),
        }
        self.host_types[id].members = members;
        Ok(Ty::Host(id))
    }

    fn host_function(&mut self, name: String) -> usize {
        if let Some(&id) = self.host_ids.get(&name) {
            return id;
        }
        let id = self.host_names.len();
        self.host_names.push(name.clone());
        self.host_ids.insert(name, id);
        id
    }

    // ---- classes ---------------------------------------------------------------------------------------------

    fn class(&mut self, module: usize, name: &str, span: Span) -> Lower<usize> {
        self.class_in(module, name, span).map_err(within(module))
    }

    #[expect(clippy::too_many_lines, reason = "one arm per class element form")]
    fn class_in(&mut self, module: usize, name: &str, span: Span) -> Lower<usize> {
        if let Some(&id) = self.class_ids.get(&(module, name.to_owned())) {
            return Ok(id);
        }
        let Some(Decl::Class(ast)) = self.modules[module].decls.get(name).copied() else {
            return fail(span, format!("{name} is not a class"));
        };
        let parent = match &ast.heritage {
            Some(h) => match &h.expression {
                Expression::Identifier(id) => {
                    let pname = id.name.as_str();
                    match self.declared(module, pname)? {
                        Some((owner, Decl::Class(_))) => Some(self.class(owner, pname, id.span)?),
                        _ => return fail(id.span, format!("{pname} is not a class")),
                    }
                }
                other => return fail(other.span(), "a class extends a class by name"),
            },
            None => None,
        };
        let id = self.classes.len();
        self.class_ids.insert((module, name.to_owned()), id);
        let (mut members, mut field_count) = match parent {
            Some(p) => (self.classes[p].members.clone(), self.classes[p].field_count),
            None => (HashMap::new(), 0),
        };
        self.classes.push(ClassInfo {
            name: name.to_owned(),
            module,
            parent,
            members: HashMap::new(),
            field_count: 0,
            ast,
        });
        self.class_ir.push(ir::Class {
            name: name.to_owned(),
            parent,
            field_count: 0,
            initializers: None,
            constructor: None,
        });
        let this = Ty::Class(id);
        let mut has_initializers = false;
        let mut constructor = None;
        for element in &ast.body.body {
            match element {
                ClassElement::PropertyDefinition(p) => {
                    let Some(n) = key_name(&p.key) else {
                        return fail(p.span, "a computed field is outside the subset");
                    };
                    if p.r#static {
                        return fail(p.span, "static fields are outside the subset");
                    }
                    let ty = match (&p.type_annotation, &p.value) {
                        (Some(t), _) => self.resolve(module, &t.type_annotation)?,
                        (None, Some(v)) => self.typed_initializer(module, &this, v)?,
                        (None, None) => return fail(p.span, format!("field {n} needs a type")),
                    };
                    has_initializers |= p.value.is_some();
                    members.insert(n, Member::Field { slot: field_count, ty });
                    field_count += 1;
                }
                ClassElement::MethodDefinition(m) => {
                    let Some(n) = key_name(&m.key) else {
                        return fail(m.span, "a computed method is outside the subset");
                    };
                    match m.kind {
                        MethodDefinitionKind::Constructor => {
                            if parent.is_some() {
                                return fail(
                                    m.span,
                                    "a derived class's own constructor (super) is outside the subset",
                                );
                            }
                            constructor = Some(&*m.value);
                        }
                        MethodDefinitionKind::Method if m.r#static => {
                            members.insert(n, Member::Static);
                        }
                        MethodDefinitionKind::Method => {
                            let ret = m.value.return_type.as_ref().map(|r| &r.type_annotation);
                            let sig = plain_function(&m.value)
                                .map_err(within(module))
                                .and_then(|()| self.params_sig(module, &m.value.params, ret));
                            let member = match sig {
                                Ok(sig) => Member::Method {
                                    ast: &m.value,
                                    sig: Rc::new(sig),
                                },
                                Err(f) => Member::Unavailable(f),
                            };
                            members.insert(n, member);
                        }
                        MethodDefinitionKind::Get | MethodDefinitionKind::Set => {
                            let declared = if m.kind == MethodDefinitionKind::Get {
                                match &m.value.return_type {
                                    Some(r) => self.resolve(module, &r.type_annotation),
                                    None => fail(m.span, "annotate the getter's type").map_err(within(module)),
                                }
                            } else {
                                match m.value.params.items.first().and_then(|p| p.type_annotation.as_ref()) {
                                    Some(t) => self.resolve(module, &t.type_annotation),
                                    None => fail(m.span, "annotate the setter's parameter").map_err(within(module)),
                                }
                            };
                            let ty = match declared {
                                Ok(t) => t,
                                Err(f) => {
                                    members.insert(n, Member::Unavailable(f));
                                    continue;
                                }
                            };
                            let entry = members.entry(n).or_insert(Member::Accessor {
                                ty: ty.clone(),
                                get: None,
                                set: None,
                            });
                            if let Member::Accessor { get, set, .. } = entry {
                                if m.kind == MethodDefinitionKind::Get {
                                    *get = Some(&m.value);
                                } else {
                                    *set = Some(&m.value);
                                }
                            }
                        }
                    }
                }
                ClassElement::StaticBlock(_)
                | ClassElement::AccessorProperty(_)
                | ClassElement::TSIndexSignature(_) => {
                    return fail(element.span(), "a class element outside the subset");
                }
            }
        }
        self.classes[id].members = members;
        self.classes[id].field_count = field_count;
        self.class_ir[id].field_count = field_count;
        if has_initializers {
            let fid = self.reserve();
            self.pending.push((fid, Pending::Initializers { class: id }));
            self.class_ir[id].initializers = Some(fid);
        }
        if let Some(ctor) = constructor {
            let mut params = Vec::new();
            for p in &ctor.params.items {
                let Some(t) = &p.type_annotation else {
                    return fail(p.span, "annotate this parameter");
                };
                params.push((
                    self.resolve(module, &t.type_annotation)?,
                    p.optional || p.initializer.is_some(),
                ));
            }
            let sig = Rc::new(Sig { params, ret: Ty::Void });
            let fid = self.reserve();
            self.pending.push((
                fid,
                Pending::Body {
                    module,
                    ast: ctor,
                    this: Some(this),
                    sig,
                },
            ));
            self.class_ir[id].constructor = Some(fid);
        }
        Ok(id)
    }

    /// The type of an unannotated field's initializer, lowered once for its type alone.
    fn typed_initializer(&mut self, module: usize, this: &Ty, value: &'a Expression<'a>) -> Lower<Ty> {
        self.stack.push(FnCtx::new(module, Some(this.clone()), None));
        let result = self.expr(value, None).map(|(_, t)| t);
        self.stack.pop();
        result
    }

    fn is_subclass(&self, mut c: usize, of: usize) -> bool {
        loop {
            if c == of {
                return true;
            }
            match self.classes[c].parent {
                Some(p) => c = p,
                None => return false,
            }
        }
    }

    fn assignable(&self, from: &Ty, to: &Ty) -> bool {
        assignable(from, to, &|a, b| self.is_subclass(a, b))
    }

    fn describe(&self, ty: &Ty) -> String {
        match ty {
            Ty::Class(c) => self.classes[*c].name.clone(),
            Ty::Host(h) => self.host_types[*h].name.clone(),
            Ty::Opt(t) => format!("{} | undefined", self.describe(t)),
            Ty::Array(t) => format!("{}[]", self.describe(t)),
            other => other.to_string(),
        }
    }

    fn reserve(&mut self) -> usize {
        self.functions.push(None);
        self.functions.len() - 1
    }

    /// The function slot of a declared function or method body, queued for compiling on first use.
    fn body(&mut self, module: usize, ast: &'a Function<'a>, this: Option<Ty>, sig: Rc<Sig>) -> usize {
        let key = (module, std::ptr::from_ref(ast) as usize);
        if let Some(&id) = self.function_ids.get(&key) {
            return id;
        }
        let id = self.reserve();
        self.function_ids.insert(key, id);
        self.pending.push((id, Pending::Body { module, ast, this, sig }));
        id
    }

    // ---- names -----------------------------------------------------------------------------------------------

    fn ctx(&mut self) -> &mut FnCtx {
        let last = self.stack.len() - 1;
        &mut self.stack[last]
    }

    fn module(&self) -> usize {
        self.stack.last().map_or(0, |c| c.module)
    }

    fn lookup(&mut self, name: &str, span: Span) -> Lower<Name<'a>> {
        for (depth, ctx) in self.stack.iter().rev().enumerate() {
            for scope in ctx.scopes.iter().rev() {
                if let Some(local) = scope.get(name) {
                    let var = if depth == 0 {
                        Var::Local(local.slot)
                    } else {
                        Var::Outer {
                            depth: u32::try_from(depth).unwrap_or(u32::MAX),
                            slot: local.slot,
                        }
                    };
                    return Ok(Name::Local(var, local.clone()));
                }
            }
        }
        if name == "undefined" {
            return Ok(Name::Undefined);
        }
        let module = self.module();
        let Some((owner, decl)) = self.declared(module, name)? else {
            return fail(span, format!("unknown name {name}"));
        };
        match decl {
            Decl::Const(d) => self.global(owner, name, d).map(|(slot, ty)| Name::Global(slot, ty)),
            Decl::Function(f) => {
                if let Some(prefix) = self.modules[owner].host.clone() {
                    let ret = f.return_type.as_ref().map(|r| &r.type_annotation);
                    let sig = self.params_sig(owner, &f.params, ret)?;
                    return Ok(Name::HostFunction(format!("{prefix}.{name}"), Rc::new(sig)));
                }
                plain_function(f).map_err(within(owner))?;
                let ret = f.return_type.as_ref().map(|r| &r.type_annotation);
                let sig = Rc::new(self.params_sig(owner, &f.params, ret)?);
                Ok(Name::Function(self.body(owner, f, None, sig), f))
            }
            Decl::Class(_) => Ok(Name::Class(self.class(owner, name, span)?)),
            Decl::Interface(_) | Decl::Alias(_) | Decl::Import { .. } => {
                fail(span, format!("{name} is a type, not a value"))
            }
        }
    }

    fn global(&mut self, module: usize, name: &str, d: &'a VariableDeclarator<'a>) -> Lower<(u32, Ty)> {
        self.global_in(module, name, d).map_err(within(module))
    }

    fn global_in(&mut self, module: usize, name: &str, d: &'a VariableDeclarator<'a>) -> Lower<(u32, Ty)> {
        if let Some(g) = self.globals.get(&(module, name.to_owned())) {
            return Ok(g.clone());
        }
        if self.modules[module].host.is_some() {
            return fail(
                d.span,
                format!("{name} is a host module constant, which the subset does not read"),
            );
        }
        // The constant's type, from its annotation or its initializer, lowered here for the type alone; the
        // initialization lowers it again.
        let ty = match (&d.type_annotation, &d.init) {
            (Some(t), _) => self.resolve(module, &t.type_annotation)?,
            (None, Some(init)) => {
                self.stack.push(FnCtx::new(module, None, None));
                let t = self.expr(init, None).map(|(_, t)| t);
                self.stack.pop();
                t?
            }
            (None, None) => return fail(d.span, format!("{name} needs a value")),
        };
        let slot = self.global_count;
        self.global_count += 1;
        self.globals.insert((module, name.to_owned()), (slot, ty.clone()));
        Ok((slot, ty))
    }

    // ---- functions -------------------------------------------------------------------------------------------

    fn compile_pending(&mut self) {
        while let Some((fid, job)) = self.pending.pop() {
            let (module, result) = match job {
                Pending::Body { module, ast, this, sig } => (module, self.function(module, ast, this, &sig)),
                Pending::Initializers { class } => (self.classes[class].module, self.initializers(class)),
                Pending::Init => (0, self.init()),
            };
            match result {
                Ok(f) => self.functions[fid] = Some(f),
                Err(e) => self.report(module, e),
            }
        }
    }

    fn declare_params(
        &mut self,
        params: &'a FormalParameters<'a>,
        types: &[(Ty, bool)],
    ) -> Lower<(Vec<Pattern>, Vec<Option<Expr>>)> {
        let mut patterns = Vec::new();
        let mut defaults = Vec::new();
        for (i, p) in params.items.iter().enumerate() {
            let ty = types.get(i).map_or(Ty::Undef, |(t, _)| t.clone());
            let default = match &p.initializer {
                Some(init) => {
                    let (e, t) = self.expr(init, Some(&ty))?;
                    self.expect(&t, &ty, init.span())?;
                    Some(e)
                }
                None => None,
            };
            patterns.push(self.pattern(&p.pattern, &ty, true)?);
            defaults.push(default);
        }
        Ok((patterns, defaults))
    }

    fn function(&mut self, module: usize, ast: &'a Function<'a>, this: Option<Ty>, sig: &Sig) -> Lower<ir::Function> {
        plain_function(ast)?;
        let Some(body) = &ast.body else {
            return fail(ast.span, "a function without a body");
        };
        self.stack.push(FnCtx::new(module, this, Some(sig.ret.clone())));
        let result = (|| {
            let (params, defaults) = self.declare_params(&ast.params, &sig.params)?;
            let stmts = self.statements(&body.statements)?;
            Ok((params, defaults, stmts))
        })();
        let ctx = self.stack.pop();
        let (params, defaults, body) = result?;
        Ok(ir::Function {
            name: ast
                .name()
                .map_or_else(|| "(anonymous)".to_owned(), |n| n.as_str().to_owned()),
            params,
            defaults,
            slots: ctx.map_or(0, |c| c.slots),
            body,
        })
    }

    fn initializers(&mut self, class: usize) -> Lower<ir::Function> {
        let (module, ast) = (self.classes[class].module, self.classes[class].ast);
        self.stack
            .push(FnCtx::new(module, Some(Ty::Class(class)), Some(Ty::Void)));
        let result = (|| {
            let mut body = Vec::new();
            for element in &ast.body.body {
                if let ClassElement::PropertyDefinition(p) = element
                    && let (Some(n), Some(v)) = (key_name(&p.key), &p.value)
                {
                    let Some(Member::Field { slot, ty }) = self.classes[class].members.get(&n).cloned() else {
                        return fail(p.span, format!("field {n} was not registered"));
                    };
                    let (e, t) = self.expr(v, Some(&ty))?;
                    self.expect(&t, &ty, v.span())?;
                    body.push(Stmt::Expr(Expr::Assign {
                        target: Target::Field {
                            object: Box::new(Expr::This),
                            slot,
                        },
                        value: Box::new(e),
                    }));
                }
            }
            Ok(body)
        })();
        let ctx = self.stack.pop();
        Ok(ir::Function {
            name: format!("{} fields", self.classes[class].name),
            params: Vec::new(),
            defaults: Vec::new(),
            slots: ctx.map_or(0, |c| c.slots),
            body: result?,
        })
    }

    /// Module initialization: every source module's constants that the program reads, in source order.
    fn init(&mut self) -> Lower<ir::Function> {
        let mut body = Vec::new();
        self.stack.push(FnCtx::new(0, None, Some(Ty::Void)));
        let mut done = std::collections::HashSet::new();
        // Lowering a constant can reach another one; repeat until every global the program reads is set.
        loop {
            let wanted: Vec<((usize, String), u32)> = self
                .globals
                .iter()
                .filter(|(k, _)| !done.contains(*k))
                .map(|(k, (slot, _))| (k.clone(), *slot))
                .collect();
            if wanted.is_empty() {
                break;
            }
            let mut ordered = wanted;
            ordered.sort_by_key(|((module, name), _)| {
                let position = self.modules[*module]
                    .consts
                    .iter()
                    .position(|d| binding_name(&d.id) == Some(name.as_str()));
                (*module, position)
            });
            for ((module, name), slot) in ordered {
                done.insert((module, name.clone()));
                let Some(d) = self.modules[module]
                    .consts
                    .iter()
                    .find(|d| binding_name(&d.id) == Some(name.as_str()))
                    .copied()
                else {
                    continue;
                };
                let Some(init) = &d.init else { continue };
                self.ctx().module = module;
                let ty = self.globals.get(&(module, name.clone())).map(|(_, t)| t.clone());
                let (e, _) = match self.expr(init, ty.as_ref()) {
                    Ok(v) => v,
                    Err(f) => {
                        self.stack.pop();
                        return Err(f);
                    }
                };
                body.push(Stmt::Expr(Expr::Assign {
                    target: Target::Var(Var::Global(slot)),
                    value: Box::new(e),
                }));
            }
        }
        let ctx = self.stack.pop();
        Ok(ir::Function {
            name: "(init)".to_owned(),
            params: Vec::new(),
            defaults: Vec::new(),
            slots: ctx.map_or(0, |c| c.slots),
            body,
        })
    }

    // ---- statements ------------------------------------------------------------------------------------------

    fn statements(&mut self, stmts: &'a [Statement<'a>]) -> Lower<Vec<Stmt>> {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            if let Some(s) = self.statement(s)? {
                out.push(s);
            }
        }
        Ok(out)
    }

    fn scoped(&mut self, stmts: &'a [Statement<'a>]) -> Lower<Vec<Stmt>> {
        self.ctx().scopes.push(HashMap::new());
        let result = self.statements(stmts);
        self.ctx().scopes.pop();
        result
    }

    fn body_of(&mut self, stmt: &'a Statement<'a>) -> Lower<Vec<Stmt>> {
        match stmt {
            Statement::BlockStatement(b) => self.scoped(&b.body),
            other => {
                self.ctx().scopes.push(HashMap::new());
                let result = self.statement(other).map(|s| s.into_iter().collect());
                self.ctx().scopes.pop();
                result
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm per statement form")]
    fn statement(&mut self, stmt: &'a Statement<'a>) -> Lower<Option<Stmt>> {
        Ok(Some(match stmt {
            Statement::ExpressionStatement(e) => Stmt::Expr(self.expr(&e.expression, None)?.0),
            Statement::VariableDeclaration(v) => {
                let mutable = v.kind == VariableDeclarationKind::Let;
                if v.kind == VariableDeclarationKind::Var {
                    return fail(v.span, "var is outside the subset; use let or const");
                }
                let mut lets = Vec::new();
                for d in &v.declarations {
                    let declared = match &d.type_annotation {
                        Some(t) => Some(self.resolve(self.module(), &t.type_annotation)?),
                        None => None,
                    };
                    let (value, ty) = match &d.init {
                        Some(init) => {
                            let (e, t) = self.expr(init, declared.as_ref())?;
                            if let Some(want) = &declared {
                                self.expect(&t, want, init.span())?;
                            }
                            (e, declared.unwrap_or(t))
                        }
                        None => match declared {
                            Some(t) => (Expr::Const(Value::Undefined), t),
                            None => return fail(d.span, "a declaration needs a type or a value"),
                        },
                    };
                    let pattern = self.pattern(&d.id, &ty, mutable)?;
                    lets.push(Stmt::Let { pattern, value });
                }
                if lets.len() == 1 {
                    lets.remove(0)
                } else {
                    Stmt::Block(lets)
                }
            }
            Statement::BlockStatement(b) => Stmt::Block(self.scoped(&b.body)?),
            Statement::IfStatement(i) => {
                let (cond, _) = self.expr(&i.test, None)?;
                let then = self.body_of(&i.consequent)?;
                let otherwise = match &i.alternate {
                    Some(a) => self.body_of(a)?,
                    None => Vec::new(),
                };
                Stmt::If { cond, then, otherwise }
            }
            Statement::ForStatement(f) => {
                self.ctx().scopes.push(HashMap::new());
                let result = (|| {
                    let init = match &f.init {
                        Some(ForStatementInit::VariableDeclaration(v)) => self.statement_of_declaration(v)?,
                        Some(other) => match other.as_expression() {
                            Some(e) => Some(Stmt::Expr(self.expr(e, None)?.0)),
                            None => None,
                        },
                        None => None,
                    };
                    let cond = match &f.test {
                        Some(t) => Some(self.expr(t, None)?.0),
                        None => None,
                    };
                    let update = match &f.update {
                        Some(u) => Some(self.expr(u, None)?.0),
                        None => None,
                    };
                    let body = self.body_of(&f.body)?;
                    let mut block: Vec<Stmt> = init.into_iter().collect();
                    block.push(Stmt::Loop { cond, body, update });
                    Ok(Stmt::Block(block))
                })();
                self.ctx().scopes.pop();
                result?
            }
            Statement::WhileStatement(w) => {
                let (cond, _) = self.expr(&w.test, None)?;
                Stmt::Loop {
                    cond: Some(cond),
                    body: self.body_of(&w.body)?,
                    update: None,
                }
            }
            Statement::ForOfStatement(f) => {
                if f.r#await {
                    return fail(f.span, "for await is outside the subset");
                }
                let (iterable, ty) = self.expr(&f.right, None)?;
                let Some(element) = ty.element() else {
                    return fail(f.right.span(), format!("cannot iterate {}", self.describe(&ty)));
                };
                self.ctx().scopes.push(HashMap::new());
                let result = (|| {
                    let pattern = match &f.left {
                        ForStatementLeft::VariableDeclaration(v) => match v.declarations.first() {
                            Some(d) if v.declarations.len() == 1 => {
                                self.pattern(&d.id, &element, v.kind == VariableDeclarationKind::Let)?
                            }
                            _ => return fail(v.span, "a for-of declares one binding"),
                        },
                        other => return fail(other.span(), "a for-of declares its binding"),
                    };
                    let body = self.body_of(&f.body)?;
                    Ok(Stmt::ForOf {
                        pattern,
                        iterable,
                        body,
                    })
                })();
                self.ctx().scopes.pop();
                result?
            }
            Statement::BreakStatement(b) => {
                if b.label.is_some() {
                    return fail(b.span, "labels are outside the subset");
                }
                Stmt::Break
            }
            Statement::ContinueStatement(c) => {
                if c.label.is_some() {
                    return fail(c.span, "labels are outside the subset");
                }
                Stmt::Continue
            }
            Statement::ReturnStatement(r) => {
                let want = self.ctx().ret.clone();
                match &r.argument {
                    Some(a) => {
                        let (e, t) = self.expr(a, want.as_ref())?;
                        match &want {
                            Some(w) => self.expect(&t, w, a.span())?,
                            None => {
                                let ctx = self.ctx();
                                if ctx.inferred.is_none() {
                                    ctx.inferred = Some(t);
                                }
                            }
                        }
                        Stmt::Return(Some(e))
                    }
                    None => Stmt::Return(None),
                }
            }
            Statement::ThrowStatement(t) => Stmt::Throw(self.expr(&t.argument, None)?.0),
            Statement::TryStatement(t) => {
                let body = self.scoped(&t.block.body)?;
                let catch = match &t.handler {
                    Some(h) => {
                        self.ctx().scopes.push(HashMap::new());
                        let result = (|| {
                            let pattern = match &h.param {
                                Some(p) => Some(self.pattern(&p.pattern, &Ty::Error, false)?),
                                None => None,
                            };
                            let handler = self.statements(&h.body.body)?;
                            Ok((pattern, handler))
                        })();
                        self.ctx().scopes.pop();
                        Some(result?)
                    }
                    None => None,
                };
                let finally = match &t.finalizer {
                    Some(f) => Some(self.scoped(&f.body)?),
                    None => None,
                };
                Stmt::Try { body, catch, finally }
            }
            Statement::SwitchStatement(s) => {
                let (discriminant, _) = self.expr(&s.discriminant, None)?;
                let mut cases = Vec::new();
                self.ctx().scopes.push(HashMap::new());
                let result = (|| {
                    for c in &s.cases {
                        let test = match &c.test {
                            Some(t) => Some(self.expr(t, None)?.0),
                            None => None,
                        };
                        cases.push((test, self.statements(&c.consequent)?));
                    }
                    Ok(())
                })();
                self.ctx().scopes.pop();
                result?;
                Stmt::Switch { discriminant, cases }
            }
            Statement::EmptyStatement(_) => return Ok(None),
            other => return fail(other.span(), format!("{} is outside the subset", statement_kind(other))),
        }))
    }

    fn statement_of_declaration(&mut self, v: &'a oxc_ast::ast::VariableDeclaration<'a>) -> Lower<Option<Stmt>> {
        let mutable = v.kind == VariableDeclarationKind::Let;
        let mut lets = Vec::new();
        for d in &v.declarations {
            let declared = match &d.type_annotation {
                Some(t) => Some(self.resolve(self.module(), &t.type_annotation)?),
                None => None,
            };
            let Some(init) = &d.init else {
                return fail(d.span, "a loop variable needs a value");
            };
            let (e, t) = self.expr(init, declared.as_ref())?;
            let ty = declared.unwrap_or(t);
            let pattern = self.pattern(&d.id, &ty, mutable)?;
            lets.push(Stmt::Let { pattern, value: e });
        }
        Ok(Some(Stmt::Block(lets)))
    }

    fn pattern(&mut self, pattern: &'a BindingPattern<'a>, ty: &Ty, mutable: bool) -> Lower<Pattern> {
        match pattern {
            BindingPattern::BindingIdentifier(id) => {
                Ok(Pattern::Slot(self.ctx().declare(id.name.as_str(), ty.clone(), mutable)))
            }
            BindingPattern::ArrayPattern(a) => {
                if a.rest.is_some() {
                    return fail(a.span, "rest elements are outside the subset");
                }
                let mut items = Vec::new();
                for (i, element) in a.elements.iter().enumerate() {
                    let element_ty = match ty.required() {
                        Ty::Tuple(ts) => match ts.get(i) {
                            Some(t) => t.clone(),
                            None => return fail(a.span, format!("the tuple has no element {i}")),
                        },
                        Ty::Array(t) => (**t).clone(),
                        other => {
                            return fail(
                                a.span,
                                format!("cannot destructure {} as an array", self.describe(other)),
                            );
                        }
                    };
                    items.push(match element {
                        Some(p) => Some(self.pattern(p, &element_ty, mutable)?),
                        None => None,
                    });
                }
                Ok(Pattern::Array(items))
            }
            BindingPattern::ObjectPattern(o) => {
                if o.rest.is_some() {
                    return fail(o.span, "rest elements are outside the subset");
                }
                let Ty::Obj(shape) = ty.required().clone() else {
                    return fail(o.span, format!("cannot destructure {} as an object", self.describe(ty)));
                };
                let mut fields = Vec::new();
                for p in &o.properties {
                    let Some(name) = key_name(&p.key) else {
                        return fail(p.span, "a computed key is outside the subset");
                    };
                    let Some((_, field_ty, _)) = shape.field(&name) else {
                        return fail(p.span, format!("no property {name}"));
                    };
                    let field_ty = field_ty.clone();
                    fields.push((Rc::from(name.as_str()), self.pattern(&p.value, &field_ty, mutable)?));
                }
                Ok(Pattern::Record(fields))
            }
            BindingPattern::AssignmentPattern(a) => fail(a.span, "defaults in patterns are outside the subset"),
        }
    }

    fn expect(&self, have: &Ty, want: &Ty, span: Span) -> Lower<()> {
        if self.assignable(have, want) {
            Ok(())
        } else {
            fail(
                span,
                format!("{} is not assignable to {}", self.describe(have), self.describe(want)),
            )
        }
    }

    // ---- expressions -----------------------------------------------------------------------------------------

    #[expect(clippy::too_many_lines, reason = "one arm per expression form")]
    fn expr(&mut self, e: &'a Expression<'a>, expected: Option<&Ty>) -> Lower<(Expr, Ty)> {
        let span = e.span();
        Ok(match e {
            Expression::NumericLiteral(n) => {
                if n.value.fract() != 0.0 || n.value.abs() > 9.0e15 {
                    return fail(span, "only integers are in the subset");
                }
                (Expr::Const(Value::Num(n.value as i64)), Ty::Num)
            }
            Expression::StringLiteral(s) => (Expr::Const(Value::str(s.value.as_str())), Ty::Str),
            Expression::BooleanLiteral(b) => (Expr::Const(Value::Bool(b.value)), Ty::Bool),
            Expression::NullLiteral(_) => (Expr::Const(Value::Null), Ty::Null),
            Expression::TemplateLiteral(t) => {
                let mut parts = Vec::new();
                for (i, q) in t.quasis.iter().enumerate() {
                    let Some(text) = &q.value.cooked else {
                        return fail(q.span, "an invalid escape in a template");
                    };
                    if !text.as_str().is_empty() {
                        parts.push(Part::Text(Rc::from(text.as_str())));
                    }
                    if let Some(x) = t.expressions.get(i) {
                        parts.push(Part::Value(self.expr(x, None)?.0));
                    }
                }
                (Expr::Template(parts), Ty::Str)
            }
            Expression::Identifier(id) => match self.lookup(id.name.as_str(), span)? {
                Name::Local(var, local) => (Expr::Var(var), local.ty),
                Name::Global(slot, ty) => (Expr::Var(Var::Global(slot)), ty),
                Name::Undefined => (Expr::Const(Value::Undefined), Ty::Undef),
                Name::Function(fid, f) => {
                    let ret = f.return_type.as_ref().map(|r| &r.type_annotation);
                    let module = self.module();
                    let sig = self.params_sig(module, &f.params, ret)?;
                    (
                        Expr::Closure {
                            function: fid,
                            arrow: false,
                        },
                        Ty::Fn(Rc::new(sig)),
                    )
                }
                Name::Class(_) | Name::HostFunction(..) => {
                    return fail(
                        span,
                        format!("{} is used as a value, which the subset does not do", id.name),
                    );
                }
            },
            Expression::ThisExpression(_) => match self.ctx().this.clone() {
                Some(t) => (Expr::This, t),
                None => return fail(span, "this outside a class"),
            },
            Expression::ParenthesizedExpression(p) => self.expr(&p.expression, expected)?,
            Expression::TSAsExpression(a) => {
                let want = self.resolve(self.module(), &a.type_annotation);
                let is_const = matches!(&a.type_annotation, TSType::TSTypeReference(r)
                    if matches!(&r.type_name, TSTypeName::IdentifierReference(id) if id.name == "const"));
                if is_const {
                    self.const_expr(&a.expression)?
                } else {
                    let want = want?;
                    let (inner, _) = self.expr(&a.expression, Some(&want))?;
                    (inner, want)
                }
            }
            Expression::TSSatisfiesExpression(s) => self.expr(&s.expression, expected)?,
            Expression::TSNonNullExpression(n) => {
                let (inner, t) = self.expr(&n.expression, expected)?;
                (inner, t.required().clone())
            }
            Expression::StaticMemberExpression(m) => {
                if m.optional {
                    return self.optional(&m.object, |c, object, ty| {
                        c.static_member(object, &ty, m.property.name.as_str(), m.span)
                    });
                }
                let (object, ty) = self.expr(&m.object, None)?;
                self.static_member(object, &ty, m.property.name.as_str(), m.span)?
            }
            Expression::ComputedMemberExpression(m) => {
                if m.optional {
                    return fail(span, "optional element access is outside the subset");
                }
                let (object, ty) = self.expr(&m.object, None)?;
                let (index, index_ty) = self.expr(&m.expression, None)?;
                let element = match (ty.required(), &index_ty) {
                    (Ty::Array(t), Ty::Num) => (**t).clone(),
                    (Ty::Tuple(ts), Ty::Num) => match (&m.expression, ts.as_ref()) {
                        (Expression::NumericLiteral(n), _) => match ts.get(n.value as usize) {
                            Some(t) => t.clone(),
                            None => return fail(span, "a tuple index past its length"),
                        },
                        _ => Ty::Never,
                    },
                    (Ty::Record(t), Ty::Str) => (**t).clone(),
                    (other, i) => {
                        return fail(
                            span,
                            format!("cannot index {} by {}", self.describe(other), self.describe(i)),
                        );
                    }
                };
                (
                    Expr::Index {
                        object: Box::new(object),
                        index: Box::new(index),
                    },
                    element,
                )
            }
            Expression::ChainExpression(c) => match &c.expression {
                ChainElement::CallExpression(call) => {
                    if after_optional(&call.callee) {
                        return fail(span, AFTER_OPTIONAL);
                    }
                    self.call(call)?
                }
                ChainElement::TSNonNullExpression(n) => self.expr(&n.expression, expected)?,
                ChainElement::StaticMemberExpression(m) => {
                    if m.optional {
                        return self.optional(&m.object, |c, object, ty| {
                            c.static_member(object, &ty, m.property.name.as_str(), m.span)
                        });
                    }
                    if after_optional(&m.object) {
                        return fail(span, AFTER_OPTIONAL);
                    }
                    let (object, ty) = self.expr(&m.object, None)?;
                    self.static_member(object, &ty, m.property.name.as_str(), m.span)?
                }
                ChainElement::ComputedMemberExpression(m) => {
                    return fail(m.span, "optional element access is outside the subset");
                }
                ChainElement::PrivateFieldExpression(p) => return fail(p.span, "private names are outside the subset"),
            },
            Expression::CallExpression(c) => self.call(c)?,
            Expression::NewExpression(n) => self.new_expr(n, expected)?,
            Expression::ArrowFunctionExpression(a) => self.arrow(a, expected)?,
            Expression::ArrayExpression(a) => self.array(a, expected)?,
            Expression::ObjectExpression(o) => {
                let mut fields = Vec::new();
                let mut shape = Vec::new();
                for p in &o.properties {
                    let ObjectPropertyKind::ObjectProperty(p) = p else {
                        return fail(p.span(), "object spread is outside the subset");
                    };
                    if p.method || p.computed {
                        return fail(
                            p.span,
                            "methods and computed keys in object literals are outside the subset",
                        );
                    }
                    let Some(name) = key_name(&p.key) else {
                        return fail(p.span, "a property needs a name");
                    };
                    let want = match expected.map(Ty::required) {
                        Some(Ty::Obj(s)) => s.field(&name).map(|(_, t, _)| t.clone()),
                        Some(Ty::Record(t)) => Some((**t).clone()),
                        _ => None,
                    };
                    let (value, ty) = self.expr(&p.value, want.as_ref())?;
                    let name: Rc<str> = Rc::from(name.as_str());
                    shape.push((name.clone(), ty, false));
                    fields.push((name, value));
                }
                let ty = match expected.map(Ty::required) {
                    Some(Ty::Record(t)) if shape.is_empty() => Ty::Record(t.clone()),
                    _ => Ty::Obj(Rc::new(Shape { fields: shape })),
                };
                (Expr::Record(fields), ty)
            }
            Expression::UnaryExpression(u) => {
                let (inner, ty) = self.expr(&u.argument, None)?;
                match u.operator {
                    UnaryOperator::LogicalNot => (Expr::Unary(UnOp::Not, Box::new(inner)), Ty::Bool),
                    UnaryOperator::UnaryNegation => {
                        self.expect(&ty, &Ty::Num, span)?;
                        match inner {
                            Expr::Const(Value::Num(n)) => (Expr::Const(Value::Num(-n)), Ty::Num),
                            other => (Expr::Unary(UnOp::Neg, Box::new(other)), Ty::Num),
                        }
                    }
                    other => return fail(span, format!("unary {} is outside the subset", other.as_str())),
                }
            }
            Expression::BinaryExpression(b) => self.binary(b)?,
            Expression::LogicalExpression(l) => {
                let (a, ta) = self.expr(&l.left, expected)?;
                let hint = if l.operator == LogicalOperator::Coalesce {
                    Some(ta.required().clone())
                } else {
                    None
                };
                let (b, tb) = self.expr(&l.right, hint.as_ref().or(expected))?;
                match l.operator {
                    LogicalOperator::And => (
                        Expr::And(Box::new(a), Box::new(b)),
                        if ta == Ty::Bool { Ty::Bool } else { tb },
                    ),
                    LogicalOperator::Or => (
                        Expr::Or(Box::new(a), Box::new(b)),
                        if tb == Ty::Bool {
                            Ty::Bool
                        } else {
                            ta.required().clone()
                        },
                    ),
                    LogicalOperator::Coalesce => {
                        let ty = if self.assignable(&tb, ta.required()) {
                            ta.required().clone()
                        } else {
                            tb
                        };
                        (Expr::Nullish(Box::new(a), Box::new(b)), ty)
                    }
                }
            }
            Expression::ConditionalExpression(c) => {
                let (cond, _) = self.expr(&c.test, None)?;
                let (a, ta) = self.expr(&c.consequent, expected)?;
                let hint = expected.cloned().unwrap_or_else(|| ta.clone());
                let (b, tb) = self.expr(&c.alternate, Some(&hint))?;
                let ty = if ta == Ty::Never {
                    tb
                } else if tb == Ty::Never || self.assignable(&tb, &ta) {
                    ta
                } else if matches!(tb, Ty::Undef) {
                    Ty::opt(ta)
                } else if self.assignable(&ta, &tb) {
                    tb
                } else {
                    return fail(
                        span,
                        format!("the branches give {} and {}", self.describe(&ta), self.describe(&tb)),
                    );
                };
                (Expr::Cond(Box::new(cond), Box::new(a), Box::new(b)), ty)
            }
            Expression::AssignmentExpression(a) => self.assignment(a)?,
            Expression::UpdateExpression(u) => {
                let (target, ty) = self.simple_target(&u.argument)?;
                self.expect(&ty, &Ty::Num, span)?;
                let delta = if u.operator == UpdateOperator::Increment { 1 } else { -1 };
                (
                    Expr::Update {
                        target,
                        delta,
                        prefix: u.prefix,
                    },
                    Ty::Num,
                )
            }
            other => {
                return fail(
                    other.span(),
                    format!("{} is outside the subset", expression_kind(other)),
                );
            }
        })
    }

    /// `object?.member`: the object kept in a temporary, `undefined` when it is nullish.
    fn optional(
        &mut self,
        object: &'a Expression<'a>,
        rest: impl FnOnce(&mut Self, Expr, Ty) -> Lower<(Expr, Ty)>,
    ) -> Lower<(Expr, Ty)> {
        let (o, ty) = self.expr(object, None)?;
        let slot = self.ctx().slot();
        let (r, rt) = rest(self, Expr::Var(Var::Local(slot)), ty.required().clone())?;
        Ok((
            Expr::Optional {
                object: Box::new(o),
                slot,
                rest: Box::new(r),
            },
            Ty::opt(rt),
        ))
    }

    /// An `as const` literal: arrays become tuples, all the way down.
    fn const_expr(&mut self, e: &'a Expression<'a>) -> Lower<(Expr, Ty)> {
        match e {
            Expression::ArrayExpression(a) => {
                let mut items = Vec::new();
                let mut types = Vec::new();
                for element in &a.elements {
                    let Some(x) = element.as_expression() else {
                        return fail(
                            element.span(),
                            "spread and holes in an as-const array are outside the subset",
                        );
                    };
                    let (ex, t) = self.const_expr(x)?;
                    items.push(Item::One(ex));
                    types.push(t);
                }
                Ok((Expr::Array(items), Ty::Tuple(Rc::from(types))))
            }
            Expression::ParenthesizedExpression(p) => self.const_expr(&p.expression),
            other => self.expr(other, None),
        }
    }

    fn array(&mut self, a: &'a oxc_ast::ast::ArrayExpression<'a>, expected: Option<&Ty>) -> Lower<(Expr, Ty)> {
        let expected = expected.map(Ty::required);
        let mut items = Vec::new();
        let mut types = Vec::new();
        for (i, element) in a.elements.iter().enumerate() {
            let want = match expected {
                Some(Ty::Array(t)) => Some((**t).clone()),
                Some(Ty::Tuple(ts)) => ts.get(i).cloned(),
                _ => None,
            };
            match element {
                ArrayExpressionElement::SpreadElement(s) => {
                    let (ex, t) = self.expr(&s.argument, None)?;
                    let Some(el) = t.element() else {
                        return fail(s.span, format!("cannot spread {}", self.describe(&t)));
                    };
                    items.push(Item::Spread(ex));
                    types.push(el);
                }
                ArrayExpressionElement::Elision(e) => return fail(e.span, "array holes are outside the subset"),
                other => {
                    let Some(x) = other.as_expression() else {
                        return fail(other.span(), "an array element outside the subset");
                    };
                    let (ex, t) = self.expr(x, want.as_ref())?;
                    if let Some(w) = &want {
                        self.expect(&t, w, x.span())?;
                    }
                    items.push(Item::One(ex));
                    types.push(t);
                }
            }
        }
        let ty = match expected {
            Some(t @ (Ty::Array(_) | Ty::Tuple(_))) => t.clone(),
            _ => match types.first() {
                None => return fail(a.span, "an empty array needs a declared type"),
                Some(first) if types.iter().all(|t| t == first) => Ty::array(first.clone()),
                Some(_) => Ty::Tuple(Rc::from(types)),
            },
        };
        Ok((Expr::Array(items), ty))
    }

    fn arrow(&mut self, a: &'a oxc_ast::ast::ArrowFunctionExpression<'a>, expected: Option<&Ty>) -> Lower<(Expr, Ty)> {
        if a.r#async {
            return fail(a.span, "async functions are outside the subset");
        }
        let module = self.module();
        let contextual = match expected.map(Ty::required) {
            Some(Ty::Fn(sig)) => Some(sig.clone()),
            _ => None,
        };
        let mut params = Vec::new();
        for (i, p) in a.params.items.iter().enumerate() {
            let ty = match &p.type_annotation {
                Some(t) => self.resolve(module, &t.type_annotation)?,
                None => match contextual.as_ref().and_then(|s| s.params.get(i)) {
                    Some((t, _)) => t.clone(),
                    None => return fail(p.span, "annotate this parameter"),
                },
            };
            params.push((ty, p.initializer.is_some()));
        }
        let declared_ret = match &a.return_type {
            Some(r) => Some(self.resolve(module, &r.type_annotation)?),
            None => None,
        };
        let this = self.ctx().this.clone();
        self.stack.push(FnCtx::new(module, this, declared_ret.clone()));
        let result = (|| {
            let (patterns, defaults) = self.declare_params(&a.params, &params)?;
            let (body, ret) = match &a.body {
                ArrowFunctionBody::FunctionBody(b) => {
                    let stmts = self.statements(&b.statements)?;
                    let ret = declared_ret
                        .clone()
                        .or_else(|| self.ctx().inferred.clone())
                        .unwrap_or(Ty::Void);
                    (stmts, ret)
                }
                other => {
                    let Some(x) = other.as_expression() else {
                        return fail(other.span(), "an arrow body outside the subset");
                    };
                    let want = declared_ret
                        .clone()
                        .or_else(|| contextual.as_ref().map(|s| s.ret.clone()));
                    let want = want.filter(|w| *w != Ty::Void);
                    let (e, t) = self.expr(x, want.as_ref())?;
                    (vec![Stmt::Return(Some(e))], declared_ret.clone().unwrap_or(t))
                }
            };
            Ok((patterns, defaults, body, ret))
        })();
        let ctx = self.stack.pop();
        let (patterns, defaults, body, ret) = result?;
        let fid = self.reserve();
        self.functions[fid] = Some(ir::Function {
            name: "(arrow)".to_owned(),
            params: patterns,
            defaults,
            slots: ctx.map_or(0, |c| c.slots),
            body,
        });
        Ok((
            Expr::Closure {
                function: fid,
                arrow: true,
            },
            Ty::Fn(Rc::new(Sig { params, ret })),
        ))
    }

    fn binary(&mut self, b: &'a oxc_ast::ast::BinaryExpression<'a>) -> Lower<(Expr, Ty)> {
        let span = b.span;
        let (l, tl) = self.expr(&b.left, None)?;
        if b.operator == BinaryOperator::Instanceof {
            let is_error = matches!(&b.right, Expression::Identifier(id) if id.name == "Error");
            if !is_error {
                return fail(span, "instanceof is in the subset for Error only");
            }
            // A caught value is an Error in the subset, so the test holds for it and fails for anything else.
            let holds = tl == Ty::Error;
            return Ok((
                Expr::And(Box::new(l), Box::new(Expr::Const(Value::Bool(holds)))),
                Ty::Bool,
            ));
        }
        let (r, tr) = self.expr(&b.right, None)?;
        let (a, z) = (tl.required().clone(), tr.required().clone());
        let num = |c: &Self, op: BinOp| -> Lower<(BinOp, Ty)> {
            if a == Ty::Num && z == Ty::Num {
                Ok((op, Ty::Num))
            } else {
                fail(
                    span,
                    format!(
                        "{} needs numbers, got {} and {}",
                        b.operator.as_str(),
                        c.describe(&tl),
                        c.describe(&tr)
                    ),
                )
            }
        };
        let (op, ty) = match b.operator {
            BinaryOperator::Addition if a == Ty::Str || z == Ty::Str => (BinOp::Concat, Ty::Str),
            BinaryOperator::Addition => num(self, BinOp::Add)?,
            BinaryOperator::Subtraction => num(self, BinOp::Sub)?,
            BinaryOperator::Multiplication => num(self, BinOp::Mul)?,
            BinaryOperator::ShiftRightZeroFill => num(self, BinOp::Ushr)?,
            BinaryOperator::BitwiseAnd => num(self, BinOp::BitAnd)?,
            BinaryOperator::BitwiseOR => num(self, BinOp::BitOr)?,
            BinaryOperator::ShiftLeft => num(self, BinOp::Shl)?,
            BinaryOperator::StrictEquality => (BinOp::Eq, Ty::Bool),
            BinaryOperator::StrictInequality => (BinOp::Ne, Ty::Bool),
            BinaryOperator::LessThan
            | BinaryOperator::LessEqualThan
            | BinaryOperator::GreaterThan
            | BinaryOperator::GreaterEqualThan => {
                let strings = a == Ty::Str && z == Ty::Str;
                if !strings && !(a == Ty::Num && z == Ty::Num) {
                    return fail(
                        span,
                        format!("cannot compare {} with {}", self.describe(&tl), self.describe(&tr)),
                    );
                }
                let op = match (b.operator, strings) {
                    (BinaryOperator::LessThan, false) => BinOp::Lt,
                    (BinaryOperator::LessEqualThan, false) => BinOp::Le,
                    (BinaryOperator::GreaterThan, false) => BinOp::Gt,
                    (BinaryOperator::GreaterEqualThan, false) => BinOp::Ge,
                    (BinaryOperator::LessThan, true) => BinOp::StrLt,
                    (BinaryOperator::LessEqualThan, true) => BinOp::StrLe,
                    (BinaryOperator::GreaterThan, true) => BinOp::StrGt,
                    _ => BinOp::StrGe,
                };
                (op, Ty::Bool)
            }
            other => return fail(span, format!("{} is outside the subset", other.as_str())),
        };
        Ok((Expr::Binary(op, Box::new(l), Box::new(r)), ty))
    }

    fn variable_target(&mut self, name: &str, span: Span) -> Lower<(Target, Ty)> {
        match self.lookup(name, span)? {
            Name::Local(var, local) => {
                if !local.mutable {
                    return fail(span, format!("{name} is a constant"));
                }
                Ok((Target::Var(var), local.ty))
            }
            _ => fail(span, format!("{name} cannot be assigned")),
        }
    }

    fn simple_target(&mut self, t: &'a SimpleAssignmentTarget<'a>) -> Lower<(Target, Ty)> {
        match t {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(id) => self.variable_target(id.name.as_str(), id.span),
            SimpleAssignmentTarget::TSNonNullExpression(n) => match &n.expression {
                Expression::ComputedMemberExpression(m) => self.member_target_computed(m),
                Expression::StaticMemberExpression(m) => self.member_target(m),
                other => fail(other.span(), "an assignment target outside the subset"),
            },
            SimpleAssignmentTarget::TSAsExpression(a) => fail(a.span, "an assignment target outside the subset"),
            SimpleAssignmentTarget::TSSatisfiesExpression(a) => fail(a.span, "an assignment target outside the subset"),
            SimpleAssignmentTarget::TSTypeAssertion(a) => fail(a.span, "an assignment target outside the subset"),
            SimpleAssignmentTarget::ComputedMemberExpression(m) => self.member_target_computed(m),
            SimpleAssignmentTarget::StaticMemberExpression(m) => self.member_target(m),
            SimpleAssignmentTarget::PrivateFieldExpression(p) => fail(p.span, "private names are outside the subset"),
        }
    }

    fn member_target(&mut self, m: &'a oxc_ast::ast::StaticMemberExpression<'a>) -> Lower<(Target, Ty)> {
        let (object, ty) = self.expr(&m.object, None)?;
        let name = m.property.name.as_str();
        match ty.required() {
            Ty::Class(c) => match self.member(*c, name) {
                Some(Member::Field { slot, ty }) => Ok((
                    Target::Field {
                        object: Box::new(object),
                        slot,
                    },
                    ty,
                )),
                Some(Member::Accessor {
                    ty, set: Some(setter), ..
                }) => {
                    let sig = Rc::new(Sig {
                        params: vec![(ty.clone(), false)],
                        ret: Ty::Void,
                    });
                    let module = self.classes[*c].module;
                    let fid = self.body(module, setter, Some(Ty::Class(*c)), sig);
                    Ok((
                        Target::Setter {
                            function: fid,
                            object: Box::new(object),
                        },
                        ty,
                    ))
                }
                Some(Member::Unavailable(f)) => Err(f),
                _ => fail(m.span, format!("{} has no settable {name}", self.classes[*c].name)),
            },
            Ty::Obj(shape) => match shape.field(name) {
                Some((_, t, _)) => Ok((
                    Target::Prop {
                        object: Box::new(object),
                        name: Rc::from(name),
                    },
                    t.clone(),
                )),
                None => fail(m.span, format!("no property {name}")),
            },
            Ty::Record(t) => Ok((
                Target::Prop {
                    object: Box::new(object),
                    name: Rc::from(name),
                },
                (**t).clone(),
            )),
            other => fail(m.span, format!("cannot assign {name} of {}", self.describe(other))),
        }
    }

    fn member_target_computed(&mut self, m: &'a oxc_ast::ast::ComputedMemberExpression<'a>) -> Lower<(Target, Ty)> {
        let (object, ty) = self.expr(&m.object, None)?;
        let (index, index_ty) = self.expr(&m.expression, None)?;
        let element = match (ty.required(), &index_ty) {
            (Ty::Array(t), Ty::Num) | (Ty::Record(t), Ty::Str) => (**t).clone(),
            (other, i) => {
                return fail(
                    m.span,
                    format!(
                        "cannot assign an element of {} by {}",
                        self.describe(other),
                        self.describe(i)
                    ),
                );
            }
        };
        Ok((
            Target::Index {
                object: Box::new(object),
                index: Box::new(index),
            },
            element,
        ))
    }

    fn assignment(&mut self, a: &'a oxc_ast::ast::AssignmentExpression<'a>) -> Lower<(Expr, Ty)> {
        let span = a.span;
        let target = match &a.left {
            AssignmentTarget::AssignmentTargetIdentifier(id) => self.variable_target(id.name.as_str(), id.span)?,
            other => match other.as_simple_assignment_target() {
                Some(s) => self.simple_target(s)?,
                None => return fail(span, "destructuring assignment is outside the subset"),
            },
        };
        let (target, ty) = target;
        let (value, vt) = self.expr(&a.right, Some(&ty))?;
        let read = |t: &Target| -> Expr {
            match t {
                Target::Var(v) => Expr::Var(*v),
                Target::Field { object, slot } => Expr::Field {
                    object: object.clone(),
                    slot: *slot,
                },
                Target::Prop { object, name } => Expr::Prop {
                    object: object.clone(),
                    name: name.clone(),
                },
                Target::Index { object, index } => Expr::Index {
                    object: object.clone(),
                    index: index.clone(),
                },
                Target::Setter { .. } => Expr::Const(Value::Undefined),
            }
        };
        match a.operator {
            AssignmentOperator::Assign => {
                self.expect(&vt, &ty, a.right.span())?;
                Ok((
                    Expr::Assign {
                        target,
                        value: Box::new(value),
                    },
                    ty,
                ))
            }
            AssignmentOperator::Addition | AssignmentOperator::Subtraction => {
                if matches!(target, Target::Setter { .. }) {
                    return fail(span, "a compound assignment to an accessor is outside the subset");
                }
                let op = match (a.operator, ty.required()) {
                    (AssignmentOperator::Addition, Ty::Str) => BinOp::Concat,
                    (AssignmentOperator::Addition, Ty::Num) if vt == Ty::Num => BinOp::Add,
                    (AssignmentOperator::Subtraction, Ty::Num) if vt == Ty::Num => BinOp::Sub,
                    _ => return fail(span, format!("{} on {}", a.operator.as_str(), self.describe(&ty))),
                };
                let combined = Expr::Binary(op, Box::new(read(&target)), Box::new(value));
                Ok((
                    Expr::Assign {
                        target,
                        value: Box::new(combined),
                    },
                    ty,
                ))
            }
            AssignmentOperator::LogicalNullish => {
                self.expect(&vt, ty.required(), a.right.span())?;
                let current = read(&target);
                let assign = Expr::Assign {
                    target,
                    value: Box::new(value),
                };
                Ok((
                    Expr::Nullish(Box::new(current), Box::new(assign)),
                    ty.required().clone(),
                ))
            }
            other => fail(span, format!("{} is outside the subset", other.as_str())),
        }
    }

    fn member(&self, class: usize, name: &str) -> Option<Member<'a>> {
        self.classes[class].members.get(name).cloned()
    }

    /// `object.name` read as a value.
    fn static_member(&mut self, object: Expr, ty: &Ty, name: &str, span: Span) -> Lower<(Expr, Ty)> {
        let builtin = |op: Builtin, ty: Ty| {
            (
                Expr::Builtin {
                    op,
                    args: vec![object.clone()],
                },
                ty,
            )
        };
        Ok(match (ty.required(), name) {
            (Ty::Array(_) | Ty::Tuple(_), "length") => builtin(Builtin::ArrayLength, Ty::Num),
            (Ty::Str, "length") => builtin(Builtin::StrLength, Ty::Num),
            (Ty::Bytes, "length") => builtin(Builtin::BytesLength, Ty::Num),
            (Ty::Map(..), "size") => builtin(Builtin::MapSize, Ty::Num),
            (Ty::Set(_), "size") => builtin(Builtin::SetSize, Ty::Num),
            (Ty::Error, "message") => builtin(Builtin::ErrorMessage, Ty::Str),
            (Ty::Obj(shape), _) => match shape.field(name) {
                Some((_, t, optional)) => {
                    let t = if *optional { Ty::opt(t.clone()) } else { t.clone() };
                    (
                        Expr::Prop {
                            object: Box::new(object),
                            name: Rc::from(name),
                        },
                        t,
                    )
                }
                None => return fail(span, format!("no property {name}")),
            },
            (Ty::Record(t), _) => (
                Expr::Prop {
                    object: Box::new(object),
                    name: Rc::from(name),
                },
                (**t).clone(),
            ),
            (Ty::Class(c), _) => match self.member(*c, name) {
                Some(Member::Field { slot, ty }) => (
                    Expr::Field {
                        object: Box::new(object),
                        slot,
                    },
                    ty,
                ),
                Some(Member::Accessor {
                    ty, get: Some(getter), ..
                }) => {
                    let sig = Rc::new(Sig {
                        params: Vec::new(),
                        ret: ty.clone(),
                    });
                    let module = self.owner_module(*c, name);
                    let fid = self.body(module, getter, Some(Ty::Class(*c)), sig);
                    (
                        Expr::Call {
                            function: fid,
                            this: Some(Box::new(object)),
                            args: Vec::new(),
                        },
                        ty,
                    )
                }
                Some(Member::Method { .. }) => return fail(span, format!("method {name} is called, not read")),
                Some(Member::Unavailable(f)) => return Err(f),
                _ => return fail(span, format!("{} has no {name}", self.classes[*c].name)),
            },
            (Ty::Host(h), _) => match self.host_types[*h].members.get(name).cloned() {
                Some(HostMember::Prop(t)) => {
                    let host = &self.host_types[*h];
                    let fid = self.host_function(format!("{}.{}.{name}", host.prefix, host.name));
                    (
                        Expr::Host {
                            function: fid,
                            args: vec![object],
                        },
                        t,
                    )
                }
                Some(HostMember::Method(_)) => return fail(span, format!("method {name} is called, not read")),
                None => {
                    return fail(
                        span,
                        format!("{} has no {name} the engine can bind", self.host_types[*h].name),
                    );
                }
            },
            (other, _) => return fail(span, format!("{} has no {name}", self.describe(other))),
        })
    }

    /// The module whose code defines a class member, walking up to the class that declares it.
    fn owner_module(&self, class: usize, name: &str) -> usize {
        let mut c = class;
        loop {
            let info = &self.classes[c];
            let declares = info.ast.body.body.iter().any(|e| match e {
                ClassElement::MethodDefinition(m) => key_name(&m.key).as_deref() == Some(name),
                ClassElement::PropertyDefinition(p) => key_name(&p.key).as_deref() == Some(name),
                ClassElement::StaticBlock(_)
                | ClassElement::AccessorProperty(_)
                | ClassElement::TSIndexSignature(_) => false,
            });
            match (declares, info.parent) {
                (false, Some(p)) => c = p,
                _ => return info.module,
            }
        }
    }

    fn arguments(&mut self, args: &'a [Argument<'a>], params: &[(Ty, bool)], span: Span) -> Lower<Vec<Expr>> {
        let required = params.iter().filter(|(_, optional)| !optional).count();
        if args.len() < required || args.len() > params.len() {
            return fail(span, format!("expected {} arguments, got {}", params.len(), args.len()));
        }
        let mut out = Vec::with_capacity(args.len());
        for (a, (ty, _)) in args.iter().zip(params) {
            let Some(x) = a.as_expression() else {
                return fail(a.span(), "spread arguments are outside the subset");
            };
            let (e, t) = self.expr(x, Some(ty))?;
            self.expect(&t, ty, x.span())?;
            out.push(e);
        }
        Ok(out)
    }

    /// Arguments of a built-in with no signature to check against: each lowered with its contextual type.
    fn loose_arguments(&mut self, args: &'a [Argument<'a>], expected: &[Option<Ty>]) -> Lower<Vec<(Expr, Ty)>> {
        let mut out = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            let Some(x) = a.as_expression() else {
                return fail(a.span(), "spread arguments are outside the subset");
            };
            out.push(self.expr(x, expected.get(i).cloned().flatten().as_ref())?);
        }
        Ok(out)
    }

    fn call(&mut self, c: &'a oxc_ast::ast::CallExpression<'a>) -> Lower<(Expr, Ty)> {
        let span = c.span;
        if c.optional {
            return fail(span, "an optional call is outside the subset");
        }
        match &c.callee {
            Expression::StaticMemberExpression(m) => {
                if let Expression::Identifier(id) = &m.object
                    && let Some(result) = self.global_call(id.name.as_str(), m.property.name.as_str(), c)?
                {
                    return Ok(result);
                }
                if m.optional {
                    return fail(span, "an optional call is outside the subset");
                }
                let (object, ty) = self.expr(&m.object, None)?;
                self.method_call(object, &ty, m.property.name.as_str(), &c.arguments, span)
            }
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if name == "String" {
                    let args = self.loose_arguments(&c.arguments, &[None])?;
                    return Ok((
                        Expr::Builtin {
                            op: Builtin::StringOf,
                            args: args.into_iter().map(|(e, _)| e).collect(),
                        },
                        Ty::Str,
                    ));
                }
                match self.lookup(name, id.span)? {
                    Name::Function(fid, f) => {
                        let module = self.module();
                        let ret = f.return_type.as_ref().map(|r| &r.type_annotation);
                        let owner = self.function_module(f).unwrap_or(module);
                        let sig = self.params_sig(owner, &f.params, ret)?;
                        let args = self.arguments(&c.arguments, &sig.params, span)?;
                        Ok((
                            Expr::Call {
                                function: fid,
                                this: None,
                                args,
                            },
                            sig.ret.clone(),
                        ))
                    }
                    Name::HostFunction(hname, sig) => {
                        let args = self.arguments(&c.arguments, &sig.params, span)?;
                        let fid = self.host_function(hname);
                        Ok((Expr::Host { function: fid, args }, sig.ret.clone()))
                    }
                    Name::Local(var, local) => match local.ty.required() {
                        Ty::Fn(sig) => {
                            let sig = sig.clone();
                            let args = self.arguments(&c.arguments, &sig.params, span)?;
                            Ok((
                                Expr::CallValue {
                                    callee: Box::new(Expr::Var(var)),
                                    args,
                                },
                                sig.ret.clone(),
                            ))
                        }
                        other => fail(span, format!("{name} is {}, not a function", self.describe(other))),
                    },
                    Name::Global(slot, ty) => match ty.required() {
                        Ty::Fn(sig) => {
                            let sig = sig.clone();
                            let args = self.arguments(&c.arguments, &sig.params, span)?;
                            Ok((
                                Expr::CallValue {
                                    callee: Box::new(Expr::Var(Var::Global(slot))),
                                    args,
                                },
                                sig.ret.clone(),
                            ))
                        }
                        other => fail(span, format!("{name} is {}, not a function", self.describe(other))),
                    },
                    Name::Class(_) | Name::Undefined => fail(span, format!("{name} is not a function")),
                }
            }
            other => {
                let (callee, ty) = self.expr(other, None)?;
                match ty.required() {
                    Ty::Fn(sig) => {
                        let sig = sig.clone();
                        let args = self.arguments(&c.arguments, &sig.params, span)?;
                        Ok((
                            Expr::CallValue {
                                callee: Box::new(callee),
                                args,
                            },
                            sig.ret.clone(),
                        ))
                    }
                    t => fail(span, format!("{} is not a function", self.describe(t))),
                }
            }
        }
    }

    fn function_module(&self, f: &Function<'_>) -> Option<usize> {
        let target = std::ptr::from_ref(f) as usize;
        self.function_ids.keys().find(|(_, p)| *p == target).map(|(m, _)| *m)
    }

    /// `Math.round(x)`, `console.error(...)`, `Array.from(...)` and the other namespace calls the subset knows.
    fn global_call(
        &mut self,
        object: &str,
        method: &str,
        c: &'a oxc_ast::ast::CallExpression<'a>,
    ) -> Lower<Option<(Expr, Ty)>> {
        // A local or module name shadows the global namespace.
        if self.is_bound(object) {
            return Ok(None);
        }
        let span = c.span;
        let args = &c.arguments;
        Ok(Some(match (object, method) {
            ("Math", "round") => {
                let a = self.loose_arguments(args, &[Some(Ty::Num)])?;
                (
                    Expr::Builtin {
                        op: Builtin::MathRound,
                        args: a.into_iter().map(|(e, _)| e).collect(),
                    },
                    Ty::Num,
                )
            }
            ("Math", "max" | "min") => {
                let a = self.loose_arguments(args, &[Some(Ty::Num), Some(Ty::Num)])?;
                let op = if method == "max" {
                    Builtin::MathMax
                } else {
                    Builtin::MathMin
                };
                (
                    Expr::Builtin {
                        op,
                        args: a.into_iter().map(|(e, _)| e).collect(),
                    },
                    Ty::Num,
                )
            }
            ("performance", "now") => (
                Expr::Builtin {
                    op: Builtin::Now,
                    args: Vec::new(),
                },
                Ty::Num,
            ),
            ("console", "error" | "log") => {
                let a = self.loose_arguments(args, &[])?;
                let op = if method == "error" {
                    Builtin::ConsoleError
                } else {
                    Builtin::ConsoleLog
                };
                (
                    Expr::Builtin {
                        op,
                        args: a.into_iter().map(|(e, _)| e).collect(),
                    },
                    Ty::Void,
                )
            }
            ("Buffer", "from") => {
                let encoding = matches!(args.get(1).and_then(|a| a.as_expression()), Some(Expression::StringLiteral(s)) if s.value == "utf8");
                if args.len() != 2 || !encoding {
                    return fail(span, "Buffer.from takes a string and \"utf8\" in the subset");
                }
                let a = self.loose_arguments(&args[..1], &[Some(Ty::Str)])?;
                (
                    Expr::Builtin {
                        op: Builtin::BufferFromUtf8,
                        args: a.into_iter().map(|(e, _)| e).collect(),
                    },
                    Ty::Bytes,
                )
            }
            ("Array", "from") => {
                // Array.from({ length: n }, (_, i) => ...): the one form the subset reads.
                let length = match args.first().and_then(|a| a.as_expression()) {
                    Some(Expression::ObjectExpression(o)) if o.properties.len() == 1 => match &o.properties[0] {
                        ObjectPropertyKind::ObjectProperty(p) if key_name(&p.key).as_deref() == Some("length") => {
                            &p.value
                        }
                        _ => return fail(span, "Array.from takes { length } and a function in the subset"),
                    },
                    _ => return fail(span, "Array.from takes { length } and a function in the subset"),
                };
                let (n, nt) = self.expr(length, Some(&Ty::Num))?;
                self.expect(&nt, &Ty::Num, length.span())?;
                let Some(map) = args.get(1).and_then(|a| a.as_expression()) else {
                    return fail(span, "Array.from takes { length } and a function in the subset");
                };
                let want = Ty::Fn(Rc::new(Sig {
                    params: vec![(Ty::Undef, false), (Ty::Num, false)],
                    ret: Ty::Void,
                }));
                let (f, ft) = self.expr(map, Some(&want))?;
                let Ty::Fn(sig) = ft else {
                    return fail(map.span(), "Array.from's second argument is a function");
                };
                (
                    Expr::Builtin {
                        op: Builtin::ArrayFromLength,
                        args: vec![n, f],
                    },
                    Ty::array(sig.ret.clone()),
                )
            }
            _ => return Ok(None),
        }))
    }

    fn is_bound(&self, name: &str) -> bool {
        self.stack
            .iter()
            .any(|ctx| ctx.scopes.iter().any(|s| s.contains_key(name)))
            || self.modules[self.module()].decls.contains_key(name)
    }

    #[expect(clippy::too_many_lines, reason = "one arm per receiver type and method")]
    fn method_call(
        &mut self,
        object: Expr,
        ty: &Ty,
        name: &str,
        args: &'a [Argument<'a>],
        span: Span,
    ) -> Lower<(Expr, Ty)> {
        // A tuple whose elements share one type takes the array methods, as an array of that type.
        let receiver = match ty.required() {
            Ty::Tuple(_) => ty.required().element().map_or_else(|| ty.required().clone(), Ty::array),
            other => other.clone(),
        };
        let build = |op: Builtin, rest: Vec<(Expr, Ty)>, object: Expr| -> Expr {
            let mut all = vec![object];
            all.extend(rest.into_iter().map(|(e, _)| e));
            Expr::Builtin { op, args: all }
        };
        let callback = |params: Vec<Ty>, ret: Ty| {
            Some(Ty::Fn(Rc::new(Sig {
                params: params.into_iter().map(|t| (t, true)).collect(),
                ret,
            })))
        };
        Ok(match &receiver {
            Ty::Class(c) => match self.member(*c, name) {
                Some(Member::Method { ast, sig }) => {
                    let module = self.owner_module(*c, name);
                    let fid = self.body(module, ast, Some(Ty::Class(*c)), sig.clone());
                    let a = self.arguments(args, &sig.params, span)?;
                    (
                        Expr::Call {
                            function: fid,
                            this: Some(Box::new(object)),
                            args: a,
                        },
                        sig.ret.clone(),
                    )
                }
                Some(Member::Field { ty: Ty::Fn(sig), slot }) => {
                    let a = self.arguments(args, &sig.params, span)?;
                    (
                        Expr::CallValue {
                            callee: Box::new(Expr::Field {
                                object: Box::new(object),
                                slot,
                            }),
                            args: a,
                        },
                        sig.ret.clone(),
                    )
                }
                Some(Member::Unavailable(f)) => return Err(f),
                _ => return fail(span, format!("{} has no method {name}", self.classes[*c].name)),
            },
            Ty::Host(h) => match self.host_types[*h].members.get(name).cloned() {
                Some(HostMember::Method(sig)) => {
                    let host = &self.host_types[*h];
                    let fid = self.host_function(format!("{}.{}.{name}", host.prefix, host.name));
                    let mut a = vec![object];
                    a.extend(self.arguments(args, &sig.params, span)?);
                    (Expr::Host { function: fid, args: a }, sig.ret.clone())
                }
                _ => {
                    return fail(
                        span,
                        format!("{} has no method {name} the engine can bind", self.host_types[*h].name),
                    );
                }
            },
            Ty::Array(el) => {
                let el = (**el).clone();
                match name {
                    "push" => {
                        let a = self.loose_arguments(args, &[Some(el.clone())])?;
                        for (_, t) in &a {
                            self.expect(t, &el, span)?;
                        }
                        (build(Builtin::ArrayPush, a, object), Ty::Num)
                    }
                    "map" | "flatMap" => {
                        let a = self.loose_arguments(args, &[callback(vec![el.clone(), Ty::Num], Ty::Void)])?;
                        let ret = match a.first().map(|(_, t)| t) {
                            Some(Ty::Fn(s)) => s.ret.clone(),
                            _ => return fail(span, format!("{name} takes a function")),
                        };
                        if name == "map" {
                            (build(Builtin::ArrayMap, a, object), Ty::array(ret))
                        } else {
                            let Some(inner) = ret.element() else {
                                return fail(span, "flatMap's function returns an array");
                            };
                            (build(Builtin::ArrayFlatMap, a, object), Ty::array(inner))
                        }
                    }
                    "filter" | "some" | "every" | "find" | "forEach" => {
                        let a = self.loose_arguments(args, &[callback(vec![el.clone(), Ty::Num], Ty::Void)])?;
                        let (op, t) = match name {
                            "filter" => (Builtin::ArrayFilter, Ty::array(el.clone())),
                            "some" => (Builtin::ArraySome, Ty::Bool),
                            "every" => (Builtin::ArrayEvery, Ty::Bool),
                            "find" => (Builtin::ArrayFind, Ty::opt(el.clone())),
                            _ => (Builtin::ArrayForEach, Ty::Void),
                        };
                        (build(op, a, object), t)
                    }
                    "includes" | "indexOf" => {
                        let a = self.loose_arguments(args, &[Some(el.clone())])?;
                        let (op, t) = if name == "includes" {
                            (Builtin::ArrayIncludes, Ty::Bool)
                        } else {
                            (Builtin::ArrayIndexOf, Ty::Num)
                        };
                        (build(op, a, object), t)
                    }
                    "join" => (
                        build(
                            Builtin::ArrayJoin,
                            self.loose_arguments(args, &[Some(Ty::Str)])?,
                            object,
                        ),
                        Ty::Str,
                    ),
                    "slice" => (
                        build(
                            Builtin::ArraySlice,
                            self.loose_arguments(args, &[Some(Ty::Num), Some(Ty::Num)])?,
                            object,
                        ),
                        receiver.clone(),
                    ),
                    "sort" => {
                        let a = self.loose_arguments(args, &[callback(vec![el.clone(), el.clone()], Ty::Num)])?;
                        (build(Builtin::ArraySort, a, object), receiver.clone())
                    }
                    "toReversed" => (build(Builtin::ArrayToReversed, Vec::new(), object), receiver.clone()),
                    "entries" => (
                        build(Builtin::ArrayEntries, Vec::new(), object),
                        Ty::array(Ty::Tuple(Rc::from([Ty::Num, el]))),
                    ),
                    _ => return fail(span, format!("array method {name} is outside the subset")),
                }
            }
            Ty::Map(k, v) => {
                let (k, v) = ((**k).clone(), (**v).clone());
                match name {
                    "get" => (
                        build(Builtin::MapGet, self.loose_arguments(args, &[Some(k)])?, object),
                        Ty::opt(v),
                    ),
                    "set" => {
                        let a = self.loose_arguments(args, &[Some(k.clone()), Some(v.clone())])?;
                        if let [(_, tk), (_, tv)] = a.as_slice() {
                            self.expect(tk, &k, span)?;
                            self.expect(tv, &v, span)?;
                        }
                        (build(Builtin::MapSet, a, object), receiver.clone())
                    }
                    "has" => (
                        build(Builtin::MapHas, self.loose_arguments(args, &[Some(k)])?, object),
                        Ty::Bool,
                    ),
                    "delete" => (
                        build(Builtin::MapDelete, self.loose_arguments(args, &[Some(k)])?, object),
                        Ty::Bool,
                    ),
                    "keys" => (build(Builtin::MapKeys, Vec::new(), object), Ty::array(k)),
                    "values" => (build(Builtin::MapValues, Vec::new(), object), Ty::array(v)),
                    "entries" => (
                        build(Builtin::MapEntries, Vec::new(), object),
                        Ty::array(Ty::Tuple(Rc::from([k, v]))),
                    ),
                    _ => return fail(span, format!("Map method {name} is outside the subset")),
                }
            }
            Ty::Set(t) => {
                let t = (**t).clone();
                match name {
                    "add" => (
                        build(Builtin::SetAdd, self.loose_arguments(args, &[Some(t)])?, object),
                        receiver.clone(),
                    ),
                    "has" => (
                        build(Builtin::SetHas, self.loose_arguments(args, &[Some(t)])?, object),
                        Ty::Bool,
                    ),
                    "values" | "keys" => (build(Builtin::SetValues, Vec::new(), object), Ty::array(t)),
                    _ => return fail(span, format!("Set method {name} is outside the subset")),
                }
            }
            Ty::Str => {
                let (op, ty, expected): (Builtin, Ty, Vec<Option<Ty>>) = match name {
                    "toLowerCase" => (Builtin::StrToLower, Ty::Str, vec![]),
                    "toUpperCase" => (Builtin::StrToUpper, Ty::Str, vec![]),
                    "includes" => (Builtin::StrIncludes, Ty::Bool, vec![Some(Ty::Str)]),
                    "startsWith" => (Builtin::StrStartsWith, Ty::Bool, vec![Some(Ty::Str)]),
                    "endsWith" => (Builtin::StrEndsWith, Ty::Bool, vec![Some(Ty::Str)]),
                    "indexOf" => (Builtin::StrIndexOf, Ty::Num, vec![Some(Ty::Str)]),
                    "slice" => (Builtin::StrSlice, Ty::Str, vec![Some(Ty::Num), Some(Ty::Num)]),
                    "trim" => (Builtin::StrTrim, Ty::Str, vec![]),
                    _ => return fail(span, format!("string method {name} is outside the subset")),
                };
                let a = self.loose_arguments(args, &expected)?;
                for ((_, t), want) in a.iter().zip(&expected) {
                    if let Some(w) = want {
                        self.expect(t, w, span)?;
                    }
                }
                (build(op, a, object), ty)
            }
            other => return fail(span, format!("{} has no method {name}", self.describe(other))),
        })
    }

    fn new_expr(&mut self, n: &'a oxc_ast::ast::NewExpression<'a>, expected: Option<&Ty>) -> Lower<(Expr, Ty)> {
        let span = n.span;
        let Expression::Identifier(id) = &n.callee else {
            return fail(span, "new takes a class name");
        };
        let name = id.name.as_str();
        let module = self.module();
        let type_args: Vec<Ty> = match &n.type_arguments {
            Some(t) => t.params.iter().map(|p| self.resolve(module, p)).collect::<Lower<_>>()?,
            None => Vec::new(),
        };
        if !self.is_bound(name) {
            match name {
                "Map" => {
                    let ty = match (type_args.as_slice(), expected.map(Ty::required)) {
                        ([k, v], _) => Ty::Map(Rc::new(k.clone()), Rc::new(v.clone())),
                        (_, Some(t @ Ty::Map(..))) => t.clone(),
                        _ => {
                            let a = self.loose_arguments(&n.arguments, &[])?;
                            let element = a.first().and_then(|(_, t)| t.element());
                            return match element {
                                Some(Ty::Tuple(kv)) if kv.len() == 2 => Ok((
                                    Expr::Builtin {
                                        op: Builtin::MapNew,
                                        args: a.into_iter().map(|(e, _)| e).collect(),
                                    },
                                    Ty::Map(Rc::new(kv[0].clone()), Rc::new(kv[1].clone())),
                                )),
                                Some(Ty::Array(t)) => Ok((
                                    Expr::Builtin {
                                        op: Builtin::MapNew,
                                        args: a.into_iter().map(|(e, _)| e).collect(),
                                    },
                                    Ty::Map(t.clone(), t),
                                )),
                                _ => fail(span, "new Map needs its key and value types"),
                            };
                        }
                    };
                    let a = self.loose_arguments(&n.arguments, &[ty.element().map(Ty::array)])?;
                    return Ok((
                        Expr::Builtin {
                            op: Builtin::MapNew,
                            args: a.into_iter().map(|(e, _)| e).collect(),
                        },
                        ty,
                    ));
                }
                "Set" => {
                    let ty = match (type_args.as_slice(), expected.map(Ty::required)) {
                        ([t], _) => Ty::Set(Rc::new(t.clone())),
                        (_, Some(t @ Ty::Set(_))) => t.clone(),
                        _ => {
                            let a = self.loose_arguments(&n.arguments, &[])?;
                            let element = a.first().and_then(|(_, t)| t.element());
                            return match element {
                                Some(t) => Ok((
                                    Expr::Builtin {
                                        op: Builtin::SetNew,
                                        args: a.into_iter().map(|(e, _)| e).collect(),
                                    },
                                    Ty::Set(Rc::new(t)),
                                )),
                                None => fail(span, "new Set needs its element type"),
                            };
                        }
                    };
                    let a = self.loose_arguments(&n.arguments, &[ty.element().map(Ty::array)])?;
                    return Ok((
                        Expr::Builtin {
                            op: Builtin::SetNew,
                            args: a.into_iter().map(|(e, _)| e).collect(),
                        },
                        ty,
                    ));
                }
                "Error" => {
                    let a = self.loose_arguments(&n.arguments, &[Some(Ty::Str)])?;
                    return Ok((
                        Expr::Builtin {
                            op: Builtin::ErrorNew,
                            args: a.into_iter().map(|(e, _)| e).collect(),
                        },
                        Ty::Error,
                    ));
                }
                _ => {}
            }
        }
        let Name::Class(class) = self.lookup(name, id.span)? else {
            return fail(span, format!("{name} is not a class"));
        };
        let params = self.constructor_params(class)?;
        let args = self.arguments(&n.arguments, &params, span)?;
        Ok((Expr::New { class, args }, Ty::Class(class)))
    }

    fn constructor_params(&mut self, class: usize) -> Lower<Vec<(Ty, bool)>> {
        let mut c = class;
        loop {
            let info = &self.classes[c];
            let ctor = info.ast.body.body.iter().find_map(|e| match e {
                ClassElement::MethodDefinition(m) if m.kind == MethodDefinitionKind::Constructor => Some(&m.value),
                ClassElement::MethodDefinition(_)
                | ClassElement::PropertyDefinition(_)
                | ClassElement::StaticBlock(_)
                | ClassElement::AccessorProperty(_)
                | ClassElement::TSIndexSignature(_) => None,
            });
            if let Some(f) = ctor {
                let module = info.module;
                let mut params = Vec::new();
                for p in &f.params.items {
                    let Some(t) = &p.type_annotation else {
                        return fail(p.span, "annotate this parameter");
                    };
                    params.push((
                        self.resolve(module, &t.type_annotation)?,
                        p.optional || p.initializer.is_some(),
                    ));
                }
                return Ok(params);
            }
            match info.parent {
                Some(p) => c = p,
                None => return Ok(Vec::new()),
            }
        }
    }
}

/// Compiles a mod.
///
/// # Errors
/// Every positioned error the front end found, or the reason a module could not be read.
pub fn compile(inputs: Inputs) -> Result<ir::Program, Vec<Diagnostic>> {
    let allocator = Allocator::default();
    let mut c = Compiler::new(&allocator, inputs.clone());
    let entry = match c.load(&inputs.entry) {
        Ok(id) => id,
        Err(message) => {
            return Err(vec![Diagnostic {
                path: inputs.entry.display().to_string(),
                line: 0,
                column: 0,
                message,
            }]);
        }
    };
    let Some(main) = c.modules[entry].default_export else {
        return Err(vec![Diagnostic {
            path: inputs.entry.display().to_string(),
            line: 1,
            column: 1,
            message: "the mod exports no default function".to_owned(),
        }]);
    };
    let main_sig = {
        let ret = main.return_type.as_ref().map(|r| &r.type_annotation);
        match c.params_sig(entry, &main.params, ret) {
            Ok(s) => Rc::new(s),
            Err(f) => {
                c.report(entry, f);
                return Err(c.diagnostics);
            }
        }
    };
    let main_id = c.body(entry, main, None, main_sig);
    c.compile_pending();
    let init = c.reserve();
    c.pending.push((init, Pending::Init));
    c.compile_pending();
    if !c.diagnostics.is_empty() {
        return Err(c.diagnostics);
    }
    let mut functions = Vec::with_capacity(c.functions.len());
    for (i, f) in c.functions.into_iter().enumerate() {
        match f {
            Some(f) => functions.push(f),
            None => {
                return Err(vec![Diagnostic {
                    path: inputs.entry.display().to_string(),
                    line: 0,
                    column: 0,
                    message: format!("function {i} was reserved and never compiled"),
                }]);
            }
        }
    }
    Ok(ir::Program {
        functions,
        classes: c.class_ir,
        globals: c.global_count,
        init,
        entry: main_id,
        host: c.host_names,
    })
}
