# Components

Status: Proposed

Each kind of material has one owner. The table says who that is. The
sections below say what each component leaves to others.

| Material | Owner |
| --- | --- |
| What a source says now | The source itself |
| What arrived, and what became of it | Akasha |
| Work that is open, and when to look at it again | Akasha |
| What the secretary did in a run | Akasha |
| The person's words that consent rests on, and what waits for it | Akasha |
| Work the secretary handed out, and what came of it | Akasha |
| What the secretary learned and how it connects | Cortex |
| Writing someone chose to keep | Archive |
| Accounts, their keys and what was done with them | Gate |
| What it means and what to do about it | The secretary |
| What is allowed | The person |

A component serves one secretary. Cortex and Archive can also
[read a record that another writes](conventions.md#reading-another-record).

## Akasha

Akasha notices what changes in the sources the person configured, keeps it
until it was dealt with, and starts the secretary when something is worth it.
It keeps the tasks of the person and the secretary in one list, records what
the secretary does, and shows the person what waits for them.

- It applies the person's exclusions before storing anything. These do not
  bind Gate. What the secretary must not read there either is forbidden by a
  rule of the person's, by which Akasha answers Gate.
- What the person says to the secretary starts it at once. For the rest a
  model may decide that the secretary is not needed. The person can see what
  was passed over and why.
- It limits how often the secretary is started, gives up on work that does
  not move and says so.
- It starts the secretary confined, or not at all.
- It starts the [crew](#the-crew) with what the secretary hands out.
- It has [Gate](#gate) inside, which starts and stops with it. On its Desk the
  person manages Gate: the accounts, which agents may use it, and the record.
- It is one of the hooks Gate asks. It applies the person's rules, judges
  whether an action follows from what the person said, and asks the person when
  it does not. For this it keeps the rules and the person's words, with the
  provenance Gate gave them. Neither its judgment nor the person's consent to
  one action lifts what a rule forbids.
- Where Gate cannot start, it goes on without outside services and says so.
- What the hooks let in it hands to the secretary without a second check. It
  decides only when to wake the secretary for it.
- It does not write to Cortex or Archive.

It is not a history of the sources. Once something was dealt with, the source
is the place to look.

## Cortex

Cortex, the memory, stores short memories and weighted links between them.
Given a cue it returns the memories that match and those linked to them, so
that a constraint can surface even when the question does not name it.

It does not detect changes, verify claims or learn by itself. Reading
never changes the memories. Only a caller adds, corrects or reweights
them, either while working or in a separate review called a dream.

## Archive

Archive keeps finished writing as ordinary Markdown files that the person
can read and edit without it. It files them, finds them by words, meaning,
date, topic and links, and protects an edit from being overwritten by a stale
one.

It does not write or interpret prose, and it does not decide what
deserves to be kept. It proposes a better place for a document or a repaired
link, and the person decides. The file is the authoritative text. Anything
Cortex remembers about it is a pointer and a summary.

## Gate

Gate is the secretary's only way to outside services, and serves other agents
of the person's too. It holds the accounts and their keys, performs each action
itself, once, and records it. It runs inside Akasha, and by itself for a person
who does not use Akasha. It hands no key to anyone, neither to Akasha nor to the
secretary. What arrives from a service it keeps until whoever it is for has
taken it.

Where the sign-in to a service ends after some hours, Gate renews it by itself.
What that takes stays in its vault with the keys: at GitHub the id and the secret
of the app the person registered.

It judges nothing itself. Before an action goes out, and before the result of
one or an event goes in, it asks the hooks: those the person set, then Akasha
where Gate runs inside it. It brings none of its own and knows nothing of their
rules. Each lets it pass, stops it or rewrites it. One that gives no answer has
not agreed, and what one stops no other lets pass. The hooks are asked in their
order, each about what the one before it left, and what the last let pass is
exactly what is done. Without any hook, everything passes. Which hooks there are
is settled when Gate starts, and nobody can change it while Gate runs.

Gate says of everything it hands on where it came from: the person, somebody
else, a program or Gate itself. Where it does not know, it says that.
It also says when a hook rewrote something. This provenance is Gate's alone to
give.

The secretary reaches Gate only through Akasha, in the name of its run and only
while the run lasts. Another agent reaches it once the person let it in, and
what the person allowed the secretary does not hold for it. What the hooks stop
holds only for an agent that is confined so that it can reach neither Gate's
data nor Gate by another way.

## The secretary

The secretary is an existing agent, such as Claude Code, Codex or Pi,
running with Akasha. It is the only part that sees the change, the memory
and the work at hand together, so it alone:

- decides what a change means and what to do about it,
- decides what to remember and what to write,
- acts, or asks the person, within the limits it was given.

The agent underneath can be exchanged. What makes the secretary the same
one afterwards is what the components hold, not the session or the model.

It need not do everything itself. Work on a project it hands to the crew, and
it stays responsible for the result.

It grows by changing its own memories, documents, skills and habits, and
proposes changes to its limits as pull requests; see the
[decision](../adr/20261222-let-the-secretary-change-how-it-works-and-propose-changes-to-its-limits.md).

## The crew

The crew carries out what the secretary hands it, one errand at a time. It is
the agent the person uses themselves, with their settings, their logins and
the limits they gave it. What it sends out does not go through Gate.

- It knows the errand and nothing else of the secretary's. It has no record of
  its own and no line to the person but the questions Akasha puts before them.
- It reports to the secretary alone. What it reports is information, like
  everything else the secretary did not see itself.
- Without one the secretary does what it can do confined.

## Where something belongs

| Material | Place |
| --- | --- |
| “Reed stock needs a night to dry after coating.” | Cortex |
| A guide to preparing proofs for the gallery | Archive |
| “The guide to gallery proofs covers drying times,” with its reference | Cortex |
| The pickup time in the shared calendar | The calendar; Cortex may note why it matters |
| “Pickup moved from Friday to Thursday,” not handled yet | The Inbox of Akasha |
| “Ask the gallery again on Monday if nobody confirmed” | The tasks of Akasha |
| “The workshop may learn pickup times, never prices” | The person's policy, by which Akasha judges |
