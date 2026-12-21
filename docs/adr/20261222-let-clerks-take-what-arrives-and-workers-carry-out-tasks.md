# Let clerks take what arrives and workers carry out tasks

Status: Proposed

## Context

Akasha started an agent in three ways: for a conversation, with a session of
its own for each thread that stayed for the next message; for a task, with a
session of its own; and for everything else that arrived, with a fresh session
each time. A conversation was a kind of run, so a thread in a chat service
took a way that a mail or a note did not, with rules of its own for what the
person wrote beside a thread. The run for what arrived read its skills and
memories anew each time: with gpt-6.2-sol, continuing a session just after
its last turn cost a third less than starting one for the same item.

## Decision

The agents of Akasha work in two roles. Clerks take what arrives from outside
and was found worth it: each answers in the conversation it came from,
records what is worth knowing, and makes or changes tasks. Workers carry out
one task each, and only they act beyond answering. Neither writes what
arrives; both write tasks.

There is no kind of run for a conversation. Everything that arrives belongs
to a flow, such as a thread, an exchange of mails or a note, and one clerk at a
time holds a flow. Its next message goes to the same clerk, which continues
its session. Work a conversation leads to becomes a task, and a worker's
report goes back to the clerk of the flow the task came from. A clerk's turn
is about one conversation at most, and only such a turn opens an entrance to
Gate for a conversation.

## Alternatives considered

- Keep a run for each conversation. Chats take a way of their own beside
  everything else, and what arrives otherwise is read in a fresh session.
- One secretary that takes everything that arrives, in one session. The
  person's message waits until it has read a batch of mails.
- Let a worker take the messages of the conversation its task follows. Two
  agents answer in one thread, the conversation waits while the work runs, and
  the worker needs an entrance for the conversation.
- Read what arrives in a fresh session each time. Each run pays again for
  reading its skills and memories.

## Consequences

- The person waits only for the clerk's earlier turn in the same flow, not
  for work or for other conversations.
- A worker learns of the world only from its task. What came of its action
  reaches it through a clerk, which costs the clerk a turn.
- Clerks keep sessions that hold what others wrote. They give no consent
  through that, since Gate keeps the person's words, and their sessions are
  begun anew from time to time and after the text they read was erased.
- Something long or an action beyond an answer is always a task, also when it
  would take a minute.
