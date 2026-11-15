# Releasing

Releases are driven entirely by git tags pushed to GitHub Actions: the tag name selects what gets built and published, and pushing a tag is the only release trigger. This document is the canonical reference for the repository's tag scheme and the procedure for each release stream.

## Governing rule

The extension is the repository's primary product, so it uses the bare, GitHub-standard `vX.Y.Z` tag. Every other releasable artifact is a component and carries a name-prefixed tag, `<component>/vX.Y.Z`. Only the reusable Action additionally has a moving major alias, because Action consumers pin to a git ref; npm consumers pin a semver range, so the library packages do not need one.

## Tag forms

| Tag form                | Workflow              | Result                                                                                                                                                                    |
| ----------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `vX.Y.Z`                | `build.yml`           | Builds the VSIX, publishes it to the VS Marketplace and Open VSX, publishes `@bgforge/mls-server` to npm, and creates the GitHub Release (with SBOM and SLSA provenance). |
| `binary/vX.Y.Z`         | `publish-library.yml` | Publishes `@bgforge/binary` to npm.                                                                                                                                       |
| `format/vX.Y.Z`         | `publish-library.yml` | Publishes `@bgforge/format` to npm.                                                                                                                                       |
| `transpile/vX.Y.Z`      | `publish-library.yml` | Publishes `@bgforge/transpile` to npm.                                                                                                                                    |
| `tssl/vX.Y.Z`           | `publish-library.yml` | Publishes `@bgforge/tssl` to npm.                                                                                                                                         |
| `ssl/vX.Y.Z`            | `publish-library.yml` | Publishes `@bgforge/ssl` to npm.                                                                                                                                          |
| `fgimg/vX.Y.Z`          | `fgimg.yml`           | Publishes native `fgimg` binaries and `SHA256SUMS` on a GitHub Release.                                                                                                   |
| `actions/<name>/vX.Y.Z` | none                  | Immutable release ref for a reusable Action (`<name>` is `binary`, `format`, `transpile`, or `tssl`).                                                                     |
| `actions/<name>/v1`     | none                  | Moving major alias, re-pointed to the latest `actions/<name>/v1.x`.                                                                                                       |

`build.yml` filters its push trigger to `v[0-9]+.[0-9]+.[0-9]+`, `publish-library.yml` to the `<lib>/v...` patterns,
and `fgimg.yml` to `fgimg/v[0-9]+.[0-9]+.[0-9]+`. The other workflows do not accept tag pushes.
Each release tag starts only its own workflow. Every `actions/*` tag starts no workflow: an Action is consumed
directly from its source at the pinned git ref, not built or published.

### Releasing fgimg

The version in `fgimg/vX.Y.Z` must equal `crates/fgimg-cli/Cargo.toml`'s package version; a mismatch fails before
building. Run the `fgimg` workflow manually to build and smoke-test every target without creating a release.
For a release, push the commit first, then create and push its `fgimg/vX.Y.Z` tag.

The workflow cross-builds on Ubuntu: Linux x64 with musl-tools, Linux arm64 and macOS universal2 with
cargo-zigbuild, and Windows x64 with MinGW. It runs `--help` and converts a committed BAMC fixture to BAM,
comparing every output byte with the expected fixture. Linux arm64 runs under qemu; the other smoke runs use
Linux x64, macOS Intel, macOS arm64 and Windows runners. Both macOS slices must pass.

Only after all builds and smoke runs pass does the workflow create the release with `fgimg` (Linux x64),
`fgimg-arm64` (Linux arm64), `fgimg-macos` (universal2), `fgimg.exe` (Windows x64), and `SHA256SUMS`.
The binaries are unsigned. The release job downloads the tested artifacts and does not rebuild them.
The component release does not replace the extension as the repository's latest release.

### Release assets

The `vX.Y.Z` release carries the VSIX, the SBOM, the editor bundles, and
`bgforge-mls-tree-sitter-grammars.zip` - the generated tree-sitter parsers, which are gitignored in the
repository and so cannot be built from a clone (see [grammars/README.md](../grammars/README.md)). All
of them are globbed into the release from `dist/`, and the same glob feeds the SLSA provenance subjects,
so a new `dist/*.zip` is covered by both without being listed again.

The grammar bundle is built on every push, not only on tags, so a non-tag build attaches it to the
`bgforge-mls-bundles` CI artifact beside the editor bundles - the same `dist/*.zip` glob. That is where an
unreleased grammar fix is available from; releases remain the only published channel. Every release step that
publishes nothing (E2E, the SBOM, the provenance hashes) runs on every push as well, so a toolchain bump breaks a
branch build before it can break a release; the SBOM is generated there but published with a release only.

## Pre-release checklist

