# Akasha

Akasha turns an AI agent such as Claude Code, Codex or Pi into a secretary
of your own: one that acts without being asked, finishes what it takes on
and grows with you.

This repository holds the `akasha` command and the description of Akasha as a
whole. The tools with a use of their own live in their own repositories.

**Experimental.** The command was tried with invented notes and with
stand-ins for the models, Slack and GitHub. With real accounts, GitHub was
tried by hand through Gate alone, and Slack briefly with an earlier version. See
[what is built](docs/design/overview.md#what-is-built).

| Component | Answers | State |
| --- | --- | --- |
| Akasha | What came in, what is still open, and is it worth waking the secretary? | Here |
| [Cortex](https://github.com/akasha-app/akasha-cortex), the memory | What do I know that matters here? | Experimental |
| [Archive](https://github.com/akasha-app/akasha-archive) | Where is the text we finished? | Experimental |
| [Gate](https://github.com/akasha-app/akasha-gate) | May this go out, and what came of it? | Experimental |

The secretary decides what the answers mean and acts within the limits you
set. Those rest on [confining the agent](docs/design/confinement.md) and on
[Gate](docs/design/gate.md). You [talk with it](docs/design/talking.md) in a
chat, and answer its questions and look into its work on
[one page](docs/design/desk.md). Larger work it can hand to
[a crew](docs/design/crew.md), your own Claude Code or Codex. Work and private life can have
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

You need macOS, or Linux with [bubblewrap](https://github.com/containers/bubblewrap),
and one of Claude Code, Codex and Pi. Cortex (v0.6.0 or later) and Archive are
used when their commands are installed. Gate is a part of Akasha.

1. Install the command, on macOS with Apple Silicon or Linux on x86_64 or
   ARM64. With [Homebrew](https://brew.sh), Cortex and Archive come
   along, and bubblewrap on Linux:

   ```sh
   brew trust akasha-app/tap
   brew install akasha-app/tap/akasha
   ```

   Homebrew takes the components along only from a tap you trust as a whole.
   After an upgrade, start `akasha serve` again, which
   `akasha install service` does where the system starts it.

   Without Homebrew, take the archive for your platform and its `.sha256`
   file from [GitHub Releases](https://github.com/akasha-app/akasha/releases).
   In a directory holding only that pair, run

   ```sh
   shasum -a 256 -c ./*.sha256
   tar -xzf ./*.tar.gz
   mkdir -p "$HOME/.local/bin"
   install -m 755 akasha-*/akasha "$HOME/.local/bin/akasha"
   ```

   The macOS build is signed with the self-signed certificate its components
   use too, so what macOS lets it do stays allowed from one release to the
   next, except that the keychain asks again after an update. See
   [releasing](docs/design/releasing.md).

   Or build it from a copy of this repository, with Nix or with a current
   stable Rust and [Bun](https://bun.sh/):

   ```sh
   nix profile install .
   bash scripts/build-web.sh && cargo install --locked --path .
   ```

2. Name the models in `~/.local/share/akasha/config.toml`. The small one decides
   what is worth waking the secretary for, and may serve `gate` too:

   ```toml
   [models]
   secretary = { kind = "claude" }
   triage = { kind = "claude", model = "haiku" }
   gate = { kind = "claude", model = "haiku" }
   ```

3. Sign the agent in for its unattended work. It has a login and sessions
   of its own there, apart from those you use yourself:

   ```sh
   akasha agent            # then sign in as usual; Codex: akasha agent -- login
   ```

   This start is not confined, so it reads nothing that an unattended run
   wrote: each one begins empty, with neither your settings nor the login from
   before, and only the login you make is kept, in place of that one. Pi keeps
   the logins of all its providers together, so sign in to each you use in the
   same start. Keys have to be given as they are; a command or a variable that
   stands for one is refused.

   What judges, `triage` and `gate`, has a login and settings apart from the
   secretary's, so that nothing the secretary writes is read by it. Sign it in
   as well, with `akasha agent triage`. The two share that login when they have
   the same kind of agent; otherwise name each. Pi also needs its provider
   there, in `~/.local/share/akasha/local/agent/judges/pi/models.json`.

   A secretary on Pi needs Pi 0.99.0 or later to reach your accounts through
   Gate. Extensions of Pi, also those in packages, are not loaded for the
   secretary, nor for what judges. Connect services to Gate, not in the
   `mcp.json` of this Pi: the secretary does not start while that file names a
   server.

   Claude Code on macOS keeps its login in the keychain, which stays closed
   to unattended runs, so `akasha agent` does not start it there. Give it a
   token instead: make one with `claude setup-token`, write it into
   `~/.local/share/akasha/.env`, and add `env = ["CLAUDE_CODE_OAUTH_TOKEN"]` to
   each role. It serves all of them, and no other login is needed:

   ```sh
   CLAUDE_CODE_OAUTH_TOKEN=<the token>
   ```

   Where the roles shared one login under an earlier version, sign `triage`
   and `gate` in once after the update, unless they have the token. Until then
   you are asked about each action, what arrived waits, and `akasha status`
   names who is signed out.

4. Tell it what to read, in the same file. See
   [sources](docs/spec/akasha.md#sources) for session logs and exclusions:

   ```toml
   [[sources]]
   id = "studio"
   kind = "markdown"
   root = "~/studio-notes"
   ```

5. See whether the confinement holds on your machine and the components work
   in it. Do this again after each update of the system, the agent or a
   component:

   ```sh
   akasha check
   ```

6. Start it, now and each time you log in:

   ```sh
   akasha install service
   ```

   launchd starts it on macOS and your own systemd on Linux, and again when it
   failed. `akasha uninstall service` ends it and has it start no more.
   It gets your `PATH` as it is now, so repeat the command after you moved an
   agent or a component, and no other variable of your terminal. What
   `models.*.env` names has to be in `.env` then.

   To start it yourself instead, leave `akasha serve` running.

7. Open <http://localhost:4173> with the code from `akasha web login`. For
   the phone, publish the page in your own network with
   `tailscale serve --bg 4173` and name that address as `web.link` below.
   Then register a passkey under Settings, Devices.

8. To talk with the secretary in Slack, press “Connect an account” on the
   Accounts page. It first sets Gate up, which keeps the key to your accounts in
   the keychain, and then says what each service needs. For Slack you paste one
   token and allow the app there. Begin with a workspace nobody else is in.
   Gmail, Google Calendar, Linear, ClickUp, Slite and any other service with an MCP
   server are connected on the same page, and so is GitHub, with an app or a token of
   your own.
   The id and the secret of that app stay in Gate's vault where its tokens expire,
   since Gate renews them.
   What the secretary does there is done in your name, and it can merge, push and
   delete wherever you can, as far as your rules and your answers let it. Each
   step asks for your passkey.

   Linux has no such keychain. Start `akasha serve` there with a key in
   `AKASHA_GATE_KEY`, which `akasha-gate key` of
   [Gate's own program](https://github.com/akasha-app/akasha-gate#readme) prints.
   Where systemd starts it, write `AKASHA_GATE_KEY=<the key>` into a file only
   you can read, name that file with `systemctl --user edit akasha` as below, and
   run `akasha install service` again, which leaves it in place:

   ```ini
   [Service]
   EnvironmentFile=%h/.config/akasha-gate-key
   ```

The page shows what waits for you, what runs and why nothing happens. So do
`akasha status --text` and `akasha log` in a terminal.

If you also want an agent you start yourself to work this way, install the
skills with `akasha install skills "$HOME/.claude/skills"`, or
`"$HOME/.agents/skills"` for Codex.

### Settings

Only `models.secretary.kind` is required. Akasha reads the file
again before each step, and an unknown name in it is an error. `web.port`
counts from the next start.

```toml
language = "ja"

[models.secretary]
kind = "claude"
program = "~/bin/claude"
model = "opus"
hosts = ["registry.example.com"]
env = ["CLAUDE_CODE_OAUTH_TOKEN"]

[models.triage]
kind = "codex"

[models.gate]
kind = "claude"
model = "haiku"
times = 1

[models.crew]
kind = "codex"
parallel = 2
limit = "4h"

[triage]
gather = "60s"
gather_channels = "60s"
gather_said = "10s"
later = "08:00"
names = ["Haru"]
only_mentions = ["#announcements"]

[folders]
read = ["~/studio-notes"]
write = ["~/studio-schedule"]

[allow]
commands = ["git status", "git diff"]
kinds = ["fetch"]

[runs]
attempts = 3
parallel = 2
retry = "5m"
limit = "1h"
share = 0.5

[reports]
at = ["08:30", "12:30", "18:00"]
daily = ["21:00"]

[clerks]
min = 2
max = 5
idle = "10m"
limit = "5m"

[tasks]
tracker = { kind = "github-project", account = "github", board = "Studio", repository = "rin/desk" }

[web]
port = 4173
link = "https://desk.example.ts.net"
```

| Name | Meaning |
| --- | --- |
| `language` | The language you read, as a [BCP 47 tag](https://www.rfc-editor.org/info/bcp47), above the first `[section]`. The secretary writes its reports and questions to you in it, and the crew its questions. It also says in it, in Slack, what it does at the moment. Without it they go by the language you use |
| `models` | Who serves each role. Without `triage` everything that no rule settles waits for the daily reading; without `gate` every action that no rule settles waits for you |
| `models.triage` with several models | `triage = [{ kind = "pi", model = "near/small", hosts = ["near.example:8000"] }, { kind = "claude", model = "haiku" }]`, or one `[[models.triage]]` for each. They are tried in this order and in no other, and nothing is asked that is not in the list. **While one above cannot answer, what it would have read goes to the provider of the next**, so list only those that may see what arrives and that you would let judge it alone. The next is asked when a login, a plan, a usage limit, a missing program or `per_day` keeps one from answering, or when one fails and then does not answer a short test question either. An answer settles it, whatever it says. One that cannot answer is left out for five minutes, then for longer, and tried again beside the questions. The test questions count towards `per_day`. Sign in the second with `akasha agent triage 2`; those of the same kind share a login. Each other role takes one model. [Why](docs/design/overview.md#several-models-for-a-role) |
| `models.*.hosts` | Hosts the agent may reach besides those of its provider. Pi has none of its own, so name its provider's |
| `models.*.env` | Names of variables it gets from where Akasha was started or, where one is not set there, from `.env` beside `config.toml`. That file holds a `NAME=value` on each line, with quotes around the value if you like. A `$` in it stands for itself. The secretary cannot read the file, but each agent sees the variables its role names |
| `models.*.per_day` | How often it may be started on one day, for each model on its own. No role has a number unless you set one: the share of the usage limits in `runs.share` holds the secretary and the crew, and `akasha status` shows how much each spent |
| `models.gate.times` | How often the model is asked about one action, from 1 to 5: once unless you set it. The action goes out without you only when every answer lets it, and the first that does not puts it before you. This catches what a smaller model lets pass now and then, and not what it lets pass each time. Each asking counts towards `per_day`, and all of them together get two minutes. It is of no use where the model always gives the same answer, as with a temperature of 0 |
| `models.crew` | Your own agent, which the secretary may hand work to. It runs as you would start it, with your settings and logins, and [not confined](docs/design/crew.md). Without it there is no crew. It takes `kind`, `program`, `model`, `per_day` and the limits shown: how many at a time, and how long one may work |
| `triage.gather` | How long items are gathered before the model is asked. A note is first left alone for a third of it, so that it is not read half written |
| `triage.gather_channels` | The same for messages in channels that may only be of use: a minute with `triage.prefilter`, five without. They go along earlier when the model is asked about something else |
| `triage.later` | When the items that could wait are read |
| `triage.gather_said` | How long messages in channels that may be said to the secretary are gathered before the model is asked which of them ask something of it. Once you named it, people go on without its name, and it [follows what was said before](docs/spec/akasha.md#channels) |
| `triage.names` | What people call the secretary besides its name in the service. The models are told them. None without it |
| `triage.only_mentions` | Channels in which only a message that names the secretary counts, by `#name` or ID, as `studio/#announcements` where several accounts have one. None without it. To keep a channel from Akasha altogether, [forbid it in Gate](docs/spec/akasha.md#channels) |
| `triage.prefilter` | `{ url = "unix:~/run/decide.sock", model = "d1-2B" }`: a decision-model server you run on this computer, such as `llama-server --host ~/run/decide.sock -m d1-2B-Q8_0.gguf --alias d1-2B`, that reads messages in channels before the Triage model and skips what is neither said to the secretary nor carries anything about work. Without it only a mention reaches the secretary at once. `url` is `unix:` and the path of its socket, or `http://127.0.0.1:` and its port; nothing else is accepted, so the messages stay on this computer. `model` is the name the server knows it by. `cut`, 0.278 without it, is the probability that a message carries something about work below which it may be skipped, and `said` the same for being said to the secretary; a message is skipped below both. They were measured for LiquidAI d1-2B, and another model needs its own measured. `akasha install llama-server` and `akasha install model --accept-license` fetch the build and the model it was measured with into `local/prefilter` and print their paths; read the model's license first, as it limits commercial use. [How it works](docs/design/starting-and-finishing.md#prefiltering-on-this-computer-first). None without it |
| `folders` | Your folders the secretary may read, or read and write. Everything else of yours is closed |
| `allow` | Commands by their first words, and kinds of tools, that it may use besides the components and programs that only print. `*` allows all |
| `runs.attempts` | How often something is tried without moving before you are asked |
| `runs.parallel` | How many tasks are worked on at the same time |
| `runs.retry` | The wait before the next attempt, longer after each |
| `runs.limit` | How long one run may take |
| `runs.share` | How much of a window of the agent's usage limits may be spent, from 0 to 1, before only your own words get a turn until the window turns. Claude Code and Codex tell it during their turns; for Pi nothing is held back |
| `clerks.min`, `clerks.max` | How many clerks wait for what arrives, and how many work at once. They take your messages and everything else that arrives, beside the tasks. One that waits uses no model, only memory |
| `clerks.idle` | How long a clerk above `clerks.min` waits before it leaves |
| `clerks.limit` | How long one turn of a clerk may take. What is left then becomes a task |
| `reports.at` | When you get a report that asks about all that can wait and tells what was done, as many times a day as you like. With `[]` there is none, and you are told once when something begins to wait |
| `reports.daily` | When you get a daily report, which tells what was done on the day and what comes, and asks nothing. `[]` for none |
| `tasks.tracker` | A board of GitHub Projects or a team in Linear where open work lives, reached with an account of Gate. [What it takes and does](docs/spec/tasks.md#where-its-item-lives). None without it, and tasks live on this computer |
| `web.link` | The address the page is published under, which a passkey belongs to |

The numbers and times shown are the defaults.

Where things lie, and how Cortex and Archive keep their data in a synchronized
folder or read that of another computer, is in
[folders and settings](docs/spec/folders.md).

## Read more

- [Concept](docs/concept.md): the purpose, who it is for and the
  principles behind it.
- [Overview](docs/design/overview.md): every part on one page.
- [Components](docs/spec/components.md): what each one is responsible for
  and what it leaves to others.
- [Working together](docs/spec/working-together.md): how the secretary carries
  material from one component to the next.
- [The akasha command](docs/spec/akasha.md) and [tasks](docs/spec/tasks.md):
  what you, the secretary and other programs can rely on.
- [Conventions](docs/spec/conventions.md): what callers can expect of
  every component.
- [Decisions](docs/adr/README.md).

## Develop

Enter `nix develop` and run `just ci` for formatting, lint and tests.
[AGENTS.md](AGENTS.md) holds the project's conventions.

## License

MIT. See [LICENSE](LICENSE).
