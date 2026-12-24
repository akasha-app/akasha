# Judge in context whether a message in a channel asks something of the secretary

Status: Proposed. Supersedes
20261222-judge-in-context-whether-a-message-in-a-channel-is-said-to-the-secretary.md.

## Context

The secretary takes part in channels as one of those there. It was woken for
a message only when a model found the message said to it, and a request to
everybody present, such as "react if you see this", is said to nobody in
particular. The model answered as asked, and the request waited for the next
reading of what can wait, also where the person made it. People ask of
whoever reads a channel as often as of one of them, and the secretary reads
it too.

## Decision

A message typed in a channel wakes the secretary when it asks something of
the secretary: an answer, a reaction or an action. A mention settles that by
itself. For any other message it is judged from what was said before it
there, in every channel the secretary takes part in and the person did not
restrict to mentions. What is said to the secretary, what goes on with a
conversation it is having and what asks something of everybody present all
ask something of it; people talking to each other, a message to somebody
else and what asks nothing of anybody do not. The decision model on this
computer reads each such message first and only skips what plainly neither
asks anything of anybody nor carries anything about work; the Triage model
judges the rest. Without the decision model, only a mention reaches the
secretary at once.

A message the person typed in a conversation is their word, marked whether it
named the secretary. What others typed there reaches the Gate model only as
quoted material.

## Alternatives considered

- Ask whether a message is said to the secretary. A request to everybody is
  said to nobody, and the secretary, which is one of everybody, lets it pass.
- Ask so only in channels where nobody but the person and the secretary
  writes. A request to everybody in a shared channel still passes, and one
  colleague's message changes how all of the person's are read.
- Keep rules for the plain cases, such as a message that begins with the
  secretary's name or follows its answer. They say yes only to a form, miss
  every other way of speaking, and make two ways of judging the same
  question.
- Let the Triage model read every message without a screen. A lively channel
  costs a question to a hosted model for each remark.
- Let the decision model also say that a message asks something of the
  secretary. A small model that is wrong wakes the secretary in a
  conversation among others.
- Count what a model judged to ask something of the secretary as the
  person's word, and the rest not. Gate would rest its consent on a judgment
  that Akasha made, from text that others wrote.

## Consequences

- The secretary is woken for more than what is said to it, most in a lively
  channel where people ask the room. The person can restrict such a channel to
  mentions.
- Whether a message asks something of the secretary is the judgment of a
  model, which can be wrong both ways. One taken by mistake costs a run, and
  the secretary is told that it was not named and may stay silent. One missed
  by mistake leaves whoever asked without an answer; the person sees on the
  page what was skipped and why.
- An answer to what somebody else asked of everybody rests on nobody's word
  but theirs, and Gate weighs it as any answer to somebody else.
- Natural conversation in channels needs the decision model on this computer.
  When the Triage model cannot be asked, only mentions are answered.