Walk this before tagging a `vX.Y.Z` extension release. The detailed procedures are in the sections below; this is the preflight that catches what is easy to forget. The extension ships regardless of the npm library versions (see _The server and VSIX bundle their libraries_ below), so nothing forces a library or Action release alongside it: a component that changed since its own last tag must be released deliberately here, or it ships stale to its own consumers while the extension moves on.

- [ ] **Upstream data refreshed.** Pull the latest engine data so the release ships current definitions: run `pnpm update-data`, which refreshes Infinity Engine BAF actions/triggers from IESDP (`ie-update`) and Fallout SSL data from sfall (`fallout-update`), then regenerates the derived data and recompiles the TextMate JSON. Review the resulting diff under `server/data/` and `syntaxes/`; any user-visible additions or changes belong in the changelog below. Separately, check for a newer **sslc** compiler release (`sfall-team/sslc`): if one exists, bump the `sslc-emscripten-noderawfs` tarball URL in `server/package.json` and refresh its `pnpm-lock.yaml` integrity (evolve the lockfile incrementally - see `docs/dependencies.md`).
- [ ] **Version bumped past the last tag.** `package.json` and `server/package.json` carry the same new version, and it is greater than the most recent `vX.Y.Z` tag - re-tagging the current version is a no-op. Confirm with `node -p "require('./package.json').version"`, `node -p "require('./server/package.json').version"`, and `git tag --list 'v*' --sort=-v:refname | head -1`.
- [ ] **Changelog finalized.** Rename the `## Unreleased` heading in `docs/changelog.md` to the new version, and confirm every user-facing change since the last tag is listed - features, bug fixes, and behavior changes alike (`git log --oneline <last-tag>..HEAD` for the source set). Implementation-only commits (refactors, tests, CI, build) stay out, and so do reusable Action changes, which go in `actions/<name>/CHANGELOG.md` (_Releasing a reusable Action_ below).
- [ ] **Independently-versioned libraries checked.** `@bgforge/binary`, `@bgforge/format`, `@bgforge/transpile`, `@bgforge/tssl`, and `@bgforge/ssl` version on their own tags; their npm packages and CLIs (`fgbin`, `fgfmt`, `fgtp`, `tssl`, `ssl`) update only when you tag them. If `binary/src`, `format/src`, `transpilers/src`, `compilers/tssl/src`, or `compilers/ssl/src` carries unreleased changes you want on npm (`pnpm view @bgforge/<pkg> version` vs the `package.json`), bump and tag each (`binary/vX.Y.Z`, `format/vX.Y.Z`, `transpile/vX.Y.Z`, `tssl/vX.Y.Z`, `ssl/vX.Y.Z`) - see _Releasing a library_ below.
- [ ] **Reusable Actions checked.** `actions/binary`, `actions/format`, `actions/transpile`, and `actions/tssl` are consumed at a pinned git ref, so a consumer on `actions/<name>/v1` sees a change to the ACTION only when you move that alias. Add its changelog section, cut a new `actions/<name>/vX.Y.Z` and re-point `actions/<name>/v1` when `actions/**` has changed since that action's last tag - its own `action.yml` or the shared `actions/_shared/` scripts. A library release counts: it moves the Action's `version` default, so the new CLI reaches Action consumers only with a new Action tag, cut after the library is on npm; why is in _Releasing a reusable Action_ below.
- [ ] **Security advisories cleared.** Run `pnpm audit`, and review the repository's open **Dependabot security alerts** (Security tab; which Dependabot channels are on is in [supply-chain.md](supply-chain.md)) and the **CodeQL** / **OpenSSF Scorecard** code-scanning findings. A new high-severity advisory is a release blocker, not a note-for-later: resolve each before tagging - bump the dependency, add a `pnpm` override pin, or, when the vulnerable path is genuinely unreachable, dismiss it with a recorded rationale. See [dependencies.md](dependencies.md).
- [ ] **Pins and overrides still necessary.** Each version pin and override is a workaround for a specific upstream state, not a permanent fixture. Walk every entry in [dependencies.md](dependencies.md) and the `overrides` + `minimumReleaseAgeExclude` in `pnpm-workspace.yaml`. For each deliberate hold, check whether its "revisit when X" trigger is now met (a matured major shipped, an advisory closed, an upstream patched its bundled dep so the override is redundant); for each override, test removing it (`pnpm install` + the gate) and keep only the minimal set still required. Drop what is no longer needed and keep the recorded rationale current for what stays.
- [ ] **Release secrets valid.** The tag workflow publishes with the `VS_MARKETPLACE_TOKEN`, `OPEN_VSX_TOKEN` and `NPM_TOKEN` repository secrets; an expired token fails its publish step after the GitHub Release already exists (see _Recovering from a partial release_ below).
- [ ] **Full gate green.** `pnpm build:all && pnpm test:all` passes (the cross-subsystem close-out gate) - run it last, on the final tree, after any library bump, security fix, or override drop above.
- [ ] **CI green on the release commit.** The Build run for the commit you are about to tag passed: it runs E2E and the SBOM, which `test:all` excludes.
- [ ] **Commit, tag, push.** Commit the version bump and changelog as `Update changelog, bump version: X.Y.Z`, then tag `vX.Y.Z` and push the tag.

