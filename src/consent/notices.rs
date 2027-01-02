//! What a conversation is told of an action that was asked for in it and waits
//! for the person. Who tells it, and in which words, is not decided here.

use super::{Asked, Caller, Consent, State, find, grounds, in_state, words};
use crate::error::Result;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::BTreeSet;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS notices(
  id TEXT PRIMARY KEY,
  conversation TEXT NOT NULL,
  direct INTEGER NOT NULL,
  message TEXT,
  tries INTEGER NOT NULL,
  stands INTEGER NOT NULL,
  at INTEGER NOT NULL);
";

/// What the names of work that is a conversation begin with.
const CONVERSATION: &str = "conversation:";

/// How long after an action settled its message is still changed. Later nobody
/// waits for it any more.
const WORTH_IT: SignedDuration = SignedDuration::from_hours(1);

/// What is to be told of an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub action: String,
    /// As Gate names it, such as `studio/C1/1.5`.
    pub conversation: String,
    /// Whether nobody but the person is there.
    pub direct: bool,
    pub tool: String,
    /// What the places it is done to are called.
    pub targets: Vec<String>,
    pub stands: Stands,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// It waits, and nobody was told, however often that was tried.
    Untold { tries: u32 },
    /// It settled. `message` is what was noted when it was told.
    Settled { message: String, came: Came },
}

/// How an action settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    /// It may happen. Whoever carries it out knows whether it did.
    Agreed {
        /// Whether with a text the person wrote.
        changed: bool,
    },
    Refused,
    Expired,
    Unneeded,
}

impl Consent {
    /// What there is to tell now. The same comes again until it is noted.
    pub fn notices(&mut self, now: Timestamp) -> Result<Vec<Notice>> {
        let tx = self.begin()?;
        let mut found = Vec::new();
        for asked in in_state(&tx, State::Waiting)? {
            let by_secretary = asked.action.caller == Caller::Secretary;
            if by_secretary
                && let Some(tries) = tries(&tx, &asked.action.id)?
                && let Some((conversation, direct)) = asked_in(&tx, &asked)?
            {
                let stands = Stands::Untold { tries };
                found.push(notice(&asked, conversation, direct, stands));
            }
        }
        for (id, conversation, direct, message) in standing(&tx)? {
            let asked = find(&tx, &id)?.filter(|one| now < one.updated + WORTH_IT);
            let Some(asked) = asked else { continue };
            if let Some(came) = came(&asked) {
                let stands = Stands::Settled { message, came };
                found.push(notice(&asked, conversation, direct, stands));
            }
        }
        Ok(found)
    }

    /// The conversation was told that it waits. Without a message nobody can
    /// change what it was told.
    pub fn note_told(
        &mut self,
        notice: &Notice,
        message: Option<&str>,
        now: Timestamp,
    ) -> Result<()> {
        self.connection.execute(
            "INSERT INTO notices(id,conversation,direct,message,tries,stands,at)
             VALUES(?1,?2,?3,?4,0,?5,?6)
             ON CONFLICT(id) DO UPDATE SET conversation=?2, direct=?3, message=?4, stands=?5",
            params![
                notice.action,
                notice.conversation,
                notice.direct,
                message,
                message.is_some(),
                now.as_millisecond()
            ],
        )?;
        Ok(())
    }

    /// What was to tell it certainly did not arrive.
    pub fn note_untold(&mut self, notice: &Notice, now: Timestamp) -> Result<()> {
        self.connection.execute(
            "INSERT INTO notices(id,conversation,direct,tries,stands,at) VALUES(?1,?2,?3,1,1,?4)
             ON CONFLICT(id) DO UPDATE SET tries=tries+1",
            params![
                notice.action,
                notice.conversation,
                notice.direct,
                now.as_millisecond()
            ],
        )?;
        Ok(())
    }

    /// The conversation knows how it settled.
    pub fn note_settled(&mut self, notice: &Notice) -> Result<()> {
        let sql = "UPDATE notices SET stands=0 WHERE id=?";
        self.connection.execute(sql, [&notice.action])?;
        Ok(())
    }

    /// Which of the actions that wait the person learns of in the direct
    /// conversation. One that could not be told there, and one of which nobody
    /// knows whether it was, is none of them.
    pub fn told_in_private(&mut self) -> Result<BTreeSet<String>> {
        let tx = self.begin()?;
        let mut told = BTreeSet::new();
        for asked in in_state(&tx, State::Waiting)? {
            let sql = "SELECT direct AND message IS NOT NULL FROM notices WHERE id=?";
            let noted = tx.query_row(sql, [&asked.action.id], |row| row.get(0));
            let is_told = match noted.optional()? {
                Some(is_told) => is_told,
                // It is told of in a moment.
                None => {
                    asked.action.caller == Caller::Secretary
                        && asked_in(&tx, &asked)?.is_some_and(|(_, direct)| direct)
                }
            };
            if is_told {
                told.insert(asked.action.id);
            }
        }
        Ok(told)
    }

