# Let Akasha judge for Gate as a hook

Status: Proposed. Amends
20261221-let-gate-say-what-became-of-an-action-and-wake-the-secretary-only-when-work-follows.md.

## Context

Gate applied rules, asked Akasha's model about what they left open, held the
person's words for it and waited for the person's consent. It could do little
of this without Akasha, and an agent that only wanted one safe way to outside
services could not use it. What an action means was known to Akasha, and what
had to be decided about it was split between the two.

## Decision

Gate judges nothing. Before an action goes out, and before the result of one
or an event goes in, it asks the hooks the person set. Each lets it pass, stops
it or rewrites it. One that fails or gives no answer has not agreed. Without
any hook everything passes.

Akasha is such a hook, and always one of the Gate it gives the secretary. It
holds the person's rules and applies them, compares an action with the person's
words, asks the person, and tells the conversation that something waits. The
words that consent rests on are kept by Akasha, with the provenance Gate gave
them. What another hook rewrote is not taken for the person's words.

What the hooks let in goes to the secretary without a second check. Akasha
still decides when it wakes the secretary for it.

## Alternatives considered

- Leave the rules to a hook that comes with Gate. Every hook has to agree, so
  what the person allows there for good Akasha would ask about all the same.
- Keep the judgment in Gate. Gate would need the person's conversations and
  tasks to judge well, and would remain a part of Akasha.
- Let Akasha judge before it calls Gate. Another agent that uses Gate would
  then pass unjudged, and what was judged need not be what is sent.
- Judge in Akasha what arrives once more, after the hooks. The same question
  would be asked twice, and nobody could tell which answer holds.

## Consequences

- Gate is of use without Akasha, with hooks the person brings and looks after.
- When Akasha fails to answer, the action does not go out.
- Akasha has to see to it that a rule that forbids holds against the model and
  the person's consent. Gate no longer does.
- Akasha has to keep what waits for consent through a restart.
- Gate alone says where words came from. If it is wrong, or does not know and
  does not say so, Akasha takes the wrong words for consent.
- Gate no longer speaks in a conversation of its own accord. The fixed
  wordings that say what became of an action are Akasha's.
