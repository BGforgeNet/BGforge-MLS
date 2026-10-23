//! The lowered program the interpreter runs: every name resolved to a variable slot, a class field slot, a function,
//! a built-in or a host function, and every operator chosen by its operands' compile-time types. Field access on
//! a game document goes through the generated API's getters and setters, which call the host with the field's name.

use std::rc::Rc;

use crate::value::Value;

/// Where a variable lives: this invocation's frame, an enclosing one (`depth` frames up), or the module globals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Var {
    Local(u32),
    Outer { depth: u32, slot: u32 },
    Global(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Concat,
    Lt,
    Le,
    Gt,
    Ge,
    StrLt,
    StrLe,
    StrGt,
    StrGe,
    Eq,
    Ne,
    /// `>>>` as JavaScript computes it on a 32-bit pattern.
    Ushr,
    BitAnd,
    BitOr,
    Shl,
}

/// The operations on built-in types; a receiver, when there is one, is the first argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    ArrayLength,
    ArrayPush,
    ArrayMap,
    ArrayFilter,
    ArrayFlatMap,
    ArrayForEach,
    ArraySome,
    ArrayEvery,
    ArrayFind,
    ArrayIncludes,
    ArrayIndexOf,
    ArrayJoin,
    ArraySlice,
    ArraySort,
    ArrayToReversed,
    ArrayEntries,
    /// `Array.from({ length: n }, (_, i) => ...)`.
    ArrayFromLength,
    MapNew,
    MapGet,
    MapSet,
    MapHas,
    MapDelete,
    MapKeys,
    MapValues,
    MapEntries,
    MapSize,
    SetNew,
    SetAdd,
    SetHas,
    SetSize,
    SetValues,
    StrLength,
    StrToLower,
    StrToUpper,
    StrIncludes,
    StrSlice,
    StrStartsWith,
    StrEndsWith,
    StrIndexOf,
    StrTrim,
    BytesLength,
    ErrorNew,
    ErrorMessage,
    MathRound,
    MathMax,
    MathMin,
    Now,
    ConsoleError,
    ConsoleLog,
    StringOf,
    BufferFromUtf8,
    /// A `Record` or interface value's property by name (for a key computed at run time).
    RecordGet,
}

#[derive(Debug, Clone)]
pub enum Item {
    One(Expr),
    Spread(Expr),
}

#[derive(Debug, Clone)]
pub enum Part {
    Text(Rc<str>),
    Value(Expr),
}

#[derive(Debug, Clone)]
pub enum Target {
    Var(Var),
    Field {
        object: Box<Expr>,
        slot: u32,
    },
    Prop {
        object: Box<Expr>,
        name: Rc<str>,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// A class setter, called with the object as `this`.
    Setter {
        function: usize,
        object: Box<Expr>,
    },
}

#[derive(Debug, Clone)]
pub enum Expr {
    Const(Value),
    Var(Var),
    This,
    Field {
        object: Box<Expr>,
        slot: u32,
    },
    Prop {
        object: Box<Expr>,
        name: Rc<str>,
    },
    /// An array or tuple element by index, or a `Record` property by key.
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// A top-level function (`this` absent) or a class method, getter or constructor-free static (`this` given).
    Call {
        function: usize,
        this: Option<Box<Expr>>,
        args: Vec<Expr>,
    },
    CallValue {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    New {
        class: usize,
        args: Vec<Expr>,
    },
    /// A function value closing over the current frame; an arrow also keeps the current `this`.
    Closure {
        function: usize,
        arrow: bool,
    },
    Builtin {
        op: Builtin,
        args: Vec<Expr>,
    },
    Host {
        function: usize,
        args: Vec<Expr>,
    },
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Nullish(Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign {
        target: Target,
        value: Box<Expr>,
    },
    /// `x += k` style updates of a number, `prefix` choosing which value the expression yields.
    Update {
        target: Target,
        delta: i64,
        prefix: bool,
    },
    Array(Vec<Item>),
    Record(Vec<(Rc<str>, Expr)>),
    Template(Vec<Part>),
    /// `object?.rest`: `object` is stored in `slot`; `undefined` when it is nullish, else `rest`, which reads it
    /// back from the slot.
    Optional {
        object: Box<Expr>,
        slot: u32,
        rest: Box<Expr>,
    },
    /// Evaluates `value` and stores it in `slot`, yielding it: the receiver of a compound assignment.
    Stash {
        slot: u32,
        value: Box<Expr>,
    },
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Slot(u32),
    Array(Vec<Option<Pattern>>),
    Record(Vec<(Rc<str>, Pattern)>),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Expr(Expr),
    Let {
        pattern: Pattern,
        value: Expr,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    Loop {
        cond: Option<Expr>,
        body: Vec<Stmt>,
        update: Option<Expr>,
    },
    ForOf {
        pattern: Pattern,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    Break,
    Continue,
    Return(Option<Expr>),
    Throw(Expr),
    Try {
        body: Vec<Stmt>,
        catch: Option<(Option<Pattern>, Vec<Stmt>)>,
        finally: Option<Vec<Stmt>>,
    },
    Switch {
        discriminant: Expr,
        cases: Vec<(Option<Expr>, Vec<Stmt>)>,
    },
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    /// Parameter patterns, bound from the arguments in order; a missing argument takes the default when there is
    /// one, else `undefined`.
    pub params: Vec<Pattern>,
    pub defaults: Vec<Option<Expr>>,
    /// Frame size: parameters, locals and temporaries.
    pub slots: u32,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: String,
    pub parent: Option<usize>,
    /// Fields of this class and its ancestors.
    pub field_count: u32,
    /// This class's own field initializers, run with the new object as `this`.
    pub initializers: Option<usize>,
    pub constructor: Option<usize>,
}

/// A compiled program: functions, classes, the module initialization and the entry point.
#[derive(Debug, Clone)]
pub struct Program {
    pub functions: Vec<Function>,
    pub classes: Vec<Class>,
    pub globals: u32,
    /// Module initialization, in import order: constant definitions.
    pub init: usize,
    /// The mod's default export.
    pub entry: usize,
    /// Host functions by index, as `<owner>.<member>`.
    pub host: Vec<String>,
}
