# Judge in context whether a message in a channel is said to the secretary

Status: Superseded by
20261222-judge-in-context-whether-a-message-in-a-channel-asks-something-of-the-secretary.md.
It superseded 20261221-attend-a-channel-after-the-person-named-the-secretary.md.

## Context

People talk to the secretary as they talk to each other: they name it once
and go on without naming it, ask a second question, turn to a colleague and
back. Rules that looked at the form of a message caught only the plainest of
these, and only for a while after a mention. Gate counted the person's
message as their word only when it named the secretary, so the person's own
follow-up question was nothing an answer could rest on, and the answer waited
for consent. Who typed a message is known from the service; whom it is said
to can only be read from what was said around it.

## Decision

A mention of the secretary is the only form that settles that a message is
said to it. Whether any other message typed in a channel is said to it is
judged from what was said before it there, in every channel the secretary
takes part in and the person did not restrict to mentions. The decision model
on this computer reads each such message first and skips what is plainly
neither said to the secretary nor of use to anybody's work; the Triage model
judges the rest. Without the decision model, only a mention reaches the
secretary at once.

A message the person typed in a conversation is their word, marked whether it
named the secretary. What others typed there reaches the Gate model only as
quoted material.

## Alternatives considered

- Keep rules for the plain cases, such as a message that begins with the
  secretary's name or follows its answer. They say yes only to a form, miss
  every other way of speaking, and make two ways of judging the same
  question.
- Attend a channel only for a while after a mention. A conversation that is
  picked up later, or begun without a mention, is not followed.
- Let the Triage model read every message without a screen. A lively channel
  costs a question to a hosted model for each remark.
- Let the decision model also say that a message is said to the secretary.
  A small model that is wrong wakes the secretary in a conversation among
  others.
- Count only what names the secretary as the person's word. Their own
  follow-up question needs consent, and the person is asked about what they
  just asked for.
- Count what a model judged to be said to the secretary as the person's word,
  and the rest not. Gate would rest its consent on a judgment that Akasha
  made, from text that others wrote.

## Consequences

- Whether a message is said to the secretary is the judgment of a model,
  which can be wrong both ways. One taken for the secretary's by mistake costs
  a run, and the secretary is told that it was not named. One skipped by
  mistake leaves whoever spoke without an answer; the person sees on the page
  what was skipped and why.
- What may be said to the secretary is judged within seconds and is not
  gathered for long. What may only be of use is gathered as before.
- Natural conversation in channels needs the decision model on this computer.
  When the Triage model cannot be asked, only mentions are answered.
- What the person says to a colleague is their word too. The Gate model has to
  tell from the conversation whether it is meant for the secretary before an
  action rests on it, and the text of others it is shown can try to persuade
  it.
