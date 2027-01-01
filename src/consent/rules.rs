//! Consent and refusal given in advance, in a file the person writes.

use super::action::{Caller, Target};
use jiff::Timestamp;
use jiff::civil::Date;
use serde::Deserialize;
use std::cmp::Reverse;

const ANY: &str = "*";
const SECRETARY: &str = "secretary";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Ask,
    Never,
}

impl Decision {
    pub fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Never => "never",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, rename = "rule")]
    rules: Vec<Written>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    who: Option<String>,
    account: String,
    action: String,
    #[serde(default)]
    to: Vec<String>,
    #[serde(default)]
    unknown_target: bool,
    decision: Decision,
    per_day: Option<u32>,
    until: Option<toml::value::Datetime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// `secretary` or the id of another AI. Without it, a rule that allows is
    /// for the secretary, one that asks for whoever can wait for an answer,
    /// and one that forbids for everybody.
    pub who: Option<String>,
    pub account: String,
    pub action: String,
    /// Empty stands for every target. Of a rule that allows it stands for a
    /// target nobody knows, and for no other.
    pub to: Vec<String>,
    pub decision: Decision,
    pub per_day: Option<u32>,
    pub until: Option<Date>,
}

/// Reads the whole file or nothing of it: what is left out could be a
/// `never`. The error says where the mistake is and quotes nothing.
pub(super) fn parse(text: &str) -> Result<Vec<Rule>, String> {
    let file: File = toml::from_str(text).map_err(|error| {
        let line = error.span().map_or(1, |span| {
            let before = text.get(..span.start).unwrap_or_default();
            before.matches('\n').count() + 1
        });
        format!("line {line} is not understood")
    })?;
    let rules = file.rules.into_iter().enumerate();
    rules
        .map(|(at, written)| check(written).map_err(|why| format!("rule {}: {why}", at + 1)))
        .collect()
}

/// A rule with what the file calls its targets in a comment beside them, as a
/// rule does that names them by their ids.
pub struct Named {
    pub rule: Rule,
    called: Option<String>,
}

impl Named {
    /// The rule in one line, for the person.
    pub fn describe(&self) -> String {
        self.rule.line(&self.to())
    }

    fn to(&self) -> String {
        match &self.called {
            Some(called) => format!("{} ({called})", self.rule.targets()),
            None => self.rule.targets(),
        }
    }
}

/// The rules as `parse` reads them, with those comments.
pub(super) fn named(text: &str) -> Result<Vec<Named>, String> {
    let rules = parse(text)?;
    let file = text.parse::<toml_edit::DocumentMut>().ok();
    let written = file
        .as_ref()
        .and_then(|file| file.get("rule")?.as_array_of_tables());
    let called = |at: usize| {
        let to = written?.get(at)?.get("to")?.as_value()?;
        let comment = to.decor().suffix()?.as_str()?.trim();
        let called = comment.strip_prefix('#')?.trim();
        (!called.is_empty()).then(|| called.to_owned())
    };
    let rules = rules.into_iter().enumerate();
    let rules = rules.map(|(at, rule)| Named {
        called: called(at),
        rule,
    });
    Ok(rules.collect())
}

fn check(written: Written) -> Result<Rule, &'static str> {
    let allows = written.decision == Decision::Allow;
    let names = [&written.account, &written.action];
    for name in names.into_iter().chain(&written.to) {
        if name.trim() != name || name.is_empty() {
            return Err("a name is empty or has spaces around it");
        }
        if name.contains(ANY) && (allows || name != ANY) {
            return Err("* stands alone, and only where the decision is ask or never");
        }
    }
    if let Some(who) = &written.who
        && (who.trim() != who || who.is_empty() || who.contains(ANY))
    {
        return Err("`who` is `secretary` or the id of an AI, and left out for everybody");
    }
    let to = match written.to.iter().any(|name| name == ANY) {
        true if written.to.len() > 1 => return Err("* leaves no place for other targets"),
        true => Vec::new(),
        false => written.to,
    };
    if written.unknown_target && !(allows && to.is_empty()) {
        return Err("`unknown_target` belongs to a rule that allows and has no `to`");
    }
    if allows && to.is_empty() && !written.unknown_target {
        return Err("a rule that allows names its targets in `to`, or has `unknown_target = true`");
    }
    if allows && written.per_day.is_none_or(|most| most == 0) {
        return Err("a rule that allows says how many `per_day`");
    }
    if !allows && written.per_day.is_some() {
        return Err("`per_day` belongs to a rule that allows");
    }
    const DAY: &str = "`until` is a day, such as 2027-03-31";
    let until = match written.until {
        Some(day) if day.time.is_some() || day.offset.is_some() => return Err(DAY),
        Some(day) => Some(day.to_string().parse().map_err(|_| DAY)?),
        None => None,
    };
    Ok(Rule {
        who: written.who,
        account: written.account,
        action: written.action,
        to,
        decision: written.decision,
        per_day: written.per_day,
        until,
    })
}

