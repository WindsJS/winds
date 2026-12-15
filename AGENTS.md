# AGENTS.md

Winds is a compiled front-end framework: a `.winds` file goes through a Rust compiler built on oxc and comes out as DOM code plus a small signals runtime. The language is defined in `spec/SPEC.md`, and its terms in `GLOSSARY.md`.

## Done means `bun run verify` passes

`bun run verify` checks formatting, runs clippy with warnings as errors, runs the Rust tests, rebuilds the native addon, runs the Bun tests, checks the size budget of the examples (`bun run size`), then runs the browser tests in `e2e/` (`bun run e2e`). Fix formatting with `cargo fmt`.

- The Bun tests and the Vite plugin load the compiler through the native addon in `packages/windsjs/native/` (gitignored). After any Rust change, rebuild it with `bun run build:native`; `verify` does this for you.
- On Windows the addon copy fails while a dev server or test run has it loaded. Stop that process first.
- The browser tests drive each app with Playwright on headless Chromium and on obscura, a headless browser with its own engine. Install both once with `bun run e2e:install`; when obscura is missing, its tests are skipped.
- `bun run eval` asks Claude to do the tasks in `bench/ai-eval/tasks.js` with `spec/llms.txt` as its only guide, then reports how many answers pass `winds check` as written and after `--fix`. It calls the Claude API, which is billed, so it is not part of `verify`: run it when asked, or to measure a change to `llms.txt`. `bun run eval --codex <model> --effort <level>` asks the Codex CLI instead, through its own sign-in.
- A spec that needs something obscura lacks skips that engine with `test.skip` and names what is missing. Its `WebSocket` carries no messages, so hot updates are tested on Chromium only.

## Snapshots

Compiler output is snapshot-tested: each `crates/*/tests/fixtures/*.winds` file has a `.snap` file beside it in `tests/snapshots/`. `cargo-insta` is not installed, so update snapshots with:

```sh
INSTA_UPDATE=always INSTA_FORCE_PASS=1 cargo test -p winds_compiler
```

Then read the `.snap` diff line by line: it is the review of your change. A new syntax form or codegen path gets a line in a fixture.

## Invariants

- **Same-length desugar.** `winds_syntax` replaces the keywords with TypeScript of the same byte length, so oxc spans are source spans. Every rewrite of the logic keeps each byte at its offset.
- **Names.** The compiler imports the runtime as `$` from `windsjs/internal`, or `windsjs/internal/server` for the server, and every name it generates starts with `$$`. User code that declares `$` gets W0307.
- **Explicit ownership.** The runtime renders inside `scope()` with tracking off. Every effect, listener and child block registers its disposer with the current owner. User `effect`s are queued until their nodes are in the document.
- **Stable ranges.** A fragment that starts with an anchor gets a leading separator node, so the first and last nodes of a block's range stay fixed while it updates.
- **One walk for both sides.** The server writes `<!--[-->…<!--]-->` around each block, component and slot, and `<!---->` before each list item; hydration counts a marked block as one node. A change to the server's output changes what the client walks, so the browser tests cover both. Hydration lives in `hydrate.ts`, which the DOM helpers reach through one hook, so a bundle that never hydrates leaves it out.
- **Spec first.** A language change updates `spec/SPEC.md` and `spec/llms.txt` in the same commit. The spec is what users and AI agents learn Winds from.

## Diagnostics

Each user-facing error has a stable code, a span on the source that caused it, and a `help` line that says what to write instead. Each code has a section in `spec/ERRORS.md`, which `winds explain` prints; a test fails when a code has none. The code ranges are:

| Range | Area |
|---|---|
| `W00xx` | TypeScript errors and internal errors |
| `W01xx` | Logic |
| `W02xx` | Markup syntax |
| `W03xx` | Compiler checks |
| `W04xx` | Lint rules and formatting |

Take the next free number in the range. Codes are permanent: a retired code is never given a new meaning.

## Style

- Rust follows `rustfmt.toml` (120 columns).
- TypeScript and JavaScript: 2-space indent, single quotes, no semicolons.
- Comments explain why, in one line. Mark a known limit as `// shortcut: <the limit>, <when to upgrade>`.

## Commits

One-line Conventional Commits, for example `feat(compiler): add @switch` or `fix(runtime): keep focus on reorder`. Write the subject line only, with no body and no co-author trailer.
