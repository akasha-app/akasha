# Overview

Discussion draft. Every part of Akasha on one page, which of them run as
processes and which as libraries.

```mermaid
flowchart LR
  services["Services"]
  files["Local files"]
  gate["Gate"]
  senses["Senses"]
  reflex["Reflex"]
  secretary(["Secretary"])
  task[("Task")]
  cortex[("Cortex")]
  archive[("Archive")]
  services <--> gate
  gate -->|arrivals| senses
  gate -->|the person's words| reflex
  files --> senses
  task -->|due work| senses
  senses -->|signal| reflex
  reflex -->|starts| secretary
  secretary -->|reads changes| senses
  secretary <--> task
  secretary <--> cortex
  secretary <--> archive
  secretary -->|asks to act| gate
```

## Parts

| Part | Job | Runs as | State |
| --- | --- | --- | --- |
| Gate | Holds accounts and keys, applies limits, is the only way to outside services | Resident process | Rust, first version; never connected to a real service |
| Senses | Notices changes, the passing of time included | Command; a resident `watch` beside Reflex | Rust, experimental; `watch` not released |
| Reflex | Starts the agent and limits how often | Resident process, part of the `akasha` command | Rust, first version; never run with a real account |
| Task | Keeps open work | Command | Rust, first version |
| Cortex | Keeps and recalls memories | Command | Rust, experimental |
| Archive | Keeps finished writing | Command | Rust, experimental |
| Secretary | Judges and acts | An existing agent, confined, one process per run | Runs for Claude Code, Codex and Pi |
| Core | Data root, private directories, error shape, skill installation | Library | Proposed |

The person starts Reflex, and Gate once an outside service is connected.
Everything else runs when called.

## Process or library?

**Between components, processes.**

- The secretary can be any agent, and what every agent can do is run a
  command. Task, Cortex, Archive and Senses need one in any case.
- Gate must be a process of its own. A library runs inside its caller, so
  the caller could read the keys.
- Components are released separately. If Reflex contained Senses as a
  library, its copy and the installed command could differ in version and
  write the same data.
- Any part can be replaced or restarted alone.

A process costs its start. That matters little beside starting an agent.
Where it does matter, as with the embedding model in Cortex, one process
already accepts many requests.

**Within a component, and for what all share, libraries.** Each command is
a thin layer over a library, for tests and for a later need to embed it.
The rules every component must follow alike belong in one library rather
than in several copies, which have already
[drifted apart](questions.md#where-components-differ-from-the-conventions).

## Gate and Senses

Gate talks to the services. It passes what arrives to Senses without
judging it, except for what the person says to the secretary, which goes to
Reflex. Senses asks through it for what it must fetch. Senses decides what
counts as a change, keeps it and applies the exclusions. No key leaves
Gate, not even one for reading.

Gate has a separate entrance for each role: the person, who connects
accounts and approves; Senses, which only reads; Reflex, which takes the
person's words; and the secretary, which reads and asks to act. The
confinement of the agent opens only the last one. Otherwise the secretary
could present itself as the person and approve its own request.

Famulen, an earlier assistant of the same author, has a gateway library in
Rust. Its vault and its connections to services can be taken over. Its
callers, limits, consent and delivery do not fit. [Gate](gate.md) compares
the two and proposes the design.

## Talking

The person talks with the secretary over Slack, through Gate, as described
in [Talking with the person](talking.md).

## Repositories

**Proposal.** Keep a repository for every part that is useful alone, and
let one named `akasha` turn them into a secretary.

| Repository | Delivers |
| --- | --- |
| `akasha` | The `akasha` command, the skills that use several components, the `akasha-core` library and these documents |
| `akasha-senses`, `akasha-cortex`, `akasha-archive`, `akasha-task`, `akasha-gate` | One command each, with the skill for that command |

The `akasha` command:

- runs Reflex, which has no use without the rest and so needs neither a
  repository nor a command of its own;
- confines the agent, and tries on request whether the confinement holds;
- installs the skill of a secretary;
- says what runs, what waits and why nothing happens.

It does not do this yet:

- install the components in versions tested together, and update them;
- install the skills of all components for the agents the person uses;
- start at login.

Its skill says how to be a secretary: how to go from a change to an
action, when to speak and how to look back on past work. A component's
skill says only how to use that component.

`akasha-core` holds only what every component must do identically, such as
the data root, private directories, the error shape and the installation
of skills. What merely happens to be similar stays in the components.
Otherwise every change to it would become a release of everything. It
lives in the `akasha` repository, since it states in code what the
conventions there state in words.

One repository for everything would make shared changes easier and rule
out mismatched versions. It would also tie every release together and
build Cortex's inference engine for a change in Task. Reconsider it if
most changes turn out to touch several repositories.

The name `akasha` is taken on crates.io by an unrelated recording tool, so
the command is distributed as a release file and not under that name
there. `akasha-core` was free on 2026-12-19.
