# Akasha

Akasha turns an AI agent such as Claude Code, Codex or Pi into a secretary
of your own: one that acts without being asked, finishes what it takes on
and grows with you.

This repository holds the `akasha` command and the description of Akasha as a
whole. The tools with a use of their own live in their own repositories.

**Being rebuilt, not released yet.** The documents describe the target. The
command still follows the [earlier shape](docs/design/overview.md#what-is-built):
it was tried with invented notes and a stand-in for the model, never with a
real account, and the secretary reaches nobody but you.

| Component | Answers | State |
| --- | --- | --- |
| Akasha | What came in, what is still open, and is it worth waking the secretary? | Being rebuilt here |
| [Cortex](https://github.com/akasha-app/akasha-cortex), the memory | What do I know that matters here? | Experimental |
| [Archive](https://github.com/akasha-app/akasha-archive) | Where is the text we finished? | Experimental |
| [Gate](https://github.com/akasha-app/akasha-gate) | May this go out, and what came of it? | First version, not connected |

The secretary decides what the answers mean and acts within the limits you
set. Those rest on [confining the agent](docs/design/confinement.md) and on
[Gate](docs/design/gate.md). You [talk with it](docs/design/talking.md) in a
chat, and answer its questions and look into its work on
[one page](docs/design/desk.md). Work and private life can have
[a secretary each](docs/design/several-secretaries.md).

## One change, start to finish

A fictional print studio normally proofs on blue paper. Proof PX-17 was
promised to a gallery, and its coated stock needs a night to dry. This is
what Akasha aims for. Nobody has asked the secretary anything.

1. **Notice.** The studio's notes now say that pickup moves a day
   earlier. Akasha reports the lines that differ, and a small model finds
   them worth waking the secretary for.
2. **Remember.** The secretary asks Cortex about PX-17. Cortex returns
   the promise and, through a link, the drying time.
3. **Act.** The proof would not dry in time. The studio's own print
   schedule can be changed back, so the secretary moves the coating to
   today. Writing to the gallery reaches someone else, and the person has not
   asked for it, so the message waits for them.
4. **Finish.** The person shortens the message on their phone and sends it.
   The secretary follows up until the gallery confirms and records the new
   time in Cortex.
5. **Keep.** It writes a short account and saves it in Archive, where the
   person can read and correct it months later.
6. **Grow.** Looking back at the shortened message, the secretary remembers that this gallery gets short
   messages. The next one needs no editing.

## Set it up

These steps are for the command as it is now, with `akasha-senses` and
`akasha-task` beside it.

You need macOS, or Linux with [bubblewrap](https://github.com/containers/bubblewrap);
one of Claude Code, Codex and Pi; and `akasha-senses` and `akasha-task`.
Senses must be v0.2.0 or later, the first with `watch`. Cortex and Archive are
used when they are installed.

1. Install the command from a copy of this repository, with Nix or with a
   current stable Rust:

   ```sh
   nix profile install .
   cargo install --locked --path .
   ```

2. Name the agent in `~/.local/share/akasha/akasha/config.json`:

   ```json
   { "version": 1, "agent": { "kind": "claude" } }
   ```

3. Sign the agent in for its unattended work. It has a login and sessions
   of its own there, apart from those you use yourself:

   ```sh
   akasha agent            # then sign in as usual; Codex: akasha agent login
   ```

   This start is not confined. Claude Code on macOS keeps its login in the
   keychain, which stays closed to unattended runs. Give it a token instead:
   set `CLAUDE_CODE_OAUTH_TOKEN` where you start Reflex, and add
   `"env": ["CLAUDE_CODE_OAUTH_TOKEN"]` to `agent`.

4. Tell Senses what to read, in `~/.local/share/akasha/senses/sources.json`.
   Include the tasks, and exclude the folder the runs work in if one of your
   sources covers it:

   ```json
   {
     "version": 1,
     "sources": [
       { "id": "studio", "kind": "markdown", "root": "/home/me/studio-notes" },
       { "id": "tasks", "kind": "task" }
     ],
     "exclude": { "paths": ["/home/me/.local/share/akasha/akasha/work"] }
   }
   ```

5. See whether the confinement holds on your machine. Do this again after
   each update of the system or the agent:

   ```sh
   akasha check
   ```

6. Start Reflex and leave it running:

   ```sh
   akasha reflex
   ```

`akasha status --text` says what runs, what waits and why nothing happens.
When a run needs you, it asks in its task: `akasha-task list --text` shows
the question, and your answer lets the work go on.

If you also want an agent you start yourself to work this way, install the
skill with `akasha install skills "$HOME/.claude/skills"`, or
`"$HOME/.agents/skills"` for Codex.

### Settings

Only `version` and `agent.kind` are required. Reflex reads the file again
before each step, and an unknown name in it is an error.

```json
{
  "version": 1,
  "agent": {
    "kind": "claude",
    "program": "/home/me/bin/claude",
    "model": "sonnet",
    "hosts": ["registry.example.com"],
    "env": ["CLAUDE_CODE_OAUTH_TOKEN"]
  },
  "folders": {
    "read": ["/home/me/studio-notes"],
    "write": ["/home/me/studio-schedule"]
  },
  "allow": {
    "commands": ["git status", "git diff"],
    "kinds": ["fetch"]
  },
  "runs": {
    "per_day": 40,
    "attempts": 3,
    "parallel": 2,
    "gather": "2m",
    "retry": "5m",
    "look": "1h",
    "limit": "1h"
  }
}
```

| Name | Meaning |
| --- | --- |
| `agent.hosts` | Hosts the agent may reach besides those of its provider. Pi has none of its own, so name its provider's |
| `agent.env` | Variables it gets from where Reflex was started |
| `folders` | Your folders it may read, or read and write. Everything else of yours is closed |
| `allow` | Commands by their first words, and kinds of tools, that it may use besides the components and programs that only print. `*` allows all |
| `runs.per_day` | How many runs may start on one day |
| `runs.attempts` | How often something is tried without moving before you are asked |
| `runs.parallel` | How many tasks are worked on at the same time |
| `runs.gather` | How long changes that are not urgent are gathered |
| `runs.retry` | The wait before the next attempt, longer after each |
| `runs.look` | How often Task is asked what is due, besides the signals |
| `runs.limit` | How long one run may take |

The values shown under `runs` are the defaults. A source in Senses with
`"urgent": true` is not gathered.

## Read more

- [Concept](docs/concept.md): the purpose, who it is for and the
  principles behind it.
- [Overview](docs/design/overview.md): every part on one page.
- [Components](docs/spec/components.md): what each one is responsible for
  and what it leaves to others.
- [Working together](docs/spec/working-together.md): how the secretary carries
  material from one component to the next.
- [Conventions](docs/spec/conventions.md): what callers can expect of
  every component.
- [Decisions](docs/adr/README.md) and
  [open questions](docs/design/questions.md).

## Develop

Enter `nix develop` and run `just ci` for formatting, lint and tests.
[AGENTS.md](AGENTS.md) holds the project's conventions.

## License

MIT. See [LICENSE](LICENSE).
