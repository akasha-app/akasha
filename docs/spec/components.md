# Components

Status: Proposed

Each kind of material has one owner. The table says who that is. The
sections below say what each component leaves to others.

| Material | Owner |
| --- | --- |
| What a source says now | The source itself |
| What changed and has not been handled yet | Senses |
| Work that is open, and when to look at it again | Task |
| What the secretary learned and how it connects | Cortex |
| Writing someone chose to keep | Archive |
| Accounts, their keys and what was done with them | Gate |
| What it means and what to do about it | The secretary |
| What is allowed | The person |

## Senses

Senses reads the sources the person configured and returns what differs
from the last time, in the source's own words and with its origin. It
keeps a change until its reader says it is finished with it, or until a
retention period ends, and it says when changes expired unread. A program
that stays connected is signalled when changes wait. Senses does not remind
it of changes it already signalled.

It applies the person's exclusions before storing or returning anything.
These bind Senses alone. What the secretary must not read through
[Gate](#gate) either is forbidden there.
Senses does not judge relevance, call a model or write to Cortex or
Archive.
It is not a history: once a change is handled, the source is the place to
look.

## Cortex

Cortex stores short memories and weighted links between them. Given a cue
it returns the memories that match and those linked to them, so that a
constraint can surface even when the question does not name it.

It does not detect changes, verify claims or learn by itself. Reading
never changes the memories. Only a caller adds, corrects or reweights
them, either while working or in a separate review called a dream.

## Archive

Archive keeps finished writing as ordinary Markdown files that the person
can read and edit without it. It files them, finds them by words, date,
topic and links, and protects an edit from being overwritten by a stale
one.

It does not write or interpret prose, and it does not decide what
deserves to be kept. The file is the authoritative text. Anything Cortex
remembers about it is a pointer and a summary.

## Task

Task keeps work that is not finished: what it is and why, the next step,
what it waits for, when to look again and whether it repeats. The person
and the secretary use the same list. It always says enough for another
session, or another agent, to continue.

It does not watch the clock or start anything. Senses reads it and reports
what became due. Appointments stay in the person's calendar.

## Reflex

Reflex starts the agent when Senses signals that something waits, and
when Task still lists due work that nobody holds. It holds a task before it
starts a run for it, so that every attempt counts. When a run ends and the
changes it was started for still wait, Reflex tries again. It limits how
often runs happen, gives up on work that does not move and says so. It
starts the agent confined, or not at all, and shows the person what runs,
what waits and why nothing happens.

It does not read the material, judge it or use a model. A person who
starts the agent by hand can do without it.

## Gate

Gate is the only way to outside services. It holds the accounts and their
keys, applies the limits the person set, asks the person when an action
needs consent, performs the action itself and records it. No other
component and no agent ever receives a key. What arrives from a service it
keeps until Senses has taken it, and what the person says to the secretary
until Reflex has.

It does not judge whether an action is wise or an arrival matters, and it
does not use a model. Local sources do not need it.

Its limits hold only for an agent that is confined so that it can reach
neither Gate's data nor the entrances meant for others.

## The secretary

The secretary is an existing agent, such as Claude Code, Codex or Pi,
running with Akasha. It is the only part that sees the change, the memory
and the work at hand together, so it alone:

- decides whether a change matters,
- decides what to remember and what to write,
- acts, or asks the person, within the limits it was given.

The agent underneath can be exchanged. What makes the secretary the same
one afterwards is what the components hold, not the session or the model.

Letting it grow is part of Akasha too, but not settled yet; see the
[open questions](../design/questions.md).

## Where something belongs

| Material | Place |
| --- | --- |
| “Reed stock needs a night to dry after coating.” | Cortex |
| A guide to preparing proofs for the gallery | Archive |
| “The guide to gallery proofs covers drying times,” with its reference | Cortex |
| The pickup time in the shared calendar | The calendar; Cortex may note why it matters |
| “Pickup moved from Friday to Thursday,” not handled yet | Senses |
| “Ask the gallery again on Monday if nobody confirmed” | Task |
