//! The mod installer with QuickJS as the script runner: the mod's TypeScript with its types stripped runs on the
//! embedded engine, over the engine-neutral host in `host-ie`.
//!
//! `fgjs-quickjs <mod.ts> --game <dir> --backup <dir> --component <n> [--var k=v ...] [--fail-after k]
//! [--corrupt-staged r] [--trace]`: as `fginstall run`, with the same one-line `run-mod:` JSON report.

use std::process::ExitCode;
use std::rc::Rc;
use std::time::Instant;

use host_ie::harness::{self, Options, lap};
use host_ie::modules::{BOOTSTRAP, Modules, PRELUDE, RUN};
use host_ie::ops::{Host, OPS, Op, Owner};
use host_ie::value::Val;
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::prelude::Rest;
use rquickjs::{
    Array, CatchResultExt, Constructor, Context, Ctx, Exception, Function, Module, Object, Runtime, TypedArray, Value,
};
use serde_json::{Map, json};
use session_ie::Session;

type JsVal<'js> = Val<Function<'js>>;

struct Resolve(Rc<Modules>);

impl Resolver for Resolve {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        self.0
            .resolve(base, name)
            .map_err(|m| rquickjs::Error::new_resolving_message(base, name, m))
    }
}

struct Load(Rc<Modules>);

impl Loader for Load {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self
            .0
            .source(name)
            .map_err(|m| rquickjs::Error::new_loading_message(name, m))?;
        Module::declare(ctx.clone(), name, source)
    }
}

fn to_val<'js>(v: &Value<'js>) -> rquickjs::Result<JsVal<'js>> {
    if v.is_undefined() {
        return Ok(Val::Undefined);
    }
    if v.is_null() {
        return Ok(Val::Null);
    }
    if let Some(b) = v.as_bool() {
        return Ok(Val::Bool(b));
    }
    if let Some(n) = v.as_number() {
        return Ok(Val::Num(n));
    }
    if let Some(s) = v.as_string() {
        return Ok(Val::Str(s.to_string()?));
    }
    if let Some(f) = v.as_function() {
        return Ok(Val::Func(f.clone()));
    }
    if let Some(a) = v.as_array() {
        return Ok(Val::Array(
            a.iter::<Value<'js>>()
                .map(|item| to_val(&item?))
                .collect::<rquickjs::Result<_>>()?,
        ));
    }
    if let Ok(bytes) = TypedArray::<u8>::from_value(v.clone()) {
        // Element by element, which needs no unsafe view of the buffer; the only byte arguments are short TLK strings.
        return Ok(Val::Bytes(
            (0..bytes.len())
                .map(|i| bytes.get::<_, u8>(u32::try_from(i).unwrap_or(u32::MAX)))
                .collect::<rquickjs::Result<_>>()?,
        ));
    }
    if let Some(o) = v.as_object() {
        return Ok(Val::Record(
            o.props::<String, Value<'js>>()
                .map(|p| {
                    let (k, item) = p?;
                    Ok((k, to_val(&item)?))
                })
                .collect::<rquickjs::Result<_>>()?,
        ));
    }
    Err(rquickjs::Error::new_from_js("value", "host value"))
}

fn from_val<'js>(ctx: &Ctx<'js>, v: JsVal<'js>) -> rquickjs::Result<Value<'js>> {
    Ok(match v {
        Val::Undefined => Value::new_undefined(ctx.clone()),
        Val::Null => Value::new_null(ctx.clone()),
        Val::Bool(b) => Value::new_bool(ctx.clone(), b),
        Val::Num(n) => Value::new_number(ctx.clone(), n),
        Val::Str(s) => rquickjs::String::from_str(ctx.clone(), &s)?.into_value(),
        Val::Bytes(b) => TypedArray::<u8>::new(ctx.clone(), b)?.into_value(),
        Val::Array(items) => {
            let a = Array::new(ctx.clone())?;
            for (i, item) in items.into_iter().enumerate() {
                a.set(i, from_val(ctx, item)?)?;
            }
            a.into_value()
        }
        Val::Record(fields) => {
            let o = Object::new(ctx.clone())?;
            for (k, item) in fields {
                o.set(k, from_val(ctx, item)?)?;
            }
            o.into_value()
        }
        Val::NumMap(entries) => {
            let map: Object<'js> = ctx.globals().get::<_, Constructor<'js>>("Map")?.construct(())?;
            let set: Function<'js> = map.get("set")?;
            for (k, item) in entries {
                set.call::<_, Value<'js>>((rquickjs::function::This(map.clone()), k, from_val(ctx, item)?))?;
            }
            map.into_value()
        }
        Val::Func(f) => f.into_value(),
    })
}

