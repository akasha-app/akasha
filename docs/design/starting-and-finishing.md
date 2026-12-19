# Starting and finishing

How the secretary starts by itself and stays with its work until it is
done, and why it is built this way. The `akasha` command follows this page,
except where it says that something is not built yet.

## Who does what

| Part | Holds or does | Never does |
| --- | --- | --- |
| Senses | Notices everything that happens outside the secretary, the passing of time included | Judge it, start anything |
| Task | Open work: what, why, the next step, what it waits for, when to look again and whether it repeats | Watch the clock, start anything |
| Reflex | Starts the agent when Senses signals, and limits how often | Read the material, judge it, use a model |
| The secretary | Decides what the work means, does it and updates the task | Keep open work only in its session |

Task is a local command like Cortex and Archive. Reflex stays running and
keeps Senses watching beside it. Without Reflex, the person can still
start an agent and every command works as before.

## Time is something to sense

A time that arrives is a change in the world, like a message that arrives.
It should reach the secretary the same way. Senses therefore reads Task as
one of its sources and reports what became due.

Apart from the person [speaking to the secretary](talking.md),
everything that can start it is then a change from Senses:

- **Something happened elsewhere.** A message came in or a note changed.
- **A time arrived.** A task said when to look again. Reminders and
  repeating work are tasks with a time.
- **Work was left open.** A run marks its task as held until a certain
  time. If the run dies, that time passes and the task becomes due.
- **The person answered.** A task that waited for a decision has it.

The benefits come from what Senses promises for every change. A due task
is reported again until it is acknowledged, so a crash loses no reminder.
For all of these there is one way in, one list of what waits and one place to look when the
secretary did not react.

Some care is needed:

- Senses asks Task through its command and never reads its files.
- It reports due times and answers, not every edit. Otherwise the
  secretary's own updates would wake it again.
