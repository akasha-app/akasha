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

A person who looks at both opens two pages, one for each Akasha. No page joins
the two, since it would have to hold both.

Cortex and Archive can keep their data in a folder that a service synchronizes,
so several computers of the same life write one record. Akasha and Gate do not:
each computer has its own Inbox, Tasks and Journal, and an account in Gate
belongs on one of them. Otherwise two programs would work on the same message.

## Naming the other record

The computer at home keeps its data where the service carries it, and the one at
work names the same folder as a [reference](../spec/folders.md):

```toml
# at home: cortex/config.toml
data = "~/Shared/Akasha/Cortex"
```

```toml
# at work: cortex/config.toml
[references]
private = "~/Shared/Akasha/Cortex"
```

Cortex and Archive read their own file, so this works without Akasha too.

The confined agent can read these files and never write them. They open folders
to the agent, so an agent that could change them would have any folder opened.
Akasha opens a reference for reading alone, also when it lies inside a folder
the agent may write.

## Using it

The secretary is told nothing about records. Cortex and Archive answer from all
of them, and what comes from another one carries its name in its ID.

- **Recalling** covers every record, and pinned memories of all of them hold.
- **Something wrong or outdated in the other record** gets a memory of the
  secretary's own that corrects it. The original stays. Cortex refuses a change
  to it and says so.
- **Something private that comes up at work**, such as an appointment, is
  remembered at work like everything on that computer, or left to the
  person. Nothing carries it home.
- **Triage** uses every record as clues too.

## Telling others

What `work` reads from `home` is private by its origin, and colleagues are
around. The secretary does not need to know: Akasha asks Cortex itself.

When an action goes out, the [Gate model](gate.md#the-model) gets what every
record holds about it, with the name of the record. Anything in the text
that rests on another record counts as confidential: it passes only when the
person's own words ask for exactly this to be told, and otherwise goes to
the Desk. What comes from the own record is told as far as its
[level](talking.md#what-it-may-tell) allows.

## Where reading carries material

Reading is allowed only where that is acceptable. What `work` reads from
`home` can then also be found

- with the provider of the model at work, under the account used there,
- in the Journal and in the sessions of the agent on that computer,
- in what `work` concludes from it and records for itself.

When something is [erased](../spec/conventions.md#erasing) in
`home`, Cortex and Archive at work no longer find it. These
other places are for `work` to erase. A person who does not want their
private memories with the employer's provider does not add the record.

## What is missing

How iCloud Drive treats these folders was not tried with two real computers:
what it leaves behind when both change one file apart, and what a command sees of
a file that was not downloaded.
