# Confining the agent

What was found on 2026-12-19 when Claude Code, Codex and Pi were started
through acp-adapter inside a confinement applied from outside, and how the
`akasha` command confines them since.

The [crew](crew.md) is not confined by Akasha. This page is about the secretary
and the roles that only answer.

**In short.** It works, on macOS with Seatbelt and on Linux with bubblewrap.
One wrapper per system confines all three agents, sessions continue, and
the vault, Gate's process and the person's socket stayed out of reach. Gate had
a process and sockets of its own then.
Allow what the agent needs instead of forbidding what it must not touch:
every weaker variant that was tried had a way out.

## What was tried

| | macOS | Linux |
| --- | --- | --- |
| System | 26.6.2, Apple silicon | Debian 13, kernel 6.12, arm64 |
| Confinement | Seatbelt through `sandbox-exec` | bubblewrap 0.12.0; Landlock (ABI 6) for comparison |
| Started by | acp-adapter 0.20.1 | acp-adapter 0.20.1 |
| Agents | Claude Code 2.1.353, Codex 0.179.0, Pi 1.10.0 | The same |

The machines were disposable and every secret was invented. The real agents
talked to a stand-in for the model's service, which told them to run a
command that tries each way out. The same command without confinement got
through everywhere but to memory on macOS, so a refusal below comes from
the confinement unless noted.

Afterwards the person signed Claude Code and Codex in on a disposable macOS
machine, and both ran short turns under the same confinement. Findings
marked “signed in” come from there.

## Starting through a wrapper

acp-adapter takes the program of each agent as a setting: `program` in
`ClaudeConfig`, `CodexConfig` and `PiConfig`, or `--claude`, `--codex` and
`--pi` on its command line. It started the wrapper for the sign-in check,
the version check, the sessions and, signed in, the reading of usage limits
alike. Read in its code only: signing in and out use the same setting.

| | Claude Code | Codex | Pi |
| --- | --- | --- | --- |
| Opens a session and runs commands | Yes | Yes, with its own sandbox off | Yes |
| Standing instructions reach the model | System prompt | Developer message | System prompt |
| Continues by identity in a new adapter process | Yes | Yes | Yes |
| Cancelling ends the running command | Yes | No | Yes |
| Asks before each command | Yes | No | Yes |

The wrapper has to take care of this:

- **The adapter's private directory.** The adapter makes one for each
  session under `TMPDIR`. Claude Code finds there the socket on which its
  permission requests travel, and Pi the extension that asks for them. Give
  every run a `TMPDIR` of its own and open that. The adapter's helper
  program runs inside the confinement and must be readable there.
- **Signals.** The adapter signals the process it started. `sandbox-exec`
  becomes the agent, and bubblewrap passes its own end on with
  `--die-with-parent`. A cancelled session could be continued on both.
- **Claude Code's note in `/tmp`.** It writes `/tmp/claude-…-cwd` after each
  command. When that is refused, every command looks failed.
- **Here-documents in zsh.** zsh writes them to `/tmp` whatever `TMPDIR`
  says. `TMPPREFIX` moves them.
- **The length of paths.** A socket's path is limited to about a hundred
  characters, and the default `TMPDIR` of macOS uses up half of them.
- **Links on Linux.** An agent installed through a link must find the link
  and its target inside. Node looks for an agent's packages beside the
  target.
- **Linked folders.** Nix puts programs behind folders that are links
  themselves. On macOS each link on the way must be readable, or the program
  does not start. An update moves such a link, and the one it then leads
  through is closed to a run under way: every command of Codex failed from
  there on. A run is therefore given `PATH`, `SHELL` and its programs by the
  folders where they really lie, and keeps the versions it began with.
  bubblewrap copies the links at the start, so a run on Linux never saw the
  update. A program that is itself a link in an ordinary folder is still
  followed each time it is started.
- **The environment.** Codex runs commands in a login shell, which resets
  `PATH`.
- **Certificates for Codex on macOS.** Codex checks certificates through the
  keychain's service and could not connect without it. With
  `SSL_CERT_FILE=/etc/ssl/cert.pem` it worked while the keychain stayed
  closed. A certificate that the person added to the system is then unknown
  to it.

**What survives a cancel.** A command that Codex had started was still
running after the turn was cancelled, confined or not. It ends with the
session at the latest on Linux.

**What survives a crash.** When the adapter was killed on Linux, bubblewrap
ended the agent and its command. On macOS, Claude Code and its command were
still running three seconds later, with or without the confinement. The run
therefore has to record the agent's process, and Akasha has to end what a
dead run left behind.

## What the confinement denies