impl Rule {
    /// The rule in one line, for the record.
    pub fn describe(&self) -> String {
        self.line(&self.targets())
    }

    fn targets(&self) -> String {
        match self.to.is_empty() {
            true if self.is_for_unknown() => "targets nobody knows".into(),
            true => "anything".into(),
            false => self.to.join(", "),
        }
    }

    /// Whether it allows a tool where nobody knows what that is done to. Once
    /// the target is known, the person can say which, so it holds no more.
    pub(super) fn is_for_unknown(&self) -> bool {
        self.decision == Decision::Allow && self.to.is_empty()
    }

    /// Whether it is about this one tool and nothing else, for whoever uses it,
    /// wherever it acts and without an end. Such a rule is set on the Desk.
    pub(super) fn is_of_tool(&self, account: &str, tool: &str) -> bool {
        self.account == account
            && self.action == tool
            && self.to.is_empty()
            && self.who.is_none()
            && self.until.is_none()
    }

    fn line(&self, to: &str) -> String {
        let decision = self.decision.name();
        let mut line = format!("{decision} {} to {to} on {}", self.action, self.account);
        if let Some(who) = &self.who {
            line += &format!(" for {who}");
        }
        if let Some(most) = self.per_day {
            line += &format!(", {most} in a day");
        }
        if let Some(day) = self.until {
            line += &format!(", until {day}");
        }
        line
    }

    /// The rule as an entry of the file. `named` is told beside its targets.
    pub(super) fn written(&self, named: &str) -> String {
        let text = |text: &str| toml::Value::String(text.into()).to_string();
        let decision = self.decision.name();
        let to = if self.is_for_unknown() {
            "unknown_target = true\n".into()
        } else if self.to.is_empty() {
            String::new()
        } else {
            let to: Vec<String> = self.to.iter().map(|one| text(one)).collect();
            // A line break in a name would end the comment.
            let named: String = named.chars().filter(|one| !one.is_control()).collect();
            format!("to = [{}] # {named}\n", to.join(", "))
        };
        let mut entry = format!(
            "[[rule]]\naccount = {}\naction = {}\n{to}decision = \"{decision}\"\n",
            text(&self.account),
            text(&self.action),
        );
        if let Some(who) = &self.who {
            entry += &format!("who = {}\n", text(who));
        }
        if let Some(most) = self.per_day {
            entry += &format!("per_day = {most}\n");
        }
        if let Some(day) = self.until {
            entry += &format!("until = {day}\n");
        }
        entry
    }

    /// The other AI it is for.
    pub(super) fn ai(&self) -> Option<&str> {
        self.who.as_deref().filter(|who| *who != SECRETARY)
    }

    fn holds_by(&self, caller: &Caller) -> bool {
        match (self.who.as_deref(), caller) {
            (None, Caller::Secretary) => true,
            (None, Caller::Ai { .. }) => self.decision != Decision::Allow,
            // It cannot wait for the person, and what tells them that they
            // are asked goes this way too.
            (None, Caller::Akasha) => self.decision == Decision::Never,
            (Some(who), Caller::Secretary) => who == SECRETARY,
            (Some(who), Caller::Ai { id, .. }) => who == id && who != SECRETARY,
            (Some(_), Caller::Akasha) => false,
        }
    }
}

