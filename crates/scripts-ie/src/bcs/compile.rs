//! BAF source to BCS: a port of `compilers/bcs/src/compile.ts` over the same tree-sitter grammar, the same output
//! byte for byte. Strings are carried as raw source bytes, so one-byte text round-trips unchanged.

use tree_sitter::{Node, Parser, Tree};

use super::ids::{Row, Symbols};
use super::signature::{
    ANYONE, Engine, IDENTIFIER_SLOTS, Parameter, has_region, is_area_tag, object_targets, trailing_fields,
};
use super::{BcsAction, BcsBlock, BcsObject, BcsResponse, BcsScript, BcsTrigger, write};

/// JavaScript `Number(text)` for the token shapes BAF numbers use (decimal, `0b`, `0o`).
fn js_number(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let radix = |prefix: &str, r: u32| {
        lower
            .strip_prefix(prefix)
            .and_then(|d| u64::from_str_radix(d, r).ok())
            .map(|v| v as f64)
    };
    if let Some(v) = radix("0b", 2).or_else(|| radix("0o", 8)) {
        return Some(v);
    }
    // Rust accepts `inf` and `nan` spellings JavaScript does not; neither can be a number token.
    if lower.contains("inf") || lower.contains("nan") {
        return None;
    }
    text.parse::<f64>().ok()
}

/// JavaScript `ToInt32`: truncate, wrap modulo 2^32 into the signed range.
fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let m = v.trunc().rem_euclid(4_294_967_296.0);
    (if m >= 2_147_483_648.0 { m - 4_294_967_296.0 } else { m }) as i32
}

unsafe extern "C" {
    fn tree_sitter_baf() -> *const ();
}

/// The BAF language, from the grammar compiled in by build.rs.
pub fn language() -> tree_sitter::Language {
    // SAFETY: tree_sitter_baf is the generated parser's entry point and returns a static TSLanguage.
    tree_sitter::Language::new(unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_baf) })
}

/// A parser for BAF.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "the grammar is compiled in and its ABI pinned with the runtime's version, so it cannot be refused"
)]
pub fn parser() -> Parser {
    let mut p = Parser::new();
    p.set_language(&language())
        .expect("BAF grammar ABI is supported by this tree-sitter runtime");
    p
}

// Node kinds and field names are looked up by string: resolving them to numeric ids once was measured and made
// no difference end to end, since tree-sitter's own lookups are a rounding error beside parsing.

/// One compile problem, positioned 1-based as an editor counts.
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

/// The calls that pack an `Area` and its partner into one stored slot (measured list; see compile.ts).
const PACKED_CALLS: &[&str] = &[
    "createcreatureatlocation",
    "createitemglobal",
    "global",
    "globalgt",
    "globallt",
    "incrementglobal",
    "incrementglobalonce",
    "movetosavedlocation",
    "movetosavedlocationn",
    "realsetglobaltimer",
    "setglobal",
    "setglobalrandom",
    "setglobalrandomplus",
    "setglobaltimer",
    "setglobaltimerrandom",
    "settokenglobal",
];

const STRING_SLOTS: usize = 2;

/// A compiler bound to one install's tables.
pub struct BafCompiler {
    symbols: Symbols,
    engine: Engine,
    parser: Parser,
}

impl std::fmt::Debug for BafCompiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BafCompiler")
            .field("engine", &self.engine)
            .finish_non_exhaustive()
    }
}

impl BafCompiler {
    /// A compiler over these tables for this engine.
    #[must_use]
    pub fn new(symbols: Symbols, engine: Engine) -> Self {
        Self {
            symbols,
            engine,
            parser: parser(),
        }
    }

    /// The tables it compiles against.
    #[must_use]
    pub fn symbols(&self) -> &Symbols {
        &self.symbols
    }

    /// The engine whose conventions it writes.
    #[must_use]
    pub fn engine(&self) -> Engine {
        self.engine
    }

