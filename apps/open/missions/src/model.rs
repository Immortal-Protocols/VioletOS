//! Core data model, Markdown issue body parser, and Agent prompt composer
//! for the VioletOS Missions app.

/// Mission track / category derived from `mission:*` GitHub labels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Category {
    App,
    Os,
    Security,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::App => "Apps",
            Category::Os => "OS",
            Category::Security => "Security",
        }
    }

    #[allow(dead_code)]
    pub fn short_label(self) -> &'static str {
        match self {
            Category::App => "APP",
            Category::Os => "OS",
            Category::Security => "SEC",
        }
    }

    pub fn eyebrow(self) -> &'static str {
        match self {
            Category::App => "APP",
            Category::Os => "OS",
            Category::Security => "SECURITY",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Category::App => "app",
            Category::Os => "os",
            Category::Security => "security",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "app" | "apps" | "mission:app" => Some(Category::App),
            "os" | "mission:os" => Some(Category::Os),
            "security" | "sec" | "mission:security" => Some(Category::Security),
            _ => None,
        }
    }
}

/// Mission difficulty / scope tier derived from `tier:*` GitHub labels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tier {
    Small,
    Medium,
    Boss,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Small => "Small",
            Tier::Medium => "Medium",
            Tier::Boss => "Boss",
        }
    }

    #[allow(dead_code)]
    pub fn short_label(self) -> &'static str {
        match self {
            Tier::Small => "Small",
            Tier::Medium => "Med",
            Tier::Boss => "Boss",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Tier::Small => "small",
            Tier::Medium => "medium",
            Tier::Boss => "boss",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "small" | "tier:small" => Some(Tier::Small),
            "medium" | "med" | "tier:medium" => Some(Tier::Medium),
            "boss" | "tier:boss" => Some(Tier::Boss),
            _ => None,
        }
    }
}

/// Issue open/closed state.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MissionState {
    Open,
    Closed,
}

#[allow(dead_code)]
impl MissionState {
    pub fn label(self) -> &'static str {
        match self {
            MissionState::Open => "Open",
            MissionState::Closed => "Done",
        }
    }

    pub fn is_closed(self) -> bool {
        matches!(self, MissionState::Closed)
    }
}

/// A live VioletOS mission backed by a GitHub Issue on `Immortal-Protocols/VioletOS`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mission {
    pub number: u64,
    pub points: Option<u32>,
    pub title: String,
    pub category: Category,
    pub tier: Tier,
    pub featured: bool,
    pub closed: bool,
    pub summary: String,
    pub problem: String,
    pub goal: String,
    pub criteria: Vec<String>,
    pub hints: Vec<String>,
    pub url: String,
    pub updated_at: String,
}

impl Mission {
    #[allow(dead_code)]
    pub fn state(&self) -> MissionState {
        if self.closed {
            MissionState::Closed
        } else {
            MissionState::Open
        }
    }
}

/// A GitHub contributor on the VioletOS Leaderboard (zero-account, keyed by GitHub `@handle`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contributor {
    pub rank: u32,
    pub handle: String,
    pub display_name: String,
    pub points: u32,
    pub contributions: u32,
    pub pr_count: u32,
    pub areas: Vec<String>,
    pub made: Vec<String>,
    pub stamps: Vec<String>,
    pub first: String,
}

/// Deterministic 5x5 mirrored dot-matrix avatar for a GitHub `@handle`,
/// matching `violet-web/src/sections/board.js` (FNV-1a 32-bit hash, center
/// dot `(2, 2)` always on, columns `0..2` mirrored to `4..2`).
///
/// Each element `rows[y]` (`y in 0..5`) is a 5-bit row mask where
/// `(rows[y] >> x) & 1 != 0` indicates dot `(x, y)` is lit (`x in 0..5`).
pub fn dot_avatar_bits(handle: &str) -> [u8; 5] {
    let mut h: u32 = 2166136261;
    for ch in handle.chars() {
        h ^= (ch as u32) & 0xFFFF;
        h = h.wrapping_mul(16777619);
    }
    let mut rows = [0u8; 5];
    for (y, row) in rows.iter_mut().enumerate() {
        let mut mask = 0u8;
        for x in 0..3 {
            let bit = ((h >> (y * 3 + x)) & 1) != 0;
            if bit || (x == 2 && y == 2) {
                mask |= 1 << x;
                if x < 2 {
                    mask |= 1 << (4 - x);
                }
            }
        }
        *row = mask;
    }
    rows
}