/// What the rules say of one tool, wherever it acts.
#[derive(Debug, PartialEq, Eq)]
pub struct OfTool {
    /// The strictest that is about this tool alone.
    pub own: Option<Rule>,
    /// What the other ones have done with it when the secretary uses it, such
    /// as one about every tool of the account.
    pub others: Option<Decision>,
}

impl OfTool {
    pub fn find(rules: &[Rule], account: &str, tool: &str, now: Timestamp) -> Self {
        let today = super::day_of(now);
        let (own, others): (Vec<&Rule>, Vec<&Rule>) = rules
            .iter()
            .partition(|rule| rule.is_of_tool(account, tool));
        let others = others.into_iter().filter(|rule| {
            (rule.account == ANY || rule.account == account)
                && (rule.action == ANY || rule.action == tool)
                && rule.to.is_empty()
                && rule.holds_by(&Caller::Secretary)
                && rule.until.is_none_or(|until| today <= until)
        });
        // Of several that allow, the first to be used up ends them all.
        let strictness = |rule: &&Rule| (rule.decision, Reverse(rule.per_day));
        Self {
            own: own.into_iter().max_by_key(strictness).cloned(),
            others: others.map(|rule| rule.decision).max(),
        }
    }

    /// Whether the person is asked about less, or more passes, where this
    /// takes the place of its own rule.
    pub(super) fn is_widened_by(&self, decision: Option<Decision>) -> bool {
        // Without a rule the person is asked, but for what they believe.
        let strictness = |decision| match decision {
            Some(Decision::Allow) => 0,
            None => 1,
            Some(Decision::Ask) => 2,
            Some(Decision::Never) => 3,
        };
        let own = self.own.as_ref().map(|rule| rule.decision);
        // Also one that allows holds others back: once it is used up, they let
        // nothing pass either.
        let takes_back = decision.is_none() && own.is_some();
        decision == Some(Decision::Allow) || takes_back || strictness(decision) < strictness(own)
    }
}

/// The file without the rule at this place. A comment right above the rule goes
/// with it, and one that a blank line sets apart stays. Nothing where the
/// file writes its rules in a form that cannot be cut.
pub(super) fn without(text: &str, at: usize) -> Option<String> {
    let mut file: toml_edit::DocumentMut = text.parse().ok()?;
    let rules = file.get_mut("rule")?.as_array_of_tables_mut()?;
    let above = prefix(rules.get(at)?);
    let apart = above.rfind("\n\n").map_or("", |end| &above[..end + 2]);
    rules.remove(at);
    if let Some(next) = rules.get_mut(at) {
        let own = prefix(next);
        let own = own.trim_start_matches('\n');
        // The first rule has no blank line above it.
        let gap = if at > 0 && apart.is_empty() { "\n" } else { "" };
        let prefix = format!("{apart}{gap}{own}");
        next.decor_mut().set_prefix(prefix);
    } else {
        let end = file.trailing().as_str().unwrap_or_default().to_owned();
        file.set_trailing(format!("{apart}{end}"));
    }
    Some(file.to_string())
}

/// What stands above a rule.
fn prefix(rule: &toml_edit::Table) -> String {
    let prefix = rule.decor().prefix().and_then(|prefix| prefix.as_str());
    prefix.unwrap_or_default().to_owned()
}

/// A rule whose targets are known by the service's own identities.
#[derive(Clone, Debug)]
pub(super) struct Pinned {
    pub rule: Rule,
    /// Empty stands for every target.
    pub targets: Vec<String>,
    /// The connections that have no action of its name now. It can have got
    /// another name there.
    pub lost: Vec<String>,
}

impl Pinned {
    pub fn is_lost(&self, connection: &str) -> bool {
        self.lost.iter().any(|one| one == connection)
    }

    /// What forbids or asks for an action nobody finds holds for each one, since
    /// each can be the one that was meant.
    fn is_about(&self, act: Act) -> bool {
        match self.is_lost(act.connection) {
            true => self.rule.decision != Decision::Allow,
            false => {
                self.rule.action == ANY || act.tool.is_none_or(|tool| self.rule.action == tool)
            }
        }
    }

