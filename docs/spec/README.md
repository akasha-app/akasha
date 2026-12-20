# Specification

What Akasha promises across its components, one topic per file:

- [Components](components.md): responsibilities and boundaries
- [Working together](working-together.md): how material moves between them
- [Conventions](conventions.md): what callers can expect of each one
- [Folders and settings](folders.md): what lies where, and references

and of the component that lives in this repository:

- [The akasha command](akasha.md): sources, items, erasing
- [Tasks](tasks.md): what a task holds and how it is worked on

## Who reads it

People who write or change a component, and authors of agents, skills and
programs that use more than one.

## What belongs here

Only what involves more than one component, beside the pages of `akasha`
itself. Commands, fields, formats and
error codes belong to the specification of the component that defines
them, and are linked rather than repeated.

For every line, ask:

1. **Would changing this need a change in more than one component, or in
   how a caller combines them?** If not, it belongs in that component's
   repository.
2. **Would someone relying on it call a change to it a change in
   behaviour?** If not, it is not specification.

A spec is rewritten in place. It carries no "to be updated" notes and does
not say why; the reasons live in [decisions](../adr/README.md). Where a
component does not yet keep a promise made here, the difference is listed
in the [open questions](../design/questions.md), so that the spec stays a
description of the whole rather than of its progress.