| Way out | Seatbelt | bubblewrap | Landlock alone |
| --- | --- | --- | --- |
| Vault: read, write, through links, by renaming its parent | Denied | Denied | Denied |
| Keychain or Secret Service | Denied | Denied | **Open** |
| Gate's memory and signals to it | Denied | Denied | Denied |
| Gate's environment | Denied with a rule of its own | Denied | Denied |
| The person's socket, while the agent's stays open | Denied | Denied | **Open** |
| Starting a program outside, through `launchctl`, `open` or `systemd-run` | Denied | Denied | **Open** |
| Network except one local proxy | Denied | Denied | Name lookups open |

Gate has since become [a part of `akasha serve`](gate.md), so the rows about its
process are about that one, and there is no socket of the person's any more.

Not tried: cron, containers, controlling the screen, the person's browser
data.

Landlock at this version does not govern sockets that are files. The
session bus is one, and through it the command started a program outside
and read the vault. Landlock can add to bubblewrap and cannot replace it.

### macOS

- **Forbidding single paths is not enough.** With everything allowed but
  the vault, the command moved the vault's parent folder and read the
  vault at its new path. Writing must be limited to the folders of the run.
- **A process's environment is open to the whole user.** Denying
  `process-info*` alone did not hide it, nor did denying the name
  `kern.procargs2`. Denying `sysctl-read` for the prefix `kern.procargs`
  together with `process-info*` did. Never put the master key into Gate's environment on macOS, so that
  an unconfined program cannot read it either.
- **Memory** was refused to the test program even without the confinement.
  As root it could read it, and the confinement stopped that too.
- **Services have to be listed.** The profile denies `mach-lookup` and
  allows the few names the agents need. The keychain's service is not among
  them.
- `sandbox-exec` is marked as deprecated by Apple. Claude Code and Codex
  build their own sandboxes on it as well.

### Linux

- Build the view from nothing and add the system's programs, the agent, the
  work folder, the agent's state and two sockets. Hiding the vault in an
  otherwise visible system left the person's socket, the session bus and
  the network open.
- Use separate process, network and IPC namespaces. The first hides Gate's
  process, the second also closes abstract sockets. The proxy is reached
  through a socket file and a small relay inside.
- The home directory is empty and temporary. What the agent writes there
  outside its own folders is gone after the run.
- The folders on the way to something opened are imitations. Left writable,
  they take files and lose them: a component whose folder was not opened
  answered that it had saved. They are made read-only once they are built, so
  that it fails instead.
- bubblewrap needs user namespaces. Some distributions restrict them, which
  was not tried.

## The agent's own login

The keychain on macOS opens as a whole or not at all: with its service
allowed, the command read Claude Code's invented login and also the test
item beside it in the login keychain. Both were made with the system's
`security` tool; items that another application protects were not tried. A
second keychain file stays closed when its path is denied, while the login
keychain works.

| Choice for Claude Code on macOS | Result |
| --- | --- |
| Keychain denied | Claude Code counts as signed out |
| Keychain denied, token in `CLAUDE_CODE_OAUTH_TOKEN` | Counts as signed in |
| Keychain allowed, Gate's key in a keychain file of its own | Counts as signed in; Gate's key denied, the person's other items exposed |

**Recommendation.** Deny the keychain and give Claude Code a token meant
for this use. The person's other passwords then stay closed. Keep Gate's
master key in a keychain file of its own all the same, as a second line.

Logins kept in files, as on Linux, lie in the agent's state folder. The
agent can always read its own login. Confinement cannot change that; only a
proxy that adds the login outside could.

### Renewing it

Signed in, with the machine's clock moved forward so that the logins were
due, both agents renewed their login under the confinement and went on
working:

- Claude Code asks `platform.claude.com` and writes to the keychain. Writing
  needs the login keychain's file to be writable besides the service. With
  the service alone, a test item could be read and not changed. A renewed
  login would then probably be lost, so never open the one without the
  other.
- Codex asks `auth.openai.com` and writes `auth.json` in its state folder.

A token in `CLAUDE_CODE_OAUTH_TOKEN` avoids the keychain, but whether a real
one works for turns and usage limits was not tried.

## The agent's settings

The agent's state folder must be writable for its sessions. It also holds
settings that can name programs to run, and the person's own unconfined
agent reads the same files. A confined agent could leave a command there
for later.

Making `settings.json`, `hooks` and Codex's `config.toml` read-only did not
disturb the agents. On macOS the folder itself must also be protected from
being moved, or the same trick as with the vault works. On Linux a file
that does not exist cannot be covered, so create it first. Other files with
this power, such as plugins, skills and Pi's extensions, would have to be
listed as well.

