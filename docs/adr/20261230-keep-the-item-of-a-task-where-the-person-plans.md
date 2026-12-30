# Keep the item of a task where the person plans

Status: Proposed. Amends
20261220-keep-what-arrives-and-what-is-open-in-one-program.md.

## Context

Akasha kept open work in a list of its own. A person who plans on a board with
others had the same work in two places, and each fell behind the other. A task
also held two things. What is to be done concerns everybody who works on it.
When the secretary looks at it again, who holds it, how often it was tried and
what it asked the person concern nobody else, and a board has no place for them.

## Decision

A task is an item and the state of the work on it. The item lives in one
tracker, which the person chooses; without a choice that is Akasha itself. The
state always lives in Akasha, which keeps no copy of an item that lives
elsewhere.

Akasha reaches a tracker through Gate alone. What changes an item is a call of
the run that wants it, and is judged like every other call of that run. Akasha
calls in its own name only to read.

## Alternatives considered

- Keep both lists and synchronize them. Two records of the same thing disagree
  as soon as one of them cannot be reached, and somebody has to say which holds.
- Put the state on the board as well, in fields or comments. Everybody there
  would read what the secretary asks the person, and each hold would need the
  network.
- Let Akasha change the board in its own name for whichever run asks. Nobody
  could then say on whose words a change rests, and it would pass around the
  judging.
- Give `akasha task` a key of its own for the tracker. The confined agent, which
  runs that command, could use the key for anything.
- Let each project have its tracker. What is due would have to be gathered from
  several places, some of which cannot be reached, before anything can start.

## Consequences

- The person and those they work with see the secretary's open work where they
  plan, and give it work by writing it down there.
- What anybody writes on the board reaches the secretary. It decides, as for
  everything others ask, whether to do it.
- Outside a run an item elsewhere can be neither read nor changed by `akasha
  task`. How the work on it stands still can.
- While Gate or the tracker cannot be reached, such work cannot be begun or
  finished as far as its item is concerned.
- A tracker can be used as far as Gate has tools for it.