    /// Of two that decide the same, the one that means just this counts.
    fn strength(&self, act: Act) -> (Decision, bool) {
        (self.rule.decision, !self.is_lost(act.connection))
    }

    /// Consent is for exactly what it names. What forbids or asks holds within
    /// it too, and wherever it may lie in.
    fn holds_for(&self, target: &Target) -> bool {
        let names = |id: &String| self.targets.contains(id);
        if self.rule.is_for_unknown() {
            return target.id.is_empty();
        }
        self.targets.is_empty()
            || names(&target.id)
            || self.rule.decision != Decision::Allow
                && (target.unsure || target.id.is_empty() || target.within.iter().any(names))
    }
}

/// What a rule is held against: who does what with which account.
#[derive(Clone, Copy)]
pub(super) struct Act<'a> {
    pub caller: &'a Caller,
    pub account: &'a str,
    pub connection: &'a str,
    /// None where it can be any.
    pub tool: Option<&'a str>,
}

/// The strictest rule that matches one target. `used_up` says whether a rule
/// that allows has let through its number for the day.
fn strictest<'a, E>(
    rules: &'a [Pinned],
    act: Act,
    target: &Target,
    today: Date,
    used_up: &mut impl FnMut(&Pinned) -> Result<bool, E>,
) -> Result<Option<&'a Pinned>, E> {
    let mut strictest: Option<&Pinned> = None;
    let mut exhausted = false;
    for pinned in rules {
        let rule = &pinned.rule;
        let matches = (rule.account == ANY || rule.account == act.account)
            && rule.holds_by(act.caller)
            && pinned.is_about(act)
            && pinned.holds_for(target)
            && rule.until.is_none_or(|until| today <= until);
        if !matches {
            continue;
        }
        if rule.decision == Decision::Allow && used_up(pinned)? {
            exhausted = true;
            continue;
        }
        if strictest.is_none_or(|found| pinned.strength(act) > found.strength(act)) {
            strictest = Some(pinned);
        }
    }
    // Two rules that allow the same are no reason to send twice as much.
    Ok(strictest.filter(|found| found.rule.decision != Decision::Allow || !exhausted))
}

