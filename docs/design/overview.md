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
    senses["Senses"] -->|items, by flow| inbox[("Inbox")]
    inbox --> triage["Triage"]
    triage -->|now or at a time| alarm["Alarm"]
    tasks[("Tasks")] -->|due| alarm
    alarm --> wake["Wake"]
    journal[("Journal")]
    desk["Desk"]
  end
  triage <-.->|worth a turn?| small(["Triage model"])
  wake -->|a turn of a flow| clerks(["Clerks"])
  wake -->|a turn of a task| workers(["Workers"])
  inbox --> clerks
  clerks <--> tasks
  workers <--> tasks
  workers -->|hands out errands| crew
  crew -->|its result| tasks
  clerks <--> memory[("Cortex, Archive")]
  workers <--> memory
  other[("Another record of<br>Cortex, Archive")] -->|read only| clerks
  clerks -.->|what it thought and did| journal
  workers -.-> journal
  crew -.->|the same, and its result| journal
  clerks -->|answers in its flow| gate
  workers -->|acts outside| gate
  gate <-.->|may this go out?| judge(["Gate model"])
  gate <-->|requests, answers| desk
  tasks <-->|questions, reports, answers| desk
  desk <--> person["Person"]
  journal --> person
```

## Parts

| Part | Job |
| --- | --- |
| Senses | Notices what changed on this computer and takes what Gate received, and tells which flow each item belongs to: a thread, a mail exchange, a note. The only part that puts items into the Inbox |
| Inbox | Holds what arrived, and what became of each item. Senses puts items here and Wake writes what became of them; no agent writes here |
| Triage | Decides whether an item is worth a turn, now, at a time, or with the next turn of its flow |
| Alarm | Knows when the next turn is due, from the Inbox and the Tasks, and calls Wake then |
| Wake | Decides whether a turn may start now, and hands it to the clerk that holds its flow or to the worker of its task |
| Tasks | Holds open work, and when to look at it again |
| [Clerks](starting-and-finishing.md#clerks) | Take what arrives: answer in its conversation, record, and make or change tasks. An existing agent, confined, that stays for the next turn |
| [Workers](starting-and-finishing.md#workers) | Carry out one task each, and the only ones that act beyond answering. The same agent, confined |
| Errands | Holds the work a worker hands out, each piece for a task, and what the crew asks about it |
| [Crew](crew.md) | Carries out one errand each. The person's own agent as they would start it, not confined by Akasha |
| Journal | Holds what each run thought, did and was refused |
| Desk | Shows what waits for the person, and takes their answers |
| Cortex | Keeps and recalls memories |
| Archive | Keeps finished writing |
| Gate | The secretary's only way to services outside: holds the keys, receives, confirms what goes out, sends it once, records it |

## What runs

| Program | Runs | Contains |
| --- | --- | --- |
| `akasha serve` | All the time | Senses, Triage, Wake, the Web page with the Desk, and Gate once the person set it up |
| A run | For one piece of work | A process of `akasha` that starts the secretary confined, or the crew as it is, and writes the Journal |
| `akasha task`, `akasha errand`, `akasha-cortex`, `akasha-archive` | When called | One answer each |

The system can [start `akasha serve` at login](../spec/akasha.md#starting-at-login).
That is a command of its own and not a service of the Homebrew formula, because
`brew services` knows neither the person's `PATH`, in which the agents lie, nor
an `AKASHA_DIR`, and a program installed another way needs it too. systemd is
told to end the program alone: a run is a process of its own and goes on while
`akasha serve` starts anew.

Inside Akasha the parts are modules of one program, not processes. Triage
and Wake are functions that are called when something happened and keep
nothing in between: what they decide from lies in the Inbox, the Tasks and
the record of runs. A restart therefore loses nothing.

Gate is a [library of its own](gate.md#who-does-what) that `akasha serve` runs.
Cortex and Archive stay commands of their own because the person also uses
them from agents they start themselves, and because each brings a search
model that Akasha does not need.

## One secretary, one Akasha

Work and private life can have a secretary each, on computers of their own.
Each then has a whole Akasha and a Gate of its own, and the two share nothing
but a view of memories and documents, in one direction. See
[several secretaries](several-secretaries.md).

## Models

The person chooses for each role which agent and which model serve it, and for
Triage [several](#several-models-for-a-role) if they like. All go through acp-adapter, so Claude Code, Codex and
Pi serve every role.

| Role | Sees | Can do |
| --- | --- | --- |
| `secretary` | What its work needs | Use tools, confined |
| `secretary`, for the words of a [report](desk.md#the-words-of-the-secretary) | The tasks the report tells of | Answer |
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

### Several models for a role

A model on a computer at home is asleep at times, and a plan can be spent. So
the person can name several models for Triage, in the order they prefer. Each
other role has one. Nothing but this list says what is asked: no kind of agent
is preferred, and none is added that the person did not name.

- **An answer settles the question, whatever it says.** That holds for one that
  cannot be read as well. Otherwise whoever writes what arrives could write it
  so that a careful model stumbles and a careless one judges.
- **The next one is asked only when this one cannot answer at all.** A missing
  login, an ended plan, a spent usage limit, a missing program and a used up
  number of calls say so themselves. Every other failure, such as no answer in
  time, can come of the question. So the model is then asked something short and
  fixed. When it answers that, the question counts as one nobody judged and is
  asked again [a little later](starting-and-finishing.md#triage). When it says
  nothing within half a minute, the next one gets the question.
- **One that cannot answer is passed over for a while**, so that not every
  question waits for it: for five minutes, then ten, twenty and thirty, and for
  an hour where its login, its plan or its usage limit is the reason. Where it
  is the login or the plan, those that certainly use the same login are passed
  over with it. A usage limit can be that of one model alone. A new login ends
  that sooner, and other settings begin anew.
- **No question tries out whether it is back.** The first one after that time
  goes to the model that works, and the short one goes to the other beside it.
  Once that is answered, the next question goes there again. While nothing
  arrives, nothing is asked.
- **Each gets two minutes, and all of them five.**
- **What is counted is counted for each model**, wherever it stands in the
  list, the short question too.

Words that keep a model busy for long could still make it miss the short
question as well. That is why each model in the list has to be one the person
would let judge alone. Each item tells [which model](../spec/akasha.md#items)
judged it.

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
| Senses, Inbox, Triage, Alarm, Wake, Tasks, Journal, the Gate model, Desk and Web, erasing | Built as `akasha serve`; tried with stand-ins for the models and for Slack, and with a real Slack only briefly in an earlier version |
| Tasks whose items live on a board of GitHub Projects | Built; reading was tried briefly with a real board on 2026-12-31, writing with a stand-in for GitHub only |
| Tasks whose items are issues of a team in Linear | Built; tried with a stand-in that takes what the schemas of Linear's own server take. It answers in the form that was seen of a real one on 2027-01-02, but for a project that is there and a reply to a comment, which were not seen yet |
| Clerks holding flows, workers, reports told in the flow a task came from, the nightly dream | Built; tried with stand-ins for the agent only |
| Holding runs back at a share of the usage limits | Built for what Claude Code and Codex report during a turn; never tried against a real window |
| Keeping a writable folder in jj or Git and recording it before and after each run | Built; tried with temporary repositories |
| Reading the archive through Archive's refresh | Built; tried with a stand-in for Archive |
| The crew | Built; tried with a stand-in for the agent, never with a real one |
| Confined runs of Claude Code, Codex and Pi | Built. Claude Code and Codex ran signed in |
| Gate with Slack and GitHub | Built in Gate, and tried there against stand-ins for both. For GitHub it hands on the tools of GitHub's own MCP server, which was tried with a real account by hand, through Gate alone. A real Slack was tried briefly with an earlier version |
| Gmail, Google Calendar, Linear, ClickUp, Slite, and any service with an MCP server, as accounts | Built in Gate and connected on the Accounts page; tried with stand-ins only, and what arrives with those for Gmail and Linear. What the inbox of Linear answers to what Gate asks for was not seen yet |
| Cortex, Archive | Released as previews that can read [another record](several-secretaries.md) |
| Changing settings on the Web page | Only the times of the reports, which the server takes and the page has no form for yet |
| Installing the components together | Built as the [Homebrew formula](releasing.md#homebrew) |
| Starting at login | [Built](../spec/akasha.md#starting-at-login); tried on disposable machines with real launchd and real systemd, never with a new login on macOS |
| `akasha erase` asking Cortex, Archive and Gate | Built; tried with stand-ins for Cortex and Archive, and with Gate itself |
| Gate inside `akasha serve`, asking Akasha as a hook; the way of a run to it; accounts on the Desk | Built. Claude Code and Codex listed and called its tools, unconfined and with a stand-in for the model, and so did Pi 0.99.0, 1.4.0 and 1.12.0, confined on macOS. Whole calls were tried with a stand-in for the agent and one for the service, never with a real account |
| Showing what a run does, and telling a conversation what waits | [Built](talking.md#what-it-does-at-the-moment). Tried with a stand-in for the service, never with a real one |
| Interrupting the person for [what cannot wait](desk.md#what-cannot-wait) | Built; tried with a stand-in for the service, never with a real one. The page has no buttons yet to set something aside |
| [Reports and daily reports](desk.md#reports-and-daily-reports) at set times | Built; the words of the secretary tried with Claude Code on made-up days only, the message tried with a stand-in for the service, never with a real one |
| The secretary's [diary](starting-and-finishing.md#the-diary) | Built; tried with a stand-in for the agent, and with Claude Code on the records of made-up days only, not in a whole dream. The page has no place for it yet |
| Letting other AIs in on the Desk | [Built](desk.md#other-ais); tried in a browser, and with calls to a stand-in for a service; never with a real AI |
| The Gate model telling whether words that did not name the secretary are meant for it | Built |
| The Gate model judging the level of what is told, going by earlier consent for a colleague, and refusing what is meant to harm | Not built |

## Repositories

`akasha` holds the program, the skill of a secretary and these documents.
`akasha-cortex`, `akasha-archive` and `akasha-gate` hold one component each.
What was `akasha-senses` and `akasha-task` is part of `akasha` now.

The name `akasha` is taken on crates.io by an unrelated recording tool, so
the command is installed from this repository and not from there.
