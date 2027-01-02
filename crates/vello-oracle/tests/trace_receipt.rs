#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Synthetic checks for the raw completed-work trace receipt (`support/trace_receipt.rs`).
//!
//! No GPU, no clock read and no measurement: the receipt grammar, the stage split and the
//! claim policy are exercised on made-up instants and sample counts. `engine_trace.rs`
//! prints its receipts with the same functions, so the lines checked here are the lines it
//! emits; what this cannot check is that a device produced them, or how fast it was.
//!
//! Run: `cargo test -p vello-oracle --test trace_receipt`

use std::time::Duration;

#[path = "support/matched_stats.rs"]
mod matched_stats;
#[path = "support/trace_receipt.rs"]
mod trace_receipt;

use trace_receipt::{Receipt, claim, quiet, raw, stages, summary, summed};

fn ns(nanos: u64) -> Duration {
    Duration::from_nanos(nanos)
}

/// The driver's five instants for a frame whose stages take `record`, `submit`, `copy` and
/// `completion` nanoseconds.
fn instants(record: u64, submit: u64, copy: u64, completion: u64) -> [Duration; 5] {
    let mut at = 0;
    let mut points = [ns(0); 5];
    for (slot, stage) in points[1..]
        .iter_mut()
        .zip([record, submit, copy, completion])
    {
        at += stage;
        *slot = ns(at);
    }
    points
}

fn receipt(load: &str) -> Receipt {
    Receipt::from_lookup(
        "ENG03_IDENTITY",
        vec![
            ("mode", "gpu".to_owned()),
            ("engine", "sumie".to_owned()),
            ("format", "Bgra8Unorm".to_owned()),
        ],
        |name| {
            Some(match name {
                "source" => "c0ffee".to_owned(),
                "binary" => "sha256:0123".to_owned(),
                "machine" => "M4_Pro".to_owned(),
                "toolchain" => "rustc-1.100".to_owned(),
                "power" => "ac".to_owned(),
                "thermal" => "nominal".to_owned(),
                // The last asserted field, so a caller can vary only what it means to.
                "load" => load.to_owned(),
                _ => return None,
            })
        },
    )
}

/// One engine and mode's per-boundary series, filled the way the driver fills them.
struct Series {
    record: Vec<u64>,
    submit: Vec<u64>,
    copy: Vec<u64>,
    completion: Vec<u64>,
    lines: Vec<String>,
}

impl Series {
    fn run(head: &[(&str, String)], frames: usize) -> Self {
        let mut series = Self {
            record: Vec::new(),
            submit: Vec::new(),
            copy: Vec::new(),
            completion: Vec::new(),
            lines: Vec::new(),
        };
        for sample in 0..frames {
            // A different duration every frame, so a percentile cannot pass by accident.
            let record = 100 + u64::try_from(sample % 7).unwrap();
            let submit = 20 + u64::try_from(sample % 5).unwrap();
            let copy = 30 + u64::try_from(sample % 3).unwrap();
            let completion = 400 + u64::try_from(sample % 11).unwrap();
            let stage = stages(instants(record, submit, copy, completion)).expect("ordered");
            assert_eq!(
                stage.total(),
                Some(record + submit + copy + completion),
                "the stages must add up to the measured span"
            );
            series.lines.push(raw(
                "ENG03_RAW",
                head,
                sample,
                &[
                    ("record_ns", stage.record),
                    ("submit_ns", stage.submit),
                    ("copy_ns", stage.copy),
                    ("completion_ns", stage.completion),
                    ("total_ns", stage.total().expect("fits")),
                ],
            ));
            series.record.push(stage.record);
            series.submit.push(stage.submit);
            series.copy.push(stage.copy);
            series.completion.push(stage.completion);
        }
        series
    }

    fn boundary(&self, name: &str) -> &[u64] {
        match name {
            "record" => &self.record,
            "submit" => &self.submit,
            "copy" => &self.copy,
            "completion" => &self.completion,
            other => panic!("no boundary {other}"),
        }
    }
}

