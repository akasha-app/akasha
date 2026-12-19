# Conventions

Status: Proposed

What a caller can expect of every component, whatever it does.
[Gate](components.md#gate) differs where this page says so.

## A local command

Each component is one command, `akasha` or `akasha-<component>`. It runs,
answers and exits. Cortex and Archive need no other component, no service in
the background and no model account. A component that can use a local model
still works without it and says when the model was not available.

Two things have to stay up: Akasha to notice and to start the secretary, and
Gate to hold connections and keys. Whatever uses an outside service needs
Gate running. Everything local works without it, and tasks can be read and
changed while Akasha does not run.

## One data root

`AKASHA_DATA` names the root that all components share, as an absolute
path. Unset, it is `~/.local/share/akasha`. An empty or relative value is
an error, never a fallback.

Each component keeps its data in places of its own below the root and
never reads or writes another's. Only [`records.json`](#reading-another-record)
is there for all of them. Archive also lets the person put the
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
| `foreign_record` | The change concerns another secretary's record |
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

The person writes them into `records.json` in the data root, and every
component reads them there:

```json
{
  "version": 1,
  "name": "work",
  "read": {
    "home": {
      "cortex": "/home/me/Shared/home/cortex",
      "archive": "/home/me/Shared/home/archive"
    }
  }
}
```

`name` is the secretary's own. Under each other name stand the folder through
which Cortex there shares its memories and the folder of the documents of
Archive there, or one of them. No command changes the file, and the secretary
cannot.

- Reading leaves the other record unchanged, the folder it arrives through
  included, and works without permission to write there. What a component
  needs for it, such as an index, it keeps below its own root.
- A change never reaches another record. A request for one is refused with
  `foreign_record`.
- An answer gives the name of the record, in `record`, with everything that
  comes from another one.
- If another record cannot be read, the answer says so and still holds what
  the rest gave.
- What was [erased](#erasing) in the other record is no longer returned once
  the erasure arrived, and no copy of it stays below the own root.

The Inbox, tasks, the journal and the accounts in Gate belong to one secretary
and are not read by others.

## Erasing

Ordinary removal may keep the old text, for a history or a trash. Every
component that keeps text also offers to remove it for good, at the person's
request and never by itself. It names what it cannot reach, such as another
computer that has not run it since.

An erasure cannot be undone. The secretary asks before it erases anything.
