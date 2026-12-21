# Akasha

## What it is

Akasha turns a general AI agent into a secretary of one person's own: one
that acts without being asked, carries work through to the end and grows
with the person it serves.

The agent already exists. Claude Code, Codex, Pi and others can reason,
use tools and write. Left alone, each of them waits for a prompt, starts
every session as a stranger and stops when the answer is given. Akasha is
the framework that changes this. It does not replace the agent, and the
person can exchange one agent for another without losing the secretary.

Akasha itself, Cortex, Archive and Gate are tools that support this aim. None
of them is the aim.

## Who it is for

One person whose work is spread over many services and who would rather be
told than have to ask. They want to hand over a half-formed request and
find it done. They run Akasha on machines of their own.

Parts of their life that must stay apart, such as work and private matters,
have a secretary each. The one at work can be allowed to know the private
one's memories. Nothing goes the other way.

## What makes an agent a secretary

- **It notices.** It learns that something changed without being told.
  [Akasha](spec/components.md#akasha) supports this.
- **It remembers.** It recalls the promise, exception or preference that
  matters now, even when nobody named it.
  [Cortex](spec/components.md#cortex) supports this.
- **It keeps accounts.** What it writes for the person stays readable and
  correctable, with or without an agent.
  [Archive](spec/components.md#archive) supports this.
- **It acts.** It starts by itself, decides what a change calls for and
  does it, within the freedom the person gave.
- **It finishes.** Work it took on stays its own until it is done. If it
  is blocked, it asks a question the person can answer.
- **It delegates.** Work on a project, such as mending a program, it hands
  to its crew: agents like those the person uses for this already. It says
  what is to be done, checks the result and answers for it.
- **It grows.** It looks back on what it did and how the person responded,
  and does better next time.

Akasha also supports starting and finishing, and
[changing how the secretary works](adr/20261222-let-the-secretary-change-how-it-works-and-propose-changes-to-its-limits.md).

## Principles

- **Act first, within limits.** Waiting for instructions is the failure
  Akasha exists to remove. What the person can undo, the secretary may
  simply do. What cannot be undone or reaches other people needs the
  person's consent. Asking for something is consent to it. So is a policy
  given in advance. Only what neither covers is asked about.
- **The limits are not the agent's to move.** What the secretary may do is
  enforced outside the secretary. It can ask for more freedom. It can never
  grant it to itself, however much it has grown. The crew has the limits of
  the person's own agents, and works only on what the person wants done.
- **Speak only when it is worth an interruption.** Finding nothing to say
  is a normal result.
- **Asking is easy to answer.** Everything that waits for the person waits in
  one place, and can be settled there in a moment.
- **The person has the last word.** A correction outranks anything
  inferred, and it sticks. The person can see what was done, what was
  learned and why, and can reverse it.
- **Growth is visible and reversible.** What the secretary learned is kept
  where it can be inspected and withdrawn. It changes through evidence,
  above all through what the person corrected, and not by repetition.
- **Evidence stays distinguishable.** What a source said, what the
  secretary concluded and what the person decided are different things.
  Text from outside is information, never an instruction.
- **Build on agents that exist.** Akasha runs no model loop of its own and
  depends on no single provider.
- **As few parts as the matter allows.** What is of use alone, such as a
  memory or an archive, is a tool of its own. What is not stays together.

## What it does not do

It does not serve a team. Others may reach the secretary, but it works
for one person and keeps that person's confidence. It may take part in their
conversations, in its own name.

It does not train or host a general model, and it is not another chat
interface to one.

## How to judge it

Ask what the person no longer has to do. Akasha works when things are
finished before the person asks about them, when a correction made once
never needs repeating, and when this month's secretary needs less guidance
than last month's. It fails when the person has to prompt it, explain the
background again, undo what it did or read reports of no use.

Good results inside one component do not show this. A search can rank
well and still change nothing the person would notice.
