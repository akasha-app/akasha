# Build Gate into Akasha

Status: Proposed

## Context

Gate ran as a process of its own so that no part of Akasha could read the
keys, and listened on a socket for each role and each run. The person had to
keep two programs running and look after both. With Akasha judging what Gate
does, the two depend on each other for every action, and each would have to
prove to the other who it is.

The one who must not reach the keys is the secretary. It runs in a confined
process of its own, whether Gate and Akasha share theirs or not.

## Decision

Gate is a library, and Akasha runs it inside its own process. Akasha starts and
stops it, passes itself to it as a hook, and manages it on the Desk. Gate gives
Akasha no way to read a key.

Gate stays a component with a repository of its own, knows nothing of Akasha,
and can be run as a program by a person who does not use Akasha. Only one
Gate at a time works on the same data. Akasha's installation no longer brings
that program along.

Akasha answers for Gate at the local address of the Desk, and nowhere else. The
secretary reaches it only through the proxy of its run, which lets it reach what
a run may use and nothing else, and adds a token for that run. The secretary
never sees the token, and it ends with the run. Other agents of the person's
reach Gate through Akasha too, once the person let them in.

## Alternatives considered

- Two processes that exchange keys at each start. It keeps the keys out of
  Akasha's memory, but a program with the person's rights could take part in
  the exchange, and Akasha may ask Gate for any action all the same. A second
  protocol and a second start would have to be looked after for that.
- A Gate for Akasha beside one for other agents. Every service would have to be
  connected twice, and no record would show everything that was done.
- Move Gate's code into Akasha's repository. Gate could then no longer be used
  without Akasha.
- Give the secretary its token. It could hand it on, and nothing would show that
  a call did not come from the run.
- Keep a socket for the runs alone. No other program could take its place, but
  there would be a second way in to look after beside the address.

## Consequences

- The person keeps one program running and manages everything in one place.
- When Akasha stops, Gate stops. Other agents then reach no service, and what
  arrives meanwhile is only fetched later, as far as the service still has it.
- One wall less stands between a flaw in Akasha and the keys. That Akasha's code
  cannot ask for a key prevents mistakes, not an attack from within the process.
- While Akasha is down, another program can take its address and be handed the
  token of a run that is still going. The token is of use only until that run
  ends, and what is asked with it is judged like anything else.
- A fix in Gate reaches the person only with a release of Akasha, and the two
  have to agree on the libraries they share.
- The secretary must be unable to reach Gate's data, to run Gate itself, and to
  reach it past the proxy. The confinement carries this alone.
