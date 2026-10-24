//! The mod installer with Boa as the script runner: the mod's TypeScript with its types stripped runs on the
//! embedded engine, over the engine-neutral host in `host-ie`.
//!
//! `fgjs-boa <mod.ts> --game <dir> --backup <dir> --component <n> [--var k=v ...] [--fail-after k]
//! [--corrupt-staged r] [--trace]`: as `fginstall run`, with the same one-line `run-mod:` JSON report.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Instant;

use boa_engine::builtins::promise::PromiseState;
use boa_engine::module::{ModuleLoader, Referrer};
use boa_engine::object::builtins::{JsArray, JsMap, JsUint8Array};
use boa_engine::property::PropertyKey;
use boa_engine::{
    Context, JsError, JsNativeError, JsObject, JsResult, JsString, JsValue, Module, NativeFunction, Source, js_string,
};
use host_ie::harness::{self, Options, lap};
use host_ie::modules::{BOOTSTRAP, Modules, PRELUDE, RUN};
use host_ie::ops::{Host, OPS, Op, Owner};
use host_ie::value::Val;
use serde_json::{Map, json};
use session_ie::Session;

type JsVal = Val<JsObject>;

thread_local! {
    /// The run's host. Boa's safe native functions capture only `Copy` values, so they reach the host here.
    static HOST: RefCell<Option<Rc<Host>>> = const { RefCell::new(None) };
    static STARTED: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

fn host() -> JsResult<Rc<Host>> {
    HOST.with(|h| h.borrow().clone())
        .ok_or_else(|| JsNativeError::error().with_message("no host").into())
}

fn describe(err: &JsError, ctx: &mut Context) -> String {
    match err.try_native(ctx) {
        Ok(native) => native.to_string(),
        Err(_) => err.to_string(),
    }
}

/// Loads each module once, by its resolved path, through `host-ie`'s resolution and transpiling.
struct Loader {
    modules: Rc<Modules>,
    loaded: RefCell<HashMap<String, Module>>,
}

impl ModuleLoader for Loader {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: boa_engine::module::ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let base = referrer
            .path()
            .map_or_else(|| BOOTSTRAP.to_owned(), |p| p.to_string_lossy().into_owned());
        let specifier = request.specifier().to_std_string_escaped();
        let name = self
            .modules
            .resolve(&base, &specifier)
            .map_err(|m| JsNativeError::typ().with_message(m))?;
        if let Some(m) = self.loaded.borrow().get(&name) {
            return Ok(m.clone());
        }
        let source = self
            .modules
            .source(&name)
            .map_err(|m| JsNativeError::syntax().with_message(m))?;
        let module = Module::parse(
            Source::from_bytes(&source).with_path(Path::new(&name)),
            None,
            &mut context.borrow_mut(),
        )?;
        self.loaded.borrow_mut().insert(name, module.clone());
        Ok(module)
    }
}

fn text(s: &JsString) -> JsResult<String> {
    s.to_std_string()
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()).into())
}

fn to_val(v: &JsValue, ctx: &mut Context) -> JsResult<JsVal> {
    if v.is_undefined() {
        return Ok(Val::Undefined);
    }
    if v.is_null() {
        return Ok(Val::Null);
    }
    if let Some(b) = v.as_boolean() {
        return Ok(Val::Bool(b));
    }
    if let Some(n) = v.as_number() {
        return Ok(Val::Num(n));
    }
    if let Some(s) = v.as_string() {
        return Ok(Val::Str(text(&s)?));
    }
    if let Some(f) = v.as_callable() {
        return Ok(Val::Func(f));
    }
    let Some(o) = v.as_object() else {
        return Err(JsNativeError::typ().with_message("a value the host cannot take").into());
    };
    if let Ok(a) = JsArray::from_object(o.clone()) {
        let len = a.length(ctx)?;
        return Ok(Val::Array(
            (0..len)
                .map(|i| to_val(&a.get(i, ctx)?, ctx))
                .collect::<JsResult<_>>()?,
        ));
    }
    if let Ok(bytes) = JsUint8Array::from_object(o.clone()) {
        let len = bytes.length(ctx)?;
        return Ok(Val::Bytes(
            (0..len)
                .map(|i| {
                    let n = bytes.get(i, ctx)?.as_number().unwrap_or(0.0);
                    #[expect(clippy::cast_possible_truncation, reason = "a Uint8Array element is 0 to 255")]
                    #[expect(clippy::cast_sign_loss, reason = "a Uint8Array element is 0 to 255")]
                    Ok(n as u8)
                })
                .collect::<JsResult<_>>()?,
        ));
    }
    let mut fields = Vec::new();
    for key in o.own_property_keys(ctx)? {
        let name = match &key {
            PropertyKey::String(s) => text(s)?,
            PropertyKey::Index(i) => i.get().to_string(),
            PropertyKey::Symbol(_) => continue,
        };
        let item = o.get(key, ctx)?;
        fields.push((name, to_val(&item, ctx)?));
    }
    Ok(Val::Record(fields))
}