/// Format an integer point total with ASCII thousands commas (e.g. `26176` -> `"26,176"`).
pub fn format_points(points: u32) -> String {
    let s = points.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Sort contributors by points descending, then contributions descending, then
/// handle ascending (case-insensitive), and assign 1-based ranks.
pub fn sort_and_rank_contributors(contributors: &mut [Contributor]) {
    contributors.sort_by(|a, b| {
        b.points
            .cmp(&a.points)
            .then_with(|| b.contributions.cmp(&a.contributions))
            .then_with(|| {
                a.handle
                    .to_ascii_lowercase()
                    .cmp(&b.handle.to_ascii_lowercase())
            })
    });
    for (idx, c) in contributors.iter_mut().enumerate() {
        c.rank = (idx + 1) as u32;
    }
}

/// Approved briefings for the six original issues while their older descriptions
/// are still live. A Problem section on the issue supersedes the bundled copy.
pub fn fill_original_briefing(mission: &mut Mission) {
    if !mission.problem.is_empty() { return; }
    let text = match mission.number {
            178 => Some(("One quick interruption can derail a whole stretch of work.", "You’ll build a timer app that guides people through a focus session and a timed break, then tracks their streak so they can make it a daily habit.")),
            179 => Some(("The recipe’s in grams, the scale’s in ounces, and there’s no signal.", "You’ll build an app that converts measurements and currencies on one keypad and saves exchange rates for when there’s no signal.")),
            180 => Some(("The battery says 40 percent. It’ll be at 20 in ten minutes, and nobody knows why.", "You’ll add a Battery page to Settings that shows how fast the battery is charging or draining, how hot it is, and what changed over time.")),
            181 => Some(("A stray word takes a string of taps to erase. A period sends you to another keyboard.", "You’ll add two shortcuts to Violet’s shared keyboard so people can erase a whole word by holding Backspace and end a sentence by tapping Space twice.")),
            182 => Some(("A private note should stay private, even with a dozen other apps installed.", "You’ll test VioletOS’s file and service permissions to make sure apps can use what they’ve been granted while each app’s private data stays protected.")),
            183 => Some(("An app asks for one set of permissions. People count on those limits to hold after they tap Install.", "You’ll add tests that check a downloaded app’s permissions when it installs, loads, and runs, so people can trust the limits they agreed to.")),
        _ => None,
    };
    if let Some((problem, goal)) = text {
        mission.problem = problem.into();
        mission.goal = goal.into();
    }
}

/// Structured sections parsed from a GitHub Issue Markdown body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedBody {
    pub points: Option<u32>,
    pub summary: String,
    pub problem: String,
    pub goal: String,
    pub criteria: Vec<String>,
    pub hints: Vec<String>,
}

/// Safe byte cap for composed Agent prompts (strictly below 3800 bytes and
/// below the 4096-byte `/tmp/.faceplate-send` transfer limit).
pub const MAX_PROMPT_BYTES: usize = 3700;

