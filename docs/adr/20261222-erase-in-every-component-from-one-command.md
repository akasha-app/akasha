# Erase in every component from one command

Status: Proposed

## Context

Every component that keeps text erases it when asked, each through a command
of its own. When the person wanted something gone, the secretary carried the
request to each, and the person looked in Akasha alone for what was left. An
erasure cannot be undone, and one that missed a component looks the same as
one that did not.

## Decision

`akasha erase` is the one way the person erases a text. It finds the text in
Akasha, Cortex, Archive and Gate, removes it from each that holds it, and
answers what went where and what it could not reach.

## Alternatives considered

- Let the secretary carry the request to each component. A component it
  forgets keeps the text, and nobody notices.
- Let each component find the text in the others. Each would have to know
  all the rest.

## Consequences

- Akasha has to know how to ask each component to find and erase, and an
  erasure is only as complete as the components it knows.
- A component that cannot be reached is named in the answer; the text stays
  there until it is asked again.
- What lies outside the components, such as backups and the provider of a
  model, stays out of reach as before.