fn from_val(v: JsVal, ctx: &mut Context) -> JsResult<JsValue> {
    Ok(match v {
        Val::Undefined => JsValue::undefined(),
        Val::Null => JsValue::null(),
        Val::Bool(b) => JsValue::from(b),
        Val::Num(n) => JsValue::from(n),
        Val::Str(s) => JsValue::from(JsString::from(s.as_str())),
        Val::Bytes(b) => JsUint8Array::from_iter(b, ctx)?.into(),
        Val::Array(items) => {
            let values = items
                .into_iter()
                .map(|item| from_val(item, ctx))
                .collect::<JsResult<Vec<_>>>()?;
            JsArray::from_iter(values, ctx).into()
        }
        Val::Record(fields) => {
            let o = JsObject::with_object_proto(ctx.intrinsics());
            for (k, item) in fields {
                let item = from_val(item, ctx)?;
                o.create_data_property_or_throw(JsString::from(k.as_str()), item, ctx)?;
            }
            o.into()
        }
        Val::NumMap(entries) => {
            let map = JsMap::new(ctx);
            for (k, item) in entries {
                let item = from_val(item, ctx)?;
                #[expect(clippy::cast_precision_loss, reason = "TRA string numbers are far below 2^53")]
                map.set(JsValue::from(k as f64), item, ctx)?;
            }
            map.into()
        }
        Val::Func(f) => f.into(),
    })
}

/// Runs one host operation for the script, turning a host failure into a thrown `Error`.
fn call_op(op: Op, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let vals = args.iter().map(|a| to_val(a, ctx)).collect::<JsResult<Vec<_>>>()?;
    let host = host()?;
    let result = {
        let mut callback = |f: &JsObject, a: Vec<JsVal>| -> Result<JsVal, String> {
            let js = a
                .into_iter()
                .map(|v| from_val(v, ctx))
                .collect::<JsResult<Vec<_>>>()
                .map_err(|e| e.to_string())?;
            match f.call(&JsValue::undefined(), &js, ctx) {
                Ok(returned) => to_val(&returned, ctx).map_err(|e| e.to_string()),
                Err(e) => Err(describe(&e, ctx)),
            }
        };
        host.call(op, &vals, &mut callback)
    };
    match result {
        Ok(v) => from_val(v, ctx),
        Err(message) => Err(JsNativeError::error().with_message(message).into()),
    }
}

fn function(f: NativeFunction, ctx: &Context) -> JsValue {
    f.to_js_function(ctx.realm()).into()
}

