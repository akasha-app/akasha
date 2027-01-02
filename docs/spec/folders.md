# Folders and settings

Status: Proposed

Where the components keep what they hold, and how the person tells them
otherwise.

## One directory

`AKASHA_DIR` names the directory of everything, as an absolute path. Unset,
it is `~/.local/share/akasha`. An empty or relative value is an error, never a
fallback. It is the only variable a person sets to say where things are.

Each component has a folder of its own there. The top level is that of the
`akasha` command.

```text
AKASHA_DIR/
├─ config.toml            settings of akasha
├─ .env                   variables for its agents
├─ rules.toml  policy.md  what the person allows
├─ data/                  task, errands, inbox, journal
├─ cache/  local/
├─ cortex/
│  ├─ config.toml
│  └─ data/  cache/
├─ archive/
│  ├─ config.toml
│  └─ data/  cache/  local/
└─ gate/
   ├─ config.toml
   └─ data/  local/
```

| Folder | Holds |
| --- | --- |
| `data` | What cannot be made again. It moves to a new computer |
| `cache` | What can be made again. Deleting it loses only time |
| `local` | What means something on this computer alone: logins, keys, locks, runs under way, answers kept for a repeated request |

A component creates only the folders it uses, readable by their owner alone. It
never writes in the folder of another.

Pointing `AKASHA_DIR` at an empty directory gives a complete and separate
Akasha, for a trial or a test.

What a person may read or write is TOML, except `.env`. What no person does is
JSON or a database.

## Data elsewhere, and references

`cortex/config.toml` and `archive/config.toml` have the same form. Without the
file, or without a key, the component keeps its data in its own `data/` and
reads nothing else.

```toml
data = "~/Shared/Akasha/Cortex"

[references]
private = "/Volumes/Home/Akasha/Cortex"
```

- `data` is the folder the component reads and writes instead of its own
  `data/`. It can lie in a folder that a service synchronizes. It has to
  exist: a folder that is away must not look like an empty one.
- `[references]` names folders that another Cortex or Archive writes. They are
  read where they lie and never changed. One that is not there is passed over
  without an error.

A path is absolute or begins with `~/`, the home directory. A name is of
lowercase letters, digits and `-`. `data` is no name, so that a `data` written
below the table by mistake is noticed. Links followed, no folder named here may
be another one, lie in it or hold it, and none may meet `AKASHA_DIR`, except
that `data` may name the component's own `data/`.

Anything else is an error, and the component then does nothing.
[These examples](config-examples.toml) show what is right and what is wrong.
Every program that reads the files is tested against them.

## What the secretary may touch

| May | What |
| --- | --- |
| Read and write | The data of Cortex, of Archive and of Tasks; the `cache` of Cortex and Archive, without the models installed there; the `local` of Archive |
| Read | The `config.toml` of Akasha, Cortex and Archive; the references; the models; in the run that dreams alone, a [copy of a part of the Journal](akasha.md#dreaming) and the [records of a day](akasha.md#the-diary) |
| Neither | The `.env`, `rules.toml` and `policy.md` of Akasha, the Inbox, the errands, the Journal itself, the reports and the diary, `gate/`, and the `local` of Akasha except for the secretary's own state, which is not that of the agents of Triage and Gate |

It cannot write a `config.toml`, since Akasha opens to it what these files name.

## Between programs

Akasha starts the secretary with an empty home directory. It hands the
components the person's own in `AKASHA_HOME`, which then stands for `~` in the
settings. A person does not set it.
