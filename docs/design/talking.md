# Talking with the person, and with others

Discussion draft.

## Talking over Slack

Slack is the usual place to talk. Nothing in the design depends on it, and
another chat service could take its place.

```mermaid
sequenceDiagram
  participant P as Person
  participant G as Gate
  participant A as Akasha
  participant S as Clerk
  P->>G: message in Slack
  G->>A: the message, marked as the person's own words
  A->>A: Senses stores it in the Inbox, then confirms to Gate
  A->>S: Triage needs no model, Wake hands it to the clerk of the thread
  S->>G: reply
  G->>P: answer in the same thread
```

Everything takes the same way through the Inbox. What tells the person's
words from other material is a mark that Gate sets, because it holds the
connection and can check the workspace and the account that wrote. Senses
copies the mark and never sets it. No agent can write the Inbox; otherwise a
misled one could leave itself an order there.

Only marked words said to the secretary, in the direct conversation or naming
it, are given to the agent as a prompt. All else it reads through a command
and treats as information, also a message that claims to speak for the
person, and also text quoted or files attached in the person's own message.
The person's words in a channel that do not name the secretary are marked
too: they are judged in context like anyone's, and a turn they start is told
that the person wrote without naming it, and that their words count only
where the conversation shows they are meant for it.

- **A thread is a flow.** One [clerk](starting-and-finishing.md#clerks) holds
  it, and a later message in the thread goes to the same clerk and continues
  its session. What the person writes in the direct conversation outside a
  thread is one flow too.
- **No message is lost or answered twice.** Gate keeps a message until it
  is in the Inbox, and the Inbox recognizes one that comes again.
- **The person sees that it was heard** before the agent has started, and
  [what it does](#what-it-does-at-the-moment) until the answer.
- **Conversation does not wait for work.** Work that takes long becomes a
  task for a [worker](starting-and-finishing.md#workers), and the thread stays
  with its clerk. The clerk tells there what the worker reports.

## What it does at the moment

While a run works on a message, Slack's status line of the thread says what it
does, such as "Looking for the decision on the delivery date". It goes with the
answer, and at the latest with the end of the run.

- **One rule holds everywhere.** Everybody in the conversation sees the line,
  so it says only what anybody may see, in the direct conversation as in a
  channel.
- **The secretary writes it.** Its instructions ask for such a line at the
  start and at each new step: what it does now and for what, without what it
  found, whom it concerns or what it read, and without the names of components,
  which mean nothing to who reads it. The line is what it says between
  its commands, so that it takes no further call of a model. Its reasoning is
  never shown, and nothing is taken over from a command, a query or an address.
- **A phrase stands in until the first line.** It follows from the kind of
  command, such as "is looking into its memory".
- **A message held back by a limit says when it is answered.** When the
  share of the usage limits is spent, or a number of runs set for the day is
  reached, a message that is not the person's words to the secretary waits.
  The line then says until when, such as "Held back by a limit: I answer after
  23:30", rather than that the secretary thinks. Slack shows a line for two
  minutes. Akasha renews that of a run, but not this one: hours of a line that
  says something is under way would be wrong.
- **What it says rests on an instruction, not on a check.** Akasha keeps to one
  line of at most 50 characters. One with a link or a mention gives way to the
  phrase, and nothing is shown where a rule forbids it. Whether the words give something away nobody judges
  before they stand there. A secretary that errs, or that a text it read
  misled, can tell others something this way, though not answer them. Fixed
  phrases alone would rule that out, but tell hardly more than that something
  happens.
- **The confined agent has no command to set it.** The process around it takes
  the line from what the agent says and leaves it in the folder of the run,
  where `akasha serve` takes it for the conversation of that run alone.
- **It is worth no delay.** A line that cannot be shown is dropped. The run
  neither waits for it nor fails with it.

A mark on the message, such as a reaction, would say only that something
happens, not what, and it needs a permission of its own.

## When something waits for the person

An answer or another action that needs the person's consent waits on the
[Desk](desk.md). Akasha, not the secretary, says so in the conversation the
action was asked for, in one message of its own, and changes that message when
the action settles: done, done with the person's text, not done, expired, no
longer needed, failed, or not known whether it was done.

- **Only where the person spoke.** A conversation in which the person did not
  speak to the secretary gets no such message; nobody there waits for it. What a
  task asks for is told where the person last said something it rests on.
- **The direct conversation names what waits.** The kind of action and the
  target's name, and a link to the Desk. Never the text to be sent.
- **A channel learns only that something waits for confirmation**, and later
  that it was confirmed or did not go ahead. Nothing of its content, no target
  and no link, and not whether the person refused it, wrote it anew or let the
  time pass.
- **Fixed wordings.** Akasha fills them with plain data, in the person's language.
  The secretary cannot make it say something of its own this way.
- **It is changed for an hour.** When the service cannot be reached for longer
  after the action settled, the message stays as it is.
- **No run tells it again.** What came of the action wakes the secretary only
  when [work follows](starting-and-finishing.md#triage). Otherwise the next run
  of the conversation learns of it, and the run that wakes for an outcome is
  told what happened, not that somebody wrote.

What [cannot wait](desk.md#what-cannot-wait) has a message of its own, and so
have the [reports](desk.md#reports-and-daily-reports), which ask about the rest.
Where the person set no times for reports, they get one [message](desk.md#one-page-for-everything-that-waits)
of their own while it waits on the Desk: a question of a task or the crew, an
action asked for in a channel or by another AI, one whose message in the
direct conversation could not be posted, and an [account](desk.md#accounts) they
have to sign in to again. An action the direct conversation names brings no
second message there.

## When the secretary cannot work

An agent that is [kept from working](starting-and-finishing.md#an-agent-that-cannot-work)
cannot say so. Akasha does, in the same way as it tells that something waits: in
one message of fixed wording, in the conversation in which the person spoke to
the secretary, and once for each time it is kept from working. The message says
that the answer comes later. In the direct conversation a link leads to the
reason. A channel learns no reason, since the person's plan is nobody else's
business. Nothing is said where a rule forbids it.

What was tried several times and failed otherwise is told in the same way when
Akasha stops trying.

## Conversations with others

The secretary takes part in the channels the person names, under its own
name. Elsewhere it reads nothing and says nothing.

| What arrives there | Triage |
| --- | --- |
| A mention of the secretary | Wakes it now |
| Any other message somebody typed | [Judged in context](#in-context) within seconds: asks something of the secretary, of use later, or nothing |

- **It answers whoever speaks to it,** as far as the
  [level of what it tells](#what-it-may-tell) allows there.
- **It decides whether to do what a colleague asks,** as the person would
  want, and [asks the person](crew.md#whose-words-led-to-it) when it is not
  sure. It does not decide, promise or accept a date for the person, and it
  declines work meant to harm.
- **“They said it is fine” is not the person's word.** Nor is a message that
  somebody else wrote in the person's name.
- **It always looks into Cortex and Archive**, whoever asks. Whether to say
  what it found is decided afterwards. What comes from
  [another record](several-secretaries.md#telling-others) is told only after
  the person agreed.
- **An answer in a channel goes out through Gate** like everything else, and
  the Gate model sees who can read it.

### In context

People name the secretary once and go on without its name, as they do with
each other, and they ask things of whoever reads a channel. The secretary
reads it as one of them, so what wakes it is a message that asks something of
it: an answer, a reaction or an action. What is said to it, what goes on with
its conversation, a greeting, and a request to everybody there, such as to
react when they see it, all do. Only a mention settles that by itself. Every other
message somebody types in a channel is judged with what was said before it
there. See the
[decision](../adr/20261222-judge-in-context-whether-a-message-in-a-channel-asks-something-of-the-secretary.md).

- **The decision model on this computer reads it first**, as in
  [prefiltering](starting-and-finishing.md#prefiltering-on-this-computer-first),
  with two questions: whether it is said to the secretary, and whether it
  carries something about anybody's work. When both are plainly no, it is
  skipped. It never says yes.
- **The Triage model judges the rest.** What may be said to the secretary is
  gathered for some seconds and asked about at once, with the messages before
  it. What may only be of use is gathered for a minute and asked about in the
  same way, since the decision model can miss what asks something of the
  secretary; only what does not is judged with the rest. One question is under
  way at a time, and what arrives meanwhile is gathered for the next.
- **What asks something of it starts or continues the conversation of its
  thread.**
  The secretary is told when it was not named, and may stay silent.
- **What the secretary is called** is read from its own messages. The person
  adds other names, such as a nickname or the name in another script, and the
  models are told them.
- **What programs post is never asked about, nor is an edit.**
- **Without the decision model only a mention reaches it at once**, and the
  rest is read with what can wait. Without the Triage model, only mentions are
  answered.
- **A channel the person restricted** takes mentions alone, and one Gate
  reads nothing from stays closed.

### What it may tell

What an answer tells has a level. See the
[decision](../adr/20261222-answer-whoever-asks-as-far-as-the-level-of-what-is-told-allows.md).

| Level | Told |
| --- | --- |
| Open: anybody may learn it, what the readers of the place can see already, what holds nothing of the person's | Wherever it is asked |
| The person's | Where the person asks for it, also with others reading along |
| Private | Only where nobody but the person reads |

- **Who asked is who typed the message the answer replies to**, as Gate knows
  it. When that is not clear, a colleague asked.
- **The person sorts nothing beforehand.** The Gate model judges the level from
  the text, from what Cortex holds about it and from what the person said
  before. What the person says when it judged wrongly is kept, and counts the
  next time. What nobody judged otherwise is the person's.
- **The secretary leaves out what the readers may not know.** An answer it
  cannot give without it waits on the [Desk](desk.md). The person's question is
  no consent to tell something private where others read.

## What the person asked for

An action that only carries out what the person asked needs no consent. The
secretary's word for that is not enough. Akasha knows which conversation a run
is for, and keeps every message the person typed in that
conversation, marked whether it named the secretary. What others typed there
the Gate model sees only as quoted material. A task made in that conversation
stands on these words too: Akasha passes them on each time a worker starts on
it, so what the person added since counts as well. A task made anywhere else has
none.

The [Gate model](gate.md#the-model) compares the action with these words.

## Speaking first

The secretary also speaks first, to report finished work or a matter that
cannot wait. Writing to the person alone needs no consent. Questions go to
the [Desk](desk.md), not into the chat, and so does the report of finished work
that no conversation told.

## Alternatives

- **Keep the person's words out of the Inbox.** They would reach the
  secretary by a second way, with its own storing, repeating and starting.
  The mark of Gate and an Inbox the secretary cannot write give the same
  protection.
- **Talk in an editor or another client.** The secretary could offer itself
  as an agent over the Agent Client Protocol. This may be added later. It
  reaches the person only where such a program is open.
- **Have the crew talk with the person itself.** The person would have to
  follow several agents at once. The [crew](crew.md) puts what it needs to
  know on the Desk, and the secretary reports.