#[test]
fn a_thousand_frames_keep_their_order_and_carry_tails() {
    let head = [
        ("case", "1/List/true/false".to_owned()),
        ("engine", "sumie".to_owned()),
    ];
    let series = Series::run(&head, 1000);
    let receipt = receipt("0.4");
    assert!(receipt.complete());

    // Raw order is the measurement order: one line per frame, sample indices ascending.
    assert_eq!(series.lines.len(), 1000);
    for (i, line) in series.lines.iter().enumerate() {
        assert!(
            line.starts_with("ENG03_RAW case=1/List/true/false engine=sumie"),
            "{line}"
        );
        assert!(line.contains(&format!(" sample={i} record_ns=")), "{line}");
        assert!(!line.contains("p50_ns"), "{line}");
    }

    let mut aggregates = Vec::new();
    for boundary in ["record", "submit", "copy", "completion"] {
        let values = series.boundary(boundary);
        assert_eq!(values.len(), 1000);
        let stats = matched_stats::percentiles(values).expect("a thousand frames");
        let claim = claim(receipt.complete(), quiet(receipt.load()), Some(stats));
        let line = summary(
            "ENG03_STATS",
            &[
                ("case", "1/List/true/false".to_owned()),
                ("engine", "sumie".to_owned()),
                ("boundary", boundary.to_owned()),
            ],
            values.len(),
            &claim,
        );
        assert!(
            line.ends_with(&format!(
                "n=1000 p50_ns={} p95_ns={} p99_ns={}",
                stats[0], stats[1], stats[2]
            )),
            "{line}"
        );
        assert!(!line.contains("withheld"), "{line}");
        aggregates.push(stats);
    }

    // The corpus aggregate is the sum of the per-boundary medians, not a pooled percentile.
    let total = summed(
        aggregates
            .iter()
            .map(|stats| [stats[0], stats[1], stats[2]]),
    )
    .expect("one case");
    for (slot, expected) in total.iter().enumerate() {
        assert_eq!(
            *expected,
            aggregates.iter().map(|stats| stats[slot]).sum::<u64>()
        );
    }
}

#[test]
fn forty_frames_on_a_busy_host_claim_nothing() {
    let head = [("case", "1/List/true/false".to_owned())];
    let series = Series::run(&head, 40);
    let receipt = receipt("6.14");
    assert!(
        receipt.complete(),
        "the fields are there; the host is not quiet"
    );
    let values = series.boundary("submit");
    // `matched_stats` refuses a tail below a thousand observations, so nothing to claim.
    assert_eq!(matched_stats::percentiles(values), None);
    let claim = claim(
        receipt.complete(),
        quiet(receipt.load()),
        matched_stats::percentiles(values),
    );
    assert_eq!(
        claim,
        Err(vec![
            trace_receipt::Withheld::Samples,
            trace_receipt::Withheld::Load,
        ])
    );
    let line = summary("ENG03_STATS", &head, values.len(), &claim);
    assert_eq!(
        line,
        "ENG03_STATS case=1/List/true/false n=40 tails=withheld reason=samples,load"
    );
    assert!(!line.contains("p99_ns"), "{line}");
}

#[test]
fn an_unasserted_receipt_withholds_even_with_a_thousand_frames() {
    let head = [("case", "1/List/true/false".to_owned())];
    let series = Series::run(&head, 1000);
    let unset = Receipt::from_lookup("ENG03_IDENTITY", Vec::new(), |_| None);
    assert!(!unset.complete());
    let values = series.boundary("completion");
    let claim = claim(
        unset.complete(),
        quiet(unset.load()),
        matched_stats::percentiles(values),
    );
    // An unasserted load is not a quiet host either: silence is not idleness.
    assert_eq!(
        claim,
        Err(vec![
            trace_receipt::Withheld::Protocol,
            trace_receipt::Withheld::Load,
        ])
    );
    assert!(unset.line().ends_with("protocol=incomplete"));
}

#[test]
fn the_environment_receipt_reads_only_its_own_prefix() {
    // A prefix nobody sets: the receipt cannot pick up another process's assertions, and an
    // unset environment leaves every required field missing rather than defaulted.
    let unset = Receipt::from_env("ENG03_TRACE_TEST_SURELY_UNSET", Vec::new());
    assert!(!unset.complete());
    assert_eq!(unset.missing(), trace_receipt::REQUIRED);
    assert_eq!(unset.get("load"), Some(""));
    assert!(unset.line().ends_with("protocol=incomplete"));
}

#[test]
fn the_balanced_modes_of_one_cycle_cover_both_positions() {
    // The driver orders its native/copy modes with this helper, so that over four cycles each
    // mode holds the first and the second position equally often.
    let order: Vec<[usize; 2]> = (0..4).map(matched_stats::engine_order).collect();
    assert_eq!(order, [[0, 1], [1, 0], [1, 0], [0, 1]]);
    assert_eq!(order[0][0] + order[1][0] + order[2][0] + order[3][0], 2);
}
