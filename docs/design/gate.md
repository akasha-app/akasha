# Gate

Discussion draft. Gate holds the accounts and their keys, applies the
person's limits and is the only way to outside services. This page proposes
how. Gate and Reflex are working names.

A first version was built from this page on 2026-12-19 and tried against an
imitation of Slack, not against Slack itself. What concerns Gate alone is
specified in its own repository, which wins where the two differ. This page
keeps the reasons and what other components have to know.

**In short.** Write the core of Gate anew and take the parts that hold
secrets and talk to services from Famulen's gateway as they are needed. Give every role, and every run of the secretary, a socket of its
own. Classify each action by facts that Gate establishes itself, ask the
person about the exact action, and let Gate carry out what was approved.
Begin with one Slack workspace and direct messages.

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
Gate. It can open every entrance. The `akasha` command therefore starts an
agent by hand under the same confinement as Reflex does.

## Entrances

Gate listens on Unix sockets in a private directory outside the shared
root. It opens no network port, since a port on the machine is open to
every program on it and a confinement cannot always tell ports apart.

**The socket decides the role.** Each system can tell Gate which user and
which process connects. The user is always the same, and a process can be
imitated or replaced. A name or a token in the request proves no more than
that the caller could read it. So Gate believes neither, and treats
whatever arrives on a socket as coming from the role that socket is for.

| Entrance | May | May not |
| --- | --- | --- |
| Person | Connect and remove accounts, replace keys, change rules, answer requests, read every record | See a key |
| Senses | Read from connected accounts, take arrivals and outcomes | Write anything, answer, change rules |
| Reflex | Take the person's words, open and close entrances for runs, post fixed notices to the person | Answer, change rules, act on a service |
| Run of the secretary | Read, ask to act, follow, withdraw and look up its own requests | Answer, change rules, see the person's words for another run |

**Every run has an entrance of its own.** Before Reflex starts an agent, it
asks Gate for one and says which task or conversation the run is for. Gate
creates a directory that holds only this run's socket, and the confinement
opens that directory alone. Opening the socket file itself would fail after
a restart of Gate, which has to create the file again. Gate removes the
directory when Reflex closes the run. Gate then knows, without trusting the agent:

- which task or conversation an action belongs to, for the record and for
  the place where consent is asked;
- that a run has ended, so nothing left behind by it can act;
- which conversation the run may answer in without consent.

A run can later be given narrower limits than others, for example one that
reads mail from strangers. The first version needs no such difference.

The secretary uses the command `akasha-gate`, which finds its socket through
an environment variable. The variable is no secret. Outside a run the same
command opens the person's entrance.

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
| Reaching | Someone else sees it or is told | The person is asked |
| Final | It cannot be undone | The person is asked |

An action that is both reaching and final is shown as both. Deleting a
message does not make it unsaid, so whatever reaches someone counts as
final for the question too.

- **The class depends on the content, not only on the operation.** A
  calendar entry is private until it has a guest. A message is private in
  the conversation with the person and reaching everywhere else.
- **Gate establishes the facts.** The code for each service names them, and
  where they depend on the service, such as who can see a document, Gate
  looks them up. What the secretary says about its action is shown to the
  person and decides nothing.
- **Doubt counts as the stricter class.** A lookup that fails, a field that
  Gate does not know and an operation that nobody classified all lead to
  the person being asked.
- **“Undo” means a step Gate can perform.** An operation counts as private
  only when Gate keeps what is needed to reverse it and offers that to the
  person. Until it does, the operation is final.
- **What an outside server says about its own tools is not a fact.** For a
  service connected through the Model Context Protocol, its hints can make
  a class stricter, never looser. The person confirms which of its tools
  only read.

