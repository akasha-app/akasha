# Akasha

Akasha turns an AI agent such as Claude Code, Codex or Pi into a secretary
of one person's own that acts without being asked and grows. This
repository describes the whole; it holds no software. Senses, Cortex and
Archive are tools toward that aim, not the aim.

## How it is built

Each layer holds one thing. Put a fact in the one layer that owns it, and
nowhere else.

| Layer | Holds |
| --- | --- |
| `docs/concept.md` | what Akasha is, for whom, and the principles |
| `docs/spec/` | what the components promise together |
| `docs/adr/` | one decision that binds more than one component, and why |
| `docs/design/` | open questions and where components differ from the spec |
| A component's repository | everything that concerns that component alone |

- Before writing, fixing or reviewing a record, read `docs/adr/README.md`;
  before writing, fixing or reviewing a spec, read `docs/spec/README.md`.
- Before describing what a component does, check its current `main`, in its
  code as well as its documents. When they disagree, follow the code and
  report the difference.
- Changing a promise here does not change a component. List the gap in
  `docs/design/questions.md` and fix it in the component's repository.
- Examples are fictional. Never use real notes, logs or names.

## Language

English for documents and commit messages.

## Commits

Scoped Commits:

```
<scope>: <description>

<why this change is needed>
```

The description starts in lower case, has no trailing period and stays
within 72 characters. The body explains why.

| Scope | Covers |
| --- | --- |
| `docs` | README, concept, open questions and writing conventions |
| `spec` | `docs/spec/` |
| `adr` | `docs/adr/` |