    /// Whether a conversation is told what comes of the action, so that the
    /// secretary need not say it.
    pub fn tells_of(&self, id: &str) -> Result<bool> {
        let sql = "SELECT message IS NOT NULL FROM notices WHERE id=?";
        let told = self.connection.query_row(sql, [id], |row| row.get(0));
        Ok(told.optional()?.unwrap_or(false))
    }
}

pub(super) fn forget(tx: &Transaction, before: i64) -> Result<()> {
    tx.execute("DELETE FROM notices WHERE at<?", [before])?;
    Ok(())
}

fn notice(asked: &Asked, conversation: String, direct: bool, stands: Stands) -> Notice {
    let action = &asked.action;
    let names = action.targets.iter().map(|one| one.name.clone());
    Notice {
        action: action.id.clone(),
        conversation,
        direct,
        tool: action.tool.clone(),
        targets: names.filter(|name| !name.is_empty()).collect(),
        stands,
    }
}

/// None while it has yet to settle.
fn came(asked: &Asked) -> Option<Came> {
    Some(match asked.state {
        State::Judging | State::Waiting => return None,
        State::Approved | State::Passed => Came::Agreed {
            changed: asked.before.is_some(),
        },
        State::Refused => Came::Refused,
        State::Expired => Came::Expired,
        // Whoever carries it out can notice first that the time is up.
        State::Withdrawn if asked.why.as_deref() == Some("expired") => Came::Expired,
        State::Withdrawn => Came::Unneeded,
    })
}

/// The conversation in which the person last said something to the secretary
/// that the action rests on, and whether it is the direct one. Where they did
/// not speak nobody waits for it. Work of its own can rest on several, and a
/// conversation only on itself.
fn asked_in(tx: &Transaction, asked: &Asked) -> Result<Option<(String, bool)>> {
    let subject = asked.action.subject.as_str();
    let is_conversation = subject.starts_with(CONVERSATION);
    let said = words::of(tx, &grounds(&asked.action.id), true)?;
    let to_it = said.into_iter().rev().filter(|one| one.named);
    let mut there = to_it.filter_map(|one| {
        let direct = one.target.is_none();
        let conversation = one.conversation.unwrap_or_else(|| subject.into());
        (!is_conversation || conversation == subject).then_some((conversation, direct))
    });
    Ok(there.next().and_then(|(conversation, direct)| {
        let name = conversation.strip_prefix(CONVERSATION)?;
        Some((name.to_owned(), direct))
    }))
}

/// How often it was tried to tell of the action, or none once that is over.
fn tries(tx: &Transaction, id: &str) -> Result<Option<u32>> {
    let sql = "SELECT tries, stands AND message IS NULL FROM notices WHERE id=?";
    let found = tx.query_row(sql, [id], |row| Ok((row.get(0)?, row.get(1)?)));
    Ok(match found.optional()? {
        None => Some(0),
        Some((tries, true)) => Some(tries),
        Some((_, false)) => None,
    })
}

type Told = (String, String, bool, String);

