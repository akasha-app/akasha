# Let the crew act as the person's own agent

Status: Proposed. Amended by
20261222-do-what-a-colleague-asks-once-the-person-consented-to-the-same-kind.md.

## Context

A person asks for work such as checking their repositories for vulnerable
dependencies and opening a pull request for each fix. The secretary cannot do
it well: it is confined, one run has one conversation, and the person already
has agents set up for exactly this, with settings, skills, logins and limits
of their own.

## Decision

The secretary hands such work to a crew: agents that Akasha starts as the
person would start them, without a confinement by Akasha and without sending
what they do through Gate. The secretary stays confined and cannot start one
itself. Work that rests on somebody else's words starts only after the person
agreed.

## Alternatives considered

- Confine the crew like the secretary. Builds, tests, version control and the
  services of a project need most of what the confinement closes, so it could
  not do the work.
- Keep a list of the places the crew may work in. The person would have to
  extend it for each new project, and inside such a place the crew could still
  do everything.
- Let the secretary open its own confinement for such work. A text from
  outside that misled it would then have everything the person has.

## Consequences

- What the crew sends out is limited by the person's own settings of the
  agent and by nothing else.
- A misled secretary can write a harmful errand. Whether somebody else's
  words were involved has to be decided from what Akasha knows, and it does
  not know what the secretary came across by itself.
- Nothing in Gate's record tells what the crew sent.