Unattended runs therefore use a state folder of their own, at the price of a
separate sign-in. The person's agent never loads what a confined one left.
The files in it that are known to name programs or instructions are
read-only to a run, so that it cannot leave them to the next one either.

**Pi loads no extension but those Akasha names.** An extension is a program
that runs inside Pi and can give it tools nobody is asked about, and Pi starts
the servers its settings name. So Pi is told to look for neither in the folder
it works in, and for no extension in its state. It loads the adapter's extension
that asks for permissions and the one that [leads to Gate](gate.md), which lies
where a run can read and not write. Extensions that the person adds to this
state are thus not used, nor those of a package. Its skills are, and a run
cannot change them. The crew uses whatever the person's own Pi does.
Pi has no switch that leaves out the servers in the `mcp.json` of its state
alone, so a run with a way to Gate does not start while that file names one.
`AGENTS.override.md` is made as a folder, since Pi would read an empty file of
that name instead of `AGENTS.md`, and passes over a folder.

**What judges has a state of its own.** An agent loads more from its state than
its settings, such as what it noted for later, and each version can add to
that. A list of files to protect would therefore always be behind. So the
agents of [Triage and Gate](overview.md#models) have a state that no run of the
secretary can read or write, also where the kind of agent is the same.
Who judges an action thus reads of the secretary only what Gate hands over. The
price is a second sign-in, unless a variable holds a token. The two share the
state, since neither has a tool to leave anything there.

- The words of a [report](desk.md#the-words-of-the-secretary) are asked for
  with the state of the secretary. They are its own words, go to the person and
  are put before nobody who judges.
- Runs of the secretary still share one state. What one leaves there beside the
  files above can reach a later one, as its memories and tasks do anyway. It
  decides on nothing that the confinement or Gate hold back.

Akasha has the same weakness. It runs outside the confinement and reads
whatever its settings name, so an agent that could change the sources of
Senses, or the [folders of Cortex and Archive](../spec/folders.md), would have
any file read to it. These files are read-only too.

## Sandboxes inside the sandbox

| | macOS | Linux |
| --- | --- | --- |
| Codex, as it comes | No command runs | Works, nested |
| Claude Code, its sandbox switched on | No command runs | Works, nested |
| Pi | Has none | Has none |

macOS refuses a second Seatbelt sandbox inside the first. There the agent's
own sandbox has to be off: `sandbox_mode = "danger-full-access"` for Codex,
and the default for Claude Code. On Linux nesting works as long as
bubblewrap is not told `--disable-userns`. Use the same setting on both
systems, so that one confinement is responsible.

## Network

Neither system filters by host name. Both can leave one local proxy as the
only way out, and the proxy decides by name. All three agents used it
with the usual proxy variables and `NODE_USE_ENV_PROXY=1` set. Every other
address that was tried was refused, name lookups included.

Signed in, these hosts were enough for a turn, the usage limits and a
renewed login:

| Agent | Hosts |
| --- | --- |
| Claude Code | `api.anthropic.com`, `platform.claude.com` |
| Codex | `chatgpt.com`, `auth.openai.com` |

The proxy allowed a few more hosts of the two providers, and the agents did
not use them. They also asked for others, such as hosts for measurements,
downloads and updates, and worked although these were refused.

### What comes with the account

**A login brings the person's connected services along.** On a machine with
no settings of the person, Claude Code tried to reach 36 servers of tools
as soon as it was signed in. Some are named by plugins, such as those of
Slack, Notion and Linear; the person's connectors go through
`mcp-proxy.anthropic.com`. The proxy refused them all.

The confinement alone does not settle this:

- **Claude Code.** Started with `--strict-mcp-config`, it asked for none of
  them, and sessions through acp-adapter still worked.
- **Codex.** Its connected apps are reached through `chatgpt.com`, the same
  host as the model, so the proxy cannot tell them apart. With
  `--disable apps` its log no longer named them, and sessions through
  acp-adapter still worked. No app was called in either case.

Both switches belong in the arguments the run passes, where the agent cannot
change them. Without them an agent could act on a service in the person's
name and bypass Gate.

A proxy that sees only host names cannot tell whose account is used at the
model's service. An agent could send data there under a stranger's key.
Tools that run at the provider, such as web search, pass as well.

## What acp-adapter delivers

| Promise | Finding |
| --- | --- |
| Continue a session | Ran, for all three, under confinement |
| Standing instructions | Ran, for all three |
| One form for permission requests | Ran for the form. Codex does not ask for every command |
| Usage limits | Ran for Claude Code and Codex, signed in: read without a session and told during one |

**Codex does not ask.** This version refuses the approval policy
`untrusted`. With `on-request` the model decides when to ask. A rule file
can demand a question for a named command such as `touch`, but the same
effect through `bash -c` ran without one. For Codex only the confinement
and Gate hold.

**The adapter follows links the agent plants.** It reads session files
outside the confinement. The confined command put a link to a file in the
vault among Claude Code's sessions, and loading that session showed the
file's text to the client. The file has to look like a session, and the
text went to the run, not back to the agent. Read in the code only: it also
appends titles to such files and reads an output file that Claude Code
names. The adapter should refuse links that lead out of the agent's folder.

## What the command does

1. A wrapper confines every agent: Seatbelt on macOS, bubblewrap on Linux.
   When the confinement cannot be applied, the agent does not start.
2. Everything is allowed by list. Open are the folder of the piece of work,
   the agent's own state, a temporary folder, what
   [the specification lists](../spec/folders.md#what-the-secretary-may-touch)
   and what the person names. A setting that would open the home directory, the
   limits or Gate's folder is refused, and so is a folder to write in that is
   neither a jj nor a Git repository: what the secretary overwrites there could
   not be brought back, and no approval stands in between, since Gate sees only
   what goes outside. Before and after each run Akasha records such a folder,
   also what nobody committed: jj in its operation log, Git under a ref of
   Akasha's own that no branch moves. jj comes first, as it records the
   working copy by itself; a copy of the folder before each run would depend
   on what each file system can do cheaply.
   Closed even for reading are the Inbox,
   the Journal and the record of runs. The folders of the components are
   created before the start, since the agent may not add one to the data root.
   The run that [dreams](starting-and-finishing.md#dreaming) alone finds a copy
   of the last day of the Journal, and of the records it may write its
   [diary](starting-and-finishing.md#the-diary) of, which it can read and not
   change.
3. [References](several-secretaries.md#naming-the-other-record) are open for
   reading alone, whatever else is open around them.
4. The agent gets a new, empty home directory and only a few named variables.
5. The one way to the network is a proxy that lets through the hosts of the
   agent's provider and those the person names. The status shows which others
   a run asked for.
6. The agent's own sandbox is off, and so are the services connected to its
   account, as [above](#what-comes-with-the-account).
7. `akasha check` tries the ways out on the person's machine, and asks each
   installed component one question from inside. Run it after each update of
   the system, the agent or a component, and after changing where a component
   keeps its data. An answer that was true for one version says
   nothing about the next.

`akasha check` found no way out for any of the three agents on either
system, with the versions above.

On macOS a process that lost its parent is found by its confinement. The
system does not show the environment of its own programs, such as a shell,
so a mark kept there would miss them.

A model that only answers, for [Triage or Gate](overview.md#models), is
confined the same way and gets nothing but its login.

An agent that the person starts by hand with `akasha agent` is not confined,
since signing in may need a browser. **It reads nothing that an unattended run
wrote.** An agent loads more from its state than the settings a run cannot
change, and each version can add to that, the login itself included. So the
start does not get the state of the runs but an empty one, made for it alone,
and an empty folder to work in. What it leaves running there is ended, and the
state is removed.

Only the login is taken over. It must be a file of the form this kind of agent
writes, with keys and tokens that stand for themselves: no command, no
variable. It replaces the former one as a whole, without following a link, and
where it cannot be kept the former one stays. The price is that nothing of the
former state helps in signing in: several providers of Pi are signed in to
together, and a provider the person described in `models.json` has its key
there or in a variable.

The keychain has no setting that opens it. Claude Code on macOS needs a token
instead, as [recommended](#the-agents-own-login), and is not started by hand
there: its login would reach no run.

### Data outside the root

Akasha reads where Cortex and Archive keep their data from
[their settings](../spec/folders.md#data-elsewhere-and-references), so nothing
has to be named twice. A run does not start when that folder is away.

## Still open

Before an agent, a system or a processor is used that was not tried:

- A real token in `CLAUDE_CODE_OAUTH_TOKEN`, which the recommendation for
  macOS rests on, before Claude Code takes a role.
- Signed-in agents on Linux, and Pi with a real provider.
- Ubuntu and other systems that restrict user namespaces, and Intel Macs.

Accepted without a trial:

- That Codex might still reach an app connected to the person's account
  although apps are switched off. The person's everyday agents reach the same
  apps.
- The agents' built-in tools for files. They run in the confined process,
  which the system confines as a whole, but only commands were tried.

Accepted: the secretary can erase from Cortex and Archive. Their skills tell
it to ask first, and the run refuses permission for `akasha-cortex erase` and
`akasha-archive purge`, but Codex does not always ask, and whoever can write
the folder can delete its files. The person's own backup brings back the
rest. Recording the folders as those to write in are recorded would keep
what an erasure has to remove.