No model takes part. A model that weighs each action is one more reader a
text from outside can persuade, and the [concept](../concept.md#principles)
asks for limits enforced outside the model.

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
- `never` also covers reading, and it binds every entrance, Senses
  included.
- An operation that Gate has no code for is refused. No rule can allow it.
- A rule file that cannot be read stops every action, and Gate tells the
  person. The last good copy could be looser than what the person just tried
  to write.

Rules look at who and what, not at whether a text is wise. A run that was
misled can still write something foolish to a target it is allowed to
write to. That is the reason for naming targets and limiting the number.

The secretary can propose a rule in words. It has no way to submit one.

## Consent

**The person approves an action, and Gate performs that action.** The
secretary does not perform it again after a permission. What was shown and
what is sent are then the same stored bytes, and the run that asked may
have ended long ago.

```mermaid
sequenceDiagram
  participant S as Secretary
  participant G as Gate
  participant P as Person
  participant N as Senses
  participant V as Service
  S->>G: asks to act, with a request key
  G->>G: resolves the target, classifies, stores
  G-->>S: waiting, with the request's identity
  G->>P: shows exactly what will be done
  P->>G: approves
  G->>G: checks again, records that it is sending
  G->>V: acts
  G->>N: outcome, as an arrival
```

1. **Fix.** Gate resolves every name to an identity, renders the content as
   it will be sent, and stores both. From here the request cannot change. A
   different wording is a new request, and the secretary withdraws the old
   one.
2. **Show.** The question names the account, the action, the target with its
   name and reach, such as “channel #proofs, 14 people, 2 from outside”, and
   the whole content. The secretary's reason appears apart from it, marked
   as its words. Content is shown as plain text: formatting cannot imitate
   the question around it, mentions do not fire, and characters that are
   invisible or reverse the direction of writing are made visible.
3. **Answer.** The buttons are “Do it once” and “Don't”. Gate accepts a
   press only from the person's account, in the workspace and on the message
   where it asked, and only while the request waits. Written words, even
   “yes” from the person, do not answer a request. They go to Reflex.
4. **Check again.** Between question and answer the world can move. When the
   target's reach has grown, a rule now says `never`, or the account was
   exchanged, Gate does not act. It asks anew or reports why it cannot.
5. **Act once.** See [below](#acting-once).
6. **Report.** Gate replaces the buttons with what happened. The outcome
   goes to Senses, which reports it like any change, and the task that
   waited for it becomes due.

Content too long to show in full can be approved only with the command on
the machine, and the question in Slack says so. Gate never asks about a shortened text without saying that
it is shortened.

The question appears in the conversation the run belongs to, when that is
the direct conversation with the person, and otherwise in a thread of its
own there. It never appears in a channel, where others could read it.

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

### Changing the text before approving

The person often wants to send it, only shorter. In the first version they
say so in the thread, and the secretary makes a new request. Later, an
“Edit” button can open the text in Slack. The edited text is then the
person's own and needs no further question. Gate reports the difference
with the outcome, since it is the best evidence for what the secretary
should learn.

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
- what decided: the rule, the class or the person's answer, and when;
- the outcome and the service's reference, such as a link;
- for writing, the content that was sent or refused;
- for reading, what was asked for and how much came back, not the text.

Accounts, rules, keys and entrances are recorded when they change. A key
appears by its name alone. Credentials are removed from error messages
before these are stored.

Records are only added. They sit in Gate's directory, outside the shared
root, because the agent can write there and must not rewrite its own
history. The secretary can read the requests of its own runs, decisions
included. The content of writes is
removed after 90 days unless the person sets another period, and the
rest stays.

**Open: reviewing past work.** A run sees only the requests of its own task or
conversation, so a regular review of everything the secretary did cannot
read them. Recommended: let Reflex open an entrance of another kind, which
can look up all requests and can neither act nor ask. Decide it together
with Reflex and the [review](questions.md#what-may-grow-and-how).

## What arrives

Gate keeps an arrival before it tells the service that it has it, and until
the reader says it has it too. Each side may deliver twice; neither may
lose one. Twice is harmless because everything that arrives has an identity
of its own.

```mermaid
flowchart LR
  slack["Slack"] -->|event| store["Gate stores it"]
  store --> ack["confirms to Slack"]
  store --> whose{"The person,<br>to the secretary?"}
  whose -->|yes| reflex["Reflex keeps it,<br>then confirms"]
  whose -->|no| senses["Senses keeps it,<br>then confirms"]
```

- **Identity.** It names the thing, not the delivery: account, channel and
  the message's own timestamp, with the time of the edit for an edit. The
  same message that arrives as two events, or again when Gate catches up,
  is then one arrival.
- **Two queues.** One holds the person's words, for Reflex. The other holds
  everything else, for Senses, with the outcomes of requests that the
  secretary could not learn at once. Each reader
  takes from its queue in order and confirms what it has stored. An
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

A message goes to Reflex only if all of this holds:

- it came over Gate's own connection to the workspace;
- the account that wrote it is the person's, which Gate learned when the
  person connected the workspace, not by its display name;
- the person wrote it in a client, and no program posted it in their name;
- it is in the direct conversation with the secretary;
- it is new. An edit goes to Reflex as an edit of words already said, so
  that it does not look like a second request.

Forwarded messages, quotations, link previews and files are handed over
separately from the words, marked as material.

A message that may come from a program goes to Senses, marked as doubtful, and
Gate tells the person so in the thread. One gap remains: a program that holds
the person's own Slack access can edit a message the person typed, and
Slack's documentation names no sign of it. Such an edit counts as the
person's words.

Reflex stores the words and the thread before it confirms them. If the
agent dies afterwards, starting it again is the concern of Reflex. An answer
uses the identity of the message as part of its request key, so a repeated
run does not post it twice.

## What Famulen already has

Read at `3c8abbb` of 2026-12-01, code and documents. The gateway is a
library and a small command in Rust, MIT, by the same author, about 12,700
lines without tests. It runs inside the Famulen service.

| Subject | What its code does | For Gate |
| --- | --- | --- |
| Vault | One age file per secret, replaced atomically, never shown; the master key comes from an environment variable | Fits; add the keychain |
| Services | Definitions in TOML for HTTP services, OAuth logins, Model Context Protocol, commands; several are bundled | Valuable from the second service on |
| Slack | Holds the socket, notices a dead one, opens it again, tells workspaces apart | Fits, except for the order of confirming |
| Callers | Trusts the name in the call. `owner` is never asked, and any caller can set a flag that skips the question | Does not fit |
| Limits | `auto`, `allow`, `confirm` or `forbid` per tool and account, without regard to target or content. Posting to Slack is allowed by default | Does not fit |
| Classification | From the server's own hints, else from the first words of the tool's name. “Final” and “reaching” are one mark. The rest is left to a model | Does not fit |
| Consent | Keeps the request and shows it. Approval leaves a pass for one identical call, which the caller has to make again and which does not expire. “Always” allows the tool for every target | The stored request fits; the rest does not |
| Records | Who, what, decision, outcome and a hash, written after the call. Content of writes is left out, yet held requests stay in the database, in plain text apart from fields marked secret | Does not show the person what was sent |
| Arrivals | Confirms to Slack first, then hands the event to a function in memory. Nothing is kept, so a stop in between loses it. Duplicates and gaps are left to the caller | Does not fit |
| Repetition | No request keys. A call over the Model Context Protocol is sent again after a broken connection, even if the first may have arrived | Does not fit |

The Slack conversation itself, with buttons, threads and file handling, is
not in the gateway. It belongs to the Famulen service and is interwoven
with it.

### Depend, take over or write anew?

| | Gain | Cost |
| --- | --- | --- |
| Depend on the library | Logins and services at once; fixes arrive by updating | What does not fit is its centre: callers, limits, consent, delivery. Each would have to change in a running system that relies on it, or be worked around outside, where a way past Gate's checks stays open. It is unpublished, so Akasha would pin a revision of another product |
| Copy it whole and change it | Everything at hand | Some 12,700 lines to own from the first day, among them browser notifications, model keys and changes to definitions that Gate does not need, with a new centre to fit into them |
| Write everything anew | Only what is needed | Login flows, token renewal and the protocol client are tedious and already proven there |
| **New centre, parts taken over** | The centre follows this page; proven parts come when their service does | Fixes have to be carried over by hand in both directions |

**Decided on 2026-12-19.** The last. Taken over for the first version are
the vault (about 300 lines) and the loop that holds the Slack socket (about 100). The
definitions with their HTTP calls and logins (about 2,600) and the protocol
client (about 2,000) wait until a service needs them. The copied files keep
their license notice. Famulen is not changed.

Whether Gate describes services in data, as Famulen does, can wait for the
second service. Classes that depend on content may prove too much for a
definition file. Slack is written in code.

## The first version

One Slack workspace, the person and the secretary in direct messages, and
posts to channels with consent.

It contains:

- connecting the workspace with a Slack app of the person's own, by entering
  the app's two tokens. Installed in one's own workspace, such an app needs
  no login flow and no address that Slack can reach;
- the entrances of the person, Reflex and the run, then that of Senses;
- the person's words from the direct conversation, and answers there;
- posting to a channel the app was invited to, after consent;
- `never` and `allow` rules, the record, expiry and the command to read them;
- arrivals from the app's channels for Senses.

It leaves out mentions in channels, the person's own Slack account, private
actions and their undoing, files, editing in the question, standing consent
by button, further services and more than one workspace.

**Not shared with Famulen.** Slack may send an event to any of the
connections an app has open. Two programs on the same app would each see a
part of the conversation, so Akasha needs an app of its own.

### What Slack gives

From its [documentation](https://docs.slack.dev/), read on 2026-12-19 and not
tried:

- An event that is not confirmed is sent again. Over HTTP that means three
  more attempts within minutes. For the socket no schedule is stated, so
  catching up from the history is needed in any case.
- A press of a button has to be confirmed within three seconds, or the person
  sees an error. Gate stores the answer, confirms and only then acts.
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
secretary. It still could not approve by writing, because only a button does.

### Order

1. **Skeleton.** Process, sockets, private directory, vault with the master
   key, record, and a made-up service inside the tests. Proves the entrances
   and the states of a request.
2. **Speaking.** Connect Slack and let a run answer in the direct
   conversation.
3. **Listening.** Store, confirm and hand over the person's words, and catch
   up after a gap. A small test program stands in for Reflex.
4. **Consent.** Questions, buttons, expiry, rules, and posting to a channel.
5. **Noticing.** Arrivals and outcomes for Senses, once its Rust version can
   take a remote source.

The steps before consent already make a conversation possible, and nothing
in them can reach another person. No real account is connected before the
[confinement](#what-gate-rests-on) was shown to hold. Until then a separate
test workspace serves.

### It works when

- stopping Gate by force at any moment loses no message from the person and
  posts none twice;
- a confined agent that tries every entrance, the vault and the keychain
  gets only its own entrance;
- a message claiming to be from the person, written by anyone or anything
  else, starts nothing as an instruction;
- no text can make the question show something other than what is sent;
- the person finds in the record, for every post, who allowed it and when.

## Decided

By the person on 2026-12-19:

- **Centre.** Gate has a centre of its own, with parts taken from Famulen,
  as [above](#depend-take-over-or-write-anew).
- **The person's entrance.** The confinement protects it in the first
  version, together with a notice of every change to accounts and rules. A
  separate system user can follow.
- **Channels.** At first the person and the secretary talk in direct messages
  only, because others read an answer in a channel and it may draw on private
  memories. Later, a mention starts the work, and the answer in the channel
  needs consent like any other post.
- **Standing consent.** It is given with the command, where its targets are
  spelled out, and not by a button. A button can be added once it is known
  which questions keep coming back.
- **Keeping.** The text of what was sent is kept for 90 days, the rest of the
  record without limit.
- **Waiting.** A question waits for one day.
- **First workspace.** One with nobody else in it, with an app made for
  Akasha.

## What follows for other components

- The [conventions](../spec/conventions.md) have to except Gate twice: it must
  stay up, and it keeps its data outside the shared root.
- Exclusions in Senses bind Senses alone. The secretary can read a service
  through Gate and so see what Senses excludes. What the secretary must not
  read either needs a `never` rule in Gate.
- The [README](../../README.md#one-change-start-to-finish) has the person
  shorten a message before approving it. The first version reaches that by a
  new request.
