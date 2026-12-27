//! The compact list's row: which two numbers a card shows. Mirrors
//! `src/ui/lib/compactRow.ts` (and `cpp/src/core/compact.cpp`): the 5h
//! session and the longer cap beside it (weekly, else monthly, else daily),
//! or, for a card without plan windows, its metered headline (balance >
//! credits > spend). Cards whose windows are pools of one length show their
//! first two, tagged by the word where their labels differ.

use crate::model::{
    classify_window, display_of, format_credits, format_reset_label, format_usd, window_hours,
    window_label, Bucket, CardGroup, CardSpec,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTone {
    Normal,
    Warn,
    Danger,
    Money,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowValue {
    /// Short window tag shown before the number ("5h", "wk", "mo").
    pub tag: String,
    pub text: String,
    pub tone: RowTone,
    /// Hover text: the full window label, exact use and reset.
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowSummary {
    pub values: Vec<RowValue>,
    /// Every window unavailable (or none reported): the row says so and sinks.
    pub unavailable: bool,
}

/// Used-% color: amber from 70%, red from 90%.
pub fn used_tone(used_pct: f64) -> RowTone {
    if used_pct >= 90.0 {
        RowTone::Danger
    } else if used_pct >= 70.0 {
        RowTone::Warn
    } else {
        RowTone::Normal
    }
}

/// A card with measurements whose every window is unavailable.
pub fn fully_unavailable(group: &CardGroup) -> bool {
    !group.all_buckets.is_empty() && group.all_buckets.iter().all(|b| b.unavailable)
}

fn trim_hours(h: f64) -> String {
    if (h - h.round()).abs() < 1e-6 {
        format!("{}", h.round() as i64)
    } else {
        format!("{h}")
    }
}

fn tag_of(spec: Option<&CardSpec>, b: &Bucket) -> String {
    match classify_window(spec, b) {
        "five_hour" => "5h".into(),
        "weekly" => "wk".into(),
        "monthly" => "mo".into(),
        "daily" => "day".into(),
        _ => match window_hours(spec, b) {
            Some(h) if h > 0.0 && (h / 24.0).fract() == 0.0 => format!("{}d", trim_hours(h / 24.0)),
            Some(h) if h > 0.0 => format!("{}h", trim_hours(h)),
            _ => window_label(spec, b)
                .split_whitespace()
                .next()
                .unwrap_or("")
                .chars()
                .take(4)
                .collect::<String>()
                .to_lowercase(),
        },
    }
}

fn percent_value(spec: Option<&CardSpec>, b: &Bucket, now: i64) -> RowValue {
    let used = b.capacity.used_pct;
    RowValue {
        tag: tag_of(spec, b),
        text: format!("{}%", used.round() as i64),
        tone: used_tone(used),
        title: format!(
            "{}: {used:.1}% used · resets {}",
            window_label(spec, b),
            format_reset_label(&b.capacity, now)
        ),
    }
}

/// The first word where two labels differ, each cut to 5 characters.
pub fn distinct_words(a: &str, b: &str) -> (String, String) {
    let split = |s: &str| -> Vec<String> {
        s.split(|c: char| c.is_whitespace() || c == '·')
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (wa, wb) = (split(a), split(b));
    for i in 0..wa.len().max(wb.len()) {
        let (x, y) = (wa.get(i).cloned().unwrap_or_default(), wb.get(i).cloned().unwrap_or_default());
        if x != y {
            return (x.chars().take(5).collect(), y.chars().take(5).collect());
        }
    }
    (String::new(), String::new())
}

fn pick_plan_windows<'a>(spec: Option<&CardSpec>, plan: &[&'a Bucket]) -> Vec<&'a Bucket> {
    let kind = |b: &Bucket| classify_window(spec, b);
    let Some(five) = plan.iter().copied().find(|b| kind(b) == "five_hour") else {
        return plan.iter().copied().take(2).collect();
    };
    let long = ["weekly", "monthly", "daily"]
        .iter()
        .find_map(|k| plan.iter().copied().find(|b| kind(b) == *k))
        .or_else(|| plan.iter().copied().find(|b| !std::ptr::eq(*b, five)));
    match long {
        Some(l) => vec![five, l],
        None => vec![five],
    }
}

pub fn row_summary(spec: Option<&CardSpec>, group: &CardGroup, now: i64) -> RowSummary {
    let usable: Vec<&Bucket> = group
        .rows
        .iter()
        .map(|r| &r.bucket)
        .filter(|b| !b.unavailable && !b.info_only)
        .collect();

    let plan: Vec<&Bucket> = usable
        .iter()
        .copied()
        .filter(|b| b.tier_type != "metered" && display_of(spec, b) == "percent")
        .collect();
    if !plan.is_empty() {
        let picked = pick_plan_windows(spec, &plan);
        let mut values: Vec<RowValue> = picked.iter().map(|b| percent_value(spec, b, now)).collect();
        if values.len() == 2 && values[0].tag == values[1].tag {
            let (a, b) = distinct_words(&window_label(spec, picked[0]), &window_label(spec, picked[1]));
            if !a.is_empty() && !b.is_empty() {
                values[0].tag = a;
                values[1].tag = b;
            }
        }
        return RowSummary { values, unavailable: false };
    }

    if let Some(money) = usable
        .iter()
        .copied()
        .find(|b| display_of(spec, b) == "currency" || b.tier_type == "metered")
    {
        let c = &money.capacity;
        let finite = |v: Option<f64>| v.filter(|n| n.is_finite());
        let headline = if let Some(v) = finite(c.balance_usd) {
            Some((format_usd(v), "balance".to_string()))
        } else if let Some(v) = finite(c.balance_credits) {
            Some((format_credits(v), "credits".to_string()))
        } else {
            finite(c.spend_usd).map(|v| {
                let word = match c.spend_period_label.as_deref() {
                    Some(p) if !p.is_empty() => format!("spent {p}"),
                    _ => "spent".to_string(),
                };
                (format_usd(v), word)
            })
        };
        if let Some((text, word)) = headline {
            let title = format!("{}: {text} {word}", window_label(spec, money));
            return RowSummary {
                values: vec![RowValue { tag: String::new(), text, tone: RowTone::Money, title }],
                unavailable: false,
            };
        }
    }

    RowSummary { values: Vec::new(), unavailable: usable.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build_groups, Capacity};

    fn bucket(provider: &str, id: &str, label: &str, hours: f64, used: f64) -> Bucket {
        Bucket {
            model_id: id.into(),
            provider: provider.into(),
            account: None,
            display_name: label.into(),
            window_label: Some(label.into()),
            tier_type: "rolling_window".into(),
            capacity: Capacity {
                used_pct: used,
                reset_in_seconds: 3600,
                limit_window_hours: Some(hours),
                ..Default::default()
            },
            waste_risk: "MODERATE".into(),
            waste_score: 0.0,
            routing_priority: 1,
            last_updated: String::new(),
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: Vec::new(),
        }
    }

    #[test]
    fn five_hour_and_weekly_with_tones() {
        let buckets = vec![bucket("p", "p-wk", "Weekly", 168.0, 95.0), bucket("p", "p-5h", "5h session", 5.0, 71.0)];
        let g = &build_groups(&[], &buckets)[0];
        let s = row_summary(None, g, 0);
        assert_eq!(s.values.iter().map(|v| v.tag.as_str()).collect::<Vec<_>>(), ["5h", "wk"]);
        assert_eq!(s.values[0].text, "71%");
        assert_eq!(s.values[0].tone, RowTone::Warn);
        assert_eq!(s.values[1].tone, RowTone::Danger);
    }

    #[test]
    fn pools_of_one_kind_get_distinct_tags_and_metered_shows_balance() {
        let pools = vec![
            bucket("g", "g-pro", "Gemini 2.5 Pro", 24.0, 10.0),
            bucket("g", "g-flash", "Gemini 2.5 Flash", 24.0, 20.0),
        ];
        let g = &build_groups(&[], &pools)[0];
        let tags: Vec<String> = row_summary(None, g, 0).values.into_iter().map(|v| v.tag).collect();
        assert_eq!(tags.len(), 2);
        assert!(tags.contains(&"Pro".to_string()) && tags.contains(&"Flash".to_string()));

        let mut m = bucket("d", "d-bal", "Balance", 0.0, 0.0);
        m.tier_type = "metered".into();
        m.capacity.balance_usd = Some(3.18);
        let g = &build_groups(&[], &[m])[0];
        let s = row_summary(None, g, 0);
        assert_eq!(s.values[0].text, "$3.18");
        assert_eq!(s.values[0].tone, RowTone::Money);

        let mut dead = bucket("x", "x-5h", "5h", 5.0, 0.0);
        dead.unavailable = true;
        let g = &build_groups(&[], &[dead])[0];
        assert!(row_summary(None, g, 0).unavailable && fully_unavailable(g));
    }

    #[test]
    fn distinct_words_finds_the_first_difference() {
        assert_eq!(distinct_words("Gemini · Gemini 2.5 Pro", "Gemini · Gemini 2.5 Flash"), ("Pro".into(), "Flash".into()));
        assert_eq!(distinct_words("Same", "Same"), (String::new(), String::new()));
    }
}
