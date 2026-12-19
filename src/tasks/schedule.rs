use super::error::{Result, TaskError};
use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ToSpan, ZonedDateTime};

fn unreadable(field: &str) -> TaskError {
    TaskError::malformed(format!(
        "{field} is not a time, such as 2026-12-21T09:00 or +2h"
    ))
}

/// Reads a time as a caller writes it, to the second.
pub(crate) fn read_time(
    field: &str,
    text: &str,
    now: Timestamp,
    zone: &TimeZone,
) -> Result<Timestamp> {
    let time = if text == "now" {
        now
    } else if let Some(span) = text.strip_prefix('+') {
        ahead(span, now, zone).ok_or_else(|| unreadable(field))?
    } else if let Ok(instant) = text.parse::<Timestamp>() {
        instant
    } else {
        read_civil(text)
            .and_then(|civil| civil.to_zoned_datetime(zone.clone()).ok())
            .ok_or_else(|| unreadable(field))?
            .timestamp()
    };
    whole_seconds(time)
}

fn read_civil(text: &str) -> Option<DateTime> {
    // Jiff reads a civil time from text that also has an offset or a zone and
    // drops both, which would silently be another instant.
    let plain = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T' | ' '));
    if plain { text.parse().ok() } else { None }
}

/// What the clock on the wall shows at a time read from `text`.
pub(crate) fn wall_clock(text: &str, time: Timestamp, zone: &TimeZone) -> DateTime {
    read_civil(text).unwrap_or_else(|| time.to_zoned_datetime(zone.clone()).datetime())
}

fn whole_seconds(time: Timestamp) -> Result<Timestamp> {
    Timestamp::from_second(time.as_second())
        .map_err(|_| TaskError::malformed("the time is out of range"))
}

fn ahead(span: &str, now: Timestamp, zone: &TimeZone) -> Option<Timestamp> {
    if !span.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let span: Span = span.parse().ok()?;
    if span.is_negative() {
        return None;
    }
    let ahead = now.to_zoned_datetime(zone.clone()).checked_add(span).ok()?;
    Some(ahead.timestamp())
}

pub(crate) fn read_zone(name: &str) -> Result<TimeZone> {
    TimeZone::get(name)
        .map_err(|_| TaskError::malformed("zone is not a time zone, such as Asia/Tokyo"))
}

/// How a task repeats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rule {
    Days(i64),
    Weeks(i64),
    Months(i64),
    Years(i64),
    On(Vec<Weekday>),
}

impl Rule {
    pub fn parse(text: &str) -> Result<Self> {
        Self::read(text).ok_or_else(|| {
            TaskError::malformed("every is not a rhythm, such as day, 2 weeks or mon,thu")
        })
    }

    fn read(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let (count, unit) = match words[..] {
            [unit] => (1, unit),
            [count, unit] => (count.parse::<u16>().ok().filter(|n| *n > 0)?, unit),
            _ => return None,
        };
        let count = i64::from(count);
        match unit {
            "day" | "days" => return Some(Self::Days(count)),
            "week" | "weeks" => return Some(Self::Weeks(count)),
            "month" | "months" => return Some(Self::Months(count)),
            "year" | "years" => return Some(Self::Years(count)),
            _ if words.len() > 1 => return None,
            _ => {}
        }
        let mut days = Vec::new();
        for name in unit.split(',') {
            let day = match name {
                "mon" => Weekday::Monday,
                "tue" => Weekday::Tuesday,
                "wed" => Weekday::Wednesday,
                "thu" => Weekday::Thursday,
                "fri" => Weekday::Friday,
                "sat" => Weekday::Saturday,
                "sun" => Weekday::Sunday,
                _ => return None,
            };
            if days.contains(&day) {
                return None;
            }
            days.push(day);
        }
        Some(Self::On(days))
    }

    /// The first time after `after` in the rhythm that began at `start`, with
    /// the same clock time in the zone.
    pub fn next(&self, start: DateTime, after: Timestamp, zone: &TimeZone) -> Result<Timestamp> {
        self.find(start, &after.to_zoned_datetime(zone.clone()))
            .ok_or_else(|| TaskError::malformed("the next time is out of range"))
    }

    fn find(&self, start: DateTime, after: &ZonedDateTime) -> Option<Timestamp> {
        let at = |date: Date| -> Option<Timestamp> {
            let time = date.to_datetime(start.time());
            let zone = after.time_zone().clone();
            Some(time.to_zoned_datetime(zone).ok()?.timestamp())
        };
        if let Self::On(days) = self {
            let mut date = after.date();
            loop {
                if days.contains(&date.weekday()) {
                    let time = at(date)?;
                    if time > after.timestamp() {
                        return Some(time);
                    }
                }
                date = date.tomorrow().ok()?;
            }
        }
        // Every occurrence is counted from the first one. Stepping from one to
        // the next would lose the 31st after the first shorter month.
        let mut n = (self.elapsed(start.date(), after.date()) - 1).max(1);
        loop {
            let time = at(start.date().checked_add(self.span(n)?).ok()?)?;
            if time > after.timestamp() {
                return Some(time);
            }
            n += 1;
        }
    }

    /// Roughly how many occurrences lie between two dates, never too many by
    /// more than one.
    fn elapsed(&self, from: Date, to: Date) -> i64 {
        let days = || i64::from((to - from).get_days());
        let years = i64::from(to.year()) - i64::from(from.year());
        match self {
            Self::Days(n) => days() / n,
            Self::Weeks(n) => days() / 7 / n,
            Self::Months(n) => (years * 12 + i64::from(to.month()) - i64::from(from.month())) / n,
            Self::Years(n) => years / n,
            Self::On(_) => 0,
        }
    }

    fn span(&self, n: i64) -> Option<Span> {
        let span = 0.days();
        match self {
            Self::Days(every) => span.try_days(every * n),
            Self::Weeks(every) => span.try_weeks(every * n),
            Self::Months(every) => span.try_months(every * n),
            Self::Years(every) => span.try_years(every * n),
            Self::On(_) => Ok(span),
        }
        .ok()
    }
}
