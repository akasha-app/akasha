# Attend a channel after the person named the secretary

Status: Proposed

## Context

In a channel only a message that names the secretary reached it at once.
Nobody talks like that: a person who was answered goes on without naming
whom they talk to. Such a message was gathered with everything else and was
judged by whether it is worth waking the secretary, late and by the wrong
question. Handing every message there to the secretary would cost a run for
each remark people make to each other.

## Decision

When the person names the secretary in a channel, that channel is attended for
a while. Each message somebody types there is judged on its arrival for one
question alone: whether it is said to the secretary. One that is reaches it
at once, and being spoken to or answering keeps the channel attended. Such a
message still does not count as the person's word, whoever typed it.

## Alternatives considered

- Attend only the thread in which the secretary was named. People go on beside
  it as often as in it.
- Hand over everything the person writes in the channel meanwhile. What they
  say to a colleague would start work.
- Count what the person writes there without naming the secretary as their
  word. A model that misjudged one remark to a colleague would turn it into an
  order.
- Let anybody's mention begin it. Others would decide how closely the
  secretary follows a channel.

## Consequences

- While a channel is attended, the model is asked about each message there,
  those of others included.
- An action that rests on a message without the name needs the consent it
  would need for anybody's message.
- When the model's calls of a day are used up, only messages that name the
  secretary are answered.