    /// One script; the error names its first problem and how many there were.
    ///
    /// # Errors
    /// The compiler's diagnostics, summarized.
    pub fn compile(&mut self, src: &[u8]) -> Result<Vec<u8>, String> {
        compile_baf(&mut self.parser, src, &self.symbols, self.engine).map_err(summarize)
    }
}

fn summarize(diagnostics: Vec<Diagnostic>) -> String {
    match diagnostics.first() {
        Some(first) if diagnostics.len() > 1 => format!("{first} (and {} more)", diagnostics.len() - 1),
        Some(first) => first.to_string(),
        None => "compilation failed".into(),
    }
}

/// Compiles one script: source bytes in, BCS bytes out, or every problem found.
pub fn compile_baf(
    parser: &mut Parser,
    src: &[u8],
    symbols: &Symbols,
    engine: Engine,
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    compile_tree(parser, src, symbols, engine).map(|s| write(&s))
}

pub fn compile_tree(
    parser: &mut Parser,
    src: &[u8],
    symbols: &Symbols,
    engine: Engine,
) -> Result<BcsScript, Vec<Diagnostic>> {
    let tree: Tree = parser.parse(src, None).ok_or_else(|| {
        vec![Diagnostic {
            line: 1,
            column: 1,
            message: "parser returned no tree".into(),
        }]
    })?;
    let root = tree.root_node();
    let mut errors = Vec::new();
    collect_parse_errors(root, &mut errors);
    if !errors.is_empty() {
        return Err(errors
            .into_iter()
            .map(|n| {
                let message = if n.is_missing() {
                    format!("missing {}", n.kind())
                } else {
                    "syntax error".into()
                };
                diag(n, message)
            })
            .collect());
    }
    let mut c = Compiler {
        src,
        symbols,
        engine,
        diagnostics: Vec::new(),
    };
    let script = c.script(root);
    if c.diagnostics.is_empty() {
        Ok(script)
    } else {
        Err(c.diagnostics)
    }
}

/// ERROR/MISSING nodes in document order, not descending into an ERROR (its insides are recovery debris).
fn collect_parse_errors<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
    if node.is_error() || node.is_missing() {
        out.push(node);
        return;
    }
    if !node.has_error() {
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_parse_errors(child, out);
    }
}

fn diag(node: Node, message: String) -> Diagnostic {
    let p = node.start_position();
    Diagnostic {
        line: p.row + 1,
        column: p.column + 1,
        message,
    }
}

/// Named children that carry meaning; comments are extras the grammar hangs anywhere.
fn items<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|c| c.kind() != "comment" && c.kind() != "line_comment")
        .collect()
}

