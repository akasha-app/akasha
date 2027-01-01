# Let the person decide which accounts to believe about their tools

Status: Proposed.

## Context

Gate knows what a tool does only where somebody wrote code for its service.
Through a server of tools, any service can be connected without such code. What
its tools do, and what they are done to, Gate then hardly knows. The server says
of each whether it only reads, and nobody checks that.

What nobody knows is never taken for harmless, so the person was asked about
each such call, and no rule could end that. Work with such a service then meant
a question for every search, and a person who is asked that often stops looking
at what they answer.

## Decision

The person decides for each account whether what its service says of its tools is
believed. Where it is, a tool that is said to only read passes without a
question. Where nothing was decided, it is not believed.

What a service says is never taken for a fact. It is shown as the word of the
service, what Gate knows counts before it, and every rule of the person's holds
against it.

Where nobody knows what a tool is done to, the person can allow the tool itself,
so many times a day. Such a rule ends where the target becomes known.

## Alternatives considered

- Believe every service that was connected, since the person chose it. Choosing a
  service for its use says nothing about the care with which it describes its
  tools, and the person would not learn that they vouch for it.
- Believe none, and have a rule written for each tool that reads. The person
  would repeat by hand what the service says, for dozens of tools, and would not
  check it either.
- Let a model judge tools nobody knows. It sees the same words of the service and
  would only make them look like a finding.
- Allow a tool without a number a day. Nothing would then end what a misled run
  does with it.

## Consequences

- A service can be used through its server of tools without a question for each
  search.
- A service that is believed and says something false changes things without a
  question, and so does one that changes its mind later. The record of Gate shows
  what was called.
- A tool that is allowed without a target reaches everything it can reach there.
  The person has to be told so where they allow it.
- Another account under the same name has to be decided on anew.
