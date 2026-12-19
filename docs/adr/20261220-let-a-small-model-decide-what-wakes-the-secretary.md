# Let a small model decide what wakes the secretary

Status: Proposed

## Context

Most of what arrives calls for nothing. Starting the secretary to find that
out costs a full session each time and delays what matters. Plain rules can
tell a direct message from a channel, but not whether a message in a channel
concerns the person.

## Decision

What the person says to the secretary wakes it at once. Everything else is
read first by a small model, which answers only whether it is worth waking
the secretary, now or later. It has no tools and passes on no judgment of
its own: the secretary reads the original. Without an answer, the material
goes to the secretary.

## Alternatives considered

- Wake the secretary for everything. Nothing is missed, and nearly all of
  the model work is spent on finding nothing to do.
- Rules alone. Whatever they were not written for is either always or never
  seen.
- Let the small model prepare a summary. The secretary would act on a
  reading it cannot check.

## Consequences

- A matter can be missed without the secretary ever having seen it, so the
  person must be able to see what was passed over and why.
- A text from outside can talk the small model into waking or not waking
  the secretary, and into nothing else.
- What is passed over never reaches the memory.
