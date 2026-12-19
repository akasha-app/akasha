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
  participant S as Secretary
  P->>G: message in Slack
  G->>A: the message, marked as the person's own words
  A->>A: Senses stores it in the Inbox, then confirms to Gate
  A->>S: Triage needs no model, Wake continues the thread's session
  S->>G: reply
  G->>P: answer in the same thread
```

Everything takes the same way through the Inbox. What tells the person's
words from other material is a mark that Gate sets, because it holds the
connection and can check the workspace and the account that wrote. Senses
copies the mark and never sets it. The secretary cannot write the Inbox;
otherwise a misled one could leave itself an order there.

Only marked words are given to the agent as a prompt. All else it
reads through a command and treats as information, also a message that claims
to speak for the person, and also text quoted or files attached in the
person's own message.

- **A thread is a conversation.** It has one agent session, and a later
  message in the thread continues it.
- **No message is lost or answered twice.** Gate keeps a message until it
  is in the Inbox, and the Inbox recognizes one that comes again.
- **The person sees that it was heard** before the agent has started.
- **Conversation does not wait for work.** Work that takes long becomes a
  task with a session of its own, and the thread stays free.

## Conversations with others

The secretary takes part in the channels the person names, under its own
name. Elsewhere it reads nothing and says nothing.

| What arrives there | Triage |
| --- | --- |
| A mention of the secretary | Wakes it now |
| Another message | The model decides whether the secretary has something to add |

- **Only the person gives it work.** A colleague's request is information
  about what the colleague would like. The secretary may take on what it can
  do by itself, and says so in its own name. It does not decide, promise or
  accept a date for the person.
- **“They said it is fine” is not the person's word.** Nor is a message that
  somebody else wrote in the person's name.
- **It always looks into Cortex and Archive**, whoever asks. Whether to say
  what it found is decided afterwards. What is confidential, and what comes
  from [another record](several-secretaries.md#telling-others), is told only
  after the person agreed.
- **An answer in a channel goes out through Gate** like everything else, and
  the Gate model sees who can read it.

## What the person asked for

An action that only carries out what the person asked needs no consent. The
secretary's word for that is not enough. Gate knows which conversation a run
was opened for, and keeps the person's words of that conversation. When the
run makes a task, it passes these words on through the entrance Gate opened
for this run, and later runs for the task stand on them too. A run that was
opened for anything else has none to pass on.

The [Gate model](gate.md#the-model) compares the action with these words.

## Speaking first

The secretary also speaks first, to report finished work or a matter that
cannot wait. Writing to the person alone needs no consent. Questions go to
the [Desk](desk.md), not into the chat.

## Alternatives

- **Keep the person's words out of the Inbox.** They would reach the
  secretary by a second way, with its own storing, repeating and starting.
  The mark of Gate and an Inbox the secretary cannot write give the same
  protection.
- **Talk in an editor or another client.** The secretary could offer itself
  as an agent over the Agent Client Protocol. This may be added later. It
  reaches the person only where such a program is open.
- **Hand larger work to another program**, such as
  [Adroit](https://github.com/adroit-app/Adroit), whose sessions the person
  can watch and join. Nothing may depend on it, and starting a session there
  has to go through Gate, because such a session is not confined.
