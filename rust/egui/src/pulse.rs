use crate::model::{UsagePulseModel, UsagePulseProvider};
use std::collections::HashMap;

pub const PULSE_BUCKET_MS: u64 = 15_000;
pub const PULSE_BUCKETS: usize = 60;
pub const PULSE_VIEW_OPTIONS: [i64; 4] = [900, 3600, 28_800, 86_400];
/// Custom graph views: 5 minutes to the 24 hours of history kept.
pub const PULSE_VIEW_MIN: i64 = 300;
pub const PULSE_VIEW_MAX: i64 = 86_400;
pub const PULSE_REFRESH_MIN: i64 = 10;
pub const PULSE_REFRESH_MAX: i64 = 300;
pub const PULSE_REFRESH_OPTIONS: [i64; 5] = [10, 20, 60, 120, 300];

pub const PULSE_STACK_SPECS: [(&str, &str, [u8; 3]); 3] = [
    ("output", "Output", [0xE6, 0x9F, 0x00]),
    ("uncached", "Uncached in", [0x56, 0xB4, 0xE9]),
    ("cached", "Cached in", [0x00, 0x9E, 0x73]),
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PulseBucketStat {
    pub cached: f64,
    pub output: f64,
    pub uncached: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PulseModelStat {
    pub model: String,
    pub total: f64,
    pub peak: f64,
    pub cached: f64,
    pub output: f64,
    pub uncached: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PulseTotals {
    pub cached: f64,
    pub output: f64,
    pub uncached: f64,
    pub total: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PulseView {
    pub buckets: Vec<PulseBucketStat>,
    pub models: Vec<PulseModelStat>,
    pub peak: f64,
    pub peak_tok_per_sec: f64,
    pub now_tok_per_sec: f64,
    pub totals: PulseTotals,
    pub bucket_ms: u64,
    pub range_seconds: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XTickAnchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub struct XAxisTick {
    pub frac: f32,
    pub label: String,
    pub anchor: XTickAnchor,
}

pub fn pulse_key(provider: &str, account: Option<&str>) -> String {
    match account {
        Some(a) if !a.is_empty() => format!("{provider}\u{0000}{a}"),
        _ => provider.to_string(),
    }
}

pub fn format_pulse_view(seconds: i64) -> String {
    if seconds < 3600 || seconds % 3600 != 0 {
        format!("{} min", ((seconds as f64) / 60.0).round() as i64)
    } else if seconds == 3600 {
        "1 hour".to_string()
    } else {
        format!("{} hours", seconds / 3600)
    }
}

pub fn format_pulse_span(seconds: i64) -> String {
    if seconds % 3600 == 0 {
        format!("{}h", seconds / 3600)
    } else {
        format!("{}m", ((seconds as f64) / 60.0).round() as i64)
    }
}

pub fn format_pulse_refresh(seconds: i64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds % 60 == 0 {
        format!("{} min", seconds / 60)
    } else {
        format!("{:.1} min", seconds as f64 / 60.0)
    }
}

pub fn build_pulse_view(
    models: &[UsagePulseModel],
    bucket_ms: u64,
    bucket_count: usize,
) -> PulseView {
    let mut n = bucket_count.max(1);
    for m in models {
        n = n.max(m.cached.len()).max(m.output.len()).max(m.uncached.len());
    }
    let mut buckets = vec![PulseBucketStat::default(); n];
    let mut stats = Vec::with_capacity(models.len());
    let mut totals = PulseTotals::default();

    for m in models {
        let mut cached = 0.0;
        let mut output = 0.0;
        let mut uncached = 0.0;
        let mut peak = 0.0;
        for (i, bucket) in buckets.iter_mut().enumerate() {
            let c = m.cached.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
            let o = m.output.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
            let u = m.uncached.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
            let total = c + o + u;
            bucket.cached += c;
            bucket.output += o;
            bucket.uncached += u;
            bucket.total += total;
            cached += c;
            output += o;
            uncached += u;
            if total > peak {
                peak = total;
            }
        }
        let total = cached + output + uncached;
        if total > 0.0 {
            stats.push(PulseModelStat {
                model: m.model.clone(),
                total,
                peak,
                cached,
                output,
                uncached,
            });
        }
        totals.cached += cached;
        totals.output += output;
        totals.uncached += uncached;
        totals.total += total;
    }

    stats.sort_by(|a, b| {
        b.total
            .partial_cmp(&a.total)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let peak = buckets.iter().map(|b| b.total).fold(0.0_f64, f64::max);
    let per_second = (bucket_ms as f64 / 1000.0).max(1e-9);
    let now_tok_per_sec = buckets.last().map(|b| b.total).unwrap_or(0.0) / per_second;
    let range_seconds = ((bucket_count.max(1) as u64).saturating_mul(bucket_ms) / 1000).max(1) as i64;

    PulseView {
        buckets,
        models: stats,
        peak,
        peak_tok_per_sec: peak / per_second,
        now_tok_per_sec,
        totals,
        bucket_ms,
        range_seconds,
    }
}

/// The series a graph view draws (`pulseFrame` in src/lib/pulse.ts): a preset
/// uses its own grid; any other length takes the shortest stored grid that
/// covers it and keeps its newest buckets.
pub fn select_pulse_view(pulse: &UsagePulseProvider, view_seconds: i64) -> PulseView {
    const RANGES: [(u64, u64, usize); 4] =
        [(900_000, PULSE_BUCKET_MS, PULSE_BUCKETS), (3_600_000, 60_000, 60), (28_800_000, 480_000, 60), (86_400_000, 1_440_000, 60)];
    let wanted = view_seconds.clamp(PULSE_VIEW_MIN, PULSE_VIEW_MAX) as u64 * 1000;
    let (range_ms, default_bucket_ms, bucket_count) =
        RANGES.iter().copied().find(|r| r.0 >= wanted).unwrap_or(RANGES[3]);
    let (models, bucket_ms): (&[UsagePulseModel], u64) = if range_ms == 900_000 {
        (&pulse.models, PULSE_BUCKET_MS)
    } else {
        match pulse.views.iter().find(|v| v.range_ms == range_ms) {
            Some(frame) => (&frame.models, if frame.bucket_ms > 0 { frame.bucket_ms } else { default_bucket_ms }),
            None => (&[], default_bucket_ms),
        }
    };
    let keep = ((wanted as f64 / bucket_ms as f64).round() as usize).clamp(1, bucket_count);
    let mut view = if keep == bucket_count {
        build_pulse_view(models, bucket_ms, bucket_count)
    } else {
        let tail = |xs: &[f64]| xs[xs.len().saturating_sub(keep)..].to_vec();
        let cropped: Vec<UsagePulseModel> = models
            .iter()
            .map(|m| UsagePulseModel {
                model: m.model.clone(),
                cached: tail(&m.cached),
                output: tail(&m.output),
                uncached: tail(&m.uncached),
            })
            .collect();
        build_pulse_view(&cropped, bucket_ms, keep)
    };
    view.range_seconds = ((keep as u64 * bucket_ms) / 1000).max(1) as i64;
    view
}

/// Returns bar segment heights in `[output, uncached, cached]` bottom-to-top order.
pub fn bar_segment_heights(
    output: f64,
    uncached: f64,
    cached: f64,
    bar_h: f32,
    min_segment: f32,
) -> [f32; 3] {
    if !bar_h.is_finite() || bar_h <= 0.0 {
        return [0.0; 3];
    }
    let vals = [output, uncached, cached];
    let active: Vec<(usize, f64)> = vals
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, v)| v.is_finite() && *v > 0.0)
        .collect();
    if active.is_empty() {
        return [0.0; 3];
    }

    let weights: Vec<f64> = active.iter().map(|(_, v)| v.sqrt()).collect();
    let wsum: f64 = {
        let s: f64 = weights.iter().sum();
        if s > 0.0 { s } else { 1.0 }
    };
    let min_h = min_segment.max(0.0).min(bar_h / active.len() as f32);
    let mut hs: Vec<f32> = weights
        .iter()
        .map(|w| min_h.max(bar_h * (*w / wsum) as f32))
        .collect();

    let mut sum: f32 = hs.iter().sum();
    if sum > bar_h {
        let mut excess = sum - bar_h;
        let mut order: Vec<usize> = (0..hs.len()).collect();
        order.sort_by(|&a, &b| {
            hs[b]
                .partial_cmp(&hs[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for idx in order {
            if excess <= 0.0 {
                break;
            }
            let take = (hs[idx] - min_h).max(0.0).min(excess);
            hs[idx] -= take;
            excess -= take;
        }
        sum = hs.iter().sum();
        if sum > bar_h && sum > 0.0 {
            let k = bar_h / sum;
            for h in &mut hs {
                *h *= k;
            }
        }
    }

    let mut out = [0.0_f32; 3];
    for ((slot, _), h) in active.into_iter().zip(hs) {
        out[slot] = h;
    }
    out
}

pub fn fmt_rate(tok_per_sec: f64) -> String {
    if !tok_per_sec.is_finite() || tok_per_sec <= 0.0 {
        return "0".into();
    }
    if tok_per_sec >= 10_000.0 {
        return format!("{}k", (tok_per_sec / 1000.0).round() as i64);
    }
    if tok_per_sec >= 1000.0 {
        return format!("{:.1}k", tok_per_sec / 1000.0);
    }
    if tok_per_sec >= 10.0 {
        return format!("{}", tok_per_sec.round() as i64);
    }
    if tok_per_sec < 0.01 {
        return "<0.01".into();
    }
    if tok_per_sec >= 1.0 {
        let s = format!("{tok_per_sec:.1}");
        return s.strip_suffix(".0").unwrap_or(&s).to_string();
    }
    let s = format!("{tok_per_sec:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn fmt_axis_tick(value: f64, peak: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "0".into();
    }
    if value >= 1000.0 || peak >= 100.0 {
        return fmt_rate(value);
    }
    let step = peak / 4.0;
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else if step >= 0.01 {
        2
    } else {
        3
    };
    format!("{value:.decimals$}")
}

pub fn x_axis_ticks(range_seconds: i64) -> Vec<XAxisTick> {
    let steps = if range_seconds <= 900 { 3 } else { 4 };
    (0..=steps)
        .map(|i| {
            let frac = i as f32 / steps as f32;
            let label = if i == steps {
                "now".to_string()
            } else {
                let offset = ((range_seconds as f64) * (1.0 - i as f64 / steps as f64)).round() as i64;
                format!("-{}", format_pulse_span(offset))
            };
            let anchor = if i == 0 {
                XTickAnchor::Start
            } else if i == steps {
                XTickAnchor::End
            } else {
                XTickAnchor::Middle
            };
            XAxisTick {
                frac,
                label,
                anchor,
            }
        })
        .collect()
}

pub fn model_key(model: &str) -> String {
    let lower = model.to_lowercase();
    lower.rsplit('/').next().unwrap_or(&lower).to_string()
}

pub fn catalog_label_for(labels: &HashMap<String, String>, id: &str) -> String {
    if let Some(v) = labels.get(id) {
        return v.clone();
    }
    let key = model_key(id);
    let mut best: Option<(&str, &str)> = None;
    for (k, v) in labels {
        if model_key(k) == key && best.is_none_or(|(bk, _)| k.as_str() < bk) {
            best = Some((k.as_str(), v.as_str()));
        }
    }
    best.map(|(_, v)| v.to_string()).unwrap_or_else(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::UsagePulseView;

    #[test]
    fn bar_segments_preserve_stack_order_minimums_and_sum() {
        let hs = bar_segment_heights(1.0, 100.0, 10_000.0, 20.0, 1.5);
        assert!(hs.iter().all(|&h| h >= 1.5 - 0.01));
        assert!(hs.iter().sum::<f32>() <= 20.0 + 0.01);
        assert!(hs[2] > hs[1] && hs[1] >= hs[0]);

        let single = bar_segment_heights(0.0, 50.0, 0.0, 12.0, 1.5);
        assert_eq!(single[0], 0.0);
        assert!((single[1] - 12.0).abs() < 0.01);
        assert_eq!(single[2], 0.0);

        let tiny = bar_segment_heights(10.0, 10.0, 10.0, 3.0, 1.5);
        assert!(tiny.iter().all(|&h| h >= 1.0 - 0.01));
        assert!(tiny.iter().sum::<f32>() <= 3.0 + 0.01);
    }

    #[test]
    fn fmt_rate_and_axis_ticks_match_js_boundaries() {
        assert_eq!(fmt_rate(0.0), "0");
        assert_eq!(fmt_rate(-5.0), "0");
        assert_eq!(fmt_rate(0.005), "<0.01");
        assert_eq!(fmt_rate(0.5), "0.5");
        assert_eq!(fmt_rate(0.25), "0.25");
        assert_eq!(fmt_rate(1.0), "1");
        assert_eq!(fmt_rate(2.4), "2.4");
        assert_eq!(fmt_rate(10.4), "10");
        assert_eq!(fmt_rate(1234.0), "1.2k");
        assert_eq!(fmt_rate(10_000.0), "10k");

        assert_eq!(fmt_axis_tick(0.0, 0.4), "0");
        assert_eq!(fmt_axis_tick(0.1, 0.4), "0.1");
        assert_eq!(fmt_axis_tick(25.0, 100.0), "25");
    }

    #[test]
    fn x_axis_ticks_for_15m_and_1h() {
        let t900: Vec<String> = x_axis_ticks(900).into_iter().map(|t| t.label).collect();
        assert_eq!(t900, vec!["-15m", "-10m", "-5m", "now"]);

        let t3600 = x_axis_ticks(3600);
        let labels: Vec<String> = t3600.iter().map(|t| t.label.clone()).collect();
        assert_eq!(labels, vec!["-1h", "-45m", "-30m", "-15m", "now"]);
        assert_eq!(t3600[0].anchor, XTickAnchor::Start);
        assert_eq!(t3600[2].anchor, XTickAnchor::Middle);
        assert_eq!(t3600[4].anchor, XTickAnchor::End);
    }

    #[test]
    fn select_pulse_view_and_catalog_labels() {
        let p = UsagePulseProvider {
            provider: "claude".into(),
            account: None,
            end_ms: 0,
            last_activity_ms: None,
            models: vec![UsagePulseModel {
                model: "claude-sonnet".into(),
                cached: vec![0.0, 150.0],
                output: vec![0.0, 30.0],
                uncached: vec![0.0, 0.0],
            }],
            views: vec![UsagePulseView {
                range_ms: 3_600_000,
                bucket_ms: 60_000,
                end_ms: 0,
                models: vec![UsagePulseModel {
                    model: "claude-opus".into(),
                    cached: vec![600.0],
                    output: vec![0.0],
                    uncached: vec![0.0],
                }],
            }],
        };

        let v15 = select_pulse_view(&p, 900);
        assert_eq!(v15.buckets.len(), 60);
        assert_eq!(v15.totals.total, 180.0);
        assert!((v15.peak_tok_per_sec - 12.0).abs() < 1e-6);

        let v1h = select_pulse_view(&p, 3600);
        assert_eq!(v1h.totals.total, 600.0);
        assert!((v1h.peak_tok_per_sec - 10.0).abs() < 1e-6);

        let v8h = select_pulse_view(&p, 28_800);
        assert_eq!(v8h.totals.total, 0.0);

        let mut labels = HashMap::new();
        labels.insert("k3".into(), "Kimi K3".into());
        assert_eq!(catalog_label_for(&labels, "kimi-code/k3"), "Kimi K3");
        assert_eq!(catalog_label_for(&labels, "unknown"), "unknown");
    }

    #[test]
    fn select_pulse_view_preserves_range_seconds_when_model_exceeds_nominal_buckets() {
        let p = UsagePulseProvider {
            provider: "claude".into(),
            account: None,
            end_ms: 0,
            last_activity_ms: None,
            models: vec![UsagePulseModel {
                model: "claude-sonnet".into(),
                cached: vec![10.0; 75],
                output: vec![5.0; 75],
                uncached: vec![0.0; 75],
            }],
            views: vec![UsagePulseView {
                range_ms: 3_600_000,
                bucket_ms: 60_000,
                end_ms: 0,
                models: vec![UsagePulseModel {
                    model: "claude-opus".into(),
                    cached: vec![60.0; 72],
                    output: vec![0.0; 72],
                    uncached: vec![0.0; 72],
                }],
            }],
        };

        let v15 = select_pulse_view(&p, 900);
        assert_eq!(v15.buckets.len(), 75);
        assert_eq!(v15.range_seconds, 900);
        assert_eq!(format_pulse_view(v15.range_seconds), "15 min");
        let ticks_15: Vec<String> = x_axis_ticks(v15.range_seconds).into_iter().map(|t| t.label).collect();
        assert_eq!(ticks_15, vec!["-15m", "-10m", "-5m", "now"]);

        let v1h = select_pulse_view(&p, 3600);
        assert_eq!(v1h.buckets.len(), 72);
        assert_eq!(v1h.range_seconds, 3600);
        assert_eq!(format_pulse_view(v1h.range_seconds), "1 hour");
        let ticks_1h: Vec<String> = x_axis_ticks(v1h.range_seconds).into_iter().map(|t| t.label).collect();
        assert_eq!(ticks_1h, vec!["-1h", "-45m", "-30m", "-15m", "now"]);
    }

    #[test]
    fn custom_views_crop_the_next_longer_grid() {
        let series = |n: usize| (1..=n).map(|i| i as f64).collect::<Vec<_>>();
        let model = |n| UsagePulseModel { model: "m".into(), cached: series(n), output: series(n), uncached: series(n) };
        let p = UsagePulseProvider {
            provider: "x".into(),
            account: None,
            end_ms: 0,
            last_activity_ms: None,
            models: vec![model(60)],
            views: vec![UsagePulseView { range_ms: 28_800_000, bucket_ms: 480_000, end_ms: 0, models: vec![model(60)] }],
        };
        let five = select_pulse_view(&p, 300);
        assert_eq!(five.buckets.len(), 20);
        assert_eq!(five.range_seconds, 300);
        assert_eq!(five.buckets[0].output, 41.0);
        let two_h = select_pulse_view(&p, 7200);
        assert_eq!(two_h.buckets.len(), 15);
        assert_eq!(two_h.bucket_ms, 480_000);
        assert_eq!(two_h.buckets[14].cached, 60.0);
        assert_eq!(format_pulse_view(5400), "90 min");
        assert_eq!(format_pulse_view(7200), "2 hours");
        // No 24-hour grid: an empty view, cropped to 30 bars of 24 minutes.
        let half_day = select_pulse_view(&p, 43_200);
        assert_eq!(half_day.buckets.len(), 30);
        assert_eq!(half_day.totals.total, 0.0);
    }
}
