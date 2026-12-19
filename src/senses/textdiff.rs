type Line<'a> = &'a [u8];

const CONTEXT: usize = 3;

/// Bounds the frontier cells kept for backtracking. Beyond it the texts share
/// too little for a line diff to help, and every line is replaced.
const MAX_TRACE: usize = 1 << 22;

#[derive(Clone, Copy, PartialEq)]
enum Op<'a> {
    Keep(Line<'a>),
    Remove(Line<'a>),
    Add(Line<'a>),
}

/// Returns the hunks of a unified diff between two texts, without file
/// headers, or nothing when the texts have the same lines.
pub fn unified(before: &[u8], after: &[u8]) -> Vec<u8> {
    let ops = diff(&lines(before), &lines(after));
    let mut out = Vec::new();
    let mut changed = (0..ops.len())
        .filter(|&i| !matches!(ops[i], Op::Keep(_)))
        .peekable();
    while let Some(first) = changed.next() {
        let mut last = first;
        while let Some(next) = changed.next_if(|&next| next - last <= 2 * CONTEXT) {
            last = next;
        }
        let from = first.saturating_sub(CONTEXT);
        let end = ops.len().min(last + CONTEXT + 1);
        write_hunk(&mut out, &ops, from, end);
    }
    out
}

fn write_hunk(out: &mut Vec<u8>, ops: &[Op], from: usize, end: usize) {
    let count = |ops: &[Op]| {
        let old = ops.iter().filter(|op| !matches!(op, Op::Add(_))).count();
        let new = ops.iter().filter(|op| !matches!(op, Op::Remove(_))).count();
        (old, new)
    };
    let (old_before, new_before) = count(&ops[..from]);
    let (old, new) = count(&ops[from..end]);
    let old_start = old_before + usize::from(old > 0);
    let new_start = new_before + usize::from(new > 0);
    out.extend(format!("@@ -{old_start},{old} +{new_start},{new} @@\n").bytes());
    for op in &ops[from..end] {
        let (mark, line) = match op {
            Op::Keep(line) => (b' ', line),
            Op::Remove(line) => (b'-', line),
            Op::Add(line) => (b'+', line),
        };
        out.push(mark);
        out.extend(*line);
        out.push(b'\n');
    }
}

fn lines(text: &[u8]) -> Vec<Line<'_>> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix(b"\n")
        .unwrap_or(text)
        .split(|&b| b == b'\n')
        .collect()
}

/// The furthest old line reached on each diagonal from `-radius` to `radius`.
struct Frontier {
    radius: isize,
    cells: Vec<isize>,
}

impl Frontier {
    fn at(&self, diagonal: isize) -> isize {
        self.cells[(diagonal + self.radius) as usize]
    }

    /// The diagonal a step along `k` comes from, preferring a removal.
    fn previous(&self, k: isize, step: isize) -> isize {
        if k == -step || (k != step && self.at(k - 1) < self.at(k + 1)) {
            k + 1
        } else {
            k - 1
        }
    }
}

/// Myers' O(ND) algorithm. Each step keeps only the frontier it can reach, so
/// memory grows with the square of the edit distance.
fn diff<'a>(a: &[Line<'a>], b: &[Line<'a>]) -> Vec<Op<'a>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let radius = n + m + 1;
    let mut reached = Frontier {
        radius,
        cells: vec![0; 2 * radius as usize + 1],
    };
    let mut trace: Vec<Frontier> = Vec::new();
    let mut kept = 0;
    for step in 0..=n + m {
        kept += 2 * step as usize + 1;
        if kept > MAX_TRACE {
            break;
        }
        trace.push(Frontier {
            radius: step,
            cells: reached.cells[(radius - step) as usize..=(radius + step) as usize].to_vec(),
        });
        for k in (-step..=step).step_by(2) {
            let from = reached.previous(k, step);
            let mut x = reached.at(from) + isize::from(from < k);
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            reached.cells[(radius + k) as usize] = x;
            if x >= n && y >= m {
                return backtrack(&trace, a, b);
            }
        }
    }
    let removed = a.iter().copied().map(Op::Remove);
    removed.chain(b.iter().copied().map(Op::Add)).collect()
}

/// Reads `trace[step]` as the frontier left by the step before it.
fn backtrack<'a>(trace: &[Frontier], a: &[Line<'a>], b: &[Line<'a>]) -> Vec<Op<'a>> {
    let (mut x, mut y) = (a.len() as isize, b.len() as isize);
    let mut ops = Vec::new();
    for frontier in trace[1..].iter().rev() {
        let previous = frontier.previous(x - y, frontier.radius);
        let previous_x = frontier.at(previous);
        let previous_y = previous_x - previous;
        while x > previous_x && y > previous_y {
            x -= 1;
            y -= 1;
            ops.push(Op::Keep(a[x as usize]));
        }
        if x == previous_x {
            y -= 1;
            ops.push(Op::Add(b[y as usize]));
        } else {
            x -= 1;
            ops.push(Op::Remove(a[x as usize]));
        }
    }
    ops.extend(a[..x as usize].iter().rev().copied().map(Op::Keep));
    ops.reverse();
    ops
}

#[cfg(test)]
mod tests {
    fn unified(before: &str, after: &str) -> String {
        String::from_utf8(super::unified(before.as_bytes(), after.as_bytes())).unwrap()
    }

    #[test]
    fn only_changed_lines_are_shown_with_context() {
        assert_eq!(
            unified(
                "# Plan\n\nProofs use blue paper.\nPickup on Friday.\n",
                "# Plan\n\nProofs use blue paper.\nPickup on Thursday.\n",
            ),
            "@@ -1,4 +1,4 @@\n # Plan\n \n Proofs use blue paper.\n-Pickup on Friday.\n+Pickup on Thursday.\n"
        );
    }

    #[test]
    fn identical_lines_make_no_hunk() {
        assert_eq!(unified("a\nb\n", "a\nb"), "");
        assert_eq!(unified("", ""), "");
    }

    #[test]
    fn distant_changes_are_separate_hunks() {
        let mut lines: Vec<_> = (1..=30).map(|i| format!("line {i}")).collect();
        let before = lines.join("\n");
        lines[1] = "changed 2".into();
        lines[27] = "changed 28".into();
        let got = unified(&before, &lines.join("\n"));
        let hunks: Vec<_> = got.lines().filter(|l| l.starts_with("@@")).collect();
        assert_eq!(hunks, ["@@ -1,5 +1,5 @@", "@@ -25,6 +25,6 @@"]);
    }

    #[test]
    fn creation_and_removal_of_all_lines_are_shown() {
        assert_eq!(unified("", "a\nb\n"), "@@ -0,0 +1,2 @@\n+a\n+b\n");
        assert_eq!(unified("a\n", ""), "@@ -1,1 +0,0 @@\n-a\n");
    }

    #[test]
    fn texts_that_share_no_lines_stay_bounded() {
        let got = unified(&"a\n".repeat(10_000), &"b\n".repeat(10_000));
        assert_eq!(got.matches("\n-a").count(), 10_000);
        assert_eq!(got.matches("\n+b").count(), 10_000);
    }
}
