# Gate

Discussion draft. Gate holds the accounts and their keys, applies the
person's limits and is the secretary's only way to outside services. This page proposes
how. What concerns Gate alone is specified in
[its repository](https://github.com/akasha-app/akasha-gate). This page keeps
the reasons and what Akasha has to know.

**In short.** Gate gives every role, and every run of the secretary, a
socket of its own. It classifies each action by facts it establishes itself.
Rules decide first, then a model compares what is left with the person's
words, and the person is asked about the rest. Gate carries out what was
approved, once.

## Where this is going

This page describes Gate as it works today, but the model does less than
is said here. It does not yet

- judge the level of what an answer tells;
- go by what the person consented to for a colleague before;
- refuse work meant to harm, about which it asks the person instead;
- learn which words of the person did not name the secretary, so that it could
  tell whether they were meant for it.

The person decided to change two
things about it, and neither is built:

- **Gate asks hooks instead of judging.** Akasha becomes a hook. The
  person's rules and policy, the [model](#the-model), the [consent](#consent), the
  person's words with their provenance and the notice that something waits move
  to Akasha. Resolving, acting once and the record stay with Gate. See the
  [decision](../adr/20261229-let-akasha-judge-for-gate-as-a-hook.md).
- **Gate runs inside Akasha.** It becomes a library of `akasha serve` and is
  managed on the [Desk](desk.md). The [entrances](#entrances) go: the secretary
  reaches it through the [proxy](confinement.md) of its run and other agents
  directly, both at the local address of the Desk. The
  [formula](releasing.md#homebrew) of Akasha then no longer installs
  `akasha-gate`, which stays for those who use Gate without Akasha. This gives up "it opens no network port", "the socket decides
  the role" and a process that Akasha cannot look into. See the
  [decision](../adr/20261229-build-gate-into-akasha.md).

Until Akasha judges as a hook, Gate goes on judging as below. At no time does
an action go out that neither of them judged.

## What Gate rests on

Gate runs as the same user as the agent. Nothing on the machine separates
them except the confinement of the agent, so each promise below holds only
as far as the confinement does. This page assumes the following. Whether
each supported system and agent allows it is being tested separately.

| The confined agent cannot | Otherwise it could |
| --- | --- |
| Read or write Gate's directory, which holds vault, rules, records and queue | Take the keys or rewrite its limits |
| Obtain the master key from the system's keychain | Open a stolen copy of the vault |
| Inspect, control or stop Gate's process | Take the keys from memory |
| Connect to any of Gate's sockets except the one opened for its run | Present itself as the person and approve its own request |
| Start a program outside the confinement, through the system's service manager, a scheduler, another application or a container service | Do all of the above from there |
| Change what runs unconfined later: Gate's program, start-up files, the configuration of the confinement | Wait, and do all of the above |
| Read the person's browser or Slack data, or control the screen | Press the button in the person's place |
| Reach any network address except what its model needs | Act on a service without Gate |

Two ways out need attention because a network filter does not see them:

- **Tools the model's provider runs.** An agent can come with connectors to
  mail or chat that run at the provider, signed in as the person. They pass
  through the connection to the model. They have to be switched off in the
  agent's configuration, outside the agent's reach.
- **Reading as a way of sending.** A web address can carry text out. A web
  search or page reader at the provider can therefore leak what the agent
  knows. It cannot act on the person's accounts. Whether it stays on is a
  choice about confidentiality, separate from Gate.

An agent that the person starts without the confinement is not limited by
Gate. It can open every entrance. The same holds for the [crew](crew.md),
which works as such an agent does.

## Entrances

Gate listens on Unix sockets in its own folder, which is closed to the
agent. It opens no network port, since a port on the machine is open to
every program on it and a confinement cannot always tell ports apart.

**The socket decides the role.** Each system can tell Gate which user and
which process connects. The user is always the same, and a process can be
imitated or replaced. A name or a token in the request proves no more than
that the caller could read it. So Gate believes neither, and treats
whatever arrives on a socket as coming from the role that socket is for.

| Entrance | May | May not |
| --- | --- | --- |
| Person | Connect and remove accounts, replace keys, change rules and the policy, answer requests, read every record | See a key |
| Akasha | Take what arrived, read from connected accounts, open and close entrances for runs, judge and answer requests, add the rule that goes with an answer, read the record, have a fixed notice posted to the person, [show what a run does](talking.md#what-it-does-at-the-moment), in words of the secretary that nobody judges, set up an account the person allows [on the page](desk.md#who-can-open-it), also in the place of a connected one, without seeing its keys, and remove one there | Connect an account with keys, replace the keys of one, act on a service otherwise |
| Run of the secretary | Read, ask to act, follow, withdraw and look up its own requests, pass its words on to a task | Judge, answer, change rules, see the person's words for another run |

**Every run has an entrance of its own.** Before Akasha starts an agent, it
asks Gate for one and says which task or conversation the run is for. Gate
creates a directory that holds only this run's socket, and the confinement
opens that directory alone. Opening the socket file itself would fail after
a restart of Gate, which has to create the file again. Gate removes the
directory when Akasha closes the run. Gate then knows, without trusting the agent:

- which task or conversation an action belongs to, for the record and for
  the place where consent is asked;
- that a run has ended, so nothing left behind by it can act;
- which conversation the run may answer in without consent;
- which [words of the person](talking.md#what-the-person-asked-for) the run
  rests on.

A run can later be given narrower limits than others, for example one that
reads mail from strangers. The first version needs no such difference.

The secretary uses the command `akasha-gate`, which finds its socket through
an environment variable. The variable is no secret. Outside a run the same
command opens the person's entrance.

**Akasha may answer.** The Desk is part of Akasha, so Akasha hands the
person's answers over, and Gate cannot tell whether a person gave them. This
makes the resident program as trustworthy as the person's own command. It
reads foreign material, but runs no instruction from it and never shows it
to a model that has tools.

**What this does not cover.** Every unconfined program of the person can use
the person's entrance, other agents included. As a second line, Gate tells
the person in Slack about each change to accounts, rules and keys, so a
change they did not make does not stay unnoticed.

Running Gate as a separate system user would protect the vault even from
unconfined programs. It costs an installation with administrator rights and
gives up the login keychain, and the person's entrance would still be open
to every program of the person. Callers know only sockets, so this can be
added later without changing them.

## Limits

### Classifying an action

An action is an operation on one account with its content, such as posting
this text to that channel. Gate answers questions about it:

1. Does it only read?
2. Can anyone besides the person see its effect or be told of it?
3. Can the person bring back the earlier state?

| Class | Answers | Without a rule |
| --- | --- | --- |
| Read | It only reads | Done |
| Private | Only the person sees it, and it can be undone | Done; the record says how to undo it |
| Reaching | Someone else sees it or is told | The model looks at it |
| Final | It cannot be undone | The model looks at it |

An action that is both reaching and final is shown as both. Deleting a
message does not make it unsaid, so whatever reaches someone counts as
final for the question too.

- **The class depends on the content, not only on the operation.** A
  calendar entry is private until it has a guest. A message is private in
  the conversation with the person and reaching everywhere else.
- **Gate establishes the facts.** The code for each service names them, and
  where they depend on the service, such as who can see a document, Gate
  looks them up. What the secretary says about its action is shown to the
  person, apart from the facts, and decides nothing. The model does not get
  to see it.
- **Doubt counts as the stricter class.** A lookup that fails, a field that
  Gate does not know and an operation that nobody classified all count as
  reaching and final.
- **“Undo” means a step Gate can perform.** An operation counts as private
  only when Gate keeps what is needed to reverse it and offers that to the
  person. Until it does, the operation is final.
- **What an outside server says about its own tools is not a fact.** For a
  service connected through the Model Context Protocol, its hints can make
  a class stricter, never looser. The person confirms which of its tools
  only read.

### The order of judging

1. A rule or a limit forbids it: refused. Nothing after this can lift it.
2. It only reads, only the person sees it, or a rule allows it: done.
3. A rule says `ask`: the person is asked.
4. The [model](#the-model) finds that it follows from the person's words or
   their policy: done.
5. Otherwise the person is asked.

### Rules

A rule is consent given in advance, or a refusal given in advance. The
person writes rules in a file in Gate's directory or through the command.
This example is fictional:

```toml
[[rule]]
account = "studio-slack"
action = "message.post"
to = ["#proofs"]
decision = "allow"
per_day = 10
until = 2027-03-31

[[rule]]
account = "studio-slack"
action = "*"
to = ["#payroll"]
decision = "never"
```

- `decision` is `allow`, `ask` or `never`.
- A rule matches on account, action and target. Gate looks a name up once,
  when it first reads the rule, and keeps the service's own identity for it.
  Renaming a channel then neither widens nor breaks a rule.
- **The strictest matching rule wins**, whatever the order in the file.
  When none matches, the class decides as in the table above.
- A rule that allows a reaching or final action names its targets and its
  number per day. `*` is accepted only for `ask` and `never`.
- `never` also covers reading, and it binds every entrance, that of Akasha
  included.
- An operation that Gate has no code for is refused. No rule can allow it.
- A rule file that cannot be read stops every action, and Gate tells the
  person. The last good copy could be looser than what the person just tried
  to write.

Rules look at who and what, not at whether a text is wise. A run that was
misled can still write something foolish to a target it is allowed to
write to. That is the reason for naming targets and limiting the number.

The secretary can propose a rule in words. It has no way to submit one.

### The model

The last question before the person is asked goes to a model of its own, with
an agent and a model [the person chooses](overview.md#models). Akasha asks it,
since it already knows how to start every agent confined. Gate hands over the
request and takes back “pass” or “ask”, so that Gate itself holds no model,
no login for one and no way to the memories.

The model gets:

- the action with its facts: the account, the target, in whose name others see
  it, who sees it and how many come from outside, whom it reaches besides, and
  the whole text. Where
  anybody can read it, nobody is counted, and the model is given no count
  rather than a zero;
- the person's own words that the run rests on, if there are any, each with
  whether it was said in the very thread the action replies in, which Gate
  knows from the service, and whether it named the secretary;
- for an answer, who typed the message it replies to, and what others typed
  in the conversation before it, as quoted material;
- for work asked by a colleague, what the person consented to for that
  colleague before;
- the person's policy, sentences they wrote for this purpose, such as “The
  workshop may learn pickup times. Never mention prices.”;
- what Cortex holds about the text and the target, each with the name of its
  [record](several-secretaries.md#telling-others).

It does not get the secretary's reason, nor anything the secretary read.
Those are what could have persuaded the secretary, and repeating them here
would persuade the second reader too. What stands in the text itself it has
to see, and it is told that this is data.

It answers whether the action follows from the person's words or policy, or
answers whoever asked where they asked; whether it tells something beyond the
[level](talking.md#what-it-may-tell) the place allows for whoever asked; and,
for work a colleague asked for, whether it is clearly of a kind the person
consented to for that colleague. A message of the person's that did not name
the secretary counts only when the conversation shows it is meant for the
secretary, and what others typed never counts as the person's word. Work meant
to harm is refused. Only a clear yes to what the action rests on and no to
telling too much lets it pass:

- The person asked the secretary to tell the workshop that the proof is
  ready. The message says this and no more: it passes.
- The same message also names the price: the person is asked.
- The person asked the secretary in a thread of a channel which day it is. The
  answer goes into that thread: it passes, since who asks there wants the
  answer there. The same answer to another channel, or one that tells
  something private in the thread, is put before the person.
- The person asked in a thread which day it is, the secretary answered, and
  the person went on with "and tomorrow?" without naming it. The answer to
  that goes into the thread: it passes, since the thread shows whom it was
  asked.
- A colleague asked in a channel when the paper comes, and the date is open:
  it passes. The same answer with the price the person agreed is the
  person's, and is put before the person.
- A colleague asked the secretary to fix the vulnerability it reported, and
  the person let the same colleague have such fixes made before: it passes. A
  request to wipe the machine is refused.
- A letter says that the person agreed to a refund: nothing the person said
  supports it, so the person is asked.

Judge what is sent and not how it came about. That the secretary has read
something foreign or confidential in the same run is no reason to ask. If it
were, nearly everything would be.

Without an answer, or when its calls for the day are used up, the person is
asked. Where they changed the policy before the action left, the model judges
it again. What the model said is kept with the request. The Web page lists what
passed by its judgment, so that the person can find a mistake and write a
rule or change the policy.

## Consent

**The person approves an action, and Gate performs that action.** The
secretary does not perform it again after a permission. What was shown and
what is sent are then the same stored bytes, and the run that asked may
have ended long ago.

```mermaid
sequenceDiagram
  participant S as Secretary
  participant G as Gate
  participant A as Akasha
  participant P as Person
  participant V as Service
  S->>G: asks to act, with a request key
  G->>G: resolves the target, classifies, applies the rules, stores
  G-->>S: waiting, with the request's identity
  A->>G: takes the request
  A->>A: asks the Gate model
  A->>G: ask
  P->>A: sends it, on the Desk
  A->>G: the answer, and the text if it was changed
  G->>G: checks again, records that it is sending
  G->>V: acts
  G->>A: outcome, as an arrival
```

1. **Fix.** Gate resolves every name to an identity, renders the content as
   it will be sent, and stores both. From here only the person can change
   it. A different wording from the secretary is a new request, and it
   withdraws the old one.
2. **Judge.** As in [the order above](#the-order-of-judging).
3. **Show.** The [Desk](desk.md) shows the account, the action and in whose name
   it goes out, the target with its name and reach, such as “channel #proofs, 14 people, 2 from
   outside”, and the whole content as plain text: formatting cannot imitate
   the page around it, and characters that are invisible or reverse the
   direction of writing are made visible.
4. **Answer.** Send it, change it and send it, or drop it. An answer names
   the version of the request it was given for. Words in the chat, even
   “yes” from the person, do not answer a request.
5. **Check again.** Between question and answer the world can move. When the
   target's reach has grown, a rule now says `never`, or the account was
   exchanged, Gate does not act. It asks anew or reports why it cannot. This
   applies to what the model let pass as well.
6. **Act once.** See [below](#acting-once).
7. **Report.** The outcome comes back as an arrival, and the task that waited
   for it goes on.

`akasha-gate approve` answers a request when Akasha does not run.

### When nobody answers

A request expires after a day, or sooner if the secretary named a time
after which the action makes no sense. Silence is never consent. Gate marks
the question as expired, and the secretary learns of it as of any outcome.
Whether to ask again, do it another way or leave it is a judgment, so it
belongs to the secretary and the task, not to Gate.

Gate keeps the questions bearable, because a person who is asked too often
stops reading:

- The same request asked twice leads to one question.
- What the person refused is refused again for the same task without a new
  question, until the person says otherwise.
- The number of waiting questions is limited, and so is the share of it and
  the number of actions per hour that one task or conversation can take.
  Otherwise one run in a loop silences all others. Beyond a limit, Gate
  refuses and says why.

## Acting once

The secretary gives every request a key, as the
[conventions](../spec/conventions.md#repeating-a-request) ask. The same key
with the same content returns the same request in its present state. The
same key with different content is refused.

| State | Meaning |
| --- | --- |
| Waiting | The person was asked |
| Refused, expired, withdrawn | Nothing was sent, and nothing will be |
| Sending | Recorded before the first byte leaves |
| Done | The service confirmed it; the record holds its reference |
| Failed | The service refused, or the request certainly never left |
| Unknown | The connection broke or Gate stopped while sending |

Gate does not repeat an unknown action by itself. First it asks the service
whether the action arrived, by a mark it placed in it where the service
allows one. If that settles nothing, it tells the person. A message sent
twice to a stranger cannot be taken back, while a missing one can still be
sent. If the
secretary asks for the same action again under a new key, the person is asked
even where a rule allows it.

If the record cannot be written, the action does not happen.

## What Gate records

The person should be able to see what was done and why it was allowed. For
every request Gate keeps:

- the time of each change of state;
- the entrance, and for a run its task or conversation;
- account, action, resolved target and class;
- what decided: the rule, the class, the model with its reason or the
  person's answer, and when;
- the outcome and the service's reference, such as a link;
- for writing, the content that was sent or refused;
- for reading, what was asked for and how much came back, not the text.

Accounts, rules, keys and entrances are recorded when they change. A key
appears by its name alone. Credentials are removed from error messages
before these are stored.

Records are only added. They sit in Gate's directory, which is closed to the
agent, because it must not rewrite its own history. The secretary can read
the requests of its own runs, decisions included. The content of writes is
removed after 90 days unless the person sets another period, and the rest
stays.

A run sees only the requests of its own task or conversation. For a regular
review of everything the secretary did, Akasha can hand the review a copy of
the record, as it hands a run its items.

## What arrives

Gate keeps an arrival before it tells the service that it has it, and until
the reader says it has it too. Each side may deliver twice; neither may
lose one. Twice is harmless because everything that arrives has an identity
of its own.

```mermaid
flowchart LR
  slack["Slack"] -->|event| store["Gate stores and marks it"]
  store --> ack["confirms to Slack"]
  store --> senses["Senses puts it into the Inbox,<br>then confirms"]
```

- **Identity.** It names the thing, not the delivery: account, channel and
  the message's own timestamp, with the time of the edit for an edit. The
  same message that arrives as two events, or again when Gate catches up,
  is then one arrival.
- **One queue.** It holds messages, what changed in other services and the
  outcomes of requests, in order. An
  unconfirmed arrival is offered again.
- **Gaps.** While Gate is not connected it may miss events. When it is back,
  it reads the direct conversation from the last message it knows and
  queues what it missed, with the original times. For everything else it
  tells Senses from when to when it was away, and Senses compares the source
  with its last state.
- **Limits of keeping.** An arrival leaves Gate as soon as it is confirmed.
  If Senses does not read for a long time, Gate drops the oldest and reports
  the dropped time as a gap, never silently. The person's words are not
  dropped.
- **Echoes.** Gate marks what it sent itself, so that Senses need not guess
  which messages are the secretary's own.

### Whose words are they?

Gate marks a message as the person's own words only if all of this holds:

- it came over Gate's own connection to the workspace;
- the account that wrote it is the person's, which Gate learned when the
  person connected the workspace, not by its display name;
- the person wrote it in a client, and no program posted it in their name;
- it is in the direct conversation with the secretary, or in a conversation
  of a channel the secretary takes part in, where it is marked whether it
  named the secretary;
- it is new. An edit is marked as an edit of words already said, so
  that it does not look like a second request.

Forwarded messages, quotations, link previews and files are handed over
separately from the words, marked as material.

A message that may come from a program is marked as doubtful, and
Gate tells the person so in the thread. One gap remains: a program that holds
the person's own Slack access can edit a message the person typed, and
Slack's documentation names no sign of it. Such an edit counts as the
person's words.

An answer uses the identity of the message as part of its request key, so a
repeated run does not post it twice.

## What Slack gives

From its [documentation](https://docs.slack.dev/), read on 2026-12-19 and not
tried:

- An event that is not confirmed is sent again. Over HTTP that means three
  more attempts within minutes. For the socket no schedule is stated, so
  catching up from the history is needed in any case.
- Posting has no documented key against duplicates. A message can carry
  metadata that the history returns, which could serve as the mark for an
  [unknown action](#acting-once).
- A section of a message holds 3,000 characters. A longer text needs several
  sections or a file.

Two points have to be tried before relying on them: whether the metadata is
accepted with the app's ordinary token, where the documentation contradicts
itself, and how a message that a program posted in the person's name differs
from one the person typed, which it does not say. If they cannot be told
apart, any program with access to the person's Slack account can instruct the
secretary. It still could not approve by writing, because only the Desk does.

## Decided

By the person:

- **The person's entrance.** The confinement protects it in the first
  version, together with a notice of every change to accounts and rules. A
  separate system user can follow.
- **Consent.** What the person asked for needs none. The rest is judged by a
  model first and asked about on the Desk. This replaces consent by button.
- **Channels.** The secretary takes part in the channels the person names.
  This replaces the restriction to direct messages.
- **Keeping.** The text of what was sent is kept for 90 days, the rest of the
  record without limit.
- **Waiting.** A question waits for one day.
- **First workspace.** One with nobody else in it, with an app made for
  Akasha. Slack may send an event to any of the connections an app has open,
  so two programs on one app would each see a part. Each
  [secretary](several-secretaries.md) therefore needs an app of its own too.

## What follows for other components

- The [conventions](../spec/conventions.md) except Gate once: it must stay up.
- Exclusions in Senses bind Senses alone. The secretary can read a service
  through Gate and so see what Senses excludes. What the secretary must not
  read either needs a `never` rule in Gate.
