# Open questions

Working notes, not promises. A question leaves this page when a decision
or a specification answers it.

## What may grow, and how?

Cortex can already be reorganized in a dream, when someone asks for one.
That improves what the secretary recalls. It does not yet improve how it
works.

**Recommendation.** Let growth start from a regular review of what the
secretary did and what the person corrected, undid or ignored. Allow it to
change memories first, then its own skills and working habits, each change
recorded and reversible. Its limits stay out of reach. Adjusting a model's
weights is a later experiment. Before building it, decide how to tell
growth from drift, for example by how often the person has to correct the
same thing.

The differences between what the secretary proposed and what the person
sent from the [Desk](desk.md), and their verdicts on what Triage passed over,
are the first evidence to start from.

## How are the keys kept?

Gate keeps credentials in a vault that only Gate opens.

- Each secret is a file of its own, encrypted in the
  [age](https://age-encryption.org/v1) format, in Gate's own folder.
  The person can recover them without Gate.
- A secret can be added, replaced and removed, but Gate never shows one
  again, to the secretary or to the person. Records of what was done name
  the secret and not its content.
- One master key opens the vault. On a desktop the system's keychain holds
  it. On a server without one, the environment that starts Gate provides
  it.
- The agent's confinement denies it the vault, the master key and Gate's
  process. Encryption alone protects a stolen copy or a backup, not a
  running machine, because the agent runs as the same user.
- Losing the master key loses only logins. The person connects the
  accounts again.

The confinement [denied the agent](confinement.md#what-the-confinement-denies)
the vault, the keychain and Gate's process on macOS and Linux, with invented
secrets. Two things follow for the master key:

- On macOS, give it a keychain file of its own and never pass it through
  the environment, which every unconfined program of the person can read.
- On Linux, the environment is hidden from the agent only by a separate
  process namespace.

**Open.** Settle what is [still open](confinement.md#still-open) before any
real account is connected.

## How far does the secretary take on what colleagues ask?

It may do by itself what it can, and never commits the person
([talking](talking.md#conversations-with-others)). Between the two lies much:
looking something up for an hour, changing a shared document, doing the same
every week. All of it spends the person's usage limits.

**Open.** Begin with answers alone, in one channel. Widen it after seeing
what colleagues ask for.

## Should files be recoverable after a change?

The secretary writes directly in the folders the person opened. A file there
that no version control covers is gone when it is overwritten, and no
approval stands in between, since Gate sees only what goes outside. A folder
that is synchronized with others even reaches them.

**Recommendation.** Keep a copy of these folders before each run where the
file system can do so cheaply, and offer it on the Web page. Until then,
open no folder that others share.

## Where components differ from the conventions

Compared with the [conventions](../spec/conventions.md) on 2026-12-20, with the
changes to Cortex, Archive and Gate that keep each in a folder of its own: no
difference is known.

## Where Gate differs from what Akasha expects of an action

Akasha expects Gate to [tell the conversation](../spec/working-together.md#acting)
what waits and what came of it. Until a release of Gate does, Gate on `main`
differs:

- `act` takes no `goes_on`.
- `notify` with the notice `waiting` takes no `language`.
- Gate posts no message of its own for what waits, and changes none, and its
  outcome says nothing of `told`.

Akasha reads an outcome of a conversation without `told` as before: one that
went out as it was waits until later, and any other wakes the secretary to
tell the conversation. No outcome of such a Gate is kept for a run of its
conversation.

**Open.** Release Gate with these, so that the secretary is woken only when
work follows.

## What does iCloud Drive do to a file that two computers changed?

Cortex and Archive report a second version that lies beside the first. A service
can also keep it out of sight or replace the first silently, and then nobody
notices.

**Open.** Try it with two Macs and invented memories before two computers write
one folder. Until then, let one computer write each.

## Can the secretary be kept from erasing?

Cortex and Archive erase when they are asked to, and the confined secretary
may call both. Their skills tell it to ask first. The run refuses
permission for `akasha-cortex erase` and `akasha-archive purge`, but
[Codex does not always ask](confinement.md#what-acp-adapter-delivers), and
whoever can write the folder can delete its files in any case.

**Open.** Whether the backup of the person is enough for the rest.

## Should Akasha read the archive?

The person may correct an archived document in an editor, and nobody
tells the secretary. Adding the archive as a source would. It would also
report every document an agent had just saved.

**Open.** Try it with a small archive and count how many of the reported
changes came from the person.

## When should Akasha hold back?

A subscription has usage limits, and unattended runs spend what the person
may need later in the day. The adapter can read how much is spent for Claude
Code and Codex.

**Open.** The number of runs per day is the only brake so far. Decide how
much to leave for the person after some days of real use.

## Is it enough to ask before an errand starts?

What led to an errand is [only partly known](crew.md#whose-words-led-to-it).
The Gate model could compare each errand with the person's words, as it does
with an action. Such words are there only for what began in a chat.

**Open.** See first what the secretary hands out in real use, and how often
the person is asked without need.

## Is the Triage model good enough?

What it passes over, the secretary never sees. Nobody has measured how often
a small model is wrong here.

**Open.** Run it beside the secretary for some days, let the secretary see
everything, and count what Triage would have skipped although the secretary
did something about it. Decide beforehand how many are acceptable.

## What does forgetting promise?

Every component that keeps text [erases it](../spec/conventions.md#erasing)
when the person asks. None reaches backups, earlier versions at a
synchronizing service, or what the provider of a model keeps. Another
secretary that read the text may have written it down in its own words.

**Open.** Whether one command should ask every component. Today the secretary
carries the request, and the person looks in Akasha.