## Releasing the extension (`vX.Y.Z`)

Root `package.json` and `server/package.json` must carry identical versions; they ship together as the VSIX and the `@bgforge/mls-server` npm package (check the current value with `node -p "require('./package.json').version"`).

1. Bump the version in both `package.json` and `server/package.json`.
2. Update `docs/changelog.md` with the user-facing changes.
3. Commit as `Update changelog, bump version: X.Y.Z`.
4. Tag `vX.Y.Z` and push the tag.

### Recovering from a partial release

The GitHub Release is created before the extension is pushed to the marketplaces, and the `@bgforge/mls-server` npm publish runs last, so a failed publish step leaves the GitHub Release and every earlier publish in place.

This repository's releases are published as immutable (the releases API reports `"immutable": true` for recent tags; check the newest with `gh api repos/BGforgeNet/BGforge-MLS/releases/latest --jq .immutable`): once published, a release's assets cannot be replaced or deleted, and its tag cannot be reused even if the release is deleted. Re-running the tag workflow therefore fails at the GitHub Release step, which re-uploads the assets, before it reaches the publish steps. So a failure that happens after the GitHub Release exists is completed by hand, from the VSIX attached to that release, once the cause (usually an expired token) is fixed:

- a marketplace: publish that VSIX with the registry's CLI (`vsce publish --packagePath <vsix>` for the Visual Studio Marketplace, `ovsx publish <vsix>` for Open VSX) and the same token the workflow uses;
- npm: run `./scripts/publish-server.sh` from a checkout of the tag.

A failure before the GitHub Release step leaves no release behind, and re-running the workflow is then safe; the marketplace steps set `skipDuplicate`, so a registry that already carries the version is skipped.

## Releasing a library (`binary` / `format` / `transpile` / `tssl` / `ssl`)

The library packages version independently of the extension and of each other. Each library and its bundled CLI (`fgbin`, `fgfmt`, `fgtp`, `tssl`, `ssl`) share one `package.json`, so a library and its CLI always move together. Workspace consumers (`server/`, `client/`) reference the packages via `workspace:*`, so bumping a library version does not require updating dependents.

1. Bump the version in the library's `package.json` (`binary/package.json`, `format/package.json`, `transpilers/package.json` for `@bgforge/transpile`, `compilers/tssl/package.json`, or `compilers/ssl/package.json`). For a library a reusable Action installs, set the same version as the `version` default in `actions/<name>/action.yml`; the test suite fails until the two match.
2. Add a `## X.Y.Z` section to the library's `CHANGELOG.md` covering its consumer-facing changes since the last tag - the CLI, parser/serializer output, and public API. Editor UI changes belong in the extension changelog (`docs/changelog.md`), not here. Each library's `CHANGELOG.md` is in its `files` allowlist, so it ships in the npm tarball.
3. Commit.
4. Tag `<lib>/vX.Y.Z`, matching the new version exactly, and push the tag.

`publish-library.yml` resolves the tag prefix to the package, verifies the tag version matches the package's `package.json`, runs the package's build and tests, then publishes to npm with provenance. How that publish authenticates - and how a package moves to trusted publishing - is described in _npm authentication_ below.

### The server and VSIX bundle their libraries (no release ordering)

Neither the published `@bgforge/mls-server` nor the VSIX declares an `@bgforge/*` package as a runtime dependency. The server bundles `@bgforge/format` and the transpilers into `server/out/server.js`, and the VSIX bundles `@bgforge/binary` and `@bgforge/binary-editor` into the client bundle (esbuild externalizes only `vscode` and `esbuild-wasm`); `@bgforge/format` is a `devDependency` of `server/`, consumed at build time. So a fresh `npm install @bgforge/mls-server` resolves no `@bgforge/*` packages, and the extension and the libraries release in any order. A library bump is needed only to publish that library's own npm package and CLI for external consumers.

## npm authentication (tokens and trusted publishing)

