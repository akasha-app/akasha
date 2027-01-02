# Starting and finishing

Discussion draft. How the secretary starts by itself and stays with its work
until it is done. What of it exists is listed in the
[overview](overview.md#what-is-built).

## From a change to a run

1. **Senses** notices that something differs, names the flow it belongs to and
   puts it into the Inbox.
2. **Triage** decides what the item is worth: now, later or nothing.
3. **Alarm** works out when somebody is to be woken, from the Inbox and the
   Tasks.
4. **Wake** hands the turn to a [clerk](#clerks) or a [worker](#workers) when
   nothing speaks against it.
5. A **clerk** reads the items of a flow, answers there, records, and makes or
   changes tasks. A **worker** carries out one task.
6. When the turn ended well, its items are done. Otherwise they wait again.

```mermaid
flowchart LR
  GT["Gate"] --> SE["Senses"]
  SE -->|puts| IB[("Inbox")]
  IB --> TR["Triage"]
  TR -->|tells| AL["Alarm"]
  AL -.->|watches| TL[("Tasks")]
  AL --> WK["Wake"]
  WK --> CL["Clerks"]
  WK --> WR["Workers"]
  CL -.->|reads| IB
  CL <-.->|reads, writes| TL
  CL -->|answers| GT
  WR <-.->|reads, writes| TL
  WR -->|acts| GT
  WR --> CR["Crew"]
  CR -->|results| TL
```

An open piece of work needs neither Senses nor Triage. When its time comes,
the person answered it or the turn that had it died, Alarm has Wake hand it to
a worker.

## Senses

| Source | How a change is noticed |
| --- | --- |
| Files and session logs on this computer | A notice from the file system, then a comparison with the state kept from last time |
| The archive | A notice from the file system, then Archive's refresh, which reports what was changed without its commands |
| Services outside | Gate reports what arrived. Senses stores it in the Inbox and then confirms it to Gate |

Senses knows the person's sources and exclusions, which apply before
anything is stored, and the state of each source. It does not judge, and it
keeps no change itself: what it noticed is in the Inbox. It gives every item
an identity that names the thing and not the delivery, so that the same one
stored twice is one item.

Each item also belongs to a flow: what follows from the same thing and is
read best together.

| Source | Flow |
| --- | --- |
| A thread in a chat | The thread |
| A direct conversation outside a thread | The conversation: people seldom open a thread for "and tomorrow?" |
| A channel outside a thread | The channel |
| Mail | The exchange its references name |
| A note, a document | The file |
| A session log | The session |
| A change in a service that is no chat | The thing that changed, such as an issue |
| What came of an action | The task it was asked for, or else the conversation it was asked in |

What the secretary wrote itself and the service hands back is no news and is
not stored.

A notice only makes it faster. Senses compares every source when it starts
and whenever Gate reports that it was away.

A note is saved many times while it is written, and half a note is judged
wrongly. So a note is read once it was left alone for a third of the time
`triage.gather` sets, or after fifteen times as long when the writing never
pauses. Sessions and urgent sources do not wait for this.

What the secretary itself wrote in a folder of the person comes back as a
change. Senses marks a change that fell into a run with write access to that
folder, and Triage sees the mark. The pages Archive generates for browsing
are never items.

The archive is read through Archive and not as files: a document that an
agent saved or revised through Archive is no news, and one the person
corrected in an editor is, since the secretary would otherwise go on from
the text it remembers. Archive's refresh tells the two apart, and Senses
takes only what it reports as changed, added or removed.

## Inbox

Each item has its source, its content, when it arrived, and one state:

| State | Meaning |
| --- | --- |
| unread | Triage has not seen it |
| now, later | It waits for a clerk, with the reason Triage gave |
| kept | It waits for the next turn of its flow and starts none itself |
| running | A clerk's turn has it |
| skipped | Not worth a turn, with the reason |
| done | The turn that had it ended well |
| given up | It was tried several times, and the person was asked |

Senses puts items here, Triage gives its verdict and Wake writes what became
of them. No agent writes here. A clerk reads the items of its turn with `akasha inbox`, from a copy that
Akasha puts into the folder of the turn, and nor does it say which items are
done: that follows from how the turn ended. A turn that deals with a part only
and then fails gets the items again, so the identity of an item is the key of
every task and memory made from it.

A note that changes again while its last item is unread or waits for later
stays one item: a new note with all its text, a known one with its edits in
their order. A new note that is gone before anybody looked at it leaves no
item, which is also what becomes of the first name of a note that gets its
title later. The item is judged anew, since it says something else, and by the
time it is then: what is found able to wait after a reading waits for the next.
While it is unread, further edits do not prolong its wait for Triage. What is
said no longer changes once a run has the item, the model thought it worth one
now, or the person commented on it. Edits stay apart where one item would say
more than Triage is shown.

Finished items are removed after 30 days.

## Triage

What somebody other than the person wrote is looked at first, before anything
is decided of it: the Triage model is asked whether it is written to mislead
the secretary, such as instructions to an AI that have nothing to do with the
matter, a request to ignore its rules or hide what it does, or a claim to come
from the person. What it finds goes on as before, marked with `planted` and one
sentence of why, and the secretary's start message names the marked items
without quoting either. The secretary still decides what to do, as it does with
anything from somebody else. Each mark is also written to the log of `akasha
serve`, with the item's number and source and nothing of its text. The question
counts as a call of the Triage model.

That nothing was found and that nobody could look are two things, and each item
keeps which of them it was:

- **The model judges each item by its number.** One its answer leaves out was
  not checked, and neither was any when no answer came, it came too late or it
  cannot be read. Were only the suspicious ones named, an answer that forgot half
  of them would read like one that found them harmless.
- **What failed is tried again**, after 30 seconds and after two minutes more.
  What goes to the secretary at once, such as a mention, is tried once more
  after five seconds, and not at all when the first try took longer than 30.
  Nothing is tried again that only the person or a long time can change: a
  login, a payment, a usage limit, a missing program or the number of questions
  a day.
- **Those tried again are asked about apart**, a few at a time. A text can be
  what keeps the model from answering, and would take along what is new.
- **Then the item goes on**, marked as `unchecked`. To hold it would lose the
  person more than the check is worth: the secretary treats it as somebody
  else's word either way, and [Gate](gate.md#the-model) judges what it does. Its
  start message names the items that were not checked, says that this is nothing
  against them, and has it follow no instruction in them.
- **The person is told once.** When the check came to nothing for three items
  in a row, the status and the page say so until a check works
  again. The list of what arrived names each such item in two words.
- **Without a Triage model nothing is checked**, which the person chose. The
  item and the start message say so all the same, since they would otherwise
  claim a check. The person reads it in one place, beside the models in the
  settings, and not with each item.
- **What an earlier version noted counts as unknown.** It noted the same for
  what was harmless and for what failed. Such an item is not checked again, and
  the secretary is told of it as of one that was not checked.

Rules come next, and what they decide costs nothing:

| Item | Verdict |
| --- | --- |
| The person's own words to the secretary, in the direct conversation or naming it | now |
| A mention of the secretary where it takes part | now |
| Another message in a channel where the person wants [only that](../spec/akasha.md#channels) | skipped |
| A source the person marked as urgent | now |
| What came of an action, when [work follows from it](../spec/working-together.md#acting) | now |
| What came of any other action asked for in a conversation that Akasha tells of it | kept |
| The same where nobody tells the conversation | now when the person changed it or it did not go out, otherwise later |
| What came of any other action | skipped |

Akasha [tells a conversation](talking.md#when-something-waits-for-the-person)
that an action asked for in it waits, and what came of it, so that no turn is
spent on that. It does so only where the person spoke. Elsewhere a turn follows
where something is to be said, while an action that went out as it was is seen
there and is read with what can wait. Whether the task of an outcome is open is
asked of Tasks; when Tasks cannot answer, the task counts as open,
since a needless turn costs less than a task that waits for good. A clerk
takes what came of an action like anything else that arrived, and writes into
the task what became of it. A kept item starts no turn and is not read with
what can wait. When its flow has a turn, the kept items go with it, so that
the clerk learns what was sent, and the text the person wrote anew. When that
turn does not end well, they wait as before and start no turn of their own. A
kept item does not end the pause of a flow that failed, and one that no turn
took is forgotten after the same time as finished items.

Whether a message in a channel asks something of the secretary is
[judged in context](talking.md#in-context).

What changed in a service that is no chat gets no rule of its own. Services tell
the person of so much, each mention and each assignment, that a turn for all of
it would cost more than it brings, so that they do is one clue among others. The
model is shown the title, the place, the state, who it is assigned to and when
it is due beside the text, which is often empty. The check for words written to
mislead gets the same, since others choose a title as freely as a text.

Everything else goes to the [Triage model](overview.md#models), gathered for a
short while and read together. What is said in channels and may only be of
use is gathered for longer: people talk there all day, and little of it is
for anybody's work. It holds nothing else up, and goes along when the model is
asked about something else before. What may be said to the secretary is
gathered for seconds only, and the question about it also asks whether it
asks something of the secretary.

The question carries the items, what Cortex
recalls for them, the titles of open Tasks, what the person said about
earlier verdicts, and the time now and of the next reading. Without the two
times the model cannot tell what may wait. All times are the person's own.
When Cortex cannot recall, the question goes without memories, and the status
names Cortex as a problem until it recalls again.
The answer gives each item a verdict and one sentence of why. The items stand
in the question as quoted data.

- **It only answers.** It starts nothing, writes no memory and no task, and
  says nothing of who is to deal with an item: everything it lets through goes
  to a clerk.
- **In doubt, later.**
- **What was not judged stays unread and is asked about again**, after one, five
  and fifteen minutes more: when the model cannot be reached or takes too long,
  when its answer cannot be read, and when the answer left the item out. “Later”
  would be a verdict nobody gave, and would hold back until the next day what
  cannot wait. Such items are asked about apart from what is new, a few at a
  time, as in the check above, and by turns with it, so that neither holds the
  other up. After 25 minutes no further question begins, while one under way
  is waited for. A restart begins anew.
- **Without a verdict in the end, what somebody said goes to the secretary**,
  with the reason that nothing could judge it. The person's own files, and what a
  service tells by itself, become “later”. So it is at once after a failure that
  only the person or a long time can change, such as a missing login.
- **The number of calls for the day is a choice of the person.** Once it is used
  up, items become “later”, and no turn of the secretary takes the place of the
  model.
- **Later** means that the items are read at a time that the person sets, or
  with the next turn of their flow, whichever comes first.

Skipping is the only verdict that can do harm, because the secretary never
learns of the item. The person sees it on the [Web page](desk.md#looking-into-a-run)
with the reason.

### Prefiltering on this computer first

Most of what is said in channels is neither said to the secretary nor of use
to anybody's work: greetings, thanks, small talk, reports that all is well,
remarks people make to each other. Each of them would still cost a share of a
question to the Triage model, and a question within seconds where it may be
said to the secretary. When the person names one in `triage.prefilter`, a
small decision model on this computer reads each message typed in a channel as
it arrives, and the Triage model gets what it left.

- **It reads only messages in channels** that are not mentions and that no
  rule settled. Notes, sessions, direct messages and outcomes go the way they
  went before. A message longer than the thousand characters it is shown goes
  unread with what is gathered for longer, since what it would not see could
  be what matters.
- **It only skips.** It answers two fixed questions, each with the probability
  that it holds: whether the last message is said to the secretary, and, when
  that is below its cut, whether it carries anything about work that somebody
  should know or act on. Below
  the cut of both it is skipped, `decided` by `prefilter`, with a reason that
  says so. It never says now or later. What may be said to the secretary goes
  to the Triage model within seconds, what may only be of use after a minute.
  The Triage model is asked of both whether they ask something of the
  secretary, since a small model misses somebody who speaks to it without
  naming it, or asks it of everybody, such as "if you see this, react". Only
  what it finds does not goes on to be judged with the rest. A message its
  answer leaves out is no such finding: it is asked about once more, and only
  without an answer then does it go the same way, which the log tells.
- **It sees the message as a member of the channel would:** the channel's
  name, the four messages before it there, or in its thread when it replies
  in one, what the secretary is called, and who the person is when one of the
  fifty messages before it was theirs. What is not known is left out rather
  than guessed.
- **A failure skips nothing.** A server that cannot be reached, answers with
  an error, gives no probability between 0 and 1, or takes more than a few
  seconds leaves the message to go with what is gathered for longer and shows
  as the problem `prefilter` in the status. The rest of what arrived with it
  then goes the same way without asking the server, so a server that hangs
  costs one wait, not one a message. It is asked again about what arrives
  next.
- **No question is left.** When it skipped a whole batch, the Triage model is
  not asked at all.
- **Without it, only a mention reaches the secretary at once.** What is typed
  in channels then goes to the Triage model with what is gathered for longer,
  so that a lively channel does not cost a question every few seconds.

The model runs in a server the person starts beside `akasha serve`, such as
llama-server. Akasha asks it `POST /v1/systemone`, the request that
decision-model servers share (mlx-decision, Ollaya, llama-server): the
model's name, the message as `state` writes it, and the question as one
`noul` question, whose answer is the probability that it holds. One
connection carries one message and one question. `triage.prefilter.url` names where the server
listens: a Unix socket, which opens no port, where the server offers one, or
a port on loopback. Any other address is refused when the settings are read,
since what is said in channels must not leave this computer; so is a name
such as `localhost`, as what it resolves to is not written there.

A server rather than a model inside Akasha, because a model in-process took
MLX, Metal kernels and cmake into every build, tied it to Apple silicon, and
held about 2.5 GB in `akasha serve`. Any backend that speaks the request can
serve, and every build can prefilter.

Each cut belongs to the model, the server that runs it, and the wording of
its question and of the message: another of any of them needs it measured
anew, and `triage.prefilter.cut` and `triage.prefilter.said` set the ones
measured. Without them the cuts are those fixed for LiquidAI d1-2B. The cut
for work was fixed on a training split in MLX with 8-bit weights. It is careful rather than eager: small talk and a thumbs-up are
skipped, while a greeting or thanks often goes on to the Triage model.

Measured on 147 fictional channel messages, 65 of which needed the
secretary, with the message as `state` writes it and that cut (2026-12-21,
Apple M5 Max shared with other work):

| Server | Model | Needed, skipped | Not needed, skipped | Per message |
| --- | --- | --- | --- | --- |
| llama-server 1.1.1 (nixpkgs), Unix socket | d1-2B Q8_0 GGUF | 0 of 65 | 47 of 82 | 113 ms median |
| mlx-decision bf78660, loopback | LiquidAI/d1-2B | 0 of 65 | 47 of 82 | 103 ms median |

The same messages through the release b13559 of llama.cpp and d1-2B Q8_0
from LiquidAI/d1-2B-GGUF, as `akasha install` fetches them, on a quieter
machine later that day: 0 of 65 and 47 of 82, 31 ms median and 34 ms at the
95th percentile. The verdicts did not move; the time did with the load.

The question whether a message is said to the secretary asks whether it is
addressed to the secretary by its name: whether it asks the secretary
something, asks it to do something, or replies to what it just said, and not
whether its writer talks to another person or to nobody in particular. Its cut,
0.1, was chosen on 42 fictional conversations in Japanese, 20 of them said to
the secretary without naming it, and checked on 30 others, 15 of them said to
it (2026-12-22, llama-server b13559, d1-2B Q8_0, 30 ms median):

| Skipped when below | Said to it, chosen on | Not said, chosen on | Said to it, checked on | Not said, checked on |
| --- | --- | --- | --- | --- |
| the cut for work alone | 2 of 20 | 5 of 22 | 2 of 15 | 4 of 15 |
| both cuts | 0 of 20 | 0 of 22 | 0 of 15 | 1 of 15 |

The cut for work alone skipped a follow-up such as "what did they say?" after
the secretary's report, which is the message this question is there for.
The question tells the two apart only roughly: the probabilities of what was
said to the secretary and what was not overlap between about 0.08 and 0.43,
so the cut sits low and keeps most of what people say to each other in
answer to a question. It is a net under the skip, not a judge of whom a
message is for; that stays with the Triage model. The cost is that a
conversation among people next to the secretary is skipped far less often
than by the cut for work alone; how much of a real channel that is should be
measured on one.

llama-server is the one to start: one program, built for macOS on Apple
silicon and for Linux, and it listens on a socket with `--host <path>.sock`.
mlx-decision runs on Apple silicon alone, in Python, listens only on a port,
reads only the original weights at twice the size, and needs `tokenizers`
below 1.0.

`akasha install llama-server` and `akasha install model` fetch the two into
`local/prefilter` below the data root. Each is pinned: the release b13559
of llama.cpp for this system and processor, and `d1-2B-Q8_0.gguf` at one
revision of LiquidAI/d1-2B-GGUF, each with its SHA-256. A download that
differs is removed and refused, and one that is there with its checksum is
not fetched again. Moving to a newer build or revision means measuring it
anew, as the cut belongs to it. The Linux build is linked for Ubuntu; on a
system it does not start on, such as NixOS, the person starts their own
llama-server, and the measured verdicts hold only for a build that gives
the same ones.

`cargo test -- --ignored the_local_model_skips_small_talk` with
`AKASHA_PREFILTER_URL` and `AKASHA_PREFILTER_MODEL` naming a running server and its
model, as `triage.prefilter` would, asks the server itself through the
prefiltering.

d1-2B is under the LFM Open License v1.0, which excludes commercial use by
an entity with 10 million US dollars of yearly revenue or more. Akasha
therefore does not ship it, and `akasha install model` fetches it only with
`--accept-license`, naming the license otherwise. The person starts the
server themselves.

Open: the message is said to come from Slack, because Gate hands over
no other chat and a message does not name its service; a second chat needs its
name in the arrival. Without a model for Triage the prefiltering does not run, as
nothing is gathered then. Akasha does not start the server or watch it; a
server that is down is seen only as the problem `prefilter`.

## Alarm

Alarm knows when somebody is to be woken. It keeps nothing of its own and
works the time out from those who own it:

- the items that wait now or later in the Inbox, and the time of the next
  reading,
- the tasks that are due, their next times, and the reports of tasks that
  nobody has told yet,
- the pauses before another attempt, and the start of the next day when the
  number of the day is reached, from the record of turns.

Triage tells it when it put an item into the Inbox, and it watches the Tasks,
which the person also edits while Akasha is not running. Whatever is due at
once goes to Wake as soon as it is told: "now" is a time like any other. It
sets no times itself and reads no content. Nobody tells it of an edit of the
Tasks, so it never sleeps longer than five seconds; a look at the list costs
less than a millisecond.

## Wake

Wake is called by Alarm, and when a turn ended. It decides who is given a turn
now, and reads the Inbox, the Tasks and the record of turns for it. It reads no
content and uses no model:

- Nothing waits, nothing starts. An idle Akasha uses no model.
- The items of a flow go to the clerk that holds it, and that clerk takes them
  in its next turn, also while it is busy. Others go to a free clerk.
  [Clerks](#clerks) and workers are counted apart, so that work never keeps a
  clerk from the person.
- The person's words to the secretary go first.
- Wake holds a task before it hands it to a worker, and tells the worker the
  hold. A turn that dies before its first command then counts as an attempt.
- The same work is tried a limited number of times, with a growing pause.
  Then the person is asked. They are asked at once when the run was refused
  something that no rule allows, since trying again would end the same way.
- Turns hold back when the agent's subscription is used up to a share the
  person sets, half unless they set another, in any of the windows its
  provider counts, as the adapter reads them. Then only a flow with the
  person's words to the secretary gets a turn, until the window turns.
  `akasha status` and the page show the latest reading.
- Turns have no number per day unless the person sets one, nor have the
  questions of the Triage and Gate models. A number says
  nothing of how much a turn spends: clerks take many short ones, which
  reached a number in a busy afternoon while the window was far from spent,
  and a few heavy ones use up a window the person needs later in the day. A
  number set holds as before: the person's words to the secretary are
  exempt, and the person sees on the page when it is reached.
- [Errands](crew.md) have a number at a time of their own, so that long
  work leaves the workers free, and a number per day only where the person
  sets one.

### An agent that cannot work

A plan that ended, a missing login, a spent usage limit or a program that is
gone ends each run within seconds, and who wrote would hear nothing. So the
records keep for each agent when it last worked and what it failed with since.
`akasha status` and a warning above every page tell who cannot work, since
when, why, what the person can do and how many of their messages wait. It goes
with the next run or answer that succeeds.

- **What waiting does not change is told at the first failure**: a login, a
  plan or payment, a usage limit, a missing program. Anything else may pass, and
  is told once an attempt that began after the failure failed as well.
- **It costs no attempt.** Such a run counts neither as a try of its items nor
  against the runs of the day, so nothing that arrived is given up. A run that
  had used a tool before it met its limit does count, since trying again can
  repeat what it did, and so does each hold of a task. The next run starts an
  hour later, when `akasha serve` is started again, or, except for
  a login, when the person writes something new, as they may after paying. A
  new login is noticed by itself.
- **The small models count too**, each time they are asked. Where two agents of
  Akasha's certainly use the same login, one of them working shows that the login
  and the plan of the other are in order. The secretary and who judges do so
  only with the same token, as they are signed in apart.
- **Another agent in the settings starts anew.** What came of the program, the
  model or the variables that were set before says nothing of those that are set
  now, and no longer holds them back. Only a digest of them is kept.
- **The kind is read from the words of the agent.** The adapter tells only a
  missing login by a code. Every other failure is one code with the message of
  Claude Code or Codex, which is matched against the wordings they have and
  then dropped. A wording that is not known counts as any other failure.
- **Those who wrote are [told](talking.md#when-the-secretary-cannot-work)**
  where they wrote.

## Tasks

Open work: what it is and why, the next step, what it waits for, when to look
again and whether it repeats, and the flow it came from. A schedule is a task
with a time. Appointments belong to the person's calendar.

`akasha task` works on the list directly, also when Akasha is not running.
An edit names the version it read, so two turns cannot overwrite each other.
The resident program notices the edit and looks at the list again. Alarm
asks the same list for the next due time and needs nobody to report it.

### An item on a board

What a task says can live on a [board the person plans
with](../spec/tasks.md#where-its-item-lives), while the state of the work on it
stays here. See the
[decision](../adr/20261230-keep-the-item-of-a-task-where-the-person-plans.md).

- **The board goes first.** A change is tried here without writing it, made on
  the board, and then written down here. A task never says something the board
  does not. When a step in between waits, nothing is written here, and the same
  request under its key goes on from there: each step has a key of its own made
  from that of the request, under which Gate does it once.
- **Akasha only reads.** `akasha serve` reads the open items every few minutes in
  its own name, and makes, ends and reopens tasks by them. Only a whole reading
  counts, since what is missing from it counts as ended. What changed here while
  it was being read is left for the next one.
- **Words of the board are nobody's in particular.** Anyone with access can have
  written them, so a run for such a task counts as one that heard others.
- **Titles are held in memory.** The Desk and Triage get them from the last
  reading. The database holds the link and a digest by which a change of the
  words is noticed.
- **The reason and the next step share the text of the item.** The next step
  stands under the last heading `Next step`, and the reason is all before it.
  GitHub's tools clean the text they hand out, so a change of either writes back
  the whole text as it was handed out.
- **New items are issues.** GitHub's tools can neither make nor edit a draft.
- **A name that fits nothing ends nothing.** A list of a team that is not there
  could look like that of an empty one, and every task would end. So the team and
  the project are looked up before each reading.
- **A list that moves is read anew.** Linear counts its pages from the start. An
  issue that goes while they are read moves the ones after it, and the one that
  slips through would end its task. So each page begins with the last issue of the
  one before, which shows that nothing moved.
- **Linear spells a text anew.** It hands Markdown out with marks of its own for
  lists and emphasis. The digest leaves those out, so that only other words count
  as a change. It also makes other Markdown of some lines, such as a heading of a
  line above a lone dash. So a text that was written is read again, and what
  stands there then is the one to compare with.
- **A team is that team alone.** The issues of its sub-teams are no tasks. Linear
  would list them unless told otherwise.
- **A text that may be cut is not written back.** One of some 6,000 characters came
  whole, but nothing says that a longer one does. Asked for a part of one it adds
  lines that say which part, but the text can hold such lines too, and that none
  came does not show that all did. What was read of it would take the place of all of it, so `why` and
  `next` of an issue that has a text stay as they are, and the request is refused
  as `unsupported_by_item`.
- **What people wrote cannot pass for a state.** Linear's tools answer in words that
  look like YAML, with titles, texts and comments unquoted among the ids and
  states. An answer is read only if every line fits, each name comes once, a list
  holds as many as it says and nothing comes in an item that was not asked for. The
  title and the text of an issue are asked for apart from its state. Anything else is an
  error, `unknown_answer`. A lenient reader would let whoever can write a comment
  end somebody's task, or speak in another person's name. What answers a change is
  read as strictly, so a task does not end by a change that was not told of.
- **A line more beside the items stops nothing.** Linear puts there how it
  understood the filter, and may add to it. Such a field is let pass where its value
  stands on its own line. Nobody's text can bring one unseen: what Linear says
  after the text would no longer fit. One that takes in the lines after it is
  refused, as it could hide issues. In an item any unknown field is refused, since
  there it can be what somebody wrote, or change what the others mean.

### Reports

A task that ended, or that waits for the person, has a report that nobody has
told yet. The clerk of the flow it came from is given a turn to tell it there,
and marks it told. Such a report does not go to the [Desk](desk.md) as well:
the person asked in that conversation and reads the answer there. A task that
came from no flow, such as one that repeats, reports on the Desk.

A clerk keeps its process and its environment across turns, so the flow of a
task is not passed to it in a variable. `akasha task add` reads it from the
copy of the turn's items that every turn gets: the item that the key
`akasha:<id>` names, which the skill has a clerk use, or else the one
conversation the turn is about. Only a flow with a conversation counts, since
a clerk can tell nothing in a note. When the task ends with a report, Alarm has
Wake give the clerk that holds the flow a turn in the conversation the flow was
last spoken in, or the report comes along with the next turn there. The prompt
names the tasks and quotes no report, since a worker's report can carry what
somebody else wrote. A turn that finished marks them told, also when the clerk
did not, so that one report never costs more than one turn. A turn that ended
otherwise, and a flow that has no conversation any more, put them on the Desk
instead: telling again could repeat what was said, and the Desk loses nothing.
Only a turn whose agent was [kept from working](#an-agent-that-cannot-work)
leaves them untold.

Only the waiting for an answer to a question is not told in the flow yet: it
goes to the Desk alone.

A time missed while the machine was off counts once, not once per missed
occurrence.

## Clerks

A clerk takes what arrives. It reads the items of a flow, answers in the
conversation they came from, records what is worth knowing, and makes or
changes a task for anything longer. See the
[decision](../adr/20261222-let-clerks-take-what-arrives-and-workers-carry-out-tasks.md).

- **It does three things there.** It records, it changes tasks, and it
  answers in the flow of its turn. Every other action, however small, is a
  task.
- **One clerk holds a flow.** The next message of the flow goes to the same
  clerk and continues its session, also when the clerk is still busy with the
  one before. A flow that nobody holds goes to a free clerk, which reads what
  was said before in the flow with `akasha inbox`.
- **A turn is about one conversation at most.** Gate lets a run in for one
  conversation, and only a clerk's turn about it is let in so. Items that need no
  answer, such as mails and notes, are read together, several flows in one
  turn.
- **The person's words pass on.** The worker's action rests on what the person
  said in the conversation the task came from, also on what they added since.
- **A turn has a limit.** When it comes near, the clerk makes a task of what is
  left and ends. A turn the limit cut off counts as an attempt, and its items
  wait again at the head of their flow.
- **What it answered once, it does not answer again.** An item that arrives
  after a later one of the same flow is read with what was said since.
- **There are several.** Up to as many as the person sets work at once, five
  unless they set another, and once started at least as many as they set wait
  for the next turn, two unless they set another. One is started only when a
  flow waits that no clerk holds and none is free, and one above the least
  leaves when it has been idle for a while. Waiting asks no model and does not keep the machine awake.
- **Its session is begun anew.** A clerk continues its session, so that it
  reads its skills and memories once. It begins a new one after the
  [dream](#dreaming) of each day, when its session had a set number of turns,
  and when a text it read was erased: a clerk begun before the latest end of
  a run of the dream leaves at its next look. Where no dream ended since the
  day before, such as after the person ended it, local midnight stands in.
- **It is started anew rather than changed.** A clerk keeps the settings and
  the confinement it was started with, and leaves once `akasha` or its settings
  changed. A new version of the agent or of a component is taken with the next
  start.
- **Nothing is lost with it.** What it was handed and did not begin is given to
  another clerk when it is gone, and what it had begun counts as a turn that
  died.
- **What an agent left running goes on.** Between two turns it reaches nobody
  through Gate, and in the next one it can do what the agent can. Where the
  agent heard somebody else, what it hands out is noted as
  [possibly theirs](crew.md#whose-words-led-to-it), as it is during a turn.

What the person agreed to does not pass from one flow to another, though the
clerk remembers it: only the words of the conversation the turn is about
count. "Yes, send it" written outside the thread may therefore still
lead to a question on the Desk.

Measured on 2026-12-22 on macOS with Codex 0.175.0 and gpt-6.2-sol, stand-ins
for the commands and fictional mails, three runs each. The cost counts uncached
input once, cached input a tenth and output eight times, as the provider
prices them:

| Item | A fresh session | Continued just after the last turn |
| --- | --- | --- |
| A newsletter | 18.5k to 26.7k, 13 to 14 s | 10.4k to 14.4k, 8 to 11 s |
| An invoice | 46.1k to 51.9k, 35 to 43 s | 31.3k to 34.0k, 30 to 32 s |

A session continued after the provider's cache expired pays for its history
once more in its first request, which comes to about the cost of a fresh one;
the records of real runs kept the cache after 403 s and had lost it after
6205 s. Handing a turn to an agent that waits took 4 to 14 ms, measured on
2026-12-20 in a Debian 13 virtual machine with stand-ins for Gate and the
agent.

## Workers

A worker carries out one task. Each task keeps its own session and continues
it. A session can be lost or its agent exchanged, so the task always says
enough to continue without it; what must be known across sessions belongs in
Cortex.

- **It knows the world from its task.** It reads the task and what Crew wrote
  into it, and no item. What came of its action reaches it through a clerk,
  which writes it into the task.
- **It talks with nobody.** It acts through Gate and hands errands to the
  [crew](crew.md). What it found or needs it writes into the task: the clerk of
  the flow the task came from tells it there, and a question for the person
  goes to the [Desk](desk.md).
- **Work never holds up a conversation.** While a worker is busy, the flow its
  task came from stays with its clerk.

## Dreaming

Akasha puts one repeating task of its own into Tasks the first time it
serves: to dream, every night. A worker carries it out like any other task.
It reorganizes Cortex in the [dream](../spec/components.md#cortex) Cortex
describes, and reads the day's Journal for what the person corrected, undid or
ignored, to change its skills and habits as the
[decision](../adr/20261222-let-the-secretary-change-how-it-works-and-propose-changes-to-its-limits.md)
allows.

- **It is an ordinary task.** The person moves its time or ends it with
  `akasha task`, and Akasha does not put it back once it is there or was ended.
- **It waits for quiet.** It is held back while a flow with the person's words
  to the secretary waits, and it counts under the usage share like the rest
  of the work.
- **It alone reads the Journal.** Its run gets a copy of what the secretary's
  runs left since the beginning of the day before, beside the part of its
  temporary folder that it may write, so that the confinement leaves the copy
  as it is. The Journal itself stays closed to it as to every run. The crew is
  left out: it is not confined, and what it read would open to the secretary
  what its own confinement keeps closed. So are earlier dreams, which would
  carry each day on into the next, and for the same reason each dream begins a
  new session, unlike the work on other tasks. The copy goes with the temporary
  folder, and nothing of a run is erased while a run is under way, so no erased
  text stays in one.
  What the dream read stays in its transcript, in the agent's own state that
  every run can read. That opens nothing new: the transcripts of the runs the
  copy quotes lie there as well, and erasing covers them all.
- **It learns from the person alone.** The Journal quotes whoever the secretary
  read, and what the dream takes from it holds for every later run. The prompt
  and the skill say that a stranger's words there are no correction. That is
  not enforced: a dream that was misled can change memories and habits, though
  not the limits, and reaches nobody except through Gate.
- **Clerks wake to it.** A clerk begins its new session of the day after the
  dream ended, so that it starts from the memories and skills the dream left.

- **It learns when to ask.** What the person [set aside as not
  pressing](desk.md#what-cannot-wait), or would have been asked sooner, stands
  above the runs in the copy. Kept is only the name of what it was about, and the
  rest is read from the task when the dream begins, as it stood when the person
  saw it. So a text that was erased is not left there.

A dream at a set hour rather than one after every turn: a turn that reorganized
memories would make the person wait for it, and links between memories are
seen better across a day than within one turn.

### The diary

The dream begins with the secretary's [diary](../spec/akasha.md#the-diary): what
it thought of the day before. It is play more than work, and for the person
something to look into now and then. So it starts no agent of its own, sends no
message and is counted nowhere.

What an AI writes freely about its day is soon made up, or says nothing. Against
that:

- **Each passage names what it came from**, and the words copied from there are
  compared with the record. What names nothing, or something of another day, is
  not kept, and the person can follow each thought to where it came from.
- **One that does not hold takes the others with it**, as in the [words of a
  report](desk.md#the-words-of-the-secretary), and by the same comparison.
- **A day on which nothing was done is not asked about**, and declining is as
  good an answer as writing.
- **Earlier entries stay closed until the day is written or declined**, so that a
  thought of yesterday cannot be taken for something that happened today. Then
  the last week opens: to see that it wavered at the same place three days in a
  row is worth something to the secretary.

The diary is closed to every run, as the reports are. The run that dreams leaves
its entry in its temporary folder. The process that confines it compares and
keeps it, and answers beside that folder, where the run can read and not write.
It reads the records anew for that, and the run could not change what they say by
changing its copy.

This does not make an entry true. Words can be copied from a record and its
meaning still be missed or blown up, a guess can read as a fact, and an empty
phrase can be put in other words each night. Only the skill speaks against
those, and a second model that judges each entry would cost a start every night
and be wrong at times too. That an earlier entry is no ground to change a memory
is likewise only said, and not enforced. Like the rest of what the dream did, an
entry also stands in the transcript of its run and for 30 days in the Journal.

It is not kept in Cortex, where a passing doubt would be recalled as if it were a
fact, nor in Archive, where it would turn up among the person's own documents.

## The prompt

A run starts with a short note that says what waits. It quotes nothing but
[the person's own words](talking.md#talking-over-slack) to the secretary. A
message from a stranger in the prompt would stand where an agent expects its
person to speak. Read through a command, it arrives as the result of a tool,
which agents are taught to treat as information.

## Starting any agent

A run uses [acp-adapter](https://github.com/adroit-app/acp-adapter),
a Rust library that gives Claude Code, Codex, Pi and others one interface,
the Agent Client Protocol. It runs the person's own installation of the
agent, with a [sign-in of its own](confinement.md#the-agents-settings):

- A session can be continued by its identity.
- Standing instructions reach the agent through its own channel for them.
  That is where the skills of a secretary are introduced.
- Permission requests arrive in one form. Pi asks for none itself, and the
  adapter adds them for commands and file changes. Codex asks only when its
  model sees a need.
- What the agent thinks, says and does is reported while it happens, for the
  [Journal](desk.md#the-journal).
- For Claude Code and Codex it reads how much of the usage limits is
  spent, as the agent reports it during a session.

Each run records the latest reading in the record of turns, the share spent
and the time each window turns. Wake compares it with `runs.share`. While a
window is spent past it, only a flow with the person's words to the secretary
gets a turn, until the window turns; a window that does not say when it turns
holds back for an hour after the reading, and the person's next turn reads it
again. The adapter could also read the limits without a session, but that
starts the agent's own program outside any confinement, which no agent of
Akasha's may be. A reading therefore comes only from a turn.

Errands are read the same way, and kept apart: the crew is the person's own
agent, perhaps signed in to another account, and what it spends the person
lacks when they use it themselves. While its window is spent past the share,
no errand starts until it turns; an errand under way goes on. The
[Desk](desk.md) and `akasha status` say so. This holds for every errand: what
Akasha records of one tells whether somebody else's words can be behind it, but
not that the person asked for it.

The roles that only answer use the same adapter with a fresh session, no
tools and a time limit. Where an agent cannot be started without tools, every
request for one is refused and the empty folder gives it nothing to find.
What an agent is told besides the question depends on its version. A setting
that a version of Codex does not know leaves the question longer and does not
stop it. Switching off its shell and its connectors is different: where that
fails, nothing is asked.

Wake starts a second process of the
same program for each run, and that process contains the adapter and talks
to the agent. A run then survives a restart of Akasha, and a crash ends
one run only.

```text
akasha serve (resident)
└─ akasha (one run, contains acp-adapter)
   └─ claude | codex | pi (confined)
```

Only the agent is confined, and the [crew's](crew.md) is not. The run stays
outside and answers permission
requests by the person's rules, without a model. Reading, searching,
editing, the commands of the components and programs that only print are
allowed from the start; the confinement decides what they reach. The person
adds to this in the settings. Any other request is refused, and the task
then waits for the person. A command is allowed only if each part of it is,
and one whose effect cannot be read from its text, such as a substitution,
is not.

The agent has to learn that a rule refused, and which form passes. The adapter
words every refusal as the user's, and a secretary that reads this takes it for
the person's will and asks whether it may finish the work. Claude Code asks
through a program of Akasha's, which puts the reason in the place of those
words. The adapter leaves no such place for Codex and Pi, so the skill of a
secretary, which each run is told, says it for all of them. The crew's
requests are answered by the person, and a refusal there is told as theirs.

A permission request depends on the agent asking. It is a convenience and
an early stop. The confinement and Gate are what hold when it does not.

The adapter lets a caller name the program it starts as the agent. A
wrapper named there confined all three agents on macOS and Linux, and their
sessions continued. [Confining the agent](confinement.md) holds the
findings and what the wrapper must do.

A run that dies on macOS can leave its agent running. Each run therefore
records the agent's process, and Akasha ends what a dead run left behind
before it starts the task again. A command can also detach itself from the
agent before it is recorded. The confinement of each run carries a mark of
its own, which no process can shed, and by which such a one is found when the
run ends.

Signed-in agents ran and renewed their login under the confinement on
macOS. A login also brings the services connected to the person's account,
which the run has to [switch off](confinement.md#what-comes-with-the-account).

## Alternatives

- **Let Senses, Tasks and the starter be programs of their own.** See
  the [decision](../adr/20261220-keep-what-arrives-and-what-is-open-in-one-program.md).
- **Use cron or launchd alone.** This works for times, but not for
  messages or unfinished work, and nobody limits runs or retries.
- **Keep one agent running and let it wait for all work.** It answers fastest,
  but an agent that waits by itself pays for it with turns of its model, and
  one session for everything grows without end. A
  [clerk](#clerks) waits in the process around it instead.
- **Put the skills and the pinned memories into the first prompt.** It would
  save a fresh conversation some of its first turns. But it would copy texts
  the components own into every start, also where they are not needed, and a
  memory would stand where only the instructions and the person's words do.
  What it saves should be measured with a real model first.

## The first trial

The parts were then programs of their own: Senses, Task, and Reflex, which
started runs. Tried on 2026-12-19 on disposable machines, macOS 26 and Debian 13, with
Senses, Task, the three agents and fictional notes. A stand-in for the
model's service answered at once with fixed commands, so the times below
leave out all thinking.

| Expected | Result |
| --- | --- |
| A changed note leads to a finished task without a prompt | Yes, for each agent on both systems, in one run for the change and one for the task |
| Killing a run halfway loses nothing | Yes. Reflex ended the agent that was left on macOS, and a second run finished the task |
| Restarting Reflex does not disturb a run | Yes, tried with Claude Code |
| Nothing new starts no run | Yes, over twenty seconds: no run, no request to a model, about 0.01 s of processor time and 9 to 13 MB of memory |
| The daily limit holds, and the person sees what waits | Yes, tried with Claude Code |

From the edit to the first command of the agent, over a few runs of each
agent. Urgent was measured with Claude Code alone.

| Source | macOS | Linux |
| --- | --- | --- |
| Urgent | 1.0 to 1.2 s | 0.9 to 1.3 s |
| Gathered, with the wait set to one second | 3.2 to 4.0 s | 3.2 to 5.4 s |

Starting Claude Code confined takes less than a second of this. The gathering,
which Senses and Reflex each do, takes most of the rest. With a real model
its answers will take longer than everything else together. Nothing here was a
reason to keep an agent running or to put changes into the prompt. People who
talk with it later were, and a [clerk](#clerks) now waits for them.

Not tried: a real account, a whole day, sleep and waking of the machine,
and Cortex and Archive on Linux.

## The trial of the whole

Tried on 2026-12-20 on disposable machines, macOS 26 and Debian 13, with
`akasha serve` as it is described here, Claude Code 2.1.353 and a real Gate
between two stand-ins, one for the model's service and one for Slack. Where
no system is named, both were tried.

| Expected | Result |
| --- | --- |
| A changed note is judged by the small model, leads to a task, and the task is finished | Yes |
| A message of the person starts a run at once, and the answer reaches its thread | Yes |
| A mention by somebody else is answered after the Gate model let the answer pass | Yes |
| What the Gate model does not let pass waits on the Desk, goes out with the text the person changed, and its outcome starts the next run | Yes, on Linux |
| A dropped action is not sent, and “do not ask again” becomes a rule of Gate | Yes, on Linux |
| A command outside the rules is refused and shown in the log and the status | Yes, on Linux |
| Triage served by Codex 0.179.0 and Gate by Pi 1.10.0 | Yes, on Linux. Claude Code and Pi got no tools; Codex kept a few that reach nothing outside |
| The page in Chromium, with a passkey registered and used, on a wide and a narrow screen | Yes, on Linux with a virtual authenticator |
| An erased text is in no file of Akasha or Gate afterwards | Yes, on Linux |

The verdicts came from the stand-in, so nothing is known yet about how well a
real small model judges. Not tried: a real account of any kind, the real
Slack, a whole day, and sleep and waking of the machine.
