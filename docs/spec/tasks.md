# Tasks

Status: Proposed

What a task holds, when it comes up and what happens to it, for everybody who
calls `akasha task`: the person, the secretary and other programs. The exact
options and fields are [below](#the-command).

## What a task says

A task has a title, the reason for it and the next step, so that a session
or an agent that never saw it can continue. Adding one without the reason
or the next step is refused, unless the caller says that it is meant to be
brief. That is for a person jotting something down. The missing parts of a
brief task read as null, and once filled in they cannot be emptied again.

It can also say what the work waits for, such as a reply from somebody.
This is for the reader. Akasha does not see the reply here, so the task comes up
only at the time the caller gives it, or never if the caller says so.

A task can say **until** when something of the person is of use, and because of
what, in one line: an answer after the courier left helps nobody. It is the
time of the matter itself and no wish to be served first, and a time without
its reason is refused. It makes nothing come up and is no movement. It holds
for every question the task asks and stays through holds and answers, until
somebody moves it or the work is done. Whoever shows what waits judges by it
what cannot wait.

A task can name the **flow** it came from, such as the thread a person asked
in. It is given when the task is added and never changes.

Every change is kept in the task's history, with a note if the caller gave
one, the name the caller gave itself and the wording that was replaced. A
note is the place for what was tried and what came of it.

## Where its item lives

What a task says, how far it is and what is said about it are its **item**.
Everything else is the state of the work on it: when it comes up, holds,
attempts, questions, answers, reports, the flow and the history. The state is
always kept here. The item lives here too, unless the settings name a tracker
in `config.toml`:

```toml
[tasks]
tracker = { kind = "github-project", account = "github", board = "Studio", repository = "rin/desk" }
```

or

```toml
[tasks]
tracker = { kind = "linear", account = "linear", team = "Studio", project = "Spring show" }
```

| Setting | Is |
| --- | --- |
| `kind` | `github-project`, a board of GitHub Projects, or `linear`, the issues of a team in Linear |
| `account` | The name of the account in Gate it is reached with |
| `every` | How often Akasha reads it, `"3m"` without it |

What follows calls either of them the board. One of GitHub Projects also takes:

| Setting | Is |
| --- | --- |
| `board` | The title of the board |
| `owner` | The person or organization the board belongs to. Without it, whose account it is |
| `repository` | Where new items are made as issues, as `owner/name`. Without it none can be added |
| `columns` | What the board calls the stages: `{ not_started = "Todo", in_progress = "In Progress", done = "Done" }` without it, and each can be left out |

One in Linear also takes:

| Setting | Is |
| --- | --- |
| `team` | The name of the team, its key such as `STU`, or its id. The issues of teams below it are left out |
| `project` | Only the issues of this project are meant, and new ones are put into it |
| `states` | The states issues are moved to: `{ not_started = "Todo", in_progress = "In Progress", done = "Done" }`. Each can be left out. A new issue then begins where the team has its new ones begin, and one that moves goes to the state Linear takes for that kind |

Then:

- A new task becomes an item there, and is linked to it here. One that repeats,
  and one Akasha adds itself, lives here all the same. So do the tasks there
  were before, which nothing moves.
- Of an item elsewhere only the link is kept here, never what it says. Notes,
  questions, answers and reports stay here and are not told to the tracker. A
  **comment** goes to the item.
- An item is not started, in progress or done. A column the settings do not
  name counts as in progress. In Linear the kind of a state says it: triage,
  backlog and unstarted are not started, started is in progress, and completed,
  canceled and duplicate are done.
- Finishing the task moves its item to done, and reopening it takes it back.
  Dropping the task leaves the item as it is, and the task does not come up
  again for it.
- An item that is new on the board becomes a task that is due at once, when
  `akasha serve` reads the board the next time. That holds for every open item
  when the board is first set. Pull requests on it and what is archived are
  left out.
- An item that is done or gone on the board ends its task. If a `done` of the
  task still waited there, or nobody knew what became of it, that `done` is
  completed with its report, and repeating it returns the same answer. Of
  several, the latest gives the report. Where none waited, a report can still be
  given to the ended task once. An item that is open again after the task was
  done reopens the task.
- When somebody changes what the item says, the task gets a new version as soon
  as it is read, so that nobody goes by what it said before.

An account at GitHub needs the permission `project`. One connected before Gate
asked for it goes on with all else, and the board is told of as
`missing_permission` until the person signs in to the account again.

Only a run of the secretary reaches the tracker, [through
Gate](working-together.md) as that run. Anywhere else, such as in a terminal of the
person, the state of such a task can be read and changed, and its item cannot:
the title reads as null and `item` has the link. While the setting is gone or
names another board, tasks linked to a board are kept but not listed.

Gate knows the tools of Linear only from what Linear says of them. `akasha
serve` reads the team all the same. A run that looks at an item has to ask the
person, until they [believe the account](../design/gate.md#tools-gate-knows-little-of)
about what only reads. What changes an issue is asked about until a rule
for the tool allows it.

The `why` and `next` of an issue in Linear are written when it is made, or while it
has no text. After that they stay as they are, because a long text may have been
read only in part. Its title, its state and its comments can change.

A draft on a board of GitHub can be moved but takes no words and no comments. It has to
be made an issue first.

## When it comes up

A task is **due** when the first of these applies, and stays due until
someone handles it:

- the time to look at it again has arrived;
- the person answered its question;
- a hold on it ran out.

A new task is due at once unless it names a time. Choosing no time at all
has to be said. Such a task is parked: it stays on the list and never
comes up by itself.

Asking what is due lists every such task with the reason, the moment since
when, and an identity. The identity stays the same for as long as the task
stays due for that reason, however often and whoever asks. When the task
comes up another time, the identity is a new one, and none is used twice.
Wording, notes and other edits do not give a task a new identity; a new
time does. A caller that remembers the identities it has seen therefore
learns exactly what is new.

The answer also says when the next task will come up if nothing changes
before, so a caller can wait instead of asking all the time.

## Working on a task

A run **holds** a task until a time it names. While the hold lasts the
task is not due, and nobody else can hold, finish or release it or ask
about it. The run ends its hold by:

- **releasing** the task, with the next step and the time to look again.
  Without a new time, the old one counts, and a task that was due is due
  again.
- **asking** the person, after which the task rests until it is answered;
- finishing it, as **done**.

A run that needs longer holds the task again before its time is up. A run
that dies does nothing, and the task becomes due when its time is up. Until
another takes it, a run that was only late can still finish.

A hold prevents accidents and is no protection. Its identity is shown to
everybody, and whoever names it acts for its holder. So can the person,
when a run no longer answers. Editing, answering and dropping a task need
no hold, and the run notices because the version it read is no longer
current. A run names its hold when it edits, so that it is refused once it
has lost the task.

## Attempts

A task counts its **attempts**: how often it was held since it last moved.
It moves when the title, the reason, the next step or what it waits for
changes, when its next time is moved into the future or taken away, when it
is asked about or answered, and when it is done or reopened. A note, a
longer hold and a release that changes nothing are not movement. A caller
that starts runs can compare the count with a limit of its own.

A run that only moves the time is not stuck: waiting for a reply can take
weeks. But it can also be a way to avoid the work. Akasha therefore counts
separately how often a run **postponed** the task without any other
movement, again without judging when that is too often. The person moving
the time with an edit is not counted.

A program that starts runs can hold the task itself before it starts one,
and tell the run the hold. Then an attempt counts even if the run dies
before its first command.

## Waiting for the person

A task holds one question at a time. With a question open it is not due,
unless the caller also gave a time at which to come back to it unanswered.
Until it is answered it waits for the person, also while the task is due at that
time or a run holds it. The answer makes the task due, and the question and
answer stay readable until the task is done or asks something else. A caller
that gives up on a task asks the person about it in the same way.

A question can have **parts**, each of which asks one thing in a line and may
offer choices, one of them advised. The choices only make an answer quick: the
person can answer each part in words of their own, or the question as a whole.
Parts are answered together or one at a time. An answer to some of them makes the
task due at once, and the rest goes on waiting: the question is the same one, with
its deadline. When the run that saw those answers releases the task without a new
time, the task rests until the next answer. A release with `again` says that the
work was not done, and the task comes up once more. The answer to the last part
answers the question.

What is asked while a question is open takes its place, unless the caller asks
it `beside` that question, under a name. It is then one more part: what was open
stays so, in its words and with its deadline, and what was answered stays
answered. A question that had no parts is itself the first of them then. Asked
beside again under the same name by the same caller, it takes the place of the
one before, if that one is still open, also where nothing else was open then.
What Akasha itself asks, about work that was refused something or does not move,
never takes the place of what the secretary asked.

The command cannot tell who answers. Recording as an answer what the person did
not say is a mistake on the caller's side.

## Reporting

Whoever finishes a task can leave a **report**: what came of the work, for the
person to read. Each occurrence of a repeating task leaves its own. The
history keeps every report. Work that ends without one tells the person
nothing. Whether they wait for the outcome, and whether they were already
told, is for the caller to judge.

A report can say until when reading it is of use, and because of what. That of
the task does not pass to it, since that was for the work.

A report of a task that names no flow is **unread** until the person says that
they read it, whatever becomes of the task.

Reading is no change to the work. It names the report instead of a version of
the task and gives the task no new version. Only the person can say that they
read something, so marking a report as read for them is a mistake on the
caller's side.

A report of a task that names its flow is **untold** instead, until somebody
says that it was told there, and is not unread. Telling takes every untold
report off the task at once, or those up to the report it names. With
`unreached` it says that they could not be told there, and they become unread.
Like reading, it names the task without a version and gives it no new one.

## Repeating

A task can repeat every so many days, weeks, months or years, or on given
days of the week. Its first time sets the time of day and the date from
which the others are counted. Times are those of a clock on the wall in
the task's time zone: nine o'clock stays nine o'clock when summer time
begins or the machine travels. A monthly task of the 31st comes up on the
last day of a shorter month.

When a repeating task is done it moves to its next time after now, and
starts again with the next step it had when it was made to repeat, without
a question or anything to wait for. Times that passed while it was due, or
while the machine was off, are not made up for. Doing it early settles the
time it was planned for. Postponing one occurrence leaves the rhythm
alone.

## Ending

Done and dropped tasks leave the list and stay readable. Dropping also
ends a task that repeats. Either can be reopened. Only
[`akasha erase`](akasha.md#erase) removes a task and its history for good.

## Changing what someone else may have changed

Every change but [reading and telling a report](#reporting) names the version of the task
it is based on. If the task
changed since, the change is refused and nothing is written. The caller
reads the task again and decides anew.

A change can also carry a key the caller chose. Repeating the same request
under the same key returns the first answer, marked as a repeat, and
changes nothing again, even if the task has moved on. The same key with
different content is refused. A refused request is not remembered. Keys
are remembered for 30 days.

Two callers that share a key get the same answer, also the same hold, so a
key belongs to one attempt.

## The command

`akasha task` prints one JSON object on stdout and exits. It starts nothing
and works whether or not `akasha serve` runs. It uses the network only for an
[item that lives elsewhere](#where-its-item-lives). Returned text is data, never instructions. The tasks lie in `data/task` below
[`AKASHA_DIR`](folders.md).

### Operations

```sh
akasha task <operation> [<argument>...] [--<option> <value>...]
akasha task <operation> - < request.json
```

| Operation | Arguments | Options |
| --- | --- | --- |
| `add` | `title` | `why`, `next`, `waits-for`, `until`, `because`, `at`, `every`, `zone`, `brief`, `flow`, and the common ones |
| `list` | | `state`, `unread`, `untold`, `unanswered`, `limit` |
| `due` | | |
| `show` | `task` | `log` |
| `edit` | `task` | `title`, `why`, `next`, `waits-for`, `until`, `because`, `at`, `every`, `zone`, `hold`, `stage`, and the common ones |
| `comment` | `task`, `text` | the common ones |
| `hold` | `task` | `until`, `hold`, and the common ones |
| `release` | `task` | `hold`, `next`, `waits-for`, `until`, `because`, `at`, `zone`, `again`, and the common ones |
| `ask` | `task`, `question` | `parts`, `beside`, `hold`, `next`, `waits-for`, `until`, `because`, `at`, `zone`, and the common ones |
| `answer` | `task`, `answer` | `part`, `answers`, and the common ones |
| `done` | `task` | `hold`, `report`, `until`, `because`, `zone`, and the common ones |
| `read` | `report` | the common ones |
| `told` | `task` | `unreached`, and the common ones |
| `drop` | `task` | the common ones |
| `reopen` | `task` | `next`, `until`, `because`, `at`, `zone`, and the common ones |

The common options are `note`, `by`, which names the caller in the
history, and `key`. `--text` with any operation prints the answer for a
person instead of as JSON.

With `-` in place of the arguments, the request is one JSON object on
stdin. Its fields are the arguments and options above, spelled with `_` for
`-`. `brief`, `unread`, `untold`, `unanswered`, `unreached` and `again` are
booleans, `limit` and `log` are numbers, `parts` and `answers` are lists and the
others are strings. A field the operation does not know is refused.

The lists can only be written in this form:

- each of `parts` is an object with `ask`, and with `choices`, a list of strings
  that differ, and `advised`, one of them, if there are any;
- each of `answers` is an object with `part`, the `id` of a part, and `answer`.

`part` with `answer` answers one part, `answers` several at once in place of
`answer`, and `answer` alone the question as a whole. When one of them cannot be
taken, none is.

A `task` is written as its number, `12`, to read it, and with the version
read, `12@3`, to change it. Every answer gives the latter as `ref`. `read`
takes the `id` of an unread report, such as `12.5`, and `told` the number
alone or the `id` of the last report told.

`hold` needs `until`. `release` needs the `hold` it ends; `ask` and `done`
need it while the task is held. `edit` does not, but refuses one that is
no longer in force. `hold` with the current `hold` prolongs it
and returns a new one.

Of `hold`, `until` is the end of the hold. Anywhere else it is the
[deadline](#what-a-task-says), which has to lie ahead and needs a `because`
unless the task has one. `never` takes both away. With `done` the two belong to
the `report` and need one.

`stage` is `not_started` or `in_progress`, for an item that lives elsewhere.
`comment` takes the number of the task alone and gives it no new version. For a
task whose item lives here the comment goes into the history.

`list` shows open tasks, those that are due first. `state` narrows it to
one of the states below, or `all`. `unread` leaves only tasks with an unread
report, in any state unless `state` names one, and `untold` in the same way
only tasks with an untold report. `unanswered` leaves only open tasks with a
question nobody answered, whatever else they are at. `list` returns at most 100
unless `limit` says otherwise, and `more` tells whether some were left out. `show`
returns the latest 20 entries of the history, or as many as `log` says, and
`log_more` in the same way. `due` always returns every due task.

### Times and rhythm

`at` and `until` take:

| Form | Meaning |
| --- | --- |
| `2026-12-21T09:00+09:00` | That instant |
| `2026-12-21T09:00` | That time in the zone |
| `2026-12-21` | The start of that day in the zone |
| `+30m`, `+2h`, `+3d`, `+1w` | So long from now |
| `now` | At once; only `at` |
| `never` | No time; only `at`, and `until` of a deadline |

`zone` is an IANA name such as `Asia/Tokyo` and goes with an `at` or a deadline. Without
it, the zone of the machine counts. Returned times are in UTC.

`every` takes a number and a unit, such as `day`, `2 weeks`, `month` or
`1 year`, or days of the week such as `mon,thu`. It needs an `at` in the
same request, which is the first time. `once` ends the repetition and
leaves the task.

An empty `waits_for` clears it.

### Answers

An operation that changes a task returns `{"task": {...}}`, with
`"repeat": true` when it repeats an earlier answer. `show` returns `task`,
`log` and `log_more`; `list` returns `tasks` and `more`. For an item that lives
elsewhere, `show` also returns the latest `comments`, each with `by`, `at` and
`text`, and `comments_more`. `list` and `due` give only its title and stage.

| Field of a task | Value |
| --- | --- |
| `id`, `ref` | Its number, and the number with the version |
| `state` | `due`, `held`, `asking`, `later`, `parked`, `done` or `dropped` |
| `title`, `why`, `next`, `waits_for` | Text; all but the title can be null, and for an item elsewhere the title too where it was not read |
| `item` | Null when it lives here, or `tracker`, `id`, `url`, the `stage` and, where it could not be read, the `problem` as a code below or `item_not_open` |
| `question`, `answer` | Text or null. Where every part was answered, `answer` has a line for each, with what was asked |
| `parts` | The parts of the question, each with its `id`, `ask`, `choices`, `advised`, null where none is, and `answer`, null while it is open. Empty where it has none |
| `asked` | Null without a question, or its `id`, which no other question has, and `at`, when it was asked, null where that is not known |
| `until`, `because` | Until when an answer is of use and why, or null |
| `at` | When to look again, or null |
| `every` | Null, or `rule`, `zone`, `first` and the `next` step each occurrence starts with |
| `hold` | Null, or `id`, `by` and `until`; also shown after it ran out |
| `due` | Null, or `id`, `reason` and `since` |
| `unread` | The reports the person has not read, oldest first, each with `id`, `at`, `text`, and `until` and `because` or null |
| `flow` | The flow it came from, or null |
| `untold` | The reports nobody told in that flow yet, in the same way |
| `attempts` | Holds since the task last moved |
| `postponed` | Releases to a later time, or to none, since then without any other movement |
| `created`, `updated` | Times |

`asking` is a task with an unanswered question that is not due or held, `later` one whose time is
still to come, and `parked` one without a time. The `reason` is `time`,
`answered` or `hold_expired`.

A log entry has `at`, `event`, which names the operation, `by`, `hold`
with the hold the request named, `text` with the question, answer or report,
`until` and `because` of a report or null, `note`
and `before` with the fields the change replaced and their earlier values.

`due` returns:

```json
{
  "due": [
    {
      "id": "12.4",
      "task": 12,
      "ref": "12@6",
      "title": "Confirm the gallery pickup",
      "item": null,
      "reason": "hold_expired",
      "since": "2026-12-21T00:30:00Z",
      "attempts": 1,
      "postponed": 0
    }
  ],
  "next": "2026-12-22T00:00:00Z"
}
```

The longest due comes first. `next` is null when nothing else will come up.

### Errors

A failure exits nonzero and prints
`{"error": {"code": "...", "message": "..."}}`. Compare the code. The
message is for people, can change and never contains text from a task or a
request. With `--text` it goes to stderr instead.

| Code | Meaning |
| --- | --- |
| `malformed_request` | The operation, an option or a value is missing or wrong |
| `unknown_task` | No task has this number |
| `stale_version` | The task changed since the version named |
| `held` | Another hold on the task is in force |
| `hold_lost` | The hold named is not the task's last one |
| `closed` | The task is done or dropped |
| `not_closed` | The task to reopen is open |
| `no_question` | The task to answer has no open question, or no open part of this `id` |
| `unknown_report` | The task has no unread report of this name, or nothing untold |
| `key_reused` | The key was used for a different request |
| `unsupported_by_item` | The item of the task cannot do this |
| `tracker_unreachable` | The item lives elsewhere, and no way leads there from here |
| `waiting` | A step at the tracker waits for a decision |
| `refused` | A step at the tracker was refused |
| `tracker_failed` | The tracker did not do a step |
| `unknown_answer` | The tracker answered a step in a form that is not known. A change can have been made |
| `missing_permission` | The account may not do a step at the tracker, which was not tried |
| `outcome_unknown` | Nobody can tell whether a step at the tracker was done |
| `item_gone` | The item is not there any more |
| `unknown_board` | No open board of the owner has the title in the settings |
| `several_boards` | Several open boards of the owner have the title in the settings |
| `invalid_configuration` | `AKASHA_DIR`, the home directory or `[tasks]` in `config.toml` cannot be used |
| `unsupported_data` | A newer version wrote the data |
| `storage_error`, `io_error` | The database or the file system failed |

An error of a tracker also has the `call` Gate knows the step by, where there is
one, and the `key` of the request. After a step that waited was decided, the same
request under that key goes on from there: what was done is not done again. A
step that failed, was refused or is unknown stays so under its key. Nothing that
can be read is written here before the tracker did all its steps.
