# Overview

Discussion draft. Every part of Akasha on one page. What is already built is
listed [below](#what-is-built).

```mermaid
flowchart LR
  out["Outside services"] <--> gate["Gate"]
  crew(["Crew"]) -->|works as the person's own agent| out
  local["This computer"] --> senses
  gate -->|what arrived| senses
  subgraph akasha["Akasha"]
    senses["Senses"] --> inbox[("Inbox")] --> triage["Triage"] --> wake["Wake"]
    tasks[("Tasks")] -->|due| wake
    errands[("Errands")] --> wake
    journal[("Journal")]
    desk["Desk"]
  end
  triage <-.->|worth waking for?| small(["Triage model"])
  wake -->|starts a run| secretary(["Secretary"])
  wake -->|starts an errand| crew
  secretary -->|hands work out| errands
  secretary <--> tasks
  secretary <--> memory[("Cortex, Archive")]
  other[("Another record of<br>Cortex, Archive")] -->|read only| secretary
  secretary -.->|what it thought and did| journal
  crew -.->|the same, and its result| journal
  secretary -->|acts outside| gate
  gate <-.->|may this go out?| judge(["Gate model"])
  gate <-->|requests, answers| desk
  tasks <-->|questions, reports, answers| desk
  errands <-->|what the crew asks, answers| desk
  desk <--> person["Person"]
  journal --> person
```

## Parts

| Part | Job |
| --- | --- |
| Senses | Notices what changed on this computer and takes what Gate received. The only part that writes to the Inbox |
| Inbox | Holds what arrived, and what became of each item |
| Triage | Decides whether an item is worth waking the secretary, now or later |
| Wake | Decides whether a run may start now: what is running already, how often, how long after a failure |
| Tasks | Holds open work, and when to look at it again |
| Secretary | Thinks, acts and asks. An existing agent with its model, confined, started for one run |
| Errands | Holds the work the secretary hands out, each piece for a task, and what the crew asks about it |
| [Crew](crew.md) | Carries out one errand each. The person's own agent as they would start it, not confined by Akasha |
| Journal | Holds what each run thought, did and was refused |
| Desk | Shows what waits for the person, and takes their answers |
| Cortex | Keeps and recalls memories |
| Archive | Keeps finished writing |
| Gate | The secretary's only way to services outside: holds the keys, receives, confirms what goes out, sends it once, records it |

## What runs

| Program | Runs | Contains |
| --- | --- | --- |
| `akasha serve` | All the time | Senses, Triage, Wake, the Web page with the Desk |
| `akasha-gate serve` | All the time, once an outside service is connected | Gate |
| A run | For one piece of work | A process of `akasha` that starts the secretary confined, or the crew as it is, and writes the Journal |
| `akasha task`, `akasha errand`, `akasha-cortex`, `akasha-archive` | When called | One answer each |

Inside Akasha the parts are modules of one program, not processes. Triage
and Wake are functions that are called when something happened and keep
nothing in between: what they decide from lies in the Inbox, the Tasks and
the record of runs. A restart therefore loses nothing.

Gate is a process of its own because a part of Akasha could read the keys.
Cortex and Archive stay commands of their own because the person also uses
them from agents they start themselves, and because each brings a search
model that Akasha does not need.

## One secretary, one Akasha

Work and private life can have a secretary each, on computers of their own.
Each then has a whole Akasha and a Gate of its own, and the two share nothing
but a view of memories and documents, in one direction. See
[several secretaries](several-secretaries.md).

## Models

The person chooses for each role which agent and which model serve it. All go through acp-adapter, so Claude Code, Codex and
Pi serve every role.

| Role | Sees | Can do |
| --- | --- | --- |
| `secretary` | What its work needs | Use tools, confined |
| `crew` | The errand, and what the person's own agent sees | What the person's own agent can |
| `triage` | Items, and what memory and Tasks hold about them | Answer |
| `gate` | One outgoing action, the person's words and policy, what memory holds about it | Answer |

Besides them, a small decision model on this computer can
[prefilter what is said in channels](starting-and-finishing.md#prefiltering-on-this-computer-first)
before the Triage model. It only skips, and is not an agent.

They never share a session. A role that only answers is started without tools,
in an empty folder, under the same [confinement](confinement.md) as a
run, with nothing opened but its own login. It is also started without what
an agent is usually told and no answer needs, such as how to program and
which skills there are. That was most of what a short question cost. Pi is
still started with its own instructions.

## Where to read on

- [Starting and finishing](starting-and-finishing.md): from a change to a
  finished piece of work.
- [Talking with the person](talking.md): conversations, with others in them
  too.
- [The crew](crew.md): handing work to the person's own agents.
- [Desk and Web](desk.md): questions, consent and looking into a run.
- [Gate](gate.md), [several secretaries](several-secretaries.md) and
  [confinement](confinement.md).

## What is built

| Part | State |
| --- | --- |
| Senses, Inbox, Triage, Wake, Tasks, Journal, the Gate model, Desk and Web, erasing | Built as `akasha serve`; tried with stand-ins for the models and for Slack, never with a real account |
| The crew | Built; tried with a stand-in for the agent, never with a real one |
| Confined runs of Claude Code, Codex and Pi | Built. Claude Code and Codex ran signed in |
| Gate with Slack | Built for this Akasha; tried against a stand-in for Slack |
| Cortex, Archive | Released as previews that can read [another record](several-secretaries.md) |
| Changing settings on the Web page | Not built |
| Installing the components together, starting at login | Not built |
| Keeping a writable folder in jj or Git and recording it before and after each run | Not built |
| `akasha erase` asking Cortex, Archive and Gate | Not built: each erases what it holds itself |
| Reading the archive through Archive's refresh | Not built |
| Holding runs back at a share of the subscription | Not built |
| Gate keeping the person's unnamed words, telling by level, a colleague's work of a consented kind | Not built in Gate |

## Repositories

`akasha` holds the program, the skill of a secretary and these documents.
`akasha-cortex`, `akasha-archive` and `akasha-gate` hold one component each.
What was `akasha-senses` and `akasha-task` is part of `akasha` now.

The name `akasha` is taken on crates.io by an unrelated recording tool, so
the command is installed from this repository and not from there.
