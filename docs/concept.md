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

Senses, Task, Cortex, Archive and Gate are tools that support this aim.
None of them is the aim.

## Who it is for

One person whose work is spread over many services and who would rather be
told than have to ask. They want to hand over a half-formed request and
find it done. They run Akasha on machines of their own.

## What makes an agent a secretary

- **It notices.** It learns that something changed without being told.
  [Senses](spec/components.md#senses) supports this.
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
- **It grows.** It looks back on what it did and how the person responded,
  and does better next time.

[Reflex](spec/components.md#reflex) supports starting and
[Task](spec/components.md#task) finishing. Growth is among the
[open questions](design/questions.md), and so is part of the limits on
acting.

## Principles

- **Act first, within limits.** Waiting for instructions is the failure
  Akasha exists to remove. What the person can undo, the secretary may
  simply do. What cannot be undone or reaches other people needs the
  person's consent, given in advance or asked for at the time.
- **The limits are not the agent's to move.** What the secretary may do is
  enforced outside the model. It can ask for more freedom. It can never
  grant it to itself, however much it has grown.
- **Speak only when it is worth an interruption.** Finding nothing to say
  is a normal result.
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
- **Small tools, each useful alone.** A component does one job through a
  local command. A person can adopt one without the rest.

## What it does not do

It does not serve a team. Others may reach the secretary, but it works
for one person and keeps that person's confidence.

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