/// `globalThis.__fg`: the native core, the mod host, the native modules' functions and the prelude's helpers.
fn install(ctx: &mut Context, o: &Options, component: i64) -> JsResult<()> {
    let fg = JsObject::with_object_proto(ctx.intrinsics());
    let core = JsObject::with_object_proto(ctx.intrinsics());
    let mod_host = JsObject::with_object_proto(ctx.intrinsics());
    for &(owner, name, op) in OPS {
        let f = function(
            NativeFunction::from_copy_closure(move |_, args, ctx| call_op(op, args, ctx)),
            ctx,
        );
        let target = match owner {
            Owner::Core => &core,
            Owner::ModHost => &mod_host,
            Owner::Module(_) => &fg,
        };
        target.set(js_string!(name), f, true, ctx)?;
    }
    #[expect(clippy::cast_precision_loss, reason = "a component number is small")]
    mod_host.set(js_string!("component"), JsValue::from(component as f64), true, ctx)?;
    fg.set(js_string!("core"), core, true, ctx)?;
    fg.set(js_string!("host"), mod_host, true, ctx)?;
    fg.set(
        js_string!("varsJson"),
        JsString::from(o.vars_json().as_str()),
        true,
        ctx,
    )?;
    let utf8 = NativeFunction::from_copy_closure(|_, args, ctx| {
        let s = args.first().and_then(JsValue::as_string).unwrap_or_default();
        Ok(JsUint8Array::from_iter(text(&s)?.into_bytes(), ctx)?.into())
    });
    fg.set(js_string!("utf8"), function(utf8, ctx), true, ctx)?;
    let now = NativeFunction::from_copy_closure(|_, _, _| {
        let ms = STARTED.with(|s| s.borrow().map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0));
        Ok(JsValue::from(ms))
    });
    fg.set(js_string!("now"), function(now, ctx), true, ctx)?;
    let eprint = NativeFunction::from_copy_closure(|_, args, _| {
        let s = args.first().and_then(JsValue::as_string).unwrap_or_default();
        eprintln!("{}", s.to_std_string_escaped());
        Ok(JsValue::undefined())
    });
    fg.set(js_string!("eprint"), function(eprint, ctx), true, ctx)?;
    ctx.global_object().set(js_string!("__fg"), fg, true, ctx)?;
    Ok(())
}

fn eval(ctx: &mut Context, code: &str) -> Result<JsValue, String> {
    ctx.eval(Source::from_bytes(code)).map_err(|e| describe(&e, ctx))
}

fn run(args: &[String]) -> Result<(), String> {
    STARTED.with(|s| *s.borrow_mut() = Some(Instant::now()));
    let o = Options::parse(args)?;
    let mut mark = Instant::now();
    let mut phases = Map::new();
    let modules = Rc::new(Modules::new(&o.script)?);
    let host = Rc::new(Host::new(Session::open(&o.game)?, i64::from(o.component), o.trace));
    HOST.with(|h| *h.borrow_mut() = Some(host.clone()));
    phases.insert("openMs".to_owned(), json!(lap(&mut mark)));
    let report = {
        let loader = Rc::new(Loader {
            modules: modules.clone(),
            loaded: RefCell::new(HashMap::new()),
        });
        let mut ctx = Context::builder()
            .module_loader(loader)
            .build()
            .map_err(|e| e.to_string())?;
        let ctx = &mut ctx;
        install(ctx, &o, host.component()).map_err(|e| describe(&e, ctx))?;
        eval(ctx, PRELUDE)?;
        let bootstrap = modules.source(BOOTSTRAP)?;
        let module = Module::parse(
            Source::from_bytes(&bootstrap).with_path(Path::new(BOOTSTRAP)),
            None,
            ctx,
        )
        .map_err(|e| describe(&e, ctx))?;
        let promise = module.load_link_evaluate(ctx);
        ctx.run_jobs().map_err(|e| describe(&e, ctx))?;
        match promise.state() {
            PromiseState::Fulfilled(_) => {}
            PromiseState::Rejected(err) => return Err(describe(&JsError::from_opaque(err), ctx)),
            PromiseState::Pending => return Err("the bootstrap module did not settle".to_owned()),
        }
        phases.insert("loadMs".to_owned(), json!(lap(&mut mark)));
        eval(ctx, RUN)?;
        let report = ctx
            .global_object()
            .get(js_string!("__fgReport"), ctx)
            .map_err(|e| describe(&e, ctx))?;
        report
            .as_string()
            .map(|s| s.to_std_string_escaped())
            .ok_or("the mod's report is not a string")?
    };
    phases.insert("runMs".to_owned(), json!(lap(&mut mark)));
    HOST.with(|h| h.borrow_mut().take());
    let host = Rc::try_unwrap(host).map_err(|_| "the engine still holds the host after the run")?;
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
