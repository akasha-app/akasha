# Conventions

Status: Proposed

What a caller can expect of every component, whatever it does.
[Gate](components.md#gate) differs where this page says so.

## A local command

Each component is one command named `akasha-<component>`. It runs, answers
and exits. No component needs another, a service in the background or a
model account. A command that stays up to watch is an addition, never a
requirement for the others. A component that can use a local model still
works without it and says when the model was not available.

Gate is the exception. It has to stay up to hold connections and keys, and
whatever uses an outside service needs it running. Everything local works
without it.

## One data root

`AKASHA_DATA` names the root that all components share, as an absolute
path. Unset, it is `~/.local/share/akasha`. An empty or relative value is
an error, never a fallback.

Each component keeps its data in places of its own below the root and
never reads or writes another's. Archive also lets the person put the
documents somewhere else. The root is private to the user, and a
component does not make it readable to others.

Pointing the variable at an empty directory gives a complete and separate
Akasha, for a trial or a test.

Gate keeps its data outside this root, in a directory with a setting of its
own, because the agent can write to the root and must not reach the keys,
the limits or the record of what was done. A trial that includes Gate sets
both.

## Answers for programs

Answers are JSON on stdout, errors and the result of installing skills
included. Exit zero means success. A failure exits nonzero and answers

```json
{"error": {"code": "stale_version", "message": "The entry changed after it was read."}}
```

Callers compare the code, which keeps its meaning between versions. The
message is for a person reading a log and may change. Neither contains the
person's text. A command that takes a stream of requests gives each failure
in its place among the answers.

What can go wrong in any component has the same code in all of them:

| Code | Meaning |
| --- | --- |
| `malformed_request` | The command, an option or a value is missing or wrong |
| `invalid_configuration` | The data root or another setting cannot be used |
| `stale_version` | What the change is based on is no longer current |
| `key_reused` | The key was used for different content |
| `skill_conflict` | An installed skill was edited |
| `storage_error` | The component's own data cannot be read or written |
| `io_error` | Another file or stream cannot be read or written |

A component names its other failures itself.

An answer that leaves something out says so: more results exist, a text
was cut, a source could not be read, changes expired.

## Repeating a request

A caller that lost the answer can repeat a change it requested under the
same key without applying it twice. Reusing a key for different content
is refused.

A change based on something the caller read names the version it read. If
that version is no longer current, the component refuses and leaves the
current state alone.

## Agent skills

Each command installs its own skills with `install skills <dir>` for
Claude Code and Codex. It leaves an identical file alone and never
overwrites one that was edited. A skill teaches when and how to use its
component. It grants no access.

## One trust domain

Whoever can read the root can read everything in it, including what was
retired. A filter narrows an answer and protects nothing. Material that
must stay apart needs a separate root. Credentials are not kept there.

The same holds for a folder through which a component shares its data with
other computers. Each root decides for itself whether it shares anything.

## Reading another record

A secretary's record is what Cortex and Archive keep for it. Both can also
read records of other secretaries, which the person adds under a name. None
is added by default.

- Reading leaves the other record unchanged, the folder it arrives through
  included, and works without permission to write there. What a component
  needs for it, such as an index, it keeps below its own root.
- A change never reaches another record. A request for one is refused.
- An answer gives the name of the record with everything that comes from
  another one.
- If another record cannot be read, the answer says so and still holds what
  the rest gave.

Changes in Senses, tasks and the accounts in Gate belong to one secretary
and are not read by others.
