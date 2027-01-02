# Gate

Discussion draft. Gate holds the accounts and their keys and is the secretary's
only way to outside services. It is a library that `akasha serve` runs, and it
asks Akasha about each action. What concerns Gate alone is specified in
[its repository](https://github.com/akasha-app/akasha-gate). This page keeps
the reasons and what Akasha has to know.

**In short.** The secretary calls Gate through the [proxy](confinement.md) of
its run. Gate establishes what an action would do and asks its hooks, of which
Akasha is one. There, rules decide first, then a model compares what is left
with the person's words, and the person is asked about the rest. Gate carries
out what was approved, once.

## Who does what

| Gate | Akasha |
| --- | --- |
| Holds the accounts and their keys | Starts and stops Gate, and has the accounts connected on the [Desk](desk.md#accounts) |
| Resolves names, and says who sees an action and whether it can be undone | Holds the person's rules, their policy and their words, and [judges](#limits) by them |
| Says whose words arrived | Asks the person, and keeps what waits for them |
| Acts once, finds out what came of it and records it | Takes what arrives into the Inbox |

Gate knows nothing of rules or consent. It asks whoever is set as its hook, and
[without one it would let everything pass](../adr/20261229-let-akasha-judge-for-gate-as-a-hook.md).
So Akasha runs no Gate that does not name it among its hooks, and there is none
while Akasha does not run.

The two share [one process](../adr/20261229-build-gate-into-akasha.md). Gate's
interface has no way to ask for a key, which guards against a mistake in Akasha
and not against somebody who took the process over.

**There is no Gate before the person wants an account.** Its first start makes a
key in the keychain, and the system may ask the person about it. That happens
when they set Gate up on the Desk. On macOS Akasha takes no key for it from the
environment, which every program of the account can read.

**A question of the system holds Gate up, not the rest of Akasha.** It can also
come at a later start, such as after an update, on a screen nobody looks at, and
until it is answered nothing arrives. The keychain does not tell that it asks.
So once Gate has waited for ten seconds to start, `akasha status` and a warning
above every page tell the person to answer it.

## What Gate rests on

Gate runs as the same user as the agent. Nothing on the machine separates
them except the confinement of the agent, so each promise below holds only
as far as the confinement does. This page assumes the following, which
`akasha check` tries on the person's machine.

| The confined agent cannot | Otherwise it could |
| --- | --- |
| Read or write Gate's directory, or the rules, the policy and the `local` of Akasha | Take the keys, rewrite its limits or answer for the person |
| Read or write the state of the agents that [judge](#the-model) | Tell them what to answer |
| Obtain the master key from the system's keychain | Open a stolen copy of the vault |
| Inspect, control or stop `akasha serve` | Take the keys from memory |
| Reach the Desk's port, or anything of the Desk but the calls of its run | Try the login, or approve its own request |
| Start a program outside the confinement, through the system's service manager, a scheduler, another application or a container service | Do all of the above from there |
| Change what runs unconfined later: Akasha's program, start-up files, the configuration of the confinement | Wait, and do all of the above |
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
Gate. The same holds for the [crew](crew.md), which works as such an agent does.

## How the secretary reaches it

Gate's tools are a server of the Model Context Protocol at the local address of
the Desk. They are offered to the agent as the server `gate`, one tool for each
thing each account can do.

```mermaid
flowchart LR
  subgraph confined["Confined"]
    agent["Agent"]
  end
  agent -->|"call without a token"| proxy["Proxy of the run"]
  proxy -->|"/mcp alone, with the token of the run"| desk["Address of the Desk"]
  desk --> gate["Gate"]
```

- **Each run is let in by itself.** Before Akasha starts a run, or hands a clerk
  its turn, it asks Gate for a token and says which task or conversation it is
  for. The token ends with the run, also when that fails or is cut off. Gate then
  knows, without trusting the agent, which work an action belongs to, and
  Akasha which [words of the person](talking.md#what-the-person-asked-for) it
  rests on.
- **The secretary never has the token.** Akasha hands it to the process around
  the agent in a file the agent cannot read, which is gone before the agent
  gets its work. The proxy adds it to each call, and takes away whatever the
  agent wrote in its place.
- **The proxy leads to `/mcp` and nowhere else.** The Desk listens at the same
  address, where the person approves actions and connects accounts. A run
  reaches none of that, not even where the person let it reach a program at
  `localhost`.
- **`akasha task` takes the same way.** The confinement tells every program of a
  run the address of its own proxy in `AKASHA_GATE_AT`. Where the
  [item of a task lives on a board](starting-and-finishing.md#an-item-on-a-board),
  the command calls Gate's tools there. For Gate and for whoever judges, that is
  a call of the run like any other. The address is no secret and opens nothing to
  who is not in the run.
- **A run without a way is told so.** Gate can be missing, or an account gone.
  The run then writes into a task what it would have said.
- **The agent learns the tools as its session begins.** A clerk leaves when an
  account was connected or disconnected, and the next one knows the new ones.
- **The crew has no way.** It works with the person's own logins.

Claude Code is given the server through the session. Codex asks nobody before it
calls a tool unless its settings say that it may, and those hold only for a
server named there, so it is named there. acp-adapter hands no server on to Pi,
and Pi takes none from its arguments. Akasha therefore writes an extension of a
few lines for each run, which names the address, and has Pi load it together
with its own client for such tools. Pi has that client since 0.99.0. An older
one ends at once when a run has a way to Gate, rather than work without it. Pi
asks for the tools once, as it starts: where Gate does not answer at that
moment, they are missing until Pi is started again.

A call is answered within 50 seconds. When the person has to be asked, the
answer says that it waits, and what came of it [arrives](#what-arrives). A call
the agent gives up before that is taken back, as far as it was not sent.

What the person starts themselves, other agents included, can reach the Desk's
address like any program. It needs a token for `/mcp`, and a login and a passkey
for the rest. The person can [let other AIs in](desk.md#other-ais), each with the
tools they pick for it.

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

An action that is both reaching and final is shown as both. It has one class,
so the model and the person are told apart from it whether it can be undone,
cannot, or nobody knows. That is a fact of Gate's. Deleting a message does not
make it unsaid, so Gate says of one that reaches someone that it cannot be
undone, while a field of a board can be set back whoever saw it.

- **The class depends on the content, not only on the operation.** A
  calendar entry is private until it has a guest. A message is private in
  the conversation with the person and reaching everywhere else.
- **Gate establishes the facts.** Its code for each service names them, and
  where they depend on the service, such as who can see a document, Gate
  looks them up. What the secretary says about its action is shown to the
  person, apart from the facts, and decides nothing. The model does not get
  to see it.
- **Doubt counts as the stricter class.** A lookup that fails, a field that
  Gate does not know and an operation that nobody classified all count as
  reaching and final.
- **“Undo” means a step Gate can perform.** An operation counts as private
  only when Gate says that it can be undone. Until it does, the operation is
  final.

### The order of judging

1. A rule or a limit forbids it: refused. Nothing after this can lift it.
2. It only reads, only the person sees it, or a rule allows it: done.
3. A rule says `ask`: the person is asked.
4. The [model](#the-model) finds that it follows from the person's words or
   their policy: done.
5. Otherwise the person is asked.

### Rules

A rule is consent given in advance, or a refusal given in advance. The
person writes rules in `rules.toml` in Akasha's folder, or has one made on the
Desk as they let an action pass.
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
- A rule matches on account, action and target. Akasha has a name looked up once,
  when it first reads the rule, and keeps the service's own identity for it.
  Renaming a channel then neither widens nor breaks a rule.
- **The strictest matching rule wins**, whatever the order in the file.
  When none matches, the class decides as in the table above.
- A rule that allows a reaching or final action names its targets and its
  number per day. `*` is accepted only for `ask` and `never`. The
  [exception](#tools-gate-knows-little-of) is a tool whose target nobody knows.
- `never` also covers reading, and it binds everybody, Akasha included.
- A rule that allows holds for the secretary. With `who`, the id the page
  shows for one of the [other AIs](desk.md#other-ais), it holds for that one
  instead.
- A tool whose doings Gate does not know is never taken for a reading. The
  person is asked about it, and never the model, unless
  [they decided otherwise](#tools-gate-knows-little-of).
- **A rule holds for a tool, whatever that does.** One tool of GitHub's opens an
  issue, changes it and closes it. The Desk says so where it offers a rule.
- A rule file that cannot be read stops every action, and so does a rule that
  names an account, a target or an AI nobody knows. The Desk says why. The last
  good copy could be looser than what the person just tried to write.
- **A rule for an action the account does not have holds for every action** at its
  targets, reading included, where it forbids or asks, and for none where it
  allows. The tools of a service can change while Akasha runs, and what the
  person forbade can go on under another name. Meanwhile, what arrives from where
  it forbids stays with Gate. The Desk names the rule to change. For a rule about
  every account this goes for those that had the action, and for all where none
  has it.
- A rule for an account that was disconnected waits for the next one connected
  under this name, and its targets are looked up there anew. Of what was said in
  the old one, Akasha forgets whatever any rule that forbids can be about.

**Consent can also be for the rest of one task.** A task often needs the same act
several times, and a rule would let it pass for good. What the person lets pass
until the task ends covers the same account, tool and target as the action they
looked at, or the tool alone where nobody knows the target.

- It lies in Akasha's records and not in the file of rules, since it goes with the
  task. It ends when the task is done or dropped, each time of one that repeats,
  and does not come back when the task is opened again. The Desk lists it and
  takes it back.
- It goes as far as the person saw. Where the like of it has become public, more
  people from outside see it, somebody else is told, it goes out in another name,
  or nobody knows one of these any more, the person is asked and no model. One
  more of their own who sees it is no reason to ask. A rule has no such end: in
  it the person names a place, and here they looked at one action.
- Their answer to that settles the one action, and the consent stays as it was.
  Where they let the like of it pass once more, it holds for both, each by
  itself.
- Consent of a version that kept nothing of what the person saw goes as far as
  all the actions of its like went that were asked about for that task. It was
  given with one of these, and nobody knows which. Where they have nothing in
  common, or a record does not tell any more, it ends, and the person is asked
  once.
- It counts after every rule, so one that asks or forbids holds against it. It
  has a number per day like a rule, counted for that task.
- It is for the secretary alone. What nobody but the person sees and nothing can
  undo is asked about each time, and so is a text with characters that cannot be
  seen.
- An action that belongs to no task cannot have it. Where nobody can tell whether
  the task is open, the person is asked.

Rules look at who and what, not at whether a text is wise. A run that was
misled can still write something foolish to a target it is allowed to
write to. That is the reason for naming targets and limiting the number.

The secretary can propose a rule in words. It has no way to submit one.

### Tools Gate knows little of

Gate has code for a few services. Others are connected through a server of
tools, and there Gate knows what a description names and no more. The
[decision](../adr/20270101-let-the-person-decide-which-accounts-to-believe-about-their-tools.md)
says why the person can settle this, and how far.

**What the service says of reading.** The server can say of a tool that it only
reads. Gate hands that on as a claim, apart from the facts. Akasha goes by it only
for an account of which the person said so under Accounts, with their passkey. Such a
call then passes, and counts as a reading in the limit of an hour. Without
that, the person is asked, and the question says what the service claims.

- What Gate knows counts before the claim, and so does a rule: one that forbids
  stops the call, and one that asks has it wait.
- Believing a service takes back no refusal. What the person refused stays refused
  until they lift it, and they are asked where nobody knows whether the call was
  carried out already.
- The choice lies in Akasha's records by the identity of the account. Another one
  under the same name starts without it.
- Taking it back needs no passkey, as it only has more asked. What already waits
  for the person when they believe the service still waits for their answer.

**A rule for the tool alone.** Where nobody knows the target, the Desk offers to let
the tool pass so many times a day. It says that this cannot be narrowed to one
place. The file then has `unknown_target = true` where the targets would be:

```toml
[[rule]]
account = "studio-plans"
action = "save_issue"
unknown_target = true
decision = "allow"
per_day = 20
```

- It has to be written out, so that forgetting `to` allows nothing.
- The Desk writes it also before the tool is first asked about, but not where
  Gate knows the place, for which it would never hold.
- It holds only where the target is not known. Once a description names it, the
  person is asked again, and can then say which one.
- A rule that forbids or asks for some target holds against it, since the call
  can go there.

**A target a description names** is known only as the call writes it. Gate does not
ask the service, so the same place can go by its name in one call and by its id in
the next. What is allowed there is allowed for it as it is written and nowhere else,
and the person is still asked about the rest, since what the tool does stays unknown.

- A rule that forbids or asks for one such place holds for every call of its tool,
  whatever place that names. Whether another word means the same place nobody can tell,
  and a rule that another word gets around would forbid nothing.
- So it holds also where another place is allowed.
- Linear takes a team by its `id` or by its `key`. What is allowed for the one is
  still asked about with the other.
- So the limit to one team is to allow that team and no more. To forbid another one
  besides stops both.
- Under Accounts the person can say which argument names the place. Offered are those
  Gate can read a name from: a text, a number, or an object with an `id` or a `key`.

**What comes from there.** Gate asks some of these services again and again what is
new, and that arrives as what changed in any other. From the rest nothing arrives.
Gate says which it is, since an account that is silent for good must not
look like one whose sign-in may have ended.

- Of a mail only the beginning comes. It is marked as cut for the secretary and the
  models, and the Desk says so.
- Of a notification in the inbox of Linear only its kind, such as `issueMention`, and
  its link come, and nothing of what anybody wrote. The secretary can look up the rest
  with the tools of the account.
- Where Gate cannot read what the service answers, nothing arrives and Gate looks
  again later. What came meanwhile arrives then, as long as the service still lists
  it and an earlier look succeeded. What the first one finds is no news. Accounts says that nothing arrives now, and asks for no sign-in, since none
  has ended.
- A rule that forbids reading keeps it out only where it names the tool Gate looks
  with. One that forbids another tool, even one that reads, does not.
- Who did it is never known. What the secretary did there itself comes back too, and
  goes to Triage like anything else.

### The model

The last question before the person is asked goes to a model of its own, with
an agent and a model [the person chooses](overview.md#models), started confined
and without tools.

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
- the person's policy, sentences they wrote for this purpose, such as “The
  workshop may learn pickup times. Never mention prices.”;
- what Cortex holds about the text and the target, each with the name of its
  [record](several-secretaries.md#telling-others).

It does not get the secretary's reason, nor anything the secretary read.
Those are what could have persuaded the secretary, and repeating them here
would persuade the second reader too. What stands in the text itself it has
to see, and it is told that this is data.

It answers whether the action follows from the person's words or policy, or
answers whoever asked where they asked, and whether it tells something
confidential to people the person did not name. A message of the person's that
did not name the secretary counts only when the conversation shows it is meant
for the secretary, and what others typed never counts as the person's word.
Only a clear yes lets it pass:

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
- A letter says that the person agreed to a refund: nothing the person said
  supports it, so the person is asked.

**It can be asked more than once.** A small model, such as one on the person's
own computer, errs now and then on the same question. `models.gate.times` says
how often it is asked about one action, each time in a conversation of its own.
Only when every answer is a clear yes does the action pass:

- The first answer that is not one puts the action before the person, and the
  model is not asked again. So do an error and an answer that cannot be read.
- They are asked for one after the other and get the time of one answer
  together, so that nobody waits longer. What is not answered by then is put
  before the person.
- Each asking counts towards the calls of the day. Where they run out in
  between, the person is asked.
- It is the same model. What it gets wrong each time still passes, and one that
  always answers alike gains nothing.

Judge what is sent and not how it came about. That the secretary has read
something foreign or confidential in the same run is no reason to ask. If it
were, nearly everything would be. Nor is it told what the
[check before the secretary](starting-and-finishing.md#triage) found in what the
run read, or that it could not check it. Neither says anything of the action,
what others typed never counts as permission here anyway, and while that check
fails the person would be asked about everything that goes out.

Without an answer, or when its calls for the day are used up, the person is
asked. Where they changed the policy before the action left, the model judges
it again. What the model said is kept with the request. The Web page lists what
passed by its judgment, so that the person can find a mistake and write a
rule or change the policy.

It does not yet judge the [level](talking.md#what-it-may-tell) of what is told,
go by what the person consented to for a colleague before, or refuse what is
meant to harm. It asks the person about such an action.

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
  S->>G: calls a tool, with a key
  G->>G: resolves the target, stores the call
  G->>A: asks its hook
  A->>A: applies the rules, asks the Gate model
  A-->>G: will answer later
  G-->>S: waiting
  P->>A: sends it, on the Desk
  A->>G: lets it pass, with the text if it was changed
  G->>G: resolves again
  G->>A: asks anew where the facts are others
  G->>V: acts
  G->>A: outcome, as an arrival
```

1. **Fix.** Gate resolves every name to an identity, renders the content as
   it will be sent, and stores both. From here only the person can change
   it, or a hook the person set. A different wording from the secretary is a new
   request.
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
   exchanged, nothing goes out. The person is asked anew, or it ends. This
   applies to what the model let pass as well. What the person agreed to goes
   back to them and not to the model, also where Gate looked again and asks
   anew, once more people see it or are told, it goes elsewhere or out in
   another name, or it does more. The same holds when it cannot be undone any
   more, or nobody knows that any more, and the Desk says so. What nobody knew
   when they agreed counts once it turns out not to be harmless. A rule that
   allows it still lets a question asked anew pass: it names the account, the
   action and the targets, and not who sees it there. So does consent for the
   rest of the task, as far as it goes.
6. **Act once.** See [below](#acting-once).
7. **Report.** The outcome comes back as an arrival, and the task that waited
   for it goes on.

[The conversation](talking.md#when-something-waits-for-the-person) it was asked
for in is told that it waits. Where that is not the direct one, the person is
told as well, as of [all that waits](desk.md#what-cannot-wait).

### When nobody answers

A request expires after three days, or sooner if the secretary named a time
after which the action makes no sense. The person is
[interrupted](desk.md#what-cannot-wait) for one that is soon over and sees the
rest when they look, which may be after a weekend. Silence is never consent. Akasha marks
the question as expired, and the secretary learns of it as of any outcome.
Whether to ask again, do it another way or leave it is a judgment, so it
belongs to the secretary and the task.

Akasha keeps the questions bearable, because a person who is asked too often
stops reading:

- The same request asked twice leads to one question.
- What the person refused is refused again for the same task without a new
  question, until the person says otherwise.
- The number of waiting questions is limited, and so is the share of it and
  the number of actions per hour that one task or conversation can take.
  Otherwise one run in a loop silences all others. What is beyond a limit is
  refused, with the reason.

## Acting once

The secretary gives a call a key, as the
[conventions](../spec/conventions.md#repeating-a-request) ask. The same key
with the same content returns the same call in its present state. The
same key with different content is refused.

| State | Meaning |
| --- | --- |
| `waiting` | A hook has not answered yet, as when the person is asked, or it is being sent |
| `stopped` | A hook stopped it: a rule, or the person. Nothing was sent |
| `done` | The service confirmed it; the record holds its reference |
| `failed` | The service refused, it was withdrawn or expired, or it certainly never left |
| `unknown` | The connection broke or Gate stopped while sending |

Gate does not repeat an unknown action by itself. First it asks the service
whether the action arrived, by a mark it placed in it where the service
allows one. If that settles nothing, it tells the person. A message sent
twice to a stranger cannot be taken back, while a missing one can still be
sent. If the
secretary asks for the same action again under a new key, the person is asked
even where a rule allows it.

If the record cannot be written, the action does not happen.

## What is recorded

The person should be able to see what was done and why it was allowed.

- **Gate's ledger** holds each call with its times, the task or conversation it
  was for, the account, the tool, what its hooks said, and what came of it with
  the service's reference. It holds no text, and only grows. The Desk shows it.
- **Akasha** holds what decided: the rule, the class, the model with its reason or
  the person's answer.
- The texts lie apart from both, are removed after a time, and can be
  [erased](desk.md#erasing) before.

All of it is closed to the agent, because it must not rewrite its own history.
The secretary can look up the calls of its own task or conversation.

## What arrives

Gate keeps an arrival before it tells the service that it has it, and until
the reader says it has it too. Each side may deliver twice; neither may
lose one. Twice is harmless because everything that arrives has an identity
of its own.

```mermaid
flowchart LR
  slack["Slack"] -->|event| store["Gate stores and marks it"]
  store --> ack["confirms to Slack"]
  store --> hook["Akasha keeps the words<br>and says whether it may come in"]
  hook --> senses["Senses puts it into the Inbox,<br>then confirms"]
```

- **What a rule forbids to read does not come in.** Gate asks its hook about what
  arrives as about what goes out.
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

## Decided

By the person:

- **Consent.** What the person asked for needs none. The rest is judged by a
  model first and asked about on the Desk. This replaces consent by button.
- **Channels.** The secretary takes part in the channels the person names.
  This replaces the restriction to direct messages.
- **Keeping.** The text of what was sent is kept for 90 days, the rest of the
  record without limit.
- **Waiting.** A question waits for three days.
- **First workspace.** One with nobody else in it, with an app made for
  Akasha. Slack may send an event to any of the connections an app has open,
  so two programs on one app would each see a part. Each
  [secretary](several-secretaries.md) therefore needs an app of its own too.

## What follows for other components

- Something has to stay up: Akasha, with Gate in it, as the
  [conventions](../spec/conventions.md) say.
- Exclusions in Senses bind Senses alone. The secretary can read a service
  through Gate and so see what Senses excludes. What the secretary must not
  read either needs a `never` rule.
