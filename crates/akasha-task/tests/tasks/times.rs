use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_time_can_be_written_in_several_ways() {
    let mut f = Fixture::new();
    for (at, expected) in [
        ("2026-12-25T09:00+01:00", "2026-12-25T08:00:00Z"),
        ("2026-12-25T09:00Z", "2026-12-25T09:00:00Z"),
        ("2026-12-25T09:00", "2026-12-25T00:00:00Z"),
        ("2026-12-25T09:00:30", "2026-12-25T00:00:30Z"),
        ("2026-12-25 09:00", "2026-12-25T00:00:00Z"),
        ("2026-12-25", "2026-12-24T15:00:00Z"),
        ("now", "2026-12-21T00:00:00Z"),
        ("+30m", "2026-12-21T00:30:00Z"),
        ("+1h30m", "2026-12-21T01:30:00Z"),
        ("+3d", "2026-12-24T00:00:00Z"),
        ("+1w", "2026-12-28T00:00:00Z"),
    ] {
        assert_eq!(f.add(json!({ "at": at }))["at"], expected, "{at}");
    }
    assert_eq!(f.add(json!({ "at": "never" }))["at"], Value::Null);
}

#[test]
fn a_zone_says_where_the_clock_hangs() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-25T09:00", "zone": "Europe/Berlin" }));
    assert_eq!(task["at"], "2026-12-25T08:00:00Z");
    assert_eq!(task["every"], Value::Null);
}

#[test]
fn days_from_now_follow_the_calendar_of_the_zone() {
    let mut f = Fixture::new();
    f.clock("2027-03-27T09:00+01:00");
    let task = f.add(json!({ "at": "+1d", "zone": "Europe/Berlin" }));
    assert_eq!(task["at"], "2027-03-28T07:00:00Z");
}

#[test]
fn a_time_that_is_not_understood_is_refused_instead_of_guessed() {
    let mut f = Fixture::new();
    for at in [
        "",
        "tomorrow",
        "9:00",
        "2026-02-30",
        "2026-12-25T25:00",
        "2026-12-25T09:00[Europe/Berlin]",
        "2026-12-25T09:00+9",
        "+",
        "+-5m",
        "-5m",
        "+5m ago",
        "+90000y",
        "99999-01-01",
    ] {
        let request = json!({ "title": "Check", "brief": true, "at": at });
        assert_eq!(f.code("add", request), "malformed_request", "{at}");
    }
    let only_zone = json!({ "title": "Check", "brief": true, "zone": "Asia/Tokyo" });
    assert_eq!(f.code("add", only_zone), "malformed_request");
}
