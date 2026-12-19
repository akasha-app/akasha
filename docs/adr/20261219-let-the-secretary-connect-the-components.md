# Let the secretary connect the components

Status: Proposed

## Context

Noticing a change, remembering what it touches and keeping an account of
it are separate jobs. Passing material from one to the next requires
deciding what it means. That needs the change, the memories and the work
at hand in one place.

## Decision

Components never pass material to each other. The secretary carries it
between them and makes every judgment about it. A component may learn
from another that something waits, but not act on what it means.

## Alternatives considered

- Let components feed each other directly. Material would be selected
  before anyone compared it with memory, and each component would depend
  on the interface and version of the next.

## Consequences

- Each component can be used, replaced and released alone.
- Every change that matters costs model work.
- Nothing moves unless the secretary is running, so Akasha has to see to
  it that it runs.
- The secretary must keep origin and identity intact while carrying
  material, which the components cannot enforce.
