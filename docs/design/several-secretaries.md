# Several secretaries

Discussion draft. How work and private life stay apart while the secretary
at work knows the person.

## The arrangement

The example has two secretaries, `home` and `work`. What belongs to the
employer may not reach the person's own computers. What the person prefers
and plans should be known at work.

```mermaid
flowchart LR
  subgraph home["The person's computers"]
    ha["Akasha, Gate"]
    hm[("Cortex, Archive<br>of home")]
    ha <--> hm
  end
  subgraph work["The computer at work"]
    wa["Akasha, Gate"]
    wm[("Cortex, Archive<br>of work")]
    wa <--> wm
  end
  hm -->|read only| wa
```

There is no arrow back. Work material stays away from `home` because it is
never put where `home` could read it, not because a secretary holds back.

## What each secretary has alone

| Its own | Because |
| --- | --- |
| Akasha: Inbox, Tasks, Journal, Desk, limits | They hold the material of its computer |
| Gate with its accounts | An account connected twice would be answered twice, and what arrives would be in both places |
| Cortex and Archive | Only it writes there |
| The login of its agent | It belongs to whoever pays for it |

A person who looks at both opens two pages, one for each Akasha. Each shows
the name of its secretary at the top, in the notices it sends and in the
Journal, so that an answer is not given to the wrong one. No page joins the
two, since it would have to hold both.

A secretary can live on several computers through the folders with which
Cortex and Archive share what they hold. Akasha and Gate run on one of them.
Otherwise two programs would work on the same message.

## Naming the other record

Which records a secretary may read is written once, in `records.json` in the
[data root](../spec/conventions.md#one-data-root):

```json
{
  "version": 1,
  "name": "work",
  "read": {
    "home": {
      "cortex": "/home/me/Shared/home/cortex",
      "archive": "/home/me/Shared/home/archive"
    }
  }
}
```

Cortex names the folder through which `home` shares its memories, Archive
the folder of its documents. Every command finds the file there, whether
Akasha started it or the person did.

The confined agent can read the file and never write it. It opens folders
to the agent, so an agent that could change it would have any folder opened.
For the same reason Akasha does not ask Cortex or Archive which folders they
read: the agent can write to what they keep.

Akasha opens the named folders for reading alone, also when they lie inside
a folder the agent may write. It refuses a record that lies inside the data
root or holds it, since one of the two promises would then be broken.

## Using it

- **Recalling** asks both records. An answer names the record with
  everything that comes from the other one, and pinned memories of both hold.
- **Where they disagree**, its own record wins. What the person decided
  about work, they told the secretary at work.
- **Correcting the other record** is not possible from here. The secretary
  says so, and the person tells the other one.
- **Something private that comes up at work**, such as an appointment, is
  remembered at work like everything on that computer, or left to the
  person. Nothing carries it home.
- **Triage** uses both records as clues too.

## Telling others

What `work` reads from `home` is private by its origin, and colleagues are
around. The secretary always looks, and only then decides whether to say it.

When an action goes out, the [Gate model](gate.md#the-model) gets what both
records hold about it, with the name of the record. Anything in the text
that rests on another record counts as confidential: it passes only when the
person's own words ask for exactly this to be told, and otherwise goes to
the Desk. The same holds for what the own record marks as confidential.

## Where reading carries material

Reading is allowed only where that is acceptable. What `work` reads from
`home` can then also be found

- with the provider of the model at work, under the account used there,
- in the Journal and in the sessions of the agent on that computer,
- in what `work` concludes from it and records for itself.

When something is [erased](questions.md#what-does-forgetting-promise) in
`home`, Cortex and Archive at work drop it with the next reading. These
other places are for `work` to erase. A person who does not want their
private memories with the employer's provider does not add the record.

## What is missing

| Component | Missing |
| --- | --- |
| Cortex | Taking in a shared folder without offering anything there, kept apart from its own memories and named in answers. An erasure from that folder has to take effect here |
| Archive | Searching a further archive with its index and its vectors below its own root, without writing `Browse/`, moves or repairs there |
| Both | Reading `records.json`, and refusing a change that names something in another record |
| Akasha | Opening the named folders for reading alone, and protecting the file |
