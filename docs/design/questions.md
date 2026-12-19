# Open questions

Working notes, not promises. A question leaves this page when a decision
or a specification answers it.

## How far may the secretary act alone?

The [concept](../concept.md#principles) lets it do what can be undone and
asks for consent before what cannot be or what reaches other people. Some
part must tell these apart, and it cannot be the model, which a text from
outside can persuade. The supported agents each have permission controls
of their own, and these differ.

**Recommendation.** Do not rely on the agents. Permission requests take
[one form](starting-and-finishing.md#starting-any-agent) for all of them,
but Codex does not ask before every command. Their sandboxes differ too,
and Pi has none. The whole agent is [confined](confinement.md) from outside,
and every action that leaves the machine should go
through one Akasha command that applies the limits and records what was
done. The cost is that this command has to connect to every service the
secretary may use.

[Gate](gate.md#limits) proposes how actions are classified, how limits are
written and how consent is asked for.

## Who holds the accounts?

Senses needs credentials to read a service, and acting on that service
needs credentials to write. Each component keeping its own would have the
person connect every account twice, and two programs renewing the same
login can invalidate each other's. Somebody has to connect accounts, renew
and revoke access and say when a login has expired.

Withholding credentials from the secretary is harder than not mentioning
them. It runs as the same user as the components, so it can read any file
they can. The [shared root](../spec/conventions.md#one-trust-domain) is
therefore no place for credentials.

**Recommendation.** Give accounts and limits to one component, working
name Gate, because whoever holds a credential decides what can be done
with it.

- The person connects an account once, in Gate.
- Gate performs every write itself, after applying the limits. The
  secretary sends a request and never sees a credential.
- Senses reads services through Gate and receives what arrives from it. It
  never holds a credential. Local sources need no Gate, so Senses stays
  useful alone.
- Gate runs outside the confinement of the agent and keeps credentials
  where the agent cannot read them, such as the system's keychain with
  access denied to the agent.
- Senses watches from outside that confinement too. The secretary reads
  only what was already recorded.

This changes a decision of Senses, which now expects to keep the
credentials of remote services itself. No remote source is implemented
yet, so the change is cheap before the first one and costly after it.

[Gate](gate.md) proposes the design in detail.

### How are the keys kept?

Gate keeps credentials in a vault that only Gate opens.

- Each secret is a file of its own, encrypted in the
  [age](https://age-encryption.org/v1) format, outside the shared root.
  The person can recover them without Gate.
- A secret can be added, replaced and removed, but Gate never shows one
  again, to the secretary or to the person. Records of what was done name
  the secret and not its content.
- One master key opens the vault. On a desktop the system's keychain holds
  it. On a server without one, the environment that starts Gate provides
  it.
- The agent's confinement denies it the vault, the master key and Gate's
  process. Encryption alone protects a stolen copy or a backup, not a
  running machine, because the agent runs as the same user.
- Losing the master key loses only logins. The person connects the
  accounts again.

The confinement [denied the agent](confinement.md#what-the-confinement-denies)
the vault, the keychain and Gate's process on macOS and Linux, with invented
secrets. Two things follow for the master key:

- On macOS, give it a keychain file of its own and never pass it through
  the environment, which every unconfined program of the person can read.
- On Linux, the environment is hidden from the agent only by a separate
  process namespace.

**Open.** Settle what is [still open](confinement.md#still-open) before any
real account is connected.

## What may grow, and how?

Cortex can already be reorganized in a dream, when someone asks for one.
That improves what the secretary recalls. It does not yet improve how it
works.

**Recommendation.** Let growth start from a regular review of what the
secretary did and what the person corrected, undid or ignored. Allow it to
change memories first, then its own skills and working habits, each change
recorded and reversible. Its limits stay out of reach. Adjusting a model's
weights is a later experiment. Before building it, decide how to tell
growth from drift, for example by how often the person has to correct the
same thing.

## Where components differ from the conventions

Compared with the [conventions](../spec/conventions.md) on 2026-12-19. Task
and Gate were written to them and are not listed.

| Convention | Senses | Cortex | Archive |
| --- | --- | --- | --- |
| Error shape | `{"error":"code"}` | As agreed on `main`; v0.1.0 has `{"error":"code"}` | `{"error":{"code":…,"message":…}}` |
| Where errors go | stderr | stdout; `fragment` uses stderr in v0.1.0 | stdout |
| Shared error codes | `usage`, `invalid_data_root`, `invalid_config`, `missing_config` and `store_unavailable` for `malformed_request`, `invalid_configuration` and `storage_error`; `failed` for the rest | As agreed on `main`; v0.1.0 has older names | As agreed where it has them |
| Result of `install skills` | JSON on stdout | JSON on stdout | JSON on stdout |
| Private data directory | Created private | Created private; refuses a shared one | Created private |

The conventions follow Archive in the error shape, because its message helps
a person reading a log. They put errors on stdout, since a caller that
streams requests needs each failure in its place among the answers. What
remains is to change the components. Changing an origin is a matter of
skills alone: the one of Senses still writes `<source>:<entity>`, and the
one of Archive does not say which form to use.

## May an archived document be split into Cortex?

Cortex can split a Markdown file into memories, and that copies the text.
[Working together](../spec/working-together.md#from-finished-writing-to-a-memory)
says that the full text stays in Archive. Splitting lets one question
reach memories and documents together. The copy goes stale when the person
edits the document, and moving the file makes Cortex treat it as a new
one.

**Recommendation.** Keep them apart and ask each component. Revisit this
if agents miss passages that they would have found in one search.

## Should Senses read the archive?

The person may correct an archived document in an editor, and nobody
tells the secretary. Adding the archive as a Markdown source in Senses would.
It would also report every document an agent had just saved.

**Open.** Try it with a small archive and count how many of the reported
changes came from the person.

## How are echoes kept out?

[Working together](../spec/working-together.md#avoiding-echoes) asks the
secretary not to record what it recalled. Unattended runs keep their session
logs with a state of the agent of their own, at the price of a
[separate sign-in](confinement.md#the-agents-settings), and work in a folder
of their own. Senses reads either only if a source covers it. Documents and
notes that a run changes in the person's folders still come back as changes.

**Open.** Count how many runs the secretary causes by its own edits once it
works with real notes, and decide then whether Senses has to know who wrote.

## Should a source be acknowledged alone?

Senses counts what a consumer handled in one sequence over all sources. Two
consequences showed when Reflex was built: an urgent message waits while a
run reads gathered changes, and the report of a due task stays unread after
its task is done, until the next run for changes passes over it.

**Recommendation.** Let a consumer read and acknowledge one source in Senses
once real use shows that either matters. Reflex can then give urgent sources
a run of their own and acknowledge due tasks itself.

## When should Reflex hold back?

A subscription has usage limits, and unattended runs spend what the person
may need later in the day. The adapter can read how much is spent for Claude
Code and Codex.

**Open.** The number of runs per day is the only brake so far. Decide how
much to leave for the person after some days of real use.

## What does forgetting promise?

No component can erase completely. Cortex keeps history, Senses keeps
unread changes and the current version of each note, and Archive keeps the
bytes its last revision replaced. A person who asks an agent to forget
something sensitive probably expects more than retirement.

**Open.** Decide whether Akasha offers erasure, which every component
would have to support, or says plainly that it does not.
