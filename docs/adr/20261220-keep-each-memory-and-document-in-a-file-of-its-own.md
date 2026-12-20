# Keep each memory and each document in a file of its own

Status: Accepted

## Context

A person works on several computers. At work, the secretary should know what the
person keeps at home, and what it learns there must stay there. A service that
synchronizes folders already carries files between the computers. A database in
such a folder can be damaged and is replaced whole, so memories were carried as
a file of changes for each computer, beside a database on each. The same memory
then existed in several places, and none of them alone said what was true.

## Decision

What Cortex and Archive keep is a folder in which every memory and every
document is one file. That folder is the only truth. Every computer that may
write it works on these files, and every computer that may only read it reads
them where they lie. A database is made from them and can be deleted.

## Alternatives considered

- A database on one computer and a copy of it for the others. The copy is always
  old, has to be published, and nobody but its one writer can correct anything.
- A file of changes for each computer. No one file says what is true, and the
  past of every computer has to be read to find out.
- One file for everything. Two computers that write before the service has
  synchronized replace each other's version of all of it.

## Consequences

- A folder can be put where a service synchronizes it, or read from another
  computer, without exporting anything.
- Two computers that change the same memory or document apart leave two versions
  of that one file. The component reports them instead of choosing.
- A change of several files can arrive in parts, so a reader has to bear with a
  link to something that is not there yet.
- A folder that is not downloaded cannot be recalled from.