/// Normalize a mission title by removing optional `[Mission]` prefixes and
/// collapsing control characters.
pub fn clean_mission_title(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut s = cleaned.trim();
    if let Some(rest) = s
        .strip_prefix("[Mission]")
        .or_else(|| s.strip_prefix("[mission]"))
        .or_else(|| s.strip_prefix("[MISSION]"))
    {
        s = rest.trim_start_matches([':', '-', ' ']);
    }
    let collapsed = collapse_whitespace(s);
    if collapsed.is_empty() {
        "Untitled Mission".to_string()
    } else {
        collapsed
    }
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_no_response(text: &str) -> bool {
    let t = text.trim();
    t.is_empty() || t.eq_ignore_ascii_case("_no response_") || t.eq_ignore_ascii_case("none")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Preamble,
    Summary,
    Points,
    Problem,
    Goal,
    Criteria,
    Hints,
    Other,
}

fn classify_heading(line: &str) -> Option<Section> {
    let trimmed = line.trim();
    if !trimmed.starts_with('#') {
        return None;
    }
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if hashes == 0 || hashes > 4 {
        return None;
    }
    let rest = trimmed[hashes..].trim();
    if rest.is_empty() {
        return None;
    }
    let normalized = rest
        .trim_end_matches([':', ' ', '#'])
        .to_ascii_lowercase();
    let section = match normalized.as_str() {
        "summary" | "hook" | "tl;dr" | "tldr" => Section::Summary,
        "points" => Section::Points,
        "problem" | "the problem" => Section::Problem,
        "goal" | "the mission" | "mission" | "description" | "overview" => Section::Goal,
        "acceptance criteria" | "criteria" | "checklist" | "requirements" => Section::Criteria,
        "hints" | "starting hints" | "tips" | "references" => Section::Hints,
        _ => Section::Other,
    };
    Some(section)
}

fn strip_list_marker(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.is_empty() {
        return None;
    }
    // Check "- [ ] ", "- [x] ", "* [ ] ", etc.
    let rest = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
        .or_else(|| t.strip_prefix("• "))
        .or_else(|| {
            // Ordered list: "1. item" or "1) item"
            let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 {
                let after = &t[digits..];
                after.strip_prefix(". ").or_else(|| after.strip_prefix(") "))
            } else {
                None
            }
        })?;
    let mut item = rest.trim();
    for prefix in ["[ ] ", "[x] ", "[X] ", "[] "] {
        if let Some(after) = item.strip_prefix(prefix) {
            item = after.trim();
            break;
        }
    }
    if item.is_empty() {
        None
    } else {
        Some(item)
    }
}

fn parse_bullets(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if is_no_response(trimmed) {
            continue;
        }
        if let Some(item) = strip_list_marker(trimmed) {
            if !is_no_response(item) {
                out.push(item.to_string());
            }
        } else if !trimmed.starts_with('>') {
            // Fallback: non-bulleted non-empty line in a list section becomes an item.
            out.push(trimmed.to_string());
        }
    }
    out
}

fn join_paragraphs(lines: &[String]) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for line in lines {
        let t = line.trim();
        if t.is_empty() {
            if !cur.is_empty() {
                paragraphs.push(cur.join(" "));
                cur.clear();
            }
        } else {
            cur.push(t.to_string());
        }
    }
    if !cur.is_empty() {
        paragraphs.push(cur.join(" "));
    }
    let joined = paragraphs.join("\n\n");
    if is_no_response(&joined) {
        String::new()
    } else {
        joined
    }
}

fn first_sentence_or_line(text: &str, max_chars: usize) -> String {
    let first_para = text.split("\n\n").next().unwrap_or(text).trim();
    let collapsed = collapse_whitespace(first_para);
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    // Try ending at a sentence boundary within max_chars.
    let mut candidate = String::new();
    for ch in collapsed.chars().take(max_chars.saturating_sub(1)) {
        candidate.push(ch);
    }
    if let Some(idx) = candidate.rfind(". ") {
        if idx >= 20 {
            return candidate[..=idx].to_string();
        }
    }
    if let Some(idx) = candidate.rfind(' ') {
        if idx >= 16 {
            candidate.truncate(idx);
        }
    }
    candidate.push('…');
    candidate
}