/// The strictest rule that matches any of the targets. One that allows counts
/// only where every target is allowed.
pub(super) fn judge<'a, E>(
    rules: &'a [Pinned],
    act: Act,
    targets: &[Target],
    today: Date,
    mut used_up: impl FnMut(&Pinned) -> Result<bool, E>,
) -> Result<Option<&'a Pinned>, E> {
    let nowhere = [Target {
        unsure: true,
        ..Target::default()
    }];
    let targets = match targets.is_empty() {
        true => &nowhere,
        false => targets,
    };
    let mut found: Option<&Pinned> = None;
    let mut all = true;
    for target in targets {
        match strictest(rules, act, target, today, &mut used_up)? {
            Some(one) if found.is_none_or(|it| one.strength(act) > it.strength(act)) => {
                found = Some(one);
            }
            Some(_) => {}
            None => all = false,
        }
    }
    Ok(found.filter(|one| one.rule.decision != Decision::Allow || all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use std::convert::Infallible;

    #[test]
    fn a_comment_beside_the_targets_says_what_they_are_called() {
        let rule = |to: &str| {
            let rest = "account = \"studio\"\naction = \"*\"\ndecision = \"ask\"";
            format!("[[rule]]\n{rest}\nto = {to}\n")
        };
        let text = [
            rule("[\"C1\"] # proofs"),
            rule("[\"C1\", \"C2\"]  # proofs, \u{6821}\u{6b63}"),
            rule("[\"#proofs\"]"),
            rule("[\"C1\"] #"),
            format!("# above\n{}# below\n", rule("[\n  \"C1\", # inside\n]")),
        ];
        let named = |text: &str| -> Vec<String> {
            let rules = named(text).unwrap();
            rules.iter().map(|one| one.to()).collect()
        };
        let lines = [
            "C1 (proofs)",
            "C1, C2 (proofs, \u{6821}\u{6b63})",
            "#proofs",
            "C1",
            "C1",
        ];
        assert_eq!(named(&text.join("\n")), lines);
        let inline =
            "rule = [{ account = \"a\", action = \"*\", to = [\"C1\"], decision = \"ask\" }]";
        assert_eq!(named(inline), ["C1"]);
    }

    fn pinned(text: &str) -> Vec<Pinned> {
        let pin = |rule: Rule| Pinned {
            targets: rule.to.clone(),
            rule,
            lost: Vec::new(),
        };
        parse(text).unwrap().into_iter().map(pin).collect()
    }

    fn at(id: &str) -> Target {
        Target {
            id: id.into(),
            ..Target::default()
        }
    }

    fn decide(text: &str, targets: &[Target], day: Date, used: bool) -> Option<Decision> {
        let rules = pinned(text);
        let act = Act {
            caller: &Caller::Secretary,
            account: "studio",
            connection: "c1",
            tool: Some("message.post"),
        };
        let found = judge(&rules, act, targets, day, |_| Ok::<_, Infallible>(used));
        found.unwrap().map(|found| found.rule.decision)
    }

    const DAY: Date = date(2027, 1, 1);
    const ALLOW: &str = r##"
        [[rule]]
        account = "studio"
        action = "message.post"
        to = ["#proofs"]
        decision = "allow"
        per_day = 2
        until = 2027-03-31
    "##;
    const NEVER: &str = r##"
        [[rule]]
        account = "*"
        action = "*"
        to = ["#proofs"]
        decision = "never"
    "##;
    const ASK: &str = r#"
        [[rule]]
        account = "studio"
        action = "message.post"
        decision = "ask"
    "#;

    #[test]
    fn a_rule_holds_for_its_targets_until_its_last_day_and_its_number() {
        let last = date(2027, 3, 31);
        let allowed = Some(Decision::Allow);
        assert_eq!(decide(ALLOW, &[at("#proofs")], last, false), allowed);
        assert_eq!(decide(ALLOW, &[at("#other")], last, false), None);
        let after = date(2027, 4, 1);
        assert_eq!(decide(ALLOW, &[at("#proofs")], after, false), None);
        assert_eq!(decide(ALLOW, &[at("#proofs")], last, true), None);
    }

    #[test]
    fn the_strictest_rule_wins_whatever_the_order() {
        for (rules, expected) in [
            (format!("{ALLOW}{NEVER}{ASK}"), Decision::Never),
            (format!("{NEVER}{ASK}{ALLOW}"), Decision::Never),
            (format!("{ALLOW}{ASK}"), Decision::Ask),
            (format!("{ASK}{ALLOW}"), Decision::Ask),
        ] {
            let found = decide(&rules, &[at("#proofs")], DAY, false);
            assert_eq!(found, Some(expected));
        }
    }

    #[test]
    fn what_forbids_holds_within_and_what_allows_does_not() {
        let place = |within: &[&str], unsure| Target {
            within: within.iter().map(|one| (*one).into()).collect(),
            unsure,
            ..at("list")
        };
        for (target, forbidden) in [
            (place(&["folder", "#proofs"], false), true),
            (place(&["folder"], true), true),
            (place(&["folder"], false), false),
        ] {
            let expected = forbidden.then_some(Decision::Never);
            let target = [target];
            assert_eq!(decide(NEVER, &target, DAY, false), expected, "{target:?}");
            assert_eq!(decide(ALLOW, &target, DAY, false), None, "{target:?}");
        }
    }

    #[test]
    fn several_targets_are_allowed_only_together_and_forbidden_by_one() {
        let both = [at("#proofs"), at("#other")];
        assert_eq!(decide(ALLOW, &both, DAY, false), None);
        assert_eq!(decide(NEVER, &both, DAY, false), Some(Decision::Never));
    }

    #[test]
    fn a_target_nobody_knows_may_be_any_that_is_forbidden() {
        assert_eq!(decide(NEVER, &[], DAY, false), Some(Decision::Never));
        assert_eq!(decide(ALLOW, &[], DAY, false), None);
        // So may be what a search over the whole service finds.
        assert_eq!(decide(NEVER, &[at("")], DAY, false), Some(Decision::Never));
        assert_eq!(decide(ALLOW, &[at("")], DAY, false), None);
    }

    #[test]
    fn a_rule_that_allows_too_much_or_says_too_little_spoils_the_file() {
        let rule = |account: &str, rest: &str| {
            format!("[[rule]]\naccount = \"{account}\"\naction = \"message.post\"\n{rest}")
        };
        let good = "to = [\"#a\"]\ndecision = \"allow\"\nper_day = 1\n";
        assert!(parse(&rule("studio", good)).is_ok());
        for wrong in [
            rule("*", good),
            rule("studio", "decision = \"allow\"\nper_day = 1\n"),
            rule("studio", "to = []\ndecision = \"allow\"\nper_day = 1\n"),
            rule(
                "studio",
                "to = [\"#a\"]\nunknown_target = true\ndecision = \"allow\"\nper_day = 1\n",
            ),
            rule("studio", "unknown_target = true\ndecision = \"allow\"\n"),
            rule("studio", "unknown_target = true\ndecision = \"never\"\n"),
            rule(
                "studio",
                "to = [\"*\"]\ndecision = \"allow\"\nper_day = 1\n",
            ),
            rule("studio", "to = [\"#a\"]\ndecision = \"allow\"\n"),
            rule(
                "studio",
                "to = [\"#a\"]\ndecision = \"allow\"\nper_day = 0\n",
            ),
            rule("studio", "to = [\"#a*\"]\ndecision = \"never\"\n"),
            rule("studio", "to = [\"#a\"]\ndecision = \"maybe\"\n"),
            rule("studio", &format!("{good}who = \"*\"\n")),
            rule("studio", &format!("{good}who = \"\"\n")),
            rule(
                "studio",
                "to = [\"#a\"]\ndecision = \"never\"\nunless = 1\n",
            ),
            rule("studio", &format!("{good}until = 2027-03-31T10:00:00Z\n")),
            format!("{}[[rule", rule("studio", good)),
        ] {
            assert!(parse(&wrong).is_err(), "{wrong}");
        }
        let private = parse("[[rule]]\nsecret-name = 1").unwrap_err();
        assert!(!private.contains("secret"), "{private}");
    }

    #[test]
    fn a_rule_is_cut_out_and_the_comments_of_the_file_stay() {
        let one = |to: &str| {
            format!(
                "[[rule]]\naccount = \"studio\"\naction = \"*\"\nto = [\"{to}\"] # {to}\ndecision = \"never\"\n"
            )
        };
        let (a, b, c) = (one("#a"), one("#b"), one("#c"));
        let text = format!("# Mine\n\n# On a\n{a}\n# Money\n\n# On b\n{b}\n{c}\n# The end\n");
        for (at, expected) in [
            (
                0,
                format!("# Mine\n\n# Money\n\n# On b\n{b}\n{c}\n# The end\n"),
            ),
            (
                1,
                format!("# Mine\n\n# On a\n{a}\n# Money\n\n{c}\n# The end\n"),
            ),
            (
                2,
                format!("# Mine\n\n# On a\n{a}\n# Money\n\n# On b\n{b}\n# The end\n"),
            ),
        ] {
            assert_eq!(without(&text, at).unwrap(), expected, "{at}");
        }
        assert_eq!(without(&text, 3), None);
        assert_eq!(without(&format!("# Mine\n\n{a}"), 0).unwrap(), "# Mine\n\n");
        assert_eq!(without("rule = [{ account = \"x\" }]", 0), None);
    }

    #[test]
    fn a_rule_is_written_so_that_it_reads_the_same() {
        let rule = Rule {
            who: Some("ai\"1".into()),
            account: "a \"studio\"".into(),
            action: "message.post".into(),
            to: vec!["C1".into(), "C\\2".into()],
            decision: Decision::Allow,
            per_day: Some(3),
            until: Some(date(2027, 3, 31)),
        };
        let text = rule.written("#proofs\ndecision = \"never\"");
        assert_eq!(parse(&text), Ok(vec![rule]));
    }
}
