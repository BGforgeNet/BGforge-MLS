# Changelog

Notable changes to the `actions/transpile` Action. CLI changes: `transpilers/CHANGELOG.md`.

## 1.2.1

- `version` defaults to `@bgforge/transpile` 0.6.1, which validates the argument count for `Global()`.
- Set `typecheck: false` to skip TypeScript checks with compiler version 0.6.0 or later.

## 1.2.0

- `version` defaults to `@bgforge/transpile` 0.6.0. It type-checks each script and refuses one with type errors, so a
  mod's CI now fails on them; set `version` to `0.5.1` to keep the old CLI. TBAF and TD values are computed as
  TypeScript evaluates them, and what BAF or D cannot express is refused.

## 1.1.0

- `actions/setup-node` v7.1.0.
- `version` defaults to `@bgforge/transpile` 0.5.1, the release this Action was tested with, instead of `latest`, so
  a pinned Action tag installs a known CLI. Set `version: latest` to keep the newest release on every run.

## 1.0.4

- Fix: when the last file in the changed list no longer exists, such as one the push deleted, the step no longer
  fails with no message and no outputs.

## 1.0.3

- Breaking: `.tssl` dropped; use `actions/tssl`.
- README examples use `actions/checkout@v7`.

## 1.0.2

- `actions/setup-node` v6.5.0.

## 1.0.1

- Node.js 24 instead of 22.
- Fork PR guard skipped under `check: true`, so fork PRs can run the check.
- Fix: fork PR guard also covers `pull_request_target`.

## 1.0.0

- First release: regenerate or check (`check: true`) the output of changed `.tbaf`/`.td`/`.tssl` sources; an edited
  output maps back to its source.
