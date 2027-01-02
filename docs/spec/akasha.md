# The akasha command

Status: Proposed

What the person, the secretary and other programs can rely on when they use
`akasha`. [Tasks](tasks.md) have a page of their own. How the command is built
and why is in the [design](../design/overview.md).

Except where a page says otherwise, a command prints one JSON object. A
failure exits nonzero and prints
`{"error": {"code": "...", "message": "..."}}`. Neither the code nor the
message holds text of a person.

| Command | For |
| --- | --- |
| `akasha serve` | Stays up and does everything that happens by itself |
| `akasha status` | What runs, what waits, why nothing happens, how many questions and unread reports are on the Desk, and how much of the usage limits the secretary and the crew found spent |
| `akasha task` | [Open work](tasks.md) |
| `akasha errand` | [Work handed to the crew](#errands) |
| `akasha inbox` | What arrived |
| `akasha log` | What one run thought, did and was refused. [The run that dreams](#dreaming) reads its copy with it, and any other run of the secretary is refused |
| `akasha diary` | The days of which the secretary [wrote in its diary](#the-diary), and with a day what it wrote. In the run that dreams, what it can write of. Any other run is refused |
| `akasha web login` | A code that opens the Web page once. With `--forget-passkeys` it first removes every passkey and ends every login, for a person who lost them all |
| `akasha erase` | Removing a text for good |
| `akasha agent` | Signing the agent of a role in. The secretary has a login of its own; `triage` and `gate` share one where they have the same kind of agent. A number after the role, as in `akasha agent triage 2`, names one of several models by its place. This start is not confined and reads nothing that an unattended run wrote: it begins with an empty state, and only the login made in it is kept |
| `akasha check` | Trying the ways out of the confinement, and whether the components work in it |
| `akasha install service`, `akasha uninstall service` | [Starting `akasha serve` at login](#starting-at-login), or no more |
| `akasha install skills` | The skills of a secretary |
| `akasha install llama-server`, `akasha install model` | What `triage.prefilter` was measured with: a build of llama-server and d1-2B, the latter once its license is accepted with `--accept-license` |

`akasha status` gives what does not work under `problems`, by its name with a
code. An agent that cannot work stands there as `secretary`, `triage`,
`gate_model` or `crew`, and by its role in `unable` with `since` and the `last` failure. `screening` stands
there while what others write cannot be checked for words meant to mislead the
secretary: `failing` when the latest few items could not be, or the code of why
the model is not even asked. `unanswered` counts
the person's messages to the secretary that wait for an answer.

Where a role has several models, `models` lists them in the order they are
tried: the `role`, the `place` from 1 on, the `model` as the settings name it,
how often it was asked today as `used`, and its `limit`. One that is passed over
has `passed_over` with the `code`, `since` when, and the time `until` which it is
not tried again. That is no problem of the role, which is in `problems` and
`unable` only when none could answer. `today` counts all of them together, and
has a `limit` only where each has one.

`status`, `task` and `inbox` take `--text` for a person. `log` always prints
text.

## Starting at login

`akasha install service` has the system start `akasha serve` when the person
logs in, and starts it at once. On macOS launchd does so, from a file in
`~/Library/LaunchAgents`; on Linux the person's own systemd, from one in
`~/.config/systemd/user`.

- It answers with the file as `service`, the `program` it starts and the
  `state`: `started`; `runs_already` when one started by hand goes on, and the
  system starts its own at the next login; or `not_started`, on macOS with the
  `log` that tells why.
- `program` is a path that an update leaves in place, such as the link of
  Homebrew. Where only the path of one version leads to the program, nothing is
  registered.
- A second call replaces what was registered and starts `akasha serve` anew, as
  after an update. Runs under way go on.
- One that fails is started again after a minute.
- An `AKASHA_DIR` other than the usual one is written into the file, and each
  such directory has a file of its own. Of the other variables only `PATH` is
  written, without the folders of one version. No key ever is.
- `akasha uninstall service` ends the one the system started and removes the
  file. `removed` tells whether there was one.

What starts at login is `akasha serve` and nothing else: it starts the
secretary and the small models confined or not at all, as it always does.

`akasha status` gives `at_login`: the `file`, the `program`, and as `works`
whether that program is still there; or null when nothing is registered.

## Sources

`config.toml` in [`AKASHA_DIR`](folders.md) holds the settings of `akasha`.
Among them it names what Akasha reads on this computer. Without a source it
reads nothing. What [Gate](components.md#gate) receives needs no entry here.

```toml
[[sources]]
id = "studio"
kind = "markdown"
root = "~/studio-notes"
urgent = true

[[sources]]
id = "codex"
kind = "codex"
root = "~/.codex/sessions"
entries = ["message", "tool_call"]

[senses]
max_text_bytes = 65536

[senses.exclude]
paths = ["~/studio-notes/private"]
text = ["CLIENT-PRIVATE"]
tools = ["Read"]
```

| Kind | Reads |
| --- | --- |
| `markdown` | `.md` files below `root` |
| `claude`, `codex` | The session logs of Claude Code and Codex below `root` |
| `archive` | The documents of [Archive](components.md#archive), in the folder it keeps them in, which takes no `root` |

An unknown key or a wrong value is an error. Until it is mended the limits set
before stay in force, and no source is read. An `id` is of lowercase letters,
digits and `-`, and `gate` is taken. `entries` selects `message`, which is the
default, `tool_call` and `tool_result`. Reasoning and the instructions of a
host are never read.

- The first time a source is read, what is there already is noted and not
  reported, unless the source has `backfill = true`.
- An item of an `urgent` source wakes the secretary without asking a model.
- A longer text than `max_text_bytes` is cut and marked `truncated`.
- What Akasha and its runs write in `AKASHA_DIR` is never reported.
- Of the archive, only what Archive's `refresh` reports as added, changed or
  removed is reported, with the text Archive reads. What was saved or revised
  through Archive, a move and the pages Archive generates for browsing are
  not.

### Exclusions

They apply before anything is stored, and again to what is stored when they
change.

- `paths` leaves out notes below a path, and what a session said while it was
  in a folder below it. Of the archive, only a path inside its folder counts.
- `text` leaves out an entry of a session, or a whole note, that contains the
  text.
- `tools` leaves out the calls of a tool and their results.

`text` also leaves out what Gate hands over when any of it contains the
text, such as the title of an issue or the name of the repository it is in,
except the person's words said to the secretary. Of a text Gate cut, only what
it handed over can be compared. `paths` and `tools` cover this computer alone.
Beyond that, the person's rules limit what Akasha keeps of what Gate hands over.

## Channels

What Gate hands over from a channel wakes the secretary at once when it
mentions the secretary. Whether anything else somebody typed there asks
something of the secretary, an answer, a reaction or an action, is judged from
the messages before it in the channel, or in its thread. What is said to the
secretary, what goes on with its conversation and what asks something of
everybody there all do:

- With `triage.prefilter`, the decision model first asks of each message
  whether it is said to the secretary and whether it carries something about
  work, and skips it when both lie below their cuts.
- What may be said to the secretary is gathered for the time
  `triage.gather_said` sets, and wakes the secretary when the Triage model
  finds that it asks something of it. The secretary is told that it was not
  named.
- What may only be of use is gathered for the time `triage.gather_channels`
  sets, a minute unless it is set, or sooner with other items. The Triage
  model is then asked of it too whether it asks something of the secretary,
  and it wakes the secretary when it does. What does not is judged as every
  other item.
- Without `triage.prefilter`, everything but a mention is gathered for the
  time `triage.gather_channels` sets, five minutes unless it is set. Without a
  model of the role `triage`,
  only mentions wake the secretary.
- What the Triage model gives no verdict on stays `unread` and is asked about
  again for about twenty minutes. What somebody typed then wakes the secretary,
  with a `why` that says that nothing could judge it, and everything else waits
  for the next reading. Once `models.triage.per_day` is used up, of each model
  where there are several, all of it waits for that.

What the person typed in a conversation counts as their words, marked whether
it mentioned the secretary. Their words in the direct conversation, or that
mention it, are said to the secretary and wake it at once, also in a channel
named in `triage.only_mentions`. Their other words in a channel are judged as
anyone's are, and count as their word only where the conversation shows they
are meant for the secretary.

Akasha reads only channels its app in the service was invited to. For each the
person chooses how closely:

| What wakes the secretary there | How |
| --- | --- |
| What the models find asks something of it or worth it | Nothing to set. With `triage.prefilter`, a decision model in a server on this computer, asked over a Unix socket or loopback, skips first what is neither |
| Only what mentions the secretary | Name the channel in `triage.only_mentions`. The rest is skipped without asking a model, also while the secretary talks there |
| Nothing | A rule that says `never` for `messages.list` there. Akasha then keeps nothing of the messages, and the secretary cannot read them there either |

A channel is named by its ID or by its name with `#`, as Gate hands them over.
The name stops working when the channel gets another one, or when Gate cannot
find it out; the ID does not.

## Changes in other services

From a service that is no chat, such as a tracker or a set of notes, Gate hands
over [what changed](https://github.com/akasha-app/akasha-gate/blob/main/docs/spec/changes.md):
an `arrival` of the kind `change`. The Triage model judges it as every other
item, by what happened to which thing, how the thing stood then and what was
written. That the service tells the person of it, as `for_person` says, is a
clue for the model and wakes nobody by itself. What the secretary did there
itself is skipped where Gate can tell. It cannot for a service it knows [only by a
description](https://github.com/akasha-app/akasha-gate/blob/main/docs/spec/described.md#news),
such as a calendar.

Nothing in a change is the person's word, whoever's account made it. It belongs
to no conversation: nobody is answered there, and the report of a task that came
from one stands on the Desk.

## Items

Everything that arrived is an item of the Inbox. In a run, `akasha inbox`
returns the items the run was started for. A clerk also finds under `before`
the last items that came earlier in the flows of those items, the oldest first.
Outside, it returns the latest.

```json
{
  "items": [
    {
      "n": 7,
      "id": "c2f61d0e8b3a4c95",
      "source": "studio",
      "kind": "markdown",
      "entity": "px17.md",
      "change": "updated",
      "observed_at": "2026-12-18T09:00:00Z",
      "diff": "@@ -1,3 +1,3 @@\n # PX-17\n \n-Pickup on Friday.\n+Pickup on Thursday.\n",
      "state": "running",
      "why": "It concerns a promise",
      "decided": "model",
      "run": 31,
      "tried": 1,
      "updated": "2026-12-18T09:01:10Z"
    }
  ]
}
```

`id` is never reused and stays the same when the item is given to another run,
so it serves as a key for what is made from it. `entity` is the path below the
root of the source, or names what an arrival is about: a message, or the thing
that changed, by its account and its ID there.

| Field | Holds |
| --- | --- |
| `change` | `created`, `updated`, `deleted`, `appended` or `arrived` |
| `text`, `diff` | A new note, or the lines that differ. Edits made before the item was looked at stand one after the other |
| `entries` | New entries of a session, each with `role`, `type`, `text`, `time` and `tool`. The role `user` is no proof that a person wrote it |
| `arrival` | What [Gate](https://github.com/akasha-app/akasha-gate) said about something from outside, in its form |
| `conversation` | The conversation it belongs to, as Gate names it |
| `flow` | What it follows on: a thread, a conversation, an exchange of mails, a file, a session, a thing in another service, or the task an outcome was asked for |
| `person` | Whether these are the person's own words, said to the secretary or not. They are said to it where the `arrival` is in the direct conversation or mentions it |
| `during` | The run that may have caused it |
| `state` | `unread`, `now`, `later`, `kept`, `running`, `skipped`, `done` or `given_up` |
| `why`, `decided` | The reason of the verdict, and whether a `rule`, the `model`, the `prefilter` on this computer or the `person` gave it |
| `model` | Which model gave it, where one did, as the settings name it |
| `said` | What the person said about the verdict |
| `planted` | Why the check before the secretary found that somebody else wrote it to mislead the secretary. An erased item keeps the mark without the reason |
| `unchecked` | Why nobody knows whether somebody else wrote it to mislead the secretary: `failed` when the check failed each time it was tried, `unset` when `triage` names no model for it, `unknown` when nothing tells, such as for what an earlier version stored. It is no suspicion. Left out while the check is still to come, and when it judged the item |
| `checked_by` | Which model that check was made by, where one answered |

An item is done when a turn that had it ended well. Otherwise it waits for
another turn. After several it is given up, and a task asks the person about
it. What was dealt with is removed after 30 days.

An item is `kept` when it tells what came of an action and
[nothing follows from it](working-together.md#acting). It waits for the next
turn of its flow and starts none itself. One that no turn took is removed
after 30 days as well.

## Errands

An errand is one piece of work for the [crew](components.md#the-crew). It
belongs to a task. Errands need `models.crew` in the settings.

| Operation | Does |
| --- | --- |
| `akasha errand list` | The latest errands and where they stand, in a run those of its task too |
| `akasha errand show 4` | One errand, with the last words of who carried it out as `result` |
| `akasha errand add -` | In a run of the secretary, hands out the work described on stdin |
| `akasha errand stop 4` | Ends it, or has it not start |

```json
{ "task": 12, "folder": "~/studio/print-queue", "text": "Find out why ...",
  "about": "Two prints came out torn. I have somebody look for the cause." }
```

`folder` is where to work, absolute or beginning with `~/`, and the person's
home when it is left out. `about` tells the person, in their language, what is
to be done and why. They read it beside the `text` when they decide whether the
errand starts, and the crew does not get it. It can be left out.
`"continues": 4` goes on with the conversation of errand 4.

- What a run writes takes effect when the run ended, however it ended. The
  same errand written twice in a run counts once.
- `state` is `waiting`, `running`, `ended` or `dropped`. One that
  ended has an `outcome`: `finished`, `failed`, `stopped`, `timed_out`,
  `signed_out` or `died`, with the code of the `error` where there is one.
- It starts as the secretary wrote it, whoever's words led to it. `others`
  tells whether words that are not the person's may have: something from
  outside was among what the run was started for or came up earlier in its
  conversation, or a run that had such an item can have written in the task.
- What the crew asks waits for the person, and the time it waits does not
  count against the limit of the errand.
- When it is over, its task is due. When its task is done or dropped first, an
  errand that did not start is dropped.
- It is removed 30 days after it ended.

## Language

`language` in `config.toml` is the language the person reads, as a BCP 47 tag
such as `ja`. It stands above the first section. Each run of the secretary and
of the crew is told it, for reports, questions and the `about` of an errand.
So is the line that tells in a chat what the secretary does. The phrases that
stand in for it follow the language where Gate has them, and are English
otherwise.
Without it they go by the language the person uses. The labels of the page are
Japanese for `ja` and English for every other language; without `language` they
go by that of the browser. It changes neither the language between the secretary
and the crew, which is English, nor the words of the commands.

## Clerks

What arrives is taken by clerks, and a task is carried out by a worker. In
`config.toml`:

| Setting | Default | Is |
| --- | --- | --- |
| `clerks.min` | `2` | How many clerks, once started, keep waiting for the next turn |
| `clerks.max` | `5` | How many work at the same time, beside the tasks of `runs.parallel` |
| `clerks.idle` | `"10m"` | How long one above `clerks.min` waits before it leaves |
| `clerks.limit` | `"5m"` | How long one turn of a clerk may take |

- The items of a flow go to the clerk that holds it, one turn after the other.
  One that arrives while that clerk works is taken in its next turn.
- A turn is about one conversation at most, and reaches Gate for it alone. Items that need no answer are read several flows at a time.
- Each turn is a run of its own in `akasha status` and `akasha log`, with its
  own outcome and limits.
- A clerk that waits counts as no run and reaches nobody through Gate.
- A task added in a clerk's turn comes from the flow of the item its key
  `akasha:<id>` names, or else from the one conversation the turn is about. When
  it ends with a report, the clerk that holds that flow gets a turn in the
  conversation the flow was last spoken in, or tells it in its next turn there,
  and marks it [told](tasks.md#reporting). It does not stand on the Desk.
  One whose flow has no conversation any more, and one of a turn that ended
  otherwise than finished, unless its agent could not work, goes to the Desk instead, and
  stays there until the person read it.
- A clerk is started when a flow waits that no clerk holds and none is free.
- A clerk begins a new session after the [dream](#dreaming) of each day, or
  each day where no dream ended since the day before, after a set number of
  turns, and when an erased text was in its session.
- It leaves when `akasha`, `config.toml` or `.env` changed, and when
  `akasha serve` is stopped, after its turn where it has one. Where that ended
  by itself, it waits half a minute for it to come back.

## Reports and daily reports

| Setting | Without it | Meaning |
| --- | --- | --- |
| `reports.at` | `["08:30", "12:30", "18:00"]` | When a report is written, which asks about what waits for the person |
| `reports.daily` | `["21:00"]` | When a daily report is written, which asks nothing |

Each is a list of any length of times of the day, as `HH:MM` in the time zone of
the computer. The order does not matter, and the same time twice is once. `[]`
means that there is none. A change holds within seconds, without a new start, and
a time that was over by then is not made up for.

- One is written only if it has something to say that the last one did not.
- The person is told of it in their direct conversation, without what it says.
- The secretary may add a few sentences of its own, which rest on the tasks the
  report tells of and name them. The model of `secretary` is asked once for each
  report, without tools. Sentences that name no record, or hold a number that is
  in none they name, are refused. A report without them is complete.
- No sentences are asked for while more than `runs.share` of a window of the
  usage limits is spent or `models.secretary.per_day` is used up, which each
  question counts towards, nor once a report is ten minutes old.
- What is of use until later than an hour after the next report waits for that
  report. Where `reports.at` is `[]`, the person is told once when something
  begins to wait.

## Dreaming

The first time it serves, Akasha adds a task of its own, titled `Dream`, that
repeats every night at 03:00 local time: to review Cortex in a dream, and to
read the day's Journal for what the person corrected, as the skill's "When you
dream" says. A worker carries it out. The person can move or end it like any
task, and Akasha does not add it again: it remembers in its own records that
it did.

- It waits while a conversation with the person's words to the secretary
  waits, and
  `akasha status` gives `quiet` as the reason.
- It counts under `runs.share` like the rest of the work.
- Its run finds a copy of the Journal that it cannot change: what the
  secretary's runs left since the beginning of the day before. In that run
  `akasha log` lists them, and `akasha log <run>` prints one. What the crew did
  and earlier dreams are not in it. The copy goes when the run ends, and
  the next dream begins a new session.
- Above them stands, as one JSON object per line, what the person said in the
  same time about when they were asked: `corrected` is `can_wait` where
  something did not press, or `sooner` where a report asked too late. `task`
  gives the title, the question, `until` and `because` as they were when the
  person saw them, or null where the task was erased, and `action` the tool and
  where it leads.

### The diary

Before it reviews anything, the dream can write what the secretary thought of
the day before. The diary is the secretary's own, and no report: nobody is told
of it, and a day without an entry means nothing.

In that run `akasha diary` gives the `day` and its `sources`, each with its
name and what it is `about`. `akasha diary <source>` prints what one says.

| Source | Is |
| --- | --- |
| `run:88` | A run of the secretary that began on the day, without the prompt |
| `task:12` | A task that changed on the day, with what was written into it then |
| `report:31` | The secretary's words in a report of the day |
| `item:40` | An item that one of those runs took, unless it was erased |

`akasha diary write` reads the entry from stdin:

```json
{ "passages": [{ "text": "I have come to like the green.",
                 "from": [{ "source": "task:12", "words": "Printed them in green" }] }],
  "mood": "amused" }
```

- Each passage names at least one source of that day, with words that stand in
  it. Each number in the passage has to stand in one of its sources. An address
  or a link is refused. All passages have at most 800 characters, and `mood`,
  which can be left out, at most 20 without a number.
- One passage that does not hold has the whole entry refused, with
  `{"error": {"code": "refused", "why": "...", "passage": 1}}`. It can be
  written anew. `why` is `no_source`, `unknown_source`, `words_not_in_source`,
  `number_not_in_source`, `leads_away`, `too_long`, `malformed`,
  `mood_is_no_word_or_two`, `written_before` where a passage stood in an entry
  of the seven days before, or `the_day_is_over`.
- What is kept are the passages with the names of their sources, and the mood.
  The words that were compared are not.
- An entry without passages declines the day, and nothing is kept.
- Once the day is written or declined, `akasha diary` gives the entries of the
  seven days before under `earlier`, and no sources. Until then the run cannot
  open them.
- A day on which no run but the dream began and no task was done is not asked
  about, and neither is one that has an entry. A day on which no dream ran is
  not written of later.
- An entry stays until it is [erased](#erase).

## Usage share

| Setting | Default | Is |
| --- | --- | --- |
| `runs.share` | `0.5` | How much of a window of the agent's usage limits may be spent, from 0 to 1 |

Claude Code and Codex tell during each turn how much of each window of their
limits is spent and when it turns. When the latest of these says that more
than `runs.share` of a window is spent, only a conversation with the person's
words to the secretary gets a turn until that window turns. Tasks, what needs no answer,
other conversations and the telling of reports wait, and `akasha status` gives
`usage_share` as the reason, with the time it ends. A window that does not say
when it turns holds back for an hour after the reading. Pi tells nothing, so
nothing is held back for it.

The crew tells the same during an errand, of the person's own login, which
is kept apart from the secretary's. While more than `runs.share` of one of
its windows is spent, no errand starts until it turns, and `akasha status`
gives `usage_share` as the reason.

Errands that wait for a usage window, for the next day or for a crew in the
settings are named on the Desk, with the reason and the time they can start,
until then. `akasha status --text` says the same in one line for all that wait
for the same. One that only waits for another errand to end is not among them on
the Desk.

`akasha status` gives the latest readings under `usage`, by `secretary` and
`crew`, each that told: when it was read, `share`, and for each window
`percent` spent and `resets`, when it turns, or null.

## Erase

`akasha erase` reads one JSON object from stdin. `{"find": "..."}` names what
holds a text without repeating it, and `{"ids": ["..."]}` removes it for good.
It finds and removes the text in Akasha, and has
[Cortex](components.md#cortex), [Archive](components.md#archive) and
[Gate](components.md#gate) do the same in what they hold, the first two through
their own `erase` and Gate within Akasha.

```json
{ "items": [{ "id": "inbox:7" }, { "id": "task:12" }, { "id": "run:31" },
            { "id": "cortex:m4" }, { "id": "archive:d3" },
            { "id": "action:12" }, { "id": "gate:call:12", "under_way": true }],
  "still_in": ["studio: px17.md", "archive: a name, topic or tag of px17.md"],
  "unreached": { "cortex": "storage_error" } }
```

| ID | What goes |
| --- | --- |
| `inbox:7` | The content of an item. Its bare entry stays, so that it does not come in again |
| `task:12` | A task with its history. An item on a board stays there, and comes up as a new task while it is open |
| `errand:4` | An errand with what was asked about it |
| `run:31` | What was recorded of a run |
| `report:9` | The sentences the secretary added to a report or a daily report. What it lists stays |
| `diary:2026-12-21` | What the secretary wrote of a day in its [diary](#the-diary). It also goes with any task, run, report or item that it names as a source |
| `action:12` | The texts of an action that was asked about. One that waits, or was agreed to and has not begun, does not happen |
| `said:...` | What somebody said, as it was kept to decide on actions |
| `granted:3` | What passes unasked until a task ends, with the names of its places and of those it notifies. The person is asked again |
| `file:...` | A file the agent keeps or worked on, such as a session, by its path, or by `#` and a digest of it when its name holds the text |
| `cortex:...` | What Cortex keeps of a memory or a link, by its ID there |
| `archive:...` | Where a document or what Archive keeps beside it says the text, by its ID there |
| `gate:...` | What Gate keeps of a call or an event, by its ID there |

`still_in` names the sources that still say it, `rules.toml` and `policy.md`
where the person's own rules do, and what Archive holds but cannot erase: a name, topic or tag, a document of a reference, or a file it
could not read. Change them first, or the text comes back. The answer to `ids`
is `{"erased": [...], "unknown": [...]}`, with `still_in` when Archive could
not rewrite its Browse pages.
Nothing of a run can be erased while one is under way, which fails with
`busy`. A clerk that waits is ended first. The secretary cannot call it.

`unreached` names each installed component that was not asked or did not
answer, with its code, or `unsupported` for an Archive
too old to erase a text. Gate need not run. `under_way` marks an item whose text
a call still needs. The answer to `ids` lists it under `under_way` and leaves it
as it is, to be erased once the call is over. The IDs
of a component that was not reached are neither erased nor unknown, and the
text stays there until it is asked again. The sessions of the crew lie with
the person's own, and are for the person to remove.

## Errors

| Code | Meaning |
| --- | --- |
| `malformed_request` | The command or the request is not of the expected form |
| `invalid_configuration` | A file of settings cannot be used |
| `already_running` | Another `akasha serve` runs with the same directory |
| `signed_out` | The agent needs a login |
| `unpaid` | The plan of the agent has ended, or a payment is due |
| `usage_limit` | The usage limit of the agent is reached |
| `no_program` | The program of the agent is not there |
| `agent_failed` | The agent ended with an error |
| `not_confined` | The confinement could not be applied, so nothing was started |
| `confinement_leaks` | `akasha check` found a way out |
| `component_failed` | Another command failed, or does not work under the confinement |
| `unknown_id` | There is nothing under this name |
| `no_folder` | There is no such folder to carry out an errand in |
| `no_session` | The conversation an errand was to go on with is gone |
| `busy` | A run is under way |
| `skill_conflict` | An installed skill was edited |
| `storage_error`, `io_error` | A database or a file could not be used |
