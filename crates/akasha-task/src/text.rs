use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;

/// Writes an answer for a person, with times in their zone.
pub fn render(answer: &Value, zone: &TimeZone) -> String {
    let page = Page { zone };
    let mut lines = Vec::new();
    if let Some(tasks) = answer["tasks"].as_array() {
        for task in tasks {
            lines.push(page.headline(task));
            lines.extend(page.essentials(task));
        }
        if tasks.is_empty() {
            lines.push("No tasks.".into());
        }
        if answer["more"] == true {
            lines.push("There are more; raise --limit to see them.".into());
        }
    } else if let Some(due) = answer["due"].as_array() {
        for task in due {
            lines.push(format!("{}  {}", plain(&task["ref"]), title(task)));
            lines.push(format!("    {}", page.due(task)));
        }
        if due.is_empty() {
            lines.push("Nothing is due.".into());
        }
        if let Some(next) = page.time(&answer["next"]) {
            lines.push(format!("Next: {next}"));
        }
    } else if answer["task"].is_object() {
        if answer["repeat"] == true {
            lines.push("Already done earlier under this key:".into());
        }
        lines.extend(page.task(&answer["task"]));
        if let Some(comments) = answer["comments"].as_array().filter(|all| !all.is_empty()) {
            lines.push(String::new());
            if answer["comments_more"] == true {
                lines.push("Earlier comments are on the board alone.".into());
            }
            lines.extend(comments.iter().map(|comment| page.comment(comment)));
        }
        if let Some(log) = answer["log"].as_array() {
            lines.push(String::new());
            if answer["log_more"] == true {
                lines.push("Earlier entries are left out; raise --log to see them.".into());
            }
            lines.extend(log.iter().map(|entry| page.entry(entry)));
        }
    } else if let Some(fields) = answer.as_object() {
        for (name, value) in fields {
            let names: Vec<String> = value.as_array().into_iter().flatten().map(plain).collect();
            if !names.is_empty() {
                lines.push(format!("{name}: {}", names.join(", ")));
            }
        }
    }
    lines.join("\n")
}

/// What the task is called, if that could be read where its item lives.
fn title(task: &Value) -> String {
    match task["title"].is_null() {
        true => "(on the board)".into(),
        false => plain(&task["title"]),
    }
}

struct Page<'a> {
    zone: &'a TimeZone,
}

/// Text without what a terminal would obey. Others may have written it.
fn plain(value: &Value) -> String {
    let text = match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    text.trim_end()
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect::<String>()
        .replace('\n', "\n      ")
}

impl Page<'_> {
    fn time(&self, value: &Value) -> Option<String> {
        let time: Timestamp = value.as_str()?.parse().ok()?;
        let local = time.to_zoned_datetime(self.zone.clone());
        Some(local.strftime("%a %Y-%m-%d %H:%M").to_string())
    }

    fn headline(&self, task: &Value) -> String {
        format!(
            "{}  [{}] {}",
            plain(&task["ref"]),
            plain(&task["state"]),
            title(task)
        )
    }

    fn due(&self, due: &Value) -> String {
        let reason = match due["reason"].as_str() {
            Some("answered") => "answered",
            Some("hold_expired") => "a run stopped without finishing",
            _ => "its time came",
        };
        let since = self.time(&due["since"]).unwrap_or_default();
        format!("due since {since} ({reason})")
    }

    /// What a person needs to decide whether to look closer.
    fn essentials(&self, task: &Value) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = |text: String| lines.push(format!("    {text}"));
        if task["question"].is_string() {
            line(format!("question: {}", plain(&task["question"])));
        }
        for part in task["parts"].as_array().into_iter().flatten() {
            let choices = part["choices"].as_array().into_iter().flatten();
            let choices: Vec<String> = choices.map(plain).collect();
            let choices = match choices.is_empty() {
                true => String::new(),
                false => format!(" ({})", choices.join(" / ")),
            };
            let answer = match part["answer"].is_string() {
                true => format!(": {}", plain(&part["answer"])),
                false => String::new(),
            };
            let (id, ask) = (plain(&part["id"]), plain(&part["ask"]));
            line(format!("part {id}: {ask}{choices}{answer}"));
        }
        if task["answer"].is_string() {
            line(format!("answer: {}", plain(&task["answer"])));
        }
        if let Some(until) = self.time(&task["until"]) {
            line(format!("wanted by {until}: {}", plain(&task["because"])));
        }
        for report in task["unread"].as_array().into_iter().flatten() {
            line(format!(
                "report to read ({}): {}",
                plain(&report["id"]),
                plain(&report["text"])
            ));
            if let Some(until) = self.time(&report["until"]) {
                line(format!("read it by {until}: {}", plain(&report["because"])));
            }
        }
        if task["next"].is_string() {
            line(format!("next: {}", plain(&task["next"])));
        }
        if task["item"].is_object() {
            let item = &task["item"];
            let words = [&item["stage"], &item["url"], &item["problem"]];
            let words = words.into_iter().filter(|word| word.is_string());
            line(format!(
                "item: {}",
                words.map(plain).collect::<Vec<_>>().join("  ")
            ));
        }
        if task["waits_for"].is_string() {
            line(format!("waits for: {}", plain(&task["waits_for"])));
        }
        if task["due"].is_object() {
            line(self.due(&task["due"]));
        } else if task["hold"].is_object() {
            let hold = &task["hold"];
            let by = if hold["by"].is_string() {
                format!(" by {}", plain(&hold["by"]))
            } else {
                String::new()
            };
            let until = self.time(&hold["until"]).unwrap_or_default();
            line(format!(
                "held{by} until {until} (hold {})",
                plain(&hold["id"])
            ));
        } else if let Some(at) = self.time(&task["at"])
            && task["state"] != "done"
            && task["state"] != "dropped"
        {
            line(format!("look again: {at}"));
        }
        lines
    }

    fn task(&self, task: &Value) -> Vec<String> {
        let mut lines = vec![self.headline(task)];
        if task["why"].is_string() {
            lines.push(format!("    why: {}", plain(&task["why"])));
        }
        lines.extend(self.essentials(task));
        if task["every"].is_object() {
            lines.push(format!(
                "    every: {} ({})",
                plain(&task["every"]["rule"]),
                plain(&task["every"]["zone"])
            ));
        }
        if task["attempts"].as_i64().is_some_and(|n| n > 1) {
            lines.push(format!("    attempts: {}", task["attempts"]));
        }
        if task["postponed"].as_i64().is_some_and(|n| n > 1) {
            lines.push(format!("    postponed: {} times", task["postponed"]));
        }
        lines
    }

    fn comment(&self, comment: &Value) -> String {
        let mut line = format!("{}  comment", self.time(&comment["at"]).unwrap_or_default());
        if comment["by"].is_string() {
            line += &format!(" by {}", plain(&comment["by"]));
        }
        line + &format!(": {}", plain(&comment["text"]))
    }

    fn entry(&self, entry: &Value) -> String {
        let mut line = format!(
            "{}  {}",
            self.time(&entry["at"]).unwrap_or_default(),
            plain(&entry["event"])
        );
        if entry["by"].is_string() {
            line += &format!(" by {}", plain(&entry["by"]));
        }
        for field in ["text", "note"] {
            if entry[field].is_string() {
                line += &format!(": {}", plain(&entry[field]));
            }
        }
        line
    }
}
