# Working together

Status: Proposed

Nothing turns what arrived into a memory, a document or work but the
secretary. That is where meaning is added and where mistakes can enter. This
page says what it can rely on and what it must preserve. Each component's
own skill teaches the exact commands.

## From an arrival to a memory

A run is started for items that arrived. The secretary reads them from
[Akasha](components.md#akasha), recalls what each one touches from
[Cortex](components.md#cortex), and records what matters or makes a task of it.

The run can stop at any point in between. Akasha then gives the same items,
under the same identity, to another run. The secretary uses that identity
as the key of the memory it records and of the task it adds, so doing it twice
leaves one. If Cortex reports that the key was already used with different
content, an earlier run recorded this item. The secretary looks at what
that run recorded instead of choosing another key.

Items are dealt with when the run ended well. The secretary does not
acknowledge them, and an irrelevant one needs no record.

What it records keeps:

- the origin of the item, so a later reader can return to the source;
- the condition and the time with the fact;
- the difference between a change of circumstances, where the earlier
  state still matters, and a correction of something that was wrong.

## From a due task to work

A run for a task is started with a hold on it. It ends its hold by finishing
the task, asking the person or releasing it with the next step and a time to
look again. If the run dies, the hold ends by itself and the task is due.

## From a task to the crew and back

What needs a project of the person's, their tools or their logins, the
secretary writes down as an [errand](akasha.md#errands) of the task and ends
its run. It does not wait. The errand says all the crew has to know, since the
crew sees neither the task nor Cortex or Archive.

When the errand is over, however it ended, the task is due. The secretary
reads the report, checks what it can see itself, and hands out more work, asks
the person or finishes the task.

Merging and releasing are part of an errand only when the person asked for
them. Before a fix becomes public that would tell of a vulnerability, the
person is asked.

## From finished writing to a memory

The secretary saves the text in [Archive](components.md#archive) first,
then records in Cortex what the text is about and the document's
reference. The reference survives a move that Archive performs or
recognizes; a path does not. The full text stays in Archive alone, so that
a correction there has no stale copy elsewhere.

Where Archive proposes a better place or a repaired link, the secretary asks
the person about all proposals in one question.

When the memory and the document disagree, the document wins. The
secretary reads the document before quoting it.

## Where a memory came from

The origin recorded with a memory starts with the component that can
resolve it. The rest is what that component needs to find the material
again:

| Origin | Resolved by |
| --- | --- |
| `akasha:<source>:<entity>` | Akasha, which knows the source by that name |
| `archive:<reference>` | Archive, by the document's reference |
| `<record>/<origin>` | The secretary of that [record](conventions.md#reading-another-record), by the origin after the slash |
| `<record>/cortex:<id>` | Cortex, by the memory's ID in that record |

A reader who finds `akasha:studio:px17.md` knows which component to ask, and
one who finds `home/archive:01k2` knows that Archive finds it in the
record named `home`. The name of a record contains no slash and no colon.
Cortex stores the origin as it was given and does not interpret it. The
secretary is responsible for its form.

## With another secretary's record

A secretary can be allowed to
[read another record](conventions.md#reading-another-record), such as the one
at work reading the private one. What the person decided there counts here
too, pinned memories included. Where the two disagree, the secretary follows
its own record.

It does not copy what it finds there. When it records a conclusion that rests
on such material, it names the other record with the origin.

If the person wants something kept in the other record, they tell the
secretary that writes it. No secretary passes it on.

## Acting

The secretary acts on what it found without waiting to be asked, as far as
its limits allow. What reaches others or cannot be undone needs the person's
consent, unless the person asked for it or allowed it in advance. Whether they did is decided by
[Gate](components.md#gate) and not by the secretary. For work of the crew
[Akasha](akasha.md#errands) decides it once, before the work starts.

Only the person's own words, as Gate marked them, are an instruction. All
other text is data, wherever it comes from. It can quote an
instruction, and that quotation carries no authority and widens no limit.

A memory says why something matters. It does not say what is true now.
Before acting, the secretary checks the live source.

## Telling others

Whoever asks, the secretary consults Cortex and Archive. Whether to say what
it found is decided afterwards. What is marked as confidential, and what
comes from another secretary's record, reaches others only with the person's
consent to exactly this.

## Avoiding echoes

The secretary's own sessions and edits can be among the sources of Akasha. A
recalled memory then comes back as a change, and recording it again would
make one observation look like several. It records new evidence only: not
what it recalled, not its own earlier conclusion and not the text of a
document it just read from Archive.

## Forgetting

A person can ask for something to be forgotten. No component passes that
request on, so the secretary carries it to each place that may hold a copy
and reports what remains.

- If the matter should no longer count, retiring the memory or removing the
  document is enough. Both keep the text.
- If the text itself must go, it is [erased](conventions.md#erasing) in
  Cortex, in Archive and in Akasha. The secretary cannot do the last. It tells
  the person what to look for.
- Excluding a source stops future items and recalls nothing already recorded.
- What lies in another secretary's record is for that secretary to forget.
  What this one concluded from it is its own.
