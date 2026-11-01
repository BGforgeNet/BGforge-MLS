# The mod-script subset

What the engine compiles: the constructs `mods/bench2/main.ts`, `mods/ua/main.ts` and the generated API
(`crates/core-node/ts/generated.ts`) use, as `fgbin script inventory` lists them, each marked:

- `in`: the front end compiles it and the interpreter runs it;
- `rewrite`: the mod was changed to avoid it (the replacement is named); the front end rejects it with its position;
- `host`: the engine implements it natively, behind the declaration the TypeScript file gives.

Types come from declarations: every parameter, field and return of a script-defined function or class member is
annotated; a local takes its initializer's type. Numbers are 64-bit integers: the mods do integer arithmetic only,
and every codec the API reads is an integer codec, so `/` is an error.

Two run-time semantics differ from JavaScript's, and a mod relying on either needs a rewrite:

- A `let` or `const` in a loop body is one binding per function call, not one per iteration: a closure created in an
  iteration and called after it sees the binding's latest value.
- `for`-`of` iterates a snapshot taken when the loop starts: an element added during the loop is not visited, and
  one removed is.

## Statements

| Construct                                                                                                | Mark    | Notes                                                                                                                             |
| -------------------------------------------------------------------------------------------------------- | ------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `const`, `let` (`VariableDeclaration`), with array and object patterns                                   | in      |                                                                                                                                   |
| `if`, `switch`/`case`, `for`, `for`-`of`, `break`, `continue`, `return`, `throw`                         | in      | `for`-`of` over arrays, `Map`, `Set` and their `keys`/`values`/`entries`                                                          |
| `try`/`catch`/`finally`                                                                                  | in      | a caught value is an `Error` (`instanceof Error` holds), its `message` the thrown text                                            |
| `function`, arrow functions, closures                                                                    | in      | a closure captures variables by reference                                                                                         |
| `class` with fields, a constructor, methods, getters, setters, `static`, `extends`                       | in      | a member's body is compiled when the program reaches it                                                                           |
| Generator functions (`function*`, `yield`)                                                               | rewrite | `Array2`'s iterator in `mods/ua/main.ts` became `list()` returning an array; `Game.items()` in the generated API is never reached |
| `import` of the API and of the host modules below                                                        | in      | any other import is an error                                                                                                      |
| `export default` of the mod's `main`; the API module's exports                                           | in      |                                                                                                                                   |
| `interface`, `type` aliases, literal-union types, tuple, function and array types, `readonly`, `as`, `!` | in      | types only; `as` and `!` change no value                                                                                          |

## Expressions

| Construct                                                                                                          | Mark    | Notes                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------ | ------- | ----------------------------------------------------------------------------------------------------------------------- |
| Number, string, boolean literals; template literals; array and object literals; spread of an array, `Map` or `Set` | in      |                                                                                                                         |
| `+` `-` `<` `<=` `>` `>=` `===` `!==` `>>>`, unary `!` `-`, `++` `--`, `=` `+=` `??=`, `&&` `\|\|` `??`, `?:`      | in      | `+` on strings concatenates                                                                                             |
| Member access, computed access (an array index, a `Record` key), optional chaining `?.`                            | in      | `?.` before a member name only; an optional call or element access, or a link after `?.` in the same chain, is an error |
| `new` of a script class, `Map`, `Set`, `Error`                                                                     | in      |                                                                                                                         |
| `RegExpLiteral`                                                                                                    | rewrite | the literal-resref check in `quotedAlternatives` became a character loop                                                |
| `DataView`, `getUint32`, `Buffer#subarray`, `Buffer#toString`                                                      | rewrite | `creValid` reads the creature's header fields (`signature`, `version`, the section offsets and counts)                  |

## Built-ins

| Name                                                                                                                                                              | Mark |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- |
| Array: `length`, `push`, `map`, `filter`, `flatMap`, `forEach`, `some`, `includes`, `join`, `slice`, `sort`, `toReversed`, `entries`, `Array.from({ length }, f)` | in   |
| `Map`: `get`, `set`, `has`, `keys`, `values`, `entries`, `size`; `Set`: `add`, `has`, `size`                                                                      | in   |
| String: `length`, `toLowerCase`, `toUpperCase`, `includes`, `slice`, `startsWith`                                                                                 | in   |
| `Math.round`, `performance.now`, `console.error`, `String(x)`, `Buffer.from(text, "utf8")`                                                                        | in   |
| `Uint8Array`: `length`                                                                                                                                            | in   |

## Host modules

| Module                                        | Members                                                                                                                                   | Mark                                                 |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| `crates/core-node/ts/addon.ts` (`NativeCore`) | every member the generated API calls                                                                                                      | host: the `session-ie` session                       |
| `mods/host.ts` (`ModHost`)                    | `component`, `readText`, `fileExistsInGame`, `dialogActions`, `patchDialogActions`, `scriptText`, `patchScriptText`, `replaceScriptBlock` | host: the `scripts-ie` DLG and BCS codecs            |
| `mods/lib/weidu-regex.ts`                     | `stringMatchesRegexp`, `replaceEvaluate`, `globalReplace`                                                                                 | host: WeiDU's `Str` semantics over the `regex` crate |
| `mods/lib/weidu-text.ts`                      | `read2daEntriesNow`, `readTra`                                                                                                            | host                                                 |
| `mods/lib/weidu-game.ts`                      | `gameIs`, `engineIs`, `gameIncludes`                                                                                                      | host                                                 |
| `mods/run-mod.ts`                             | `ModReport`                                                                                                                               | type only                                            |