- A due report starts no run for changes. Reflex asks Task what is due and
  gives the task a run of its own. The report stays unread in Senses until
  the next run for changes, unless Senses lets Reflex
  [acknowledge one source](questions.md#should-a-source-be-acknowledged-alone).
- A due report can be old when it is read. The secretary checks the task
  before acting, as it does with any live source.
- A task stays due in Task until someone handles it, even if the report
  expired in Senses or was acknowledged by a run that then did nothing.
  Reflex therefore also asks Task what is due, when it starts and at a long
  interval. This is a safety net and not a second way in: the signal from
  Senses remains the fast one.
- A time missed while the machine was off is reported once, not once per
  missed occurrence.

## Where schedules live

A schedule is information: what should happen and when. It needs a home
that the person and the secretary can read and change, and no program of
its own that runs.

Keep it in Task. “Every Monday, check the paper stock” is
work with a time, and it has the same questions as other work: is it done,
who does it, what came of it. A separate Schedules component would hold
the times while Task held the work, and the two would have to agree after
every change.

Appointments are different. They belong to the person's calendar, which
Senses reads like any other source.

Reconsider a separate component if times appear that belong neither to
work nor to a calendar.

## Reacting at once

A program that only looks at intervals cannot answer a chat message when
it is posted. Something has to hold a connection on which the source can
speak first.

Senses does this in a second way of running, a command that
stays up and watches. It already owns the sources and the exclusions. Chat
arrives through [Gate](gate.md#what-arrives), which holds the open
connection and the credentials, local files through notices from the file
system, and due tasks by waiting for the next time.
A source that can only be asked is asked at an interval suited to it, so
its changes arrive later.

Each change is stored before it is signalled. An open connection misses
what happens while it is down, so Senses compares the source with its last
state whenever Gate reports such a gap. The signal only makes the secretary
faster. What was stored decides what it sees.

Not every message deserves a run. The person marks what is urgent by plain
rules, such as a direct message or a mention. The rest is gathered.

## Reflex

What remains is a small program that turns a signal into a run. It learns
only that something waits, from which source and whether it is urgent. It
starts the agent with a short note that says which changes wait, and the
secretary reads them from Senses itself. Its rules need no judgment:

- Nothing waits, nothing starts. An idle Akasha uses no model.
- An urgent change starts a run at once. Others are gathered for a while
  and handled together.
- Changes are read in runs of their own, one at a time, so a long task does
  not delay an answer. Long work found there becomes a task instead of
  holding up the next message. One run takes the changes of every source,
  because Senses counts what was handled in one sequence.
- Reflex holds a task itself before it starts a run for it, and tells the
  run the hold. A run that dies before its first command then counts as an
  attempt, and cannot be started again without end.
- A held task is not taken by a second run.
- The same task is tried a limited number of times, with a growing pause in
  between. If nothing moved, Reflex stops and asks the person in the task.
  It asks at once when the run was refused something that no rule allows,
  since trying again would end the same way.
- After each run Reflex looks whether changes still wait, and starts
  another run if they do. Senses signals a waiting change once, so after a
  run that died no new signal comes by itself. These attempts are limited in
  the same way. What is given up stays in Senses, and the next new change
  starts a run again. So does a restart of Reflex, once, since the person may
  have mended the cause.
- Runs have a daily limit set by the person. When it is reached, work
  waits and the person can see that it does.
- Finding nothing to do is a normal end and produces no message.

Reflex could put the changes into the note and save the secretary one step.
But the note is the prompt, the place where an agent expects its person to
speak. A message from a stranger would arrive there as if the person had
written it. Read through a command, it arrives as the result of a tool,
which agents are taught to treat as information. Either way the secretary
needs Senses to acknowledge what it handled, and an agent started by hand
reads changes in the same way. If the extra step proves too slow for
urgent chat, reconsider it with measurements.

Senses could start the agent itself and save this program. It would then
also have to know the agents, count runs and limit them, and a person who
only wants to know what changed would get all of that.

## One session per piece of work

Each task keeps its own agent session and continues it, and so does each
conversation with the person. Changes are read
in a fresh session. A single endless session would make every small event
pay for rereading everything before it, and would tie the secretary to one
agent. What must be known across sessions belongs in Cortex.

A session can be lost or its agent exchanged. The task therefore always
says enough to continue without it.

## Starting any agent

A run uses [acp-adapter](https://github.com/adroit-app/acp-adapter),
a Rust library that gives Claude Code, Codex, Pi and others one interface,
the Agent Client Protocol. It runs the person's own installation of the
agent, with a [sign-in of its own](confinement.md#the-agents-settings). It
promises what Reflex needs, and most of it was
[tried on 2026-12-19](confinement.md#what-acp-adapter-delivers):

- A session can be continued by its identity, for each of the three.
- Standing instructions reach the agent through its own channel for them.
  That is where the skills of a secretary are introduced.
- Permission requests arrive in one form. Pi asks for none itself, and the
  adapter adds them for commands and file changes. Codex asks only when its
  model sees a need.
- For Claude Code and Codex it reads how much of the usage limits is
  spent, so Reflex can hold back before the person runs out. This is not
  built yet.

Everything is one `akasha` program. Reflex starts a second process of the
same program for each run, and that process contains the adapter and talks
to the agent. A run then survives a restart of Reflex, and a crash ends
one run only.

```text
akasha (Reflex, resident)
└─ akasha (one run, contains acp-adapter)
   └─ claude | codex | pi (confined)
```

Only the agent is confined. The run stays outside and answers permission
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
records the agent's process, and Reflex ends what a dead run left behind
before it starts the task again. A command can also detach itself from the
agent before it is recorded. Every process of a run carries a mark in its
environment, by which such a one is found when the run ends.

Signed-in agents ran and renewed their login under the confinement on
macOS. A login also brings the services connected to the person's account,
which the run has to [switch off](confinement.md#what-comes-with-the-account).

## What this does not solve

- **Limits.** Permission requests do not replace them. See [how far the secretary may act alone](questions.md#how-far-may-the-secretary-act-alone).
  Until that is settled, keep unattended runs away from anything that
  reaches other people.
- **Growth.** A regular review is a repeating task with a skill of its
  own. It seems to need no component.

## Alternatives

- **Use cron or launchd alone.** This works for times, but not for
  messages or unfinished work, and nobody limits runs or retries.
- **Give one program both the times and the starting.** Times would then
  need their own way to be repeated after a crash and their own record of
  what was missed, which Senses already has for everything else.
- **Keep the agent running and let it wait.** It answers fastest, but pays
  for waiting and loses its place when it stops. It may return for urgent
  chat if starting an agent proves too slow.

## The first trial

Tried on 2026-12-19 on disposable machines, macOS 26 and Debian 13, with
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
