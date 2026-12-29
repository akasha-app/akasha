# Let Gate say what became of an action, and wake the secretary only when work follows

Status: Proposed. Amended by 20261229-let-akasha-judge-for-gate-as-a-hook.md.

## Context

When an action waited for the person's consent, the secretary wrote a line of
its own into the conversation saying so. After the person decided on the Desk
that line stayed as it was, and what came of the action started a run of the
secretary whose only work was to tell the conversation. That run cost as much
as any other, came late, and could be told wrongly what started it.

## Decision

Gate posts one message in the conversation an action was asked for, where the
person spoke to the secretary there, saying that it waits, and changes that
same message when the action settles. It uses fixed wordings filled with plain
data, never words of the secretary. The secretary writes no line of its own
about it.

What came of an action wakes the secretary only when work follows from it: the
run said when asking that it goes on with the result, the task it was asked
for is still open, or the action failed or nobody can tell whether it went
out. Otherwise Akasha keeps the outcome with its conversation, and the next
run there learns of it.

## Alternatives considered

- Keep waking the secretary for every outcome and let it change its own line.
  Each decision on the Desk would cost a run, for words that follow from the
  outcome alone.
- Let Gate tell the outcome and wake nobody. The secretary would not learn that
  the person wrote its text anew, and a task waiting for the result would not
  go on.
- Let Gate decide whether work follows. Gate does not know whether a task is
  open; only Akasha does.

## Consequences

- Gate speaks in the conversation in its own name, with wordings it fixes, so
  nobody can make it say something of their own.
- A run that asks for an action has to say whether it goes on with the result.
  One that says no and is wrong learns of the outcome only with the next
  message in its conversation.
- Akasha keeps outcomes that started no run, and forgets them after a while
  like the rest of the Inbox.
