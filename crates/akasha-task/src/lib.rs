//! Open work that a person and their secretary share.

mod calls;
mod content;
mod elsewhere;
mod error;
mod github;
mod linear;
mod list;
mod request;
mod root;
mod schedule;
mod store;
mod task;
mod text;
mod tracker;

pub use calls::*;
pub use elsewhere::*;
pub use error::*;
pub use github::*;
pub use linear::*;
pub use list::*;
pub use request::*;
pub use text::*;
pub use tracker::*;

pub const HELP: &str = "\
Keep open work where you and your secretary both find it.

usage: akasha task <operation> [<argument>...] [--<option> <value>...]
       akasha task <operation> - < request.json

Look:
  list                     open tasks, what needs attention first
                           [--state due|asking|held|later|parked|done|dropped|all] [--limit N]
                           [--unread] only those with a report nobody read
                           [--untold] only those with a report nobody told in its flow
                           [--unanswered] only those with a question nobody answered
  due                      what is due now, and when the next task comes up
  show TASK                one task and its history [--log N]

Write down:
  add TITLE                --why TEXT --next TEXT, or --brief
                           [--waits-for TEXT] [--at TIME] [--every RULE] [--zone ZONE]
                           [--until TIME --because TEXT] until when an answer is of use
                           [--flow FLOW] where its reports are told
  edit TASK                [--title TEXT] [--why TEXT] [--next TEXT] [--waits-for TEXT]
                           [--at TIME] [--every RULE|once] [--zone ZONE] [--hold HOLD]
                           [--until TIME|never] [--because TEXT]
                           [--stage not_started|in_progress] where its item is on a board
  comment TASK TEXT        add to what is said about it

Work:
  hold TASK --until TIME   take it, or with --hold HOLD keep it longer
  release TASK --hold HOLD give it back [--next TEXT] [--waits-for TEXT] [--at TIME]
                           [--until TIME|never] [--because TEXT]
  ask TASK QUESTION        let it wait for the person [--hold HOLD] [--next TEXT] [--at TIME]
                           [--until TIME|never] [--because TEXT]
                           parts to answer one by one are given as JSON
  answer TASK ANSWER       answer its question [--part N] only that part of it
  done TASK                finish it, or this occurrence of it [--hold HOLD]
                           [--report TEXT] what came of it, for the person to read
                           [--until TIME --because TEXT] until when reading it is of use
  read REPORT              the person read a report, such as 12.5
  told TASK                its reports were told in the flow it came from, or
                           those up to a report, such as 12.5
                           [--unreached] they could not be, and wait to be read
  drop TASK               give it up
  reopen TASK              take back done or drop [--next TEXT] [--at TIME]

TASK is 12 to read and 12@3, as shown, to change.
TIME is 2026-12-21T09:00, 2026-12-21, +30m, +3d, now or never.
RULE is day, 2 weeks, month, year or mon,thu and starts at --at.
Every change also takes --note TEXT, --by NAME and --key KEY.
Answers are JSON. Add --text to read them yourself.";
