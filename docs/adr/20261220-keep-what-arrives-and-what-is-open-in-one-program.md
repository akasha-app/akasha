# Keep what arrives and what is open in one program

Status: Proposed. Amended by
20261230-keep-the-item-of-a-task-where-the-person-plans.md.

## Context

Noticing changes, holding open work and starting the agent were separate
programs, each with a command and a store of its own. None of them was used
without the others. A time that arrived went from the list of work through
the store of changes to the starter, which then had to ask the list again,
because neither store knew what had become of a run.

## Decision

One resident program notices what changes, holds what arrived and what is
open, and starts the agent. Only material with a use of its own, and keys,
stay with separate programs: memories, documents and the accounts.

## Alternatives considered

- Keep one program for each job. Each could be replaced alone, but every
  fact about a run had to be carried through two others before anyone could
  act on it.
- Join the memories and documents too. An agent the person starts by hand
  uses them without Akasha, and their search models would be built and
  released with every other change.
- Join the accounts too. The program that reads untrusted material and
  starts agents would then hold the keys.

## Consequences

- What arrived, its state and the run it led to are found in one place.
- Noticing changes and keeping tasks is no longer possible without Akasha.
- A fault in one of these jobs can stop the others.
