# The crew

Discussion draft. How the secretary hands work to the person's own agents.
What an errand holds is in the [specification](../spec/akasha.md#errands), and
why the crew is not confined in the
[decision](../adr/20261220-let-the-crew-act-as-the-persons-own-agent.md).

```mermaid
sequenceDiagram
  participant S as Secretary
  participant A as Akasha
  participant C as Crew
  participant P as Person
  S->>A: an errand for a task, then its run ends
  A->>C: starts the person's own agent with the errand
  opt it has to know something
    C->>P: a question, through the Desk
    P->>C: the answer
  end
  C->>A: its last words, kept in the Journal
  A->>S: the task is due
  S->>S: checks the result, and hands out more or finishes
```

“Check my repositories for vulnerabilities and open pull requests with the
fixes” becomes one errand that finds the repositories, then one for each
repository, then one report of the secretary.

## How the crew runs

A run carries out an errand with the same process around the agent as a run of
the secretary, so it has a Journal, survives a restart of `akasha serve` and
can be stopped. What differs is the agent:

- It is started with the whole environment of `akasha serve` and in the
  person's own home, so it finds their settings, skills, sandbox and logins.
  Akasha adds no confinement, and no login or state of its own.
- Whether it may do something without asking is what the person set for their
  agent. What it asks appears on the Desk, word for word, and the run waits for
  the answer. The person can only choose among the answers the agent offers.
  When it needs more, it ends with its question, and the secretary asks and
  has it go on.
- It is told that its last message is all the secretary reads, to change a
  repository only in a workspace or worktree of its own, to merge and release
  only when the errand says so, and to ask before it publishes anything that
  tells of a vulnerability in a public repository. These are instructions, and
  nothing enforces them.

The person sets how many errands may run on one day and at one time. Both are
apart from the limits of the secretary.

## An errand is not a task

Errands lie in a file of their own that the secretary cannot open. The Tasks
are open to it, and an errand there could be changed after the person agreed
to it. The secretary reads a copy and leaves what it wants in the folder of
its run. Akasha takes that over when the run ended, so a run that was cut off
loses nothing it handed out.

An errand that is over only makes its task due. All the secretary needs to go
on is in the task and in the report.

## Whose words led to it

The secretary decides whether to do what somebody else asked, as the person
would want: it does what fits the person's work, declines what is meant to
harm, such as destroying a machine or data, and asks the person through the
question of a task when it is not sure. What it hands out is carried out as it
wrote it; Akasha does not hold an errand back for whose words were behind it.
See the
[decision](../adr/20261223-let-the-secretary-decide-whether-to-do-what-others-ask.md).

Akasha still notes whether somebody else's words can be behind an errand, from
what it recorded itself and not from what the secretary says, and shows it with
the errand. That is so when

- an item that somebody else caused was among those its run was started for,
- its run continued a conversation, or the work on a task, in which such an item
  came up before, or
- a run with such an item can have written in the errand's task before, or a
  program it left running while its agent
  [waited](starting-and-finishing.md#clerks). An entry
  that names the hold of the task is that of the task's own run.

Words meant to mislead the secretary are to be caught before they reach it. A
secretary that was misled can have the crew do harm, and what is left then are
the limits the person gave their own agent.

## What stays with the person's agent

Its sessions lie where those of the person's other work lie. Akasha does not
report them as news, and does not erase them. What the agent leaves running in
the background, such as a server, is ended with the errand where Akasha saw it
start. A process that detached itself at once goes on, as it would after the
person's own work.

## Alternatives

- **Let the errand wait inside the run of the secretary.** The run would hold
  its session open for hours, and a restart would lose the work.
- **Have the secretary call `claude` or `codex`.** Started by it, they would be
  confined with it.
- **Carry errands out in [Adroit](https://github.com/adroit-app/Adroit)**, whose
  sessions the person can watch and join. It may become a second place for
  errands. Nothing may depend on it.
