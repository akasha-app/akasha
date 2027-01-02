# Akasha

Akasha turns an AI agent such as Claude Code, Codex or Pi into a secretary
of one person's own that acts without being asked and grows. This
repository describes the whole and holds the `akasha` command: what notices
changes, keeps tasks, starts the agent, confines it, hands work to the crew
and shows the person what waits. Cortex, Archive and Gate are components of their own. All of them
are tools toward that aim, not the aim.

## How it is built

**Test first.** Red → green → refactor. Write the failing test before the
code that makes it pass.

**Each layer holds one thing.** Put a fact in the one layer that owns it,
and nowhere else.

| Layer | Holds |
| --- | --- |
| `docs/concept.md` | what Akasha is, for whom, and the principles |
| `docs/spec/` | what the components promise together |
| `docs/adr/` | one decision that binds more than one component, and why |
| `docs/design/` | how the `akasha` command is designed and why |
| Tests | the details that pin the behaviour of the command down |
| Comments | why something is not done another way |
| A component's repository | everything that concerns that component alone |

- Before writing, fixing or reviewing a record, read `docs/adr/README.md`;
  before writing, fixing or reviewing a spec, read `docs/spec/README.md`.
- Before describing what a component does, check its current `main`, in its
  code as well as its documents. When they disagree, follow the code and
  report the difference.
- Changing a promise here does not change a component. Fix the gap in the
  component's repository.
- Examples are fictional. Never use real notes, logs or names.
- Dependencies are current. Before adding or bumping one, look up its latest
  release in the registry.
- Errors and records never carry a person's text, such as a note, a title or
  a value from the settings. What exists to hold it, the Inbox, the Tasks, the
  errands and the Journal, is the exception, and never gives it to a log.
- An agent of Akasha's is never started without its confinement. A failure to
  apply it ends the run. The crew is the person's own agent and has none.

## Quality gate

Run `just ci` before reporting a change as done. CI runs the same recipe.

The program holds the pages that are drawn in the browser. Run `just web` once
before calling `cargo` by hand, and again after a change below `web/`.

After changing what the agent may touch, or how it is started, also run
`just confinement` on macOS and on Linux. It starts programs that try to get
out and cannot run inside another sandbox, so use a disposable machine.

Set `AKASHA_DIR` to a temporary directory whenever you run the command. The
default is the person's own data.

## Layout

| Path | What lives there |
| --- | --- |
| `docs/` | concept, specs, ADRs and design |
| `crates/akasha-task/` | the Tasks, which know nothing of the rest of Akasha |
| `src/` | the library and the `akasha` command |
| `web/` | the pages drawn in the browser, built into the command by `build.rs` |
| `web/new/` | the pages that will replace them, held only with the feature `new-pages`, which no release has |
| `tests/` | `akasha serve` with an agent that fails and one that stands in, and with a service that stands in, what a release must not have, `akasha task`, Senses, erasing, and the confinement |
| `skills/` | the skill of a secretary, which each run is also told, and that of `akasha task` |
| `nix/` | how `flake.nix` fetches what the pages are made with |
| `scripts/` | the version stamp the release runs and `just ci` checks, and the packaging and macOS signing of a release |
| `.github/` | CI workflows |

## Language

English for documents, code, messages of the command and commits.

## Commits

Scoped Commits:

```
<scope>: <description>

<why this change is needed>
```

The description starts in lower case, has no trailing period and stays
within 72 characters. The body explains why.

| Scope | Covers |
| --- | --- |
| `docs` | README, concept and writing conventions |
| `spec` | `docs/spec/` |
| `adr` | `docs/adr/` |
| `confine` | what the agent may touch, the proxy and `akasha check` |
| `run` | one run: the agent's session, permission requests, records and Journal |
| `senses` | the sources, the Inbox and what Gate hands over |
| `triage` | what the small models judge, for the Inbox and for Gate |
| `tasks` | open work |
| `crew` | errands and the agents that carry them out |
| `serve` | when a run starts, the resident program and the status |
| `web` | the page, its login and erasing |
| `skills` | `skills/` and their installation |
| `build` | `Cargo.toml`, `flake.nix`, `nix/`, `justfile`, toolchain, `scripts/` |
| `ci` | `.github/workflows/` |
