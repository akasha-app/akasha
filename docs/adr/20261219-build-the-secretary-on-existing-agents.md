# Build the secretary on existing agents

Status: Proposed

## Context

Claude Code, Codex, Pi and others already reason, use tools and improve
quickly. None of them starts by itself, remembers across sessions or grows
with one person. People also change which of them they prefer.

## Decision

Akasha adds what an existing agent lacks to become a secretary. It does
not run a model loop of its own, and the agent underneath can be
exchanged.

## Alternatives considered

- Write an agent for the purpose. It would spend most of its effort
  catching up with agents that already exist, and tie the secretary to the
  models it supports.
- Build on one agent only. Deeper integration would come sooner, but the
  secretary would be lost with a change of agent or provider.

## Consequences

- What makes the secretary itself must live outside the agent and its
  sessions.
- Akasha can rely only on what the supported agents have in common, or
  needs an adapter for each.
- Improvements in the agents reach the secretary without work in Akasha.