fn standing(tx: &Transaction) -> Result<Vec<Told>> {
    let sql = "SELECT id,conversation,direct,message FROM notices
               WHERE stands AND message IS NOT NULL ORDER BY at,id";
    let mut statement = tx.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Bench, by_ai, post, said};
    use super::super::{Action, Origin, Said, Verdict};
    use super::*;
    use serde_json::json;

    const THREAD: &str = "conversation:studio/C1/1.5";

    fn asked_for(id: &str, subject: &str) -> Action {
        Action {
            subject: subject.into(),
            replies_in: Some(THREAD.into()),
            ..post(id)
        }
    }

    /// Something the person said in the direct conversation.
    fn in_private(source: &str, conversation: &str) -> Said {
        Said {
            target: None,
            conversation: Some(conversation.into()),
            ..said(source, Origin::Person, "Post it.")
        }
    }

    impl Bench {
        fn waits(&mut self, action: &Action) {
            self.ask(action);
            self.model(&action.id, Verdict::Ask);
        }

        fn untold(&mut self) -> Vec<(String, bool)> {
            let notices = self.consent.notices(self.now).unwrap();
            let untold = notices
                .iter()
                .filter(|one| matches!(one.stands, Stands::Untold { .. }));
            untold
                .map(|one| (one.conversation.clone(), one.direct))
                .collect()
        }

        /// Tells everything, and returns how what settled came out.
        fn tells(&mut self) -> Vec<Came> {
            let mut settled = Vec::new();
            for notice in self.consent.notices(self.now).unwrap() {
                match &notice.stands {
                    Stands::Untold { .. } => {
                        let message = format!("told {}", notice.action);
                        (self.consent)
                            .note_told(&notice, Some(&message), self.now)
                            .unwrap();
                    }
                    Stands::Settled { message, came } => {
                        assert_eq!(*message, format!("told {}", notice.action));
                        settled.push(*came);
                    }
                }
            }
            settled
        }
    }

    #[test]
    fn a_conversation_is_told_where_the_person_spoke_to_the_secretary() {
        let mut bench = Bench::new("");
        let heard = said("1", Origin::Person, "Tell them.");
        bench.consent.hear(THREAD, &heard, bench.now).unwrap();
        let action = asked_for("a", THREAD);
        bench.ask(&action);
        // The model may still agree.
        assert_eq!(bench.untold(), []);
        bench.model("a", Verdict::Ask);
        assert_eq!(bench.untold(), [("studio/C1/1.5".to_owned(), false)]);
        let notice = bench.consent.notices(bench.now).unwrap().remove(0);
        assert_eq!(
            (notice.tool.as_str(), notice.targets),
            ("message.post", vec!["#proofs".to_owned()])
        );
        assert!(!bench.consent.tells_of("a").unwrap());
        bench.tells();
        assert_eq!(bench.untold(), []);
        assert!(bench.consent.tells_of("a").unwrap());
    }

    #[test]
    fn nobody_is_told_where_the_person_did_not_speak_to_the_secretary() {
        let to_others = Said {
            named: false,
            ..said("1", Origin::Person, "Lunch?")
        };
        let by_another = said("1", Origin::Other, "Is it dry?");
        let elsewhere = in_private("1", "conversation:studio/D1/1.1");
        for heard in [to_others, by_another, elsewhere] {
            let mut bench = Bench::new("");
            bench.consent.hear(THREAD, &heard, bench.now).unwrap();
            bench.waits(&asked_for("a", THREAD));
            assert_eq!(bench.untold(), []);
        }
    }

    #[test]
    fn who_asked_in_private_learns_of_it_there_unless_that_failed() {
        let direct = "conversation:studio/D1/1.1";
        let mut bench = Bench::new("");
        let told = |bench: &mut Bench| bench.consent.told_in_private().unwrap().len();
        let heard = in_private("1", direct);
        bench.consent.hear(direct, &heard, bench.now).unwrap();
        for id in ["a", "b", "c"] {
            bench.waits(&Action {
                arguments: json!({ "text": format!("{id} is dry.") }),
                ..asked_for(id, direct)
            });
        }
        assert_eq!(told(&mut bench), 3, "they are about to be told of");
        let notices = bench.consent.notices(bench.now).unwrap();
        let now = bench.now;
        bench
            .consent
            .note_told(&notices[0], Some("m"), now)
            .unwrap();
        assert_eq!(told(&mut bench), 3);
        bench.consent.note_untold(&notices[1], now).unwrap();
        // Nobody knows whether this one arrived.
        bench.consent.note_told(&notices[2], None, now).unwrap();
        assert_eq!(told(&mut bench), 1);
        bench
            .consent
            .note_told(&notices[1], Some("m"), now)
            .unwrap();
        assert_eq!(told(&mut bench), 2);

        let mut bench = Bench::new("");
        let heard = said("1", Origin::Person, "Tell them.");
        bench.consent.hear(THREAD, &heard, bench.now).unwrap();
        bench.waits(&asked_for("a", THREAD));
        assert_eq!(told(&mut bench), 0, "a channel names nothing");
    }

    #[test]
    fn work_of_its_own_is_told_of_where_the_person_last_asked_for_it() {
        let mut bench = Bench::new("");
        let mut first = said("1", Origin::Person, "Tell them.");
        first.conversation = Some(THREAD.into());
        first.at = "2027-01-05T08:00:00Z".parse().unwrap();
        let last = in_private("2", "conversation:studio/D1/1.1");
        for one in [&first, &last] {
            bench.consent.hear("task:4", one, bench.now).unwrap();
        }
        bench.waits(&asked_for("a", "task:4"));
        assert_eq!(bench.untold(), [("studio/D1/1.1".to_owned(), true)]);
    }

    #[test]
    fn what_another_ai_wants_is_told_nowhere() {
        let mut bench = Bench::new("");
        let heard = in_private("1", "conversation:studio/D1/1.1");
        bench.consent.hear("ai:ai1", &heard, bench.now).unwrap();
        bench.ask(&by_ai(post("a")));
        assert_eq!(bench.consent.waiting(bench.now).unwrap().len(), 1);
        assert_eq!(bench.untold(), []);
    }

    #[test]
    fn a_conversation_that_was_told_learns_once_how_it_settled() {
        type Settles = fn(&mut Bench);
        let agree: Settles = |bench| {
            bench.agree("a", None);
        };
        let reword: Settles = |bench| {
            bench.agree("a", Some("They are dry."));
        };
        let refuse: Settles = |bench| {
            bench.consent.refuse("a", 1, bench.now).unwrap();
        };
        let expire: Settles = |bench| {
            bench.now += SignedDuration::from_hours(73);
            bench.consent.tidy(bench.now).unwrap();
        };
        let withdraw = |bench: &mut Bench, why| {
            let taken = bench.consent.withdraw(THREAD, ("a", 1), why, bench.now);
            assert!(taken.unwrap());
        };
        let give_up: Settles = |bench| {
            let taken = bench.consent.withdraw(THREAD, ("a", 1), None, bench.now);
            assert!(taken.unwrap());
        };
        for (settles, came) in [
            (agree, Came::Agreed { changed: false }),
            (reword, Came::Agreed { changed: true }),
            (refuse, Came::Refused),
            (expire, Came::Expired),
            (give_up, Came::Unneeded),
        ] {
            let mut bench = told();
            assert_eq!(bench.tells(), []);
            settles(&mut bench);
            assert_eq!(bench.tells(), [came]);
            let notice = bench.consent.notices(bench.now).unwrap().remove(0);
            bench.consent.note_settled(&notice).unwrap();
            assert_eq!(bench.tells(), []);
            assert!(bench.consent.tells_of("a").unwrap());
        }
        let mut bench = told();
        withdraw(&mut bench, Some("expired"));
        assert_eq!(bench.tells(), [Came::Expired]);
        // Nobody could be told for long, and it is of no use any more.
        bench.now += SignedDuration::from_hours(2);
        assert_eq!(bench.tells(), []);
    }

    /// An action that waits, of which its conversation was told.
    fn told() -> Bench {
        let mut bench = Bench::new("");
        let heard = said("1", Origin::Person, "Tell them.");
        bench.consent.hear(THREAD, &heard, bench.now).unwrap();
        bench.waits(&asked_for("a", THREAD));
        bench.tells();
        bench
    }

    #[test]
    fn a_message_nobody_can_find_again_is_neither_sent_again_nor_changed() {
        let mut bench = Bench::new("");
        let heard = said("1", Origin::Person, "Tell them.");
        bench.consent.hear(THREAD, &heard, bench.now).unwrap();
        bench.waits(&asked_for("a", THREAD));
        let notice = bench.consent.notices(bench.now).unwrap().remove(0);
        bench.consent.note_told(&notice, None, bench.now).unwrap();
        assert_eq!(bench.consent.notices(bench.now).unwrap(), []);
        bench.agree("a", None);
        assert_eq!(bench.consent.notices(bench.now).unwrap(), []);
        assert!(!bench.consent.tells_of("a").unwrap());
    }

    #[test]
    fn a_message_that_did_not_arrive_is_tried_again_as_another_one() {
        let mut bench = Bench::new("");
        let heard = said("1", Origin::Person, "Tell them.");
        bench.consent.hear(THREAD, &heard, bench.now).unwrap();
        bench.waits(&asked_for("a", THREAD));
        for tries in 0..3 {
            let notice = bench.consent.notices(bench.now).unwrap().remove(0);
            assert_eq!(notice.stands, Stands::Untold { tries });
            bench.consent.note_untold(&notice, bench.now).unwrap();
        }
        assert!(!bench.consent.tells_of("a").unwrap());
        bench.tells();
        assert!(bench.consent.tells_of("a").unwrap());
        assert_eq!(bench.untold(), []);
        bench.agree("a", None);
        assert_eq!(bench.tells(), [Came::Agreed { changed: false }]);
    }

    #[test]
    fn which_conversation_was_told_is_forgotten_with_what_was_said() {
        let mut bench = told();
        bench.consent.forget(bench.now).unwrap();
        assert!(bench.consent.tells_of("a").unwrap());
        let later = bench.now + SignedDuration::from_hours(1);
        bench.consent.forget(later).unwrap();
        assert!(!bench.consent.tells_of("a").unwrap());
    }
}
