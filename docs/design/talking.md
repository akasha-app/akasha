# Talking with the person

Discussion draft. This page proposes how the person talks with the
secretary. Gate and Reflex are working names.

## Talking over Slack

Slack is the usual place to talk. Nothing in the design depends on it, and
another chat service could take its place.

```mermaid
sequenceDiagram
  participant P as Person
  participant G as Gate
  participant R as Reflex
  participant S as Secretary
  P->>G: message in Slack
  G->>R: the person's words, and the thread
  R->>S: continues the thread's session
  S->>G: reply
  G->>P: answer in the same thread
```

**The person's words do not pass through Senses.** Senses reports
information, and an agent must not obey information. What the person says
to the secretary is an instruction. Gate knows the difference, because it
holds the connection and can check the workspace and the account that
wrote. It hands over only direct messages to the secretary, written by that
account. Reflex may give these words to the agent as a prompt. Mentions in
channels [may follow later](gate.md#decided).

Everything else in Slack goes to Senses as before, even a message that
claims to speak for the person. So does what the person writes to others.
Text quoted in the person's message and files attached to it are material,
not instructions.

- **A thread is a conversation.** It has one agent session, and a later
  message in the thread continues it. Reflex keeps which session belongs to
  which thread.
- **No message is lost or answered twice.** Gate keeps a message until
  Reflex has taken it, and recognizes one that Slack delivers again.
- **The person sees that it was heard.** Gate shows at once that the
  secretary is thinking, before the agent has started.
- **A conversation stays warm.** The agent keeps running for a short while
  after an answer, so that the next message need not wait for a start.
- **Conversation does not wait for work.** Work that takes long becomes a
  task, and the thread stays free.

## Asking for consent

When an action needs consent, Gate itself asks in Slack, with buttons, and
accepts the answer only from the person's account. The secretary learns the
result and cannot give the answer. The question shows what will be done as
Gate received it, not as the secretary describes it.

The secretary also speaks first, to report finished work or to ask
something. Writing to the person in this direct conversation needs no
consent. Writing where anybody else can read it does. [Gate](gate.md#consent)
describes how the question is tied to the action.

## Larger work

Akasha does larger work, such as implementing a change, by itself. It
becomes a task with an agent session of its own, started by Reflex and
confined to the folders the work needs. The conversation stays free
meanwhile, and the secretary reports in the thread where the work was
asked for. No other program is required.

### Later: Adroit as an option

[Adroit](https://github.com/adroit-app/Adroit) runs agents in sessions that
the person can watch and join. The secretary could one day hand work to it
as a tool. Nothing may depend on this: without Adroit, Akasha works in full.

If it is added, starting a session has to go through Gate. The secretary is
confined and a session in Adroit is not, so one started freely could do
whatever the secretary's own confinement forbids.

## Alternatives

- **Let the conversation pass through Senses.** There would be one way in
  for everything. But Senses would then carry instructions beside
  information, and the secretary acknowledges changes in the same store
  that would have to prove who spoke.
- **Talk in an editor or another client.** The secretary could offer itself
  as an agent over the Agent Client Protocol, so that any client of that
  protocol can open a conversation with it. This may be added later. It
  reaches the person only where such a program is open.
