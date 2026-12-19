# Akasha

Akasha turns an AI agent such as Claude Code, Codex or Pi into a secretary
of your own: one that acts without being asked, finishes what it takes on
and grows with you.

**Draft.** This repository describes Akasha as a whole. It holds no
software. The tools that support the secretary live in their own
repositories, and each can be used alone.

| Component | Answers | State |
| --- | --- | --- |
| Senses | What changed since I last looked? | [Experimental](https://github.com/akasha-app/akasha-senses) |
| Cortex | What do I know that matters here? | [Experimental](https://github.com/akasha-app/akasha-cortex) |
| Archive | Where is the text we finished? | [Experimental](https://github.com/akasha-app/akasha-archive) |
| Task | What is still open, and when do I look again? | [First version](https://github.com/akasha-app/akasha-task) |
| Reflex | None; it starts the agent when something waits | Proposed |
| Gate | May I do this outside, and what came of it? | First version, not published |

The secretary asks these questions, decides what the answers mean and acts
within the limits its person set. How it starts and stays with its
work is [proposed](docs/design/starting-and-finishing.md), and so is how the
person [talks with it](docs/design/talking.md). Its limits rest on
[Gate](docs/design/gate.md) and on
[confining the agent](docs/design/confinement.md). How it grows is
[open](docs/design/questions.md).

## One change, start to finish

A fictional print studio normally proofs on blue paper. Proof PX-17 was
promised to a gallery, and its coated stock needs a night to dry. This is
what Akasha aims for. Nobody has asked the secretary anything.

1. **Notice.** The studio's notes now say that pickup moves a day
   earlier. Senses reports the lines that differ.
2. **Remember.** The secretary asks Cortex about PX-17. Cortex returns
   the promise and, through a link, the drying time.
3. **Act.** The proof would not dry in time. The studio's own print
   schedule can be changed back, so the secretary moves the coating to
   today. Writing to the gallery reaches someone else, so it prepares the
   message and asks the person to approve it.
4. **Finish.** The person approves. The secretary sends the message,
   follows up until the gallery confirms and records the new time in
   Cortex.
5. **Keep.** It writes a short account and saves it in Archive, where the
   person can read and correct it months later.
6. **Grow.** The person had shortened the message before approving it.
   Looking back, the secretary remembers that this gallery gets short
   messages. The next one needs no editing.

## Read more

- [Concept](docs/concept.md): the purpose, who it is for and the
  principles behind it.
- [Overview](docs/design/overview.md): every part on one page, as currently
  proposed.
- [Components](docs/spec/components.md): what each one is responsible for
  and what it leaves to others.
- [Working together](docs/spec/working-together.md): how the secretary carries
  material from one component to the next.
- [Conventions](docs/spec/conventions.md): what callers can expect of
  every component.
- [Decisions](docs/adr/README.md) and
  [open questions](docs/design/questions.md).
