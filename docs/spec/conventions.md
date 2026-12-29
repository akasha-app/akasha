# Conventions

Status: Proposed

What a caller can expect of every component, whatever it does.
[Gate](components.md#gate) differs where this page says so.

## A local command

Akasha, Cortex and Archive are one command each, `akasha` or
`akasha-<component>`. It runs, answers and exits. Cortex and Archive need no other component, no service in
the background and no model account. A component that can use a local model
still works without it and says when the model was not available.

One thing has to stay up: Akasha, to notice, to start the secretary, and to hold
the connections and keys of Gate, which runs inside it. Agents use Gate over
HTTP on the same computer and not as a command. Whatever uses an outside service
needs Akasha running. Everything local works without it, and tasks can be read
and changed meanwhile.

## A folder of its own

Each component keeps everything in one folder of its own below `AKASHA_DIR`,
and never reads or writes another's. What lies where, and how the person puts
the data of Cortex or Archive elsewhere, is in
[folders and settings](folders.md).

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
| `invalid_configuration` | `AKASHA_DIR` or a file of settings cannot be used |
| `stale_version` | What the change is based on is no longer current |
| `key_reused` | The key was used for different content |
| `skill_conflict` | An installed skill was edited |
| `foreign_record` | The change concerns a [reference](#reading-another-record), which is only read |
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

Whoever can read the data of a component can read everything in it, including
what was retired. A filter narrows an answer and protects nothing. Material
that must stay apart needs a separate `AKASHA_DIR`. Credentials are kept by
Gate alone.

The same holds for a synchronized folder that the person names as the data of a
component.

## Reading another record

What Cortex and Archive keep for a secretary is its record. Both can also read
records that another Cortex or Archive writes, which the person names as
[references](folders.md#data-elsewhere-and-references). None is added by
default, and the secretary cannot add one.

- Reading leaves the other record unchanged and works without permission to
  write there.
- Whatever comes from it has an ID that begins with its name, as in
  `private/dry`, and names it in `record`. The ID is used like any other.
- A change never reaches it. A request for one is refused with
  `foreign_record`, and the message says what to do instead.
- If it cannot be read, the answer says so in `unreadable` and still holds what
  the rest gave. One that is not there is nothing to report.
- What was [erased](#erasing) in it is no longer returned, and what was
  computed from it here goes with the next answer that covers it.

So an agent needs to know nothing about references to use them.

The Inbox, tasks, the journal and the accounts in Gate belong to one secretary
and are not read by others.

## Erasing

Ordinary removal may keep the old text, for a history or a trash. Every
component that keeps text also offers to remove it for good, at the person's
request and never by itself. It names what it cannot reach, such as another
computer that has not run it since.

An erasure cannot be undone. The secretary asks before it erases anything.