/// Parse a GitHub Issue Markdown body into structured `Summary`, `Goal`,
/// `Acceptance Criteria`, and `Hints` fields.
///
/// Accepts both `## Heading` and `### Heading` (as generated by GitHub Issue
/// Forms), ignores `_No response_` placeholders, and falls back gracefully
/// when an issue has a plain unstructured Markdown body.
pub fn parse_mission_body(body: &str) -> ParsedBody {
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    let mut section = Section::Preamble;
    let mut preamble = Vec::new();
    let mut summary_lines = Vec::new();
    let mut points_lines = Vec::new();
    let mut problem_lines = Vec::new();
    let mut goal_lines = Vec::new();
    let mut criteria_lines = Vec::new();
    let mut hints_lines = Vec::new();

    for raw_line in normalized.lines() {
        if let Some(next_section) = classify_heading(raw_line) {
            section = next_section;
            continue;
        }
        match section {
            Section::Preamble => preamble.push(raw_line.to_string()),
            Section::Summary => summary_lines.push(raw_line.to_string()),
            Section::Points => points_lines.push(raw_line.to_string()),
            Section::Problem => problem_lines.push(raw_line.to_string()),
            Section::Goal => goal_lines.push(raw_line.to_string()),
            Section::Criteria => criteria_lines.push(raw_line.to_string()),
            Section::Hints => hints_lines.push(raw_line.to_string()),
            Section::Other => {}
        }
    }

    let mut summary = collapse_whitespace(&join_paragraphs(&summary_lines));
    let mut goal = join_paragraphs(&goal_lines);
    let criteria = parse_bullets(&criteria_lines);
    let hints = parse_bullets(&hints_lines);

    // Graceful fallback when an issue lacks structured headings.
    if goal.is_empty() {
        let preamble_text = join_paragraphs(&preamble);
        if !preamble_text.is_empty() {
            goal = preamble_text;
        } else if !summary.is_empty() {
            goal = summary.clone();
        }
    }
    if summary.is_empty() && !goal.is_empty() {
        summary = first_sentence_or_line(&goal, 110);
    }

    ParsedBody {
        points: join_paragraphs(&points_lines).trim().parse().ok().filter(|&points| points > 0),
        summary,
        problem: join_paragraphs(&problem_lines),
        goal,
        criteria,
        hints,
    }
}