Two workflows publish to npm: `publish-library.yml` (the published libraries, on `<lib>/vX.Y.Z` tags) and
`build.yml` (`@bgforge/mls-server`, on the extension's `vX.Y.Z` tag). Both authenticate with the `NPM_TOKEN`
repository secret, passed to the publish step as `NODE_AUTH_TOKEN`, and both jobs carry `id-token: write` so
the publish can attest SLSA provenance.

### The first publish of a new package name

A trusted publisher can only be configured on a package that already exists on npm, so a brand-new package
name cannot start on OIDC - its first publish has to go through `NPM_TOKEN`. Two things bite only on a first
publish:

- The token must be allowed to CREATE a package. A granular access token restricted to an explicit package
  allowlist publishes the existing packages happily and still fails on a new name; scope it to the `@bgforge`
  scope, or use an automation token, before tagging.
- The package must be published public. `scripts/publish-lib.sh` passes `--access public`, and the library
  manifests also set `publishConfig.access`; a scoped package would otherwise be rejected as private.

### Migrating a package to trusted publishing

Trusted publishing is configured per package on npmjs.com, naming this repository and the workflow that
publishes it (`publish-library.yml` for a library, `build.yml` for the server). It can be adopted one package
at a time, and switching one over needs no workflow change: npm attempts the OIDC exchange before it reads
any configured credentials, and on success replaces the auth token for that request. So a package publishes
over OIDC from the moment its trusted publisher exists, while the rest keep using the token.

`pnpm publish` performs the OIDC exchange and the provenance signing itself rather than delegating to
`npm publish`, so what matters is the pinned pnpm (`packageManager`) and a `pnpm/action-setup` that can install
it - see the `pnpm` entry in [dependencies.md](dependencies.md).

Once a package is on trusted publishing npm generates its provenance automatically, so the explicit
`--provenance` flag becomes redundant for it - harmless, and still doing the work for every package left on
the token path.

### Why `NPM_TOKEN` comes out afterwards

While the secret is still set, a broken trusted-publisher configuration does not fail the release: the
publish quietly falls back to the token, and the package drops from the Trusted Publisher trust tier back to
Provenance without saying so. Remove `NODE_AUTH_TOKEN` from a publish step once every package that step can
publish has a working trusted publisher, so a misconfiguration fails loudly instead.

Trust tiers are safe to climb and not to descend: pnpm refuses to install a version whose trust level
regressed from the previous one (`ERR_PNPM_TRUST_DOWNGRADE`), so a package that has published with provenance
must keep publishing with at least provenance.

## Releasing a reusable Action (`actions/<name>/vX.Y.Z`)

The repo publishes four reusable Actions - `actions/binary`, `actions/format`, `actions/transpile`, and `actions/tssl` - each versioned independently. An Action is consumed as `uses: BGforgeNet/BGforge-MLS/actions/<name>@<ref>`. Releasing one is purely a matter of tags; there is nothing to build or publish.

An Action's tag covers the Action and, by default, the CLI version it drives. Each installs its CLI from npm rather than building the repo at the pinned ref - `npm install -g "@bgforge/<pkg>@${PKG_VERSION}"`, with `PKG_VERSION` taken from the caller's `version` input. That input defaults to the version in the library's `package.json` at the tagged commit, and a guard test under `scripts/utils/test/` keeps the two equal, so bumping a library also edits its Action. A library release therefore reaches Action consumers on the default only when the Action is re-tagged; a consumer who sets `version: latest` gets it as soon as it is published.

1. Add a `## X.Y.Z` section to `actions/<name>/CHANGELOG.md` covering the Action's consumer-facing changes since its last tag - its inputs, outputs, and what a run commits or checks. Changes to the CLI it installs belong in that library's changelog, not here.
2. Choose the commit to release. It must contain the `actions/<name>/` directory (changelog included), the shared `actions/_shared/` directory it sources at runtime, and the current, filtered `build.yml`, and the library version its `version` default names must already be on npm (`pnpm view @bgforge/<pkg> version`). A commit from before the trigger was filtered is unsafe: its `build.yml` runs on every tag and would start a full extension release on the Action tag push.
3. Create the immutable tag and move the major alias to it (example for `binary`; substitute `format`, `transpile` or `tssl`):
   ```
   git tag actions/binary/v1.0.0 <commit>
   git tag -f actions/binary/v1 <commit>
   git push origin actions/binary/v1.0.0
   git push -f origin actions/binary/v1
   ```
4. Bump the major (`v2`) for breaking changes to that Action's interface. The four Actions version independently - a bump to one does not move the others.

The workflow that runs for any tag push is read from the tagged commit, not from the default branch - which is why the chosen commit must already carry the filtered `build.yml`.

## Safety notes

- A bare `vX.Y.Z` always means the extension. Never tag a library or the Action with an unprefixed `vX.Y.Z`, or you start a full extension release at whatever version `package.json` currently holds.
- Tag-name typos that match no pattern - a missing `v`, or a two-part version like `binary/v1.2` - trigger nothing. They fail safe rather than misfire.
