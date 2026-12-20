# Starting and finishing

Discussion draft. How the secretary starts by itself and stays with its work
until it is done. What of it exists is listed in the
[overview](overview.md#what-is-built).

## From a change to a run

1. **Senses** notices that something differs and puts it into the Inbox.
2. **Triage** decides what the item is worth.
3. **Wake** starts a run when nothing speaks against it.
4. The **secretary** reads the items, acts, and leaves what is not finished
   in the Tasks.
5. When the run ended well, its items are done. Otherwise they wait again.

An open piece of work needs neither Senses nor Triage. When its time comes,
the person answered it or the run that had it died, Wake starts the next run
for it.

## Senses

| Source | How a change is noticed |
| --- | --- |
| Files and session logs on this computer | A notice from the file system, then a comparison with the state kept from last time |
| Services outside | Gate reports what arrived. Senses stores it in the Inbox and then confirms it to Gate |

Senses knows the person's sources and exclusions, which apply before
anything is stored, and the state of each source. It does not judge, and it
keeps no change itself: what it noticed is in the Inbox. It gives every item
an identity that names the thing and not the delivery, so that the same one
stored twice is one item.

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

## Inbox

Each item has its source, its content, when it arrived, and one state:

| State | Meaning |
| --- | --- |
| unread | Triage has not seen it |
| now, later | It waits for a run, with the reason Triage gave |
| running | A run has it |
| skipped | Not worth a run, with the reason |
| done | The run that had it ended well |
| given up | It was tried several times, and the person was asked |

The secretary cannot write here. It reads the items its run was started for
with `akasha inbox`, from a copy that Akasha puts into the folder of the run.
Nor does it say which items are done: that follows from how the run ended.
A run that deals with a part only and then fails gets the items again, so
the identity of an item is the key of every task and memory made from it.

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

Rules come first, and what they decide costs nothing:

| Item | Verdict |
| --- | --- |
| The person's own words to the secretary | now |
| A mention of the secretary where it takes part | now |
| A source the person marked as urgent | now |

Everything else goes to the [Triage model](overview.md#models), gathered for
a short while and read together. The question carries the items, what Cortex
recalls for them, the titles of open Tasks, what the person said about
earlier verdicts, and the time now and of the next reading. Without the two
times the model cannot tell what may wait. All times are the person's own.
The answer gives each item a verdict and one sentence of why. The items stand
in the question as quoted data.

- **It only answers.** It starts nothing, writes no memory and no task. An
  item that concerns an open task wakes the secretary for that task.
- **In doubt, later.** So does an answer that cannot be read, and an item
  the answer left out.
- **Without a model nothing is lost.** When it cannot be reached or its
  number of calls for the day is used up, items become “later”.
- **Later** means that the items are read by one run at a time that the
  person sets, or with the next run for items, whichever comes first.

Skipping is the only verdict that can do harm, because the secretary never
learns of the item. The person sees it on the [Web page](desk.md#looking-into-a-run)
with the reason.

## Wake

A function that is called when an item got its verdict, a task became due, a
run ended, or the time came that it named itself. It looks at the Inbox, the
Tasks and the record of runs, and answers what to start and when to be called
again. It reads no content and uses no model:

- Nothing waits, nothing starts. An idle Akasha uses no model.
- Items are read by one run at a time, except that each conversation has its
  own. Tasks run beside them, up to a number the person sets.
- Wake holds a task before it starts a run for it, and tells the run the
  hold. A run that dies before its first command then counts as an attempt.
- The same work is tried a limited number of times, with a growing pause.
  Then the person is asked. They are asked at once when the run was refused
  something that no rule allows, since trying again would end the same way.
- Runs have a number per day. The person's own words are exempt, and the
  person sees on the page when the number is reached.
- [Errands](crew.md) have a number per day and at a time of their own, so
  that long work leaves the secretary free.

## Tasks

Open work: what it is and why, the next step, what it waits for, when to look
again and whether it repeats. A schedule is a task with a time. Appointments
belong to the person's calendar.

`akasha task` works on the list directly, also when Akasha is not running.
An edit names the version it read, so two runs cannot overwrite each other.
The resident program notices the edit and looks at the list again. Wake
asks the same list for the next due time and needs nobody to report it.

A time missed while the machine was off counts once, not once per missed
occurrence.

## One session per piece of work

Each task and each conversation keeps its own agent session and continues
it. Items are read in a fresh session. A single endless session would make every small event
pay for rereading everything before it, and would tie the secretary to one
agent. What must be known across sessions belongs in Cortex.

A session can be lost or its agent exchanged. The task therefore always
says enough to continue without it.

## The prompt

A run starts with a short note that says what waits. It quotes nothing but
[the person's own words](talking.md#talking-over-slack). A message from a
stranger in the prompt would stand where an agent expects its person to
speak. Read through a command, it arrives as the result of a tool, which
agents are taught to treat as information.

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
  spent. Holding back by it is not designed yet.

The roles that only answer use the same adapter with a fresh session, no
tools and a time limit. Where an agent cannot be started without tools, every
request for one is refused and the empty folder gives it nothing to find.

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
- **Keep the agent running and let it wait.** It answers fastest, but pays
  for waiting and loses its place when it stops. It may return for
  conversations if starting an agent proves too slow.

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
its answers will take longer than everything else together. There is no
reason yet to keep an agent running or to put changes into the prompt.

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