/// Runs one host operation for the script, turning a host failure into a thrown `Error`.
fn call_op<'js>(ctx: &Ctx<'js>, host: &Host, op: Op, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
    let vals = args.iter().map(to_val).collect::<rquickjs::Result<Vec<_>>>()?;
    let mut callback = |f: &Function<'js>, a: Vec<JsVal<'js>>| -> Result<JsVal<'js>, String> {
        let js = a
            .into_iter()
            .map(|v| from_val(ctx, v))
            .collect::<rquickjs::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        let returned: Value<'js> = f.call((Rest(js),)).catch(ctx).map_err(|e| e.to_string())?;
        to_val(&returned).map_err(|e| e.to_string())
    };
    match host.call(op, &vals, &mut callback) {
        Ok(v) => from_val(ctx, v),
        Err(message) => Err(Exception::throw_message(ctx, &message)),
    }
}

/// `globalThis.__fg`: the native core, the mod host, the native modules' functions and the prelude's helpers.
fn install<'js>(ctx: &Ctx<'js>, host: &Rc<Host>, o: &Options, started: Instant) -> rquickjs::Result<()> {
    let fg = Object::new(ctx.clone())?;
    let core = Object::new(ctx.clone())?;
    let mod_host = Object::new(ctx.clone())?;
    for &(owner, name, op) in OPS {
        let h = host.clone();
        let f = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
            call_op(&ctx, &h, op, &args.0)
        })?;
        match owner {
            Owner::Core => core.set(name, f)?,
            Owner::ModHost => mod_host.set(name, f)?,
            Owner::Module(_) => fg.set(name, f)?,
        }
    }
    mod_host.set("component", host.component())?;
    fg.set("core", core)?;
    fg.set("host", mod_host)?;
    fg.set("varsJson", o.vars_json())?;
    fg.set(
        "utf8",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, text: String| {
            TypedArray::<u8>::new(ctx, text.into_bytes())
        })?,
    )?;
    fg.set(
        "now",
        Function::new(ctx.clone(), move || started.elapsed().as_secs_f64() * 1000.0)?,
    )?;
    fg.set(
        "eprint",
        Function::new(ctx.clone(), |text: String| eprintln!("{text}"))?,
    )?;
    ctx.globals().set("__fg", fg)
}

fn run(args: &[String]) -> Result<(), String> {
    let started = Instant::now();
    let o = Options::parse(args)?;
    let mut mark = Instant::now();
    let mut phases = Map::new();
    let modules = Rc::new(Modules::new(&o.script)?);
    let host = Rc::new(Host::new(Session::open(&o.game)?, i64::from(o.component), o.trace));
    phases.insert("openMs".to_owned(), json!(lap(&mut mark)));
    let report = {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_loader(Resolve(modules.clone()), Load(modules.clone()));
        let context = Context::full(&rt).map_err(|e| e.to_string())?;
        context.with(|ctx| -> Result<String, String> {
            let thrown = |e: rquickjs::CaughtError<'_>| e.to_string();
            install(&ctx, &host, &o, started).catch(&ctx).map_err(thrown)?;
            ctx.eval::<(), _>(PRELUDE).catch(&ctx).map_err(thrown)?;
            let bootstrap = modules.source(BOOTSTRAP)?;
            Module::evaluate(ctx.clone(), BOOTSTRAP, bootstrap)
                .catch(&ctx)
                .map_err(thrown)?
                .finish::<()>()
                .catch(&ctx)
                .map_err(thrown)?;
            phases.insert("loadMs".to_owned(), json!(lap(&mut mark)));
            ctx.eval::<(), _>(RUN).catch(&ctx).map_err(thrown)?;
            ctx.globals().get::<_, String>("__fgReport").catch(&ctx).map_err(thrown)
        })?
    };
    phases.insert("runMs".to_owned(), json!(lap(&mut mark)));
    let host = Rc::try_unwrap(host).map_err(|_| "the engine still holds the host after its runtime was dropped")?;
    harness::finish(host.into_state(), &o, modules.root.as_deref(), &report, phases, mark)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("run-mod: {message}");
            ExitCode::FAILURE
        }
    }
}