/// `^Unknown(Trigger|Action)(\d+)$`, case-insensitively.
fn unknown_id(name: &str, prefix: &str) -> Option<f64> {
    let rest = name
        .get(..prefix.len())
        .filter(|p| p.eq_ignore_ascii_case(prefix))
        .map(|_| &name[prefix.len()..])?;
    (!rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        .then(|| rest.parse::<f64>().ok())
        .flatten()
}

struct Bound {
    integers: Vec<f64>,
    strings: Vec<Vec<u8>>,
    objects: Vec<BcsObject>,
    point: Option<[i32; 2]>,
}

struct Compiler<'a> {
    src: &'a [u8],
    symbols: &'a Symbols,
    engine: Engine,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Compiler<'a> {
    fn text(&self, node: Node) -> &'a str {
        // Names, numbers and markers are ASCII by the grammar; only strings carry other bytes, and those are
        // read as raw bytes by `string`.
        std::str::from_utf8(&self.src[node.byte_range()]).unwrap_or("")
    }

    fn fail(&mut self, node: Node, message: String) {
        self.diagnostics.push(diag(node, message));
    }

    fn script(&mut self, root: Node) -> BcsScript {
        let blocks = items(root)
            .into_iter()
            .filter(|n| n.kind() == "block")
            .map(|n| self.block(n))
            .collect();
        BcsScript { blocks }
    }

    fn block(&mut self, node: Node) -> BcsBlock {
        let mut triggers = Vec::new();
        let Some(if_clause) = node.child_by_field_name("if") else {
            return BcsBlock {
                triggers,
                responses: Vec::new(),
            };
        };
        for item in items(if_clause) {
            if item.kind() == "or_marker" {
                triggers.push(self.or_marker(item));
                continue;
            }
            let Some(call) = item.child_by_field_name("call") else {
                continue;
            };
            let mut cursor = item.walk();
            let negated = item.children(&mut cursor).any(|c| c.kind() == "!");
            if self.call_name(call).eq_ignore_ascii_case("triggeroverride") {
                let args = self.arguments(call);
                if args.len() != 2 || args[1].kind() != "call_expr" {
                    self.fail(
                        call,
                        "TriggerOverride takes an object and the trigger it retargets".into(),
                    );
                    continue;
                }
                let next = self.next_trigger_object(call, args[0]);
                triggers.push(next);
                let t = self.trigger(args[1], negated);
                triggers.push(t);
                continue;
            }
            let t = self.trigger(call, negated);
            triggers.push(t);
        }
        let responses = match node.child_by_field_name("then") {
            Some(then) => items(then)
                .into_iter()
                .filter(|i| i.kind() == "response")
                .map(|i| self.response(i))
                .collect(),
            None => Vec::new(),
        };
        BcsBlock { triggers, responses }
    }

    fn response(&mut self, node: Node) -> BcsResponse {
        let weight = match node.child_by_field_name("weight") {
            Some(w) => self.integer(w) as f64,
            None => 0.0,
        };
        let actions = items(node)
            .into_iter()
            .filter(|i| i.kind() == "action")
            .map(|i| self.action(i))
            .collect();
        BcsResponse { weight, actions }
    }

    fn call_name(&self, call: Node) -> &'a str {
        call.child_by_field_name("func").map(|f| self.text(f)).unwrap_or("")
    }

    fn arguments<'t>(&self, call: Node<'t>) -> Vec<Node<'t>> {
        let mut cursor = call.walk();
        call.children_by_field_name("args", &mut cursor).collect()
    }

    /// The row whose argument count fits; the last fitting, else the last.
    fn select(rows: &[Row], count: usize) -> Option<&Row> {
        if rows.len() <= 1 {
            return rows.first();
        }
        let fitting: Vec<&Row> = rows
            .iter()
            .filter(|r| r.parsed.as_ref().is_some_and(|p| p.parameters.len() == count))
            .collect();
        if fitting.is_empty() {
            rows.last()
        } else {
            fitting.last().copied()
        }
    }

    fn trigger(&mut self, call: Node, negated: bool) -> BcsTrigger {
        let name = self.call_name(call);
        if let Some(id) = unknown_id(name, "UnknownTrigger") {
            return self.empty_trigger(id, negated);
        }
        let args = self.arguments(call);
        let symbols = self.symbols;
        let Some(row) = Self::select(symbols.trigger_by_name(name), args.len()) else {
            self.fail(call, format!("this game's TRIGGER.IDS has no trigger called {name}"));
            return self.empty_trigger(0.0, negated);
        };
        let mut b = self.bind(call, row, &args);
        let int = |i: usize| b.integers.get(i).copied().unwrap_or(0.0);
        let ints = vec![row.id as f64, int(0), if negated { 1.0 } else { 0.0 }, int(1), int(2)];
        let object = if b.objects.is_empty() {
            self.empty_object()
        } else {
            b.objects.swap_remove(0)
        };
        BcsTrigger {
            ints,
            point: (self.engine == Engine::Pst).then(|| b.point.unwrap_or([0, 0])),
            strings: std::mem::take(&mut b.strings),
            object,
        }
    }

    fn empty_trigger(&self, id: f64, negated: bool) -> BcsTrigger {
        BcsTrigger {
            ints: vec![id, 0.0, if negated { 1.0 } else { 0.0 }, 0.0, 0.0],
            point: (self.engine == Engine::Pst).then_some([0, 0]),
            strings: vec![Vec::new(), Vec::new()],
            object: self.empty_object(),
        }
    }

    fn next_trigger_object(&mut self, call: Node, target: Node) -> BcsTrigger {
        let symbols = self.symbols;
        let Some(row) = Self::select(symbols.trigger_by_name("NextTriggerObject"), 1) else {
            self.fail(
                call,
                "this game's TRIGGER.IDS has no NextTriggerObject, so TriggerOverride cannot be written".into(),
            );
            return self.empty_trigger(0.0, false);
        };
        let mut t = self.empty_trigger(row.id as f64, false);
        t.object = self.object(target);
        t
    }

    fn or_marker(&mut self, node: Node) -> BcsTrigger {
        let symbols = self.symbols;
        let Some(row) = Self::select(symbols.trigger_by_name("OR"), 1) else {
            self.fail(node, "this game's TRIGGER.IDS has no OR".into());
            return self.empty_trigger(0.0, false);
        };
        let mut t = self.empty_trigger(row.id as f64, false);
        t.ints[1] = match node.child_by_field_name("count") {
            Some(c) => self.integer(c) as f64,
            None => 0.0,
        };
        t
    }

    fn action(&mut self, node: Node) -> BcsAction {
        let Some(mut call) = node.child_by_field_name("call") else {
            return self.empty_action(0.0);
        };
        let mut acting = None;
        if self.call_name(call).eq_ignore_ascii_case("actionoverride") {
            let args = self.arguments(call);
            if args.len() != 2 || args[1].kind() != "call_expr" {
                self.fail(
                    call,
                    "ActionOverride takes an object and the action it applies to".into(),
                );
                return self.empty_action(0.0);
            }
            acting = Some(self.object(args[0]));
            call = args[1];
        }
        let name = self.call_name(call);
        if let Some(id) = unknown_id(name, "UnknownAction") {
            let mut a = self.empty_action(id);
            a.objects = self.objects(acting, Vec::new());
            return a;
        }
        let args = self.arguments(call);
        let symbols = self.symbols;
        let Some(row) = Self::select(symbols.action_by_name(name), args.len()) else {
            self.fail(call, format!("this game's ACTION.IDS has no action called {name}"));
            return self.empty_action(0.0);
        };
        let b = self.bind(call, row, &args);
        let point = b.point.unwrap_or([0, 0]);
        let int = |i: usize| b.integers.get(i).copied().unwrap_or(0.0);
        BcsAction {
            id: row.id as f64,
            ints: vec![int(0), f64::from(point[0]), f64::from(point[1]), int(1), int(2)],
            objects: self.objects(acting, b.objects),
            strings: b.strings,
        }
    }

    fn empty_action(&self, id: f64) -> BcsAction {
        BcsAction {
            id,
            objects: self.objects(None, Vec::new()),
            ints: vec![0.0; 5],
            strings: vec![Vec::new(), Vec::new()],
        }
    }

    /// Always three: the acting-object override, then the call's own two object slots.
    fn objects(&self, acting: Option<BcsObject>, args: Vec<BcsObject>) -> Vec<BcsObject> {
        let mut args = args.into_iter();
        vec![
            acting.unwrap_or_else(|| self.empty_object()),
            args.next().unwrap_or_else(|| self.empty_object()),
            args.next().unwrap_or_else(|| self.empty_object()),
        ]
    }

    fn bind(&mut self, call: Node, row: &Row, args: &[Node]) -> Bound {
        static NONE: Vec<Parameter> = Vec::new();
        let parameters = row.parsed.as_ref().map(|p| &p.parameters).unwrap_or(&NONE);
        if args.len() != parameters.len() {
            let n = parameters.len();
            self.fail(
                call,
                format!(
                    "{} takes {n} argument{}, not {}",
                    row.signature,
                    if n == 1 { "" } else { "s" },
                    args.len()
                ),
            );
        }
        let mut b = Bound {
            integers: Vec::new(),
            strings: Vec::new(),
            objects: Vec::new(),
            point: None,
        };
        for (index, parameter) in parameters.iter().enumerate() {
            let Some(&arg) = args.get(index) else { continue };
            match parameter.ty {
                b'I' => {
                    let v = self.enumerated(arg, parameter);
                    b.integers.push(v as f64);
                }
                b'S' => {
                    let s = self.string(arg);
                    b.strings.push(s);
                }
                b'O' => {
                    let o = self.object(arg);
                    b.objects.push(o);
                }
                b'P' => b.point = Some(self.point(arg)),
                _ => self.fail(
                    arg,
                    format!(
                        "{} takes an argument of a type BCS has no stored form for",
                        row.signature
                    ),
                ),
            }
        }
        b.strings = self.pack(call, parameters, std::mem::take(&mut b.strings));
        b
    }

    fn pack(&mut self, call: Node, parameters: &[Parameter], values: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let tags: Vec<&str> = parameters
            .iter()
            .filter(|p| p.ty == b'S')
            .map(|p| p.tag.as_str())
            .collect();
        let packs = PACKED_CALLS.contains(&self.call_name(call).to_lowercase().as_str());
        let value = |i: usize| values.get(i).cloned().unwrap_or_default();
        let mut slots: Vec<Vec<u8>> = Vec::new();
        let mut i = 0;
        while i < tags.len() {
            let pair = packs && i + 1 < tags.len() && (is_area_tag(tags[i]) || is_area_tag(tags[i + 1]));
            if pair {
                let (area, name) = if is_area_tag(tags[i]) {
                    (value(i), value(i + 1))
                } else {
                    (value(i + 1), value(i))
                };
                let mut s = area;
                s.extend_from_slice(&name);
                slots.push(s);
                i += 2;
            } else {
                slots.push(value(i));
                i += 1;
            }
        }
        if slots.len() > STRING_SLOTS {
            self.fail(
                call,
                format!("this call's strings do not fit the {STRING_SLOTS} a record stores"),
            );
            slots.truncate(STRING_SLOTS);
        }
        while slots.len() < STRING_SLOTS {
            slots.push(Vec::new());
        }
        slots
    }

    fn string(&mut self, node: Node) -> Vec<u8> {
        if node.kind() != "string" {
            let t = self.text(node);
            self.fail(node, format!("expected a quoted string, not {t}"));
            return Vec::new();
        }
        let bytes = &self.src[node.byte_range()];
        bytes[1..bytes.len() - 1].to_vec()
    }

    fn point(&mut self, node: Node) -> [i32; 2] {
        let coords: Vec<i32> = items(node).into_iter().map(|c| self.integer(c)).collect();
        if coords.len() != 2 {
            let t = self.text(node);
            self.fail(node, format!("expected a point like [640.480], not {t}"));
            return [0, 0];
        }
        [coords[0], coords[1]]
    }

    fn enumerated(&mut self, node: Node, parameter: &Parameter) -> i32 {
        match node.kind() {
            "number" => return self.integer(node),
            "object_ref" => {
                let components = items(node);
                if components.len() == 1 {
                    return self.enumerated(components[0], parameter);
                }
            }
            _ => {}
        }
        let text = self.text(node);
        if node.kind() != "identifier" {
            self.fail(node, format!("expected a number, not {text}"));
            return 0;
        }
        let value = parameter.table.as_deref().and_then(|t| self.symbols.value(t, text));
        match (value, &parameter.table) {
            (Some(v), _) => v,
            (None, None) => {
                self.fail(
                    node,
                    format!("{text} is a name where a number belongs, and this argument names no table"),
                );
                0
            }
            (None, Some(t)) => {
                self.fail(
                    node,
                    format!("this game's {}.IDS does not name {text}", t.to_uppercase()),
                );
                0
            }
        }
    }

    fn integer(&mut self, node: Node) -> i32 {
        let text = self.text(node);
        let neg = text.starts_with('-');
        let body = if neg { &text[1..] } else { text };
        let value = if body.len() >= 2 && body[..2].eq_ignore_ascii_case("0x") {
            let digits: String = body[2..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            u128::from_str_radix(&digits, 16)
                .ok()
                .map(|v| if neg { -(v as f64) } else { v as f64 })
        } else {
            js_number(text)
        };
        match value.filter(|v| v.is_finite()) {
            Some(v) => to_int32(v),
            None => {
                self.fail(node, format!("{text} is not a number"));
                0
            }
        }
    }

    fn empty_object(&self) -> BcsObject {
        let targets = object_targets(self.engine).len();
        let trailing = trailing_fields(self.engine);
        BcsObject {
            ints: vec![0.0; targets - trailing + IDENTIFIER_SLOTS],
            region: has_region(self.engine).then_some([-1; 4]),
            string: Vec::new(),
            trailing: (trailing > 0).then(|| vec![0.0; trailing]),
        }
    }

    fn object(&mut self, node: Node) -> BcsObject {
        let targets = object_targets(self.engine).len();
        let trailing = trailing_fields(self.engine);
        let mut fields = vec![0.0; targets];
        let mut slots: Vec<f64> = Vec::new();
        let mut text = Vec::new();
        let mut layer = Some(node);
        while let Some(l) = layer {
            layer = None;
            match l.kind() {
                "call_expr" => {
                    let name = self.call_name(l);
                    let id = self.identifier(l, name);
                    slots.push(f64::from(id));
                    layer = self.arguments(l).first().copied();
                    // Empty parentheses name an implicit `Myself` inside, as the reference reads `Name()`:
                    // `LastSeenBy()` stores as `LastSeenBy(Myself)`, not as a bare `LastSeenBy`.
                    if layer.is_none() {
                        let myself = self.identifier(l, "Myself");
                        slots.push(f64::from(myself));
                    }
                }
                "identifier" => {
                    let name = self.text(l);
                    let id = self.identifier(l, name);
                    slots.push(id as f64);
                }
                "string" => text = self.string(l),
                "object_ref" | "point" => self.object_fields(l, &mut fields),
                _ => {
                    let t = self.text(l);
                    self.fail(l, format!("{t} is not an object"));
                }
            }
        }
        // Stored innermost first.
        slots.reverse();
        if slots.len() > IDENTIFIER_SLOTS {
            self.fail(node, format!("an object nests at most {IDENTIFIER_SLOTS} identifiers"));
            slots.truncate(IDENTIFIER_SLOTS);
        }
        slots.resize(IDENTIFIER_SLOTS, 0.0);
        let mut ints: Vec<f64> = fields[..targets - trailing].to_vec();
        ints.extend_from_slice(&slots);
        BcsObject {
            ints,
            region: has_region(self.engine).then_some([-1; 4]),
            string: text,
            trailing: (trailing > 0).then(|| fields[targets - trailing..].to_vec()),
        }
    }

    fn identifier(&mut self, node: Node, name: &str) -> i32 {
        if let Some(v) = self.symbols.value("OBJECT", name) {
            return v;
        }
        self.fail(node, format!("this game's OBJECT.IDS does not name {name}"));
        0
    }

    fn object_fields(&mut self, node: Node, fields: &mut [f64]) {
        let components = items(node);
        if components.len() == 1 && self.text(components[0]).eq_ignore_ascii_case(ANYONE) {
            return;
        }
        let targets = object_targets(self.engine);
        if components.len() > targets.len() {
            self.fail(
                node,
                format!(
                    "this game's objects take at most {} fields, not {}",
                    targets.len(),
                    components.len()
                ),
            );
            return;
        }
        for (index, component) in components.into_iter().enumerate() {
            let table = targets[index];
            if component.kind() == "number" {
                fields[index] = self.integer(component) as f64;
                continue;
            }
            let name = self.text(component);
            let value = self
                .symbols
                .value(table, name)
                .map(|v| if table == "SUBRACE" { v & 0xffff } else { v });
            match value {
                Some(v) => fields[index] = v as f64,
                None => self.fail(component, format!("this game's {table}.IDS does not name {name}")),
            }
        }
    }
}