/// Extract fallback category/tier from GitHub Issue Form dropdown sections
/// (`### Category` / `### Tier`) when labels are missing.
pub fn parse_form_fallback_meta(body: &str) -> (Option<Category>, Option<Tier>) {
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    let mut mode = 0u8; // 1 = category, 2 = tier
    let mut cat = None;
    let mut tier = None;
    for raw_line in normalized.lines() {
        let t = raw_line.trim();
        if t.starts_with('#') {
            let h = t.trim_start_matches('#').trim().to_ascii_lowercase();
            mode = match h.as_str() {
                "category" => 1,
                "tier" => 2,
                _ => 0,
            };
            continue;
        }
        if t.is_empty() || is_no_response(t) {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if mode == 1 && cat.is_none() {
            if lower.contains("security") {
                cat = Some(Category::Security);
            } else if lower.contains("os") {
                cat = Some(Category::Os);
            } else if lower.contains("app") {
                cat = Some(Category::App);
            }
        } else if mode == 2 && tier.is_none() {
            if lower.contains("boss") {
                tier = Some(Tier::Boss);
            } else if lower.contains("small") {
                tier = Some(Tier::Small);
            } else if lower.contains("medium") {
                tier = Some(Tier::Medium);
            }
        }
    }
    (cat, tier)
}

/// Sort missions for display:
/// 1. Open missions before closed missions.
/// 2. Among open missions, featured missions first.
/// 3. Highest issue number first (newest first).
pub fn sort_missions(missions: &mut [Mission]) {
    missions.sort_by(|a, b| {
        a.closed
            .cmp(&b.closed)
            .then_with(|| b.featured.cmp(&a.featured))
            .then_with(|| b.number.cmp(&a.number))
    });
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let ellipsis = "...";
    if max_bytes <= ellipsis.len() {
        return String::new();
    }
    let limit = max_bytes - ellipsis.len();
    let mut end = limit;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = s[..end].trim_end().to_string();
    out.push_str(ellipsis);
    out
}

/// Build a sharp, category-aware prompt for VioletOS Agent.
///
/// Always stays strictly under `MAX_PROMPT_BYTES` (3700 bytes, safely below
/// the 3800-byte budget and 4096-byte `/tmp/.faceplate-send` limit), while
/// preserving the mission header, category instructions, and any user notes.
pub fn compose_agent_prompt(mission: &Mission, extra_notes: &str) -> String {
    let header = format!(
        "VioletOS Mission #{num}: {title}\nCategory: {cat} | Tier: {tier}\nIssue: {url}\n",
        num = mission.number,
        title = mission.title.trim(),
        cat = mission.category.label(),
        tier = mission.tier.label(),
        url = if mission.url.is_empty() {
            format!("https://github.com/Immortal-Protocols/VioletOS/issues/{}", mission.number)
        } else {
            mission.url.clone()
        },
    );

    let directive = match mission.category {
        Category::App => format!(
            "\nInstructions:\nBuild this VioletOS app in Faceplate Round 5 style, test it thoroughly (host unit tests + aarch64 build), install it on the connected VioletOS phone, and offer to publish the repo to GitHub with topic `violetos` referencing Immortal-Protocols/VioletOS#{}.\n",
            mission.number
        ),
        Category::Os => format!(
            "\nInstructions:\nInspect Immortal-Protocols/VioletOS, implement this OS improvement cleanly with zero regressions, run unit tests and aarch64 build verification, and open a pull request containing `Closes #{}`.\n",
            mission.number
        ),
        Category::Security => format!(
            "\nInstructions:\nAudit, test, and verify the target security boundary in Immortal-Protocols/VioletOS. Open a hardening/test pull request referencing #{} — or, if you discover a live exploitable vulnerability, stop public disclosure and draft a private GitHub Security Advisory instead.\n",
            mission.number
        ),
    };

    let notes_trimmed = extra_notes.trim();
    let notes_block = if notes_trimmed.is_empty() {
        String::new()
    } else {
        // Reserve at most 1000 bytes for extra_notes so the mission still fits cleanly.
        let capped_notes = truncate_utf8(notes_trimmed, 1000);
        format!("\nAdditional instructions from user:\n{capped_notes}\n")
    };

    // Build optional middle body sections: Goal, Acceptance Criteria, Hints.
    let mut middle = String::new();
    if !mission.problem.trim().is_empty() {
        middle.push_str("\nProblem:\n");
        middle.push_str(mission.problem.trim());
        middle.push('\n');
    }
    let goal_text = if !mission.goal.trim().is_empty() {
        mission.goal.trim()
    } else {
        mission.summary.trim()
    };
    if !goal_text.is_empty() {
        middle.push_str("\nGoal:\n");
        middle.push_str(goal_text);
        middle.push('\n');
    }
    if !mission.criteria.is_empty() {
        middle.push_str("\nAcceptance Criteria:\n");
        for item in &mission.criteria {
            let t = item.trim();
            if !t.is_empty() {
                middle.push_str("- ");
                middle.push_str(t);
                middle.push('\n');
            }
        }
    }
    if !mission.hints.is_empty() {
        middle.push_str("\nHints:\n");
        for item in &mission.hints {
            let t = item.trim();
            if !t.is_empty() {
                middle.push_str("- ");
                middle.push_str(t);
                middle.push('\n');
            }
        }
    }

    let fixed_len = header.len() + directive.len() + notes_block.len();
    let mut prompt = String::with_capacity(MAX_PROMPT_BYTES.min(fixed_len + middle.len()));
    prompt.push_str(&header);
    if fixed_len < MAX_PROMPT_BYTES {
        let budget = MAX_PROMPT_BYTES - fixed_len;
        if middle.len() <= budget {
            prompt.push_str(&middle);
        } else {
            let trimmed_mid = truncate_utf8(&middle, budget.saturating_sub(1));
            prompt.push_str(&trimmed_mid);
            if !trimmed_mid.is_empty() {
                prompt.push('\n');
            }
        }
    }
    prompt.push_str(&directive);
    prompt.push_str(&notes_block);

    if prompt.len() > MAX_PROMPT_BYTES {
        truncate_utf8(&prompt, MAX_PROMPT_BYTES)
    } else {
        prompt.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_mission(category: Category) -> Mission {
        Mission {
            number: 178,
            points: Some(220),
            title: "Focus Timer & Pomodoro".into(),
            category,
            tier: Tier::Medium,
            featured: true,
            closed: false,
            summary: "Tactile Faceplate timer with dot-matrix ring".into(),
            problem: String::new(),
            goal: "Build a crisp Faceplate Round 5 focus timer with haptics.".into(),
            criteria: vec![
                "Supports light and dark themes".into(),
                "Includes host unit tests".into(),
            ],
            hints: vec!["Check apps/lib/violet/src/haptic.rs".into()],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/178".into(),
            updated_at: "2026-12-06T06:00:00Z".into(),
        }
    }

    #[test]
    fn parses_standard_h2_sections() {
        let body = "\
## Summary
Tactile Faceplate timer with dot-matrix ring

## Points
220

## Goal
Build a focus timer with session presets
and local streak storage.

Second paragraph of goal.

## Acceptance Criteria
- [ ] Works in light and dark themes
- [x] Persists daily streaks under `/data/`
* Uses haptic feedback

## Hints
- Check `apps/lib/violet/src/haptic.rs`
1. Reference `apps/open/notes/`
";
        let parsed = parse_mission_body(body);
        assert_eq!(parsed.points, Some(220));
        assert_eq!(parsed.summary, "Tactile Faceplate timer with dot-matrix ring");
        assert_eq!(
            parsed.goal,
            "Build a focus timer with session presets and local streak storage.\n\nSecond paragraph of goal."
        );
        assert_eq!(
            parsed.criteria,
            vec![
                "Works in light and dark themes",
                "Persists daily streaks under `/data/`",
                "Uses haptic feedback",
            ]
        );
        assert_eq!(
            parsed.hints,
            vec![
                "Check `apps/lib/violet/src/haptic.rs`",
                "Reference `apps/open/notes/`",
            ]
        );
    }

    #[test]
    fn parses_github_issue_form_h3_and_ignores_no_response() {
        let body = "\
### Category

Security Testing (mission:security)

### Tier

Boss (tier:boss)

### Summary

Audit Sentinel IPC and path boundaries

### Goal

Verify untrusted apps cannot escape `/data/<app>`.

### Acceptance Criteria

- [ ] Deny `/tmp/.faceplate-send` for installed apps

### Hints

_No response_
";
        let parsed = parse_mission_body(body);
        assert_eq!(parsed.summary, "Audit Sentinel IPC and path boundaries");
        assert_eq!(parsed.goal, "Verify untrusted apps cannot escape `/data/<app>`.");
        assert_eq!(
            parsed.criteria,
            vec!["Deny `/tmp/.faceplate-send` for installed apps"]
        );
        assert!(parsed.hints.is_empty());

        let (cat, tier) = parse_form_fallback_meta(body);
        assert_eq!(cat, Some(Category::Security));
        assert_eq!(tier, Some(Tier::Boss));
    }

    #[test]
    fn plain_body_falls_back_gracefully() {
        let body = "Add a quick compass calibration helper.\n\nKeep the UI minimal and tactile.";
        let parsed = parse_mission_body(body);
        assert_eq!(
            parsed.goal,
            "Add a quick compass calibration helper.\n\nKeep the UI minimal and tactile."
        );
        assert_eq!(parsed.summary, "Add a quick compass calibration helper.");
        assert!(parsed.criteria.is_empty());
        assert!(parsed.hints.is_empty());
    }

    #[test]
    fn cleans_mission_title_prefix() {
        assert_eq!(
            clean_mission_title("[Mission] Focus Timer & Pomodoro"),
            "Focus Timer & Pomodoro"
        );
        assert_eq!(
            clean_mission_title("  [mission]: Unit Converter  "),
            "Unit Converter"
        );
        assert_eq!(clean_mission_title("   "), "Untitled Mission");
    }

    #[test]
    fn composes_category_aware_prompts() {
        let app_prompt = compose_agent_prompt(&sample_mission(Category::App), "");
        assert!(app_prompt.contains("VioletOS Mission #178: Focus Timer & Pomodoro"));
        assert!(app_prompt.contains("violetos"));
        assert!(app_prompt.contains("Immortal-Protocols/VioletOS#178"));
        assert!(!app_prompt.contains("Additional instructions from user:"));

        let os_prompt = compose_agent_prompt(&sample_mission(Category::Os), "");
        assert!(os_prompt.contains("Closes #178"));
        assert!(os_prompt.contains("Immortal-Protocols/VioletOS"));

        let sec_prompt = compose_agent_prompt(&sample_mission(Category::Security), "");
        assert!(sec_prompt.contains("Security Advisory"));
        assert!(sec_prompt.contains("#178"));
    }

    #[test]
    fn appends_extra_notes_and_enforces_byte_cap() {
        let mut huge = sample_mission(Category::Os);
        huge.goal = "Very detailed requirement with emoji 🚀 and info. ".repeat(120);
        huge.criteria = (0..40)
            .map(|i| format!("Criterion number {i} with extra descriptive details"))
            .collect();
        let prompt = compose_agent_prompt(&huge, "Use dark theme by default and target Moto G Pure.");
        assert!(
            prompt.len() <= MAX_PROMPT_BYTES,
            "prompt len {} exceeded {}",
            prompt.len(),
            MAX_PROMPT_BYTES
        );
        assert!(prompt.len() < 3800);
        assert!(prompt.contains("Closes #178"));
        assert!(prompt.contains("Additional instructions from user:\nUse dark theme by default and target Moto G Pure."));
    }

    #[test]
    fn sorts_open_featured_newest_first() {
        let mut m1 = sample_mission(Category::App);
        m1.number = 10;
        m1.featured = false;
        m1.closed = false;

        let mut m2 = sample_mission(Category::Os);
        m2.number = 12;
        m2.featured = true;
        m2.closed = false;

        let mut m3 = sample_mission(Category::Security);
        m3.number = 15;
        m3.featured = false;
        m3.closed = false;

        let mut m4 = sample_mission(Category::App);
        m4.number = 20;
        m4.featured = true;
        m4.closed = true;

        let mut list = vec![m1, m4, m3, m2];
        sort_missions(&mut list);
        let nums: Vec<u64> = list.iter().map(|m| m.number).collect();
        assert_eq!(nums, vec![12, 15, 10, 20]);
    }

    #[test]
    fn dot_avatar_is_deterministic_mirrored_and_center_lit() {
        for handle in ["nskpaun", "wonderdawg", "Leanderlorenzo", "", "a"] {
            let bits = dot_avatar_bits(handle);
            assert_eq!(bits, dot_avatar_bits(handle), "must be deterministic");
            // Center dot (x=2, y=2) is always lit.
            assert_ne!(bits[2] & (1 << 2), 0, "center dot must be on for {handle}");
            // Every row must be symmetric left-to-right across the 5 columns.
            for (y, &row) in bits.iter().enumerate() {
                assert_eq!(row & !0x1F, 0, "only lower 5 bits used on row {y}");
                assert_eq!((row >> 0) & 1, (row >> 4) & 1, "col 0 == col 4 on row {y}");
                assert_eq!((row >> 1) & 1, (row >> 3) & 1, "col 1 == col 3 on row {y}");
            }
        }
        // Distinct handles produce distinct patterns.
        assert_ne!(dot_avatar_bits("nskpaun"), dot_avatar_bits("wonderdawg"));
    }

    #[test]
    fn formats_points_and_ranks_contributors() {
        assert_eq!(format_points(0), "0");
        assert_eq!(format_points(630), "630");
        assert_eq!(format_points(8686), "8,686");
        assert_eq!(format_points(26176), "26,176");
        assert_eq!(format_points(1_234_567), "1,234,567");

        let mut list = vec![
            Contributor {
                rank: 0,
                handle: "Leanderlorenzo".into(),
                display_name: "Leanderlorenzo".into(),
                points: 630,
                contributions: 2,
                pr_count: 2,
                areas: vec!["runtime".into()],
                made: vec![],
                stamps: vec![],
                first: "dec 2026".into(),
            },
            Contributor {
                rank: 0,
                handle: "nskpaun".into(),
                display_name: "Nathan Spaun".into(),
                points: 26176,
                contributions: 126,
                pr_count: 124,
                areas: vec!["kernel".into()],
                made: vec![],
                stamps: vec![],
                first: "nov 2026".into(),
            },
            Contributor {
                rank: 0,
                handle: "wonderdawg".into(),
                display_name: "Farb Nivi".into(),
                points: 8686,
                contributions: 46,
                pr_count: 16,
                areas: vec!["hardware".into()],
                made: vec![],
                stamps: vec![],
                first: "nov 2026".into(),
            },
        ];
        sort_and_rank_contributors(&mut list);
        assert_eq!(list[0].handle, "nskpaun");
        assert_eq!(list[0].rank, 1);
        assert_eq!(list[1].handle, "wonderdawg");
        assert_eq!(list[1].rank, 2);
        assert_eq!(list[2].handle, "Leanderlorenzo");
        assert_eq!(list[2].rank, 3);
    }
}
