//! Receipt grammar and claim policy for the raw completed-work trace in
//! `engine_trace.rs` (`docs/plans/ASTRA-ENGINE-GAPS.md`, PERF-02/05).
//!
//! The trace prints one raw line per measured frame, in the order it measured them, then
//! one summary line per boundary. Nothing here measures or times: it formats
//! operator-asserted provenance, splits already-taken host instants into adjacent stages,
//! and decides whether a percentile may be printed at all.
//!
//! A percentile is printed only when all three hold: the provenance receipt is complete,
//! the asserted one-minute load average leaves the host quiet, and the sample count is one
//! `matched_stats::percentiles` accepts (a thousand). Otherwise the summary names what
//! withheld it. A p99 from forty frames is not a tail.
//!
//! The provenance fields are operator assertions, not attestation: a process cannot read
//! its own source revision, binary hash or thermal state. And a completed copy into an
//! offscreen texture is a copy, never a presentation.

use std::time::Duration;

/// The asserted one-minute load average above which no percentile is printed.
pub const MAX_QUIET_LOAD: f64 = 2.0;

/// What a missing or unreadable provenance field prints as, so every field has one token.
pub const ABSENT: &str = "-";

/// The provenance fields every measured process must assert, in output order.
pub const REQUIRED: [&str; 7] = [
    "source",
    "binary",
    "machine",
    "toolchain",
    "load",
    "power",
    "thermal",
];

/// The environment variable a required field is read from: `prefix` and the upper-cased name.
pub fn env_name(prefix: &str, field: &str) -> String {
    format!("{prefix}_{}", field.to_ascii_uppercase())
}

/// One token: every whitespace and control character becomes `_`.
///
/// A record is one space-separated line, so a host name or driver string carrying a space
/// has to stay inside its own field.
pub fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// One record: `tag key=value ...` in the caller's order, one line, nothing dropped.
pub fn record(tag: &str, fields: &[(&str, String)]) -> String {
    let mut out = String::from(tag);
    for (key, value) in fields {
        out.push(' ');
        out.push_str(key);
        out.push('=');
        let value = sanitize(value);
        out.push_str(if value.is_empty() { ABSENT } else { &value });
    }
    out
}

/// The provenance and measurement fields of one process, present or not.
#[derive(Clone, Debug)]
pub struct Receipt {
    tag: &'static str,
    fields: Vec<(&'static str, String)>,
}

impl Receipt {
    /// Reads each [`REQUIRED`] field through `lookup` (an absent or empty answer stays
    /// missing) and appends `measured` after them.
    pub fn from_lookup(
        tag: &'static str,
        measured: Vec<(&'static str, String)>,
        mut lookup: impl FnMut(&str) -> Option<String>,
    ) -> Self {
        let mut fields = Vec::with_capacity(measured.len() + REQUIRED.len());
        fields.extend(measured);
        for name in REQUIRED {
            fields.push((name, lookup(name).unwrap_or_default()));
        }
        Self { tag, fields }
    }

    /// [`Receipt::from_lookup`] over `ENG03_{SOURCE,BINARY,MACHINE,TOOLCHAIN,LOAD,POWER,THERMAL}`.
    pub fn from_env(tag: &'static str, measured: Vec<(&'static str, String)>) -> Self {
        Self::from_lookup(tag, measured, |name| {
            std::env::var(env_name("ENG03", name)).ok()
        })
    }

    /// One field as it was asserted, before sanitizing.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The required fields nobody asserted, in [`REQUIRED`] order.
    #[must_use]
    pub fn missing(&self) -> Vec<&'static str> {
        REQUIRED
            .into_iter()
            .filter(|name| self.get(name).is_none_or(|v| sanitize(v).is_empty()))
            .collect()
    }

    /// Whether every required field was asserted.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.missing().is_empty()
    }

    /// The asserted load average, when it parses as a finite, non-negative number.
    #[must_use]
    pub fn load(&self) -> Option<f64> {
        self.get("load")?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|load| load.is_finite() && *load >= 0.0)
    }

    /// The identity record, ending in `protocol=complete` or `protocol=incomplete`.
    #[must_use]
    pub fn line(&self) -> String {
        let mut fields = self.fields.clone();
        fields.push((
            "protocol",
            if self.complete() {
                "complete"
            } else {
                "incomplete"
            }
            .to_owned(),
        ));
        record(self.tag, &fields)
    }
}

/// A host is quiet when the asserted load average is at most [`MAX_QUIET_LOAD`].
///
/// An unasserted or unparsable load is not quiet: silence is not idleness.
#[must_use]
pub fn quiet(load: Option<f64>) -> bool {
    load.is_some_and(|load| (0.0..=MAX_QUIET_LOAD).contains(&load))
}

/// Four adjacent stages of one measured frame, in host-clock nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stages {
    /// Recording the frame into the renderer.
    pub record: u64,
    /// Encoding and submitting drawing, including any flush of pending work.
    pub submit: u64,
    /// Encoding and submitting the final presentation copy; zero when no separate copy is
    /// taken, or when the engine appends its copy to the draw encoder (`copy=integrated`).
    pub copy: u64,
    /// From the last submission to the host-visible completion the driver waited for.
    pub completion: u64,
}

impl Stages {
    /// The stage called `boundary`, in host-clock nanoseconds.
    ///
    /// `total` is the sum of the others; a name this crate does not measure is `None`, so a
    /// caller can name only what its engine really has.
    #[must_use]
    pub fn get(&self, boundary: &str) -> Option<u64> {
        match boundary {
            "record" => Some(self.record),
            "submit" => Some(self.submit),
            "copy" => Some(self.copy),
            "completion" => Some(self.completion),
            "total" => self.total(),
            _ => None,
        }
    }

    /// The whole measured span, added up: `None` when the parts do not fit in `u64` ns.
    #[must_use]
    pub fn total(&self) -> Option<u64> {
        self.record
            .checked_add(self.submit)?
            .checked_add(self.copy)?
            .checked_add(self.completion)
    }
}

/// Splits five ordered instants (frame start, recording done, submission done, copy done,
/// wait returned) into adjacent [`Stages`].
///
/// `None` when an instant goes backwards or an interval does not fit in `u64` ns, so a
/// wrapped clock reading is never reported as a stage.
#[must_use]
pub fn stages(points: [Duration; 5]) -> Option<Stages> {
    let mut ns = [0u64; 4];
    for (slot, pair) in ns.iter_mut().zip(points.windows(2)) {
        *slot = pair[1].checked_sub(pair[0])?.as_nanos().try_into().ok()?;
    }
    Some(Stages {
        record: ns[0],
        submit: ns[1],
        copy: ns[2],
        completion: ns[3],
    })
}

/// Why a summary printed no percentile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Withheld {
    /// A required provenance field was not asserted.
    Protocol,
    /// Too few observations for `matched_stats::percentiles`.
    Samples,
    /// The asserted load average left the host busy.
    Load,
}

impl Withheld {
    /// The word the summary record prints for this reason.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::Protocol => "protocol",
            Self::Samples => "samples",
            Self::Load => "load",
        }
    }
}

/// The statistics a summary may print, or every reason it may not.
///
/// `stats` comes from `matched_stats::percentiles`, which is what decides that a thousand
/// observations are the fewest that can carry a tail: this function adds the provenance and
/// host conditions around that decision rather than restating it.
///
/// # Errors
/// Every [`Withheld`] reason that applies, in `protocol`, `samples`, `load` order.
pub fn claim(
    protocol_complete: bool,
    quiet: bool,
    stats: Option<[u64; 3]>,
) -> Result<[u64; 3], Vec<Withheld>> {
    let mut withheld = Vec::new();
    if !protocol_complete {
        withheld.push(Withheld::Protocol);
    }
    if stats.is_none() {
        withheld.push(Withheld::Samples);
    }
    if !quiet {
        withheld.push(Withheld::Load);
    }
    match stats {
        Some(stats) if withheld.is_empty() => Ok(stats),
        _ => Err(withheld),
    }
}

/// One raw frame record: `head`, the sample index, then each named stage value in order.
///
/// The caller names only the stages that exist for its engine and mode, so an engine that
/// appends its copy to the draw encoder prints no `copy_ns` instead of a zero standing in
/// for a stage nobody measured.
#[must_use]
pub fn raw(tag: &str, head: &[(&str, String)], sample: usize, values: &[(&str, u64)]) -> String {
    let mut fields = head.to_vec();
    fields.push(("sample", sample.to_string()));
    for (name, value) in values {
        fields.push((*name, value.to_string()));
    }
    record(tag, &fields)
}

/// One summary record: `n=`, then `p50_ns= p95_ns= p99_ns=` or `tails=withheld reason=`.
#[must_use]
pub fn summary(
    tag: &str,
    head: &[(&str, String)],
    n: usize,
    claim: &Result<[u64; 3], Vec<Withheld>>,
) -> String {
    let mut fields = head.to_vec();
    fields.push(("n", n.to_string()));
    match claim {
        Ok([p50, p95, p99]) => {
            fields.push(("p50_ns", p50.to_string()));
            fields.push(("p95_ns", p95.to_string()));
            fields.push(("p99_ns", p99.to_string()));
        }
        Err(withheld) => {
            fields.push(("tails", "withheld".to_owned()));
            fields.push((
                "reason",
                withheld
                    .iter()
                    .map(|w| w.reason())
                    .collect::<Vec<_>>()
                    .join(","),
            ));
        }
    }
    record(tag, &fields)
}

/// The sum of one boundary's per-case statistics: the corpus's p50, p95 and p99 added up,
/// which is not a percentile of a pooled series.
///
/// `None` for an empty corpus or a sum that does not fit, so a partial corpus never prints
/// as an aggregate.
#[must_use]
pub fn summed(cases: impl IntoIterator<Item = [u64; 3]>) -> Option<[u64; 3]> {
    let mut total = [0u64; 3];
    let mut any = false;
    for case in cases {
        any = true;
        for (slot, value) in total.iter_mut().zip(case) {
            *slot = slot.checked_add(value)?;
        }
    }
    any.then_some(total)
}

#[cfg(test)]
mod tests {
    use super::{
        ABSENT, MAX_QUIET_LOAD, REQUIRED, Receipt, Stages, Withheld, claim, env_name, quiet, raw,
        record, sanitize, stages, summary, summed,
    };
    use std::time::Duration;

    fn asserted() -> Receipt {
        Receipt::from_lookup("ENG03_IDENTITY", vec![("mode", "gpu".to_owned())], |name| {
            Some(match name {
                "source" => "0123abc".to_owned(),
                "binary" => "sha256:beef".to_owned(),
                "machine" => "M4 Pro".to_owned(),
                "toolchain" => "rustc-1.100".to_owned(),
                "load" => "0.5".to_owned(),
                "power" => "ac".to_owned(),
                "thermal" => "nominal".to_owned(),
                _ => return None,
            })
        })
    }

    fn ns(n: u64) -> Duration {
        Duration::from_nanos(n)
    }

    #[test]
    fn a_record_is_one_line_with_one_token_per_value() {
        let line = record(
            "ENG03_RAW",
            &[
                ("case", "1/List/true/false".to_owned()),
                ("host", "MBP von Bob\nsecond line".to_owned()),
                ("empty", String::new()),
            ],
        );
        assert_eq!(
            line,
            "ENG03_RAW case=1/List/true/false host=MBP_von_Bob_second_line empty=-"
        );
        // Each whitespace character becomes one `_`, so `\r\n` is two.
        assert_eq!(sanitize(" a\tb\r\nc "), "_a_b__c_");
        assert!(!line.contains('\n'));
        assert_eq!(line.split(' ').count(), 4);
    }

    #[test]
    fn env_names_are_the_prefixed_upper_case_field() {
        assert_eq!(env_name("ENG03", "source"), "ENG03_SOURCE");
        assert_eq!(env_name("PERF02", "thermal"), "PERF02_THERMAL");
        assert_eq!(env_name("ENG03", "load"), "ENG03_LOAD");
    }

    #[test]
    fn a_receipt_names_every_field_nobody_asserted() {
        assert_eq!(
            Receipt::from_lookup("ENG03_IDENTITY", Vec::new(), |_| None).missing(),
            REQUIRED
        );
        assert!(asserted().complete());
        assert_eq!(asserted().missing(), Vec::<&str>::new());
        let partial = Receipt::from_lookup("ENG03_IDENTITY", Vec::new(), |name| {
            (name != "power").then(|| "ac".to_owned())
        });
        assert_eq!(partial.missing(), ["power"]);
        assert!(!partial.complete());
        // An asserted but empty value is as missing as an unset one.
        let blank = Receipt::from_lookup("ENG03_IDENTITY", Vec::new(), |_| Some(String::new()));
        assert_eq!(blank.missing(), REQUIRED);
    }

    #[test]
    fn an_unset_environment_leaves_every_field_missing() {
        // The prefix names nothing, so the receipt cannot depend on the ambient environment.
        let unset = Receipt::from_lookup("ENG03_TRACE_TEST_UNSET", Vec::new(), |_| {
            std::env::var("ENG03_TRACE_TEST_UNSET_NEVER_SET").ok()
        });
        assert!(!unset.complete());
        let line = unset.line();
        assert!(line.ends_with("protocol=incomplete"), "{line}");
        assert!(line.contains(&format!("source={ABSENT}")), "{line}");
    }

    #[test]
    fn the_identity_line_carries_the_measurement_and_the_protocol() {
        let line = asserted().line();
        assert!(line.starts_with("ENG03_IDENTITY mode=gpu source=0123abc binary=sha256:beef"));
        assert!(line.contains("thermal=nominal"), "{line}");
        assert!(line.ends_with("protocol=complete"), "{line}");
    }

    #[test]
    fn the_load_field_parses_and_gates_the_host() {
        assert_eq!(asserted().load(), Some(0.5));
        assert!(quiet(asserted().load()));
        assert!(quiet(Some(MAX_QUIET_LOAD)));
        assert!(!quiet(Some(MAX_QUIET_LOAD + 0.01)));
        assert!(!quiet(None));
        assert!(!quiet(Some(f64::NAN)));
        assert!(!quiet(Some(f64::INFINITY)));
        assert!(!quiet(Some(-1.0)));
        let unreadable = Receipt::from_lookup("ENG03_IDENTITY", Vec::new(), |name| {
            Some(if name == "load" { "busy" } else { "x" }.to_owned())
        });
        assert_eq!(unreadable.load(), None);
        assert!(!quiet(unreadable.load()));
    }

    #[test]
    fn stages_split_adjacent_instants_and_add_up_to_the_span() {
        let points = [ns(10), ns(11), ns(15), ns(17), ns(20)];
        let split = stages(points).expect("ordered instants");
        assert_eq!(
            split,
            Stages {
                record: 1,
                submit: 4,
                copy: 2,
                completion: 3,
            }
        );
        assert_eq!(split.total(), Some(10));
        assert_eq!(
            split.total(),
            Some((points[4] - points[0]).as_nanos() as u64)
        );
        assert_eq!(split.get("record"), Some(1));
        assert_eq!(split.get("submit"), Some(4));
        assert_eq!(split.get("copy"), Some(2));
        assert_eq!(split.get("completion"), Some(3));
        assert_eq!(split.get("total"), Some(10));
        assert_eq!(split.get("frame"), None);
        // A frame with no separate copy stage keeps the instants equal, not negative.
        let without = stages([ns(0), ns(2), ns(3), ns(3), ns(9)]).expect("ordered instants");
        assert_eq!(without.copy, 0);
        assert_eq!(without.total(), Some(9));
    }

    #[test]
    fn stages_reject_a_backwards_or_overflowing_clock() {
        assert_eq!(stages([ns(0), ns(2), ns(1), ns(3), ns(4)]), None);
        assert_eq!(stages([ns(0), ns(0), ns(0), ns(u64::MAX), ns(0)]), None);
        let huge = Duration::from_secs(u64::MAX);
        assert_eq!(stages([ns(0), huge, huge, huge, huge]), None);
        assert_eq!(
            Stages {
                record: u64::MAX,
                submit: 1,
                copy: 0,
                completion: 0,
            }
            .total(),
            None
        );
    }

    #[test]
    fn a_percentile_needs_the_protocol_the_samples_and_a_quiet_host() {
        let stats = Some([10, 20, 30]);
        assert_eq!(claim(true, true, stats), Ok([10, 20, 30]));
        assert_eq!(claim(false, true, stats), Err(vec![Withheld::Protocol]));
        assert_eq!(claim(true, false, stats), Err(vec![Withheld::Load]));
        assert_eq!(claim(true, true, None), Err(vec![Withheld::Samples]));
        assert_eq!(
            claim(false, false, None),
            Err(vec![Withheld::Protocol, Withheld::Samples, Withheld::Load])
        );
    }

    #[test]
    fn a_raw_record_names_only_the_stages_its_engine_has() {
        let head = [
            ("case", "1/List/true/false".to_owned()),
            ("engine", "sumie".to_owned()),
        ];
        let full = Stages {
            record: 1,
            submit: 2,
            copy: 3,
            completion: 4,
        };
        let line = raw(
            "ENG03_RAW",
            &head,
            7,
            &[
                ("record_ns", full.record),
                ("submit_ns", full.submit),
                ("copy_ns", full.copy),
                ("completion_ns", full.completion),
                ("total_ns", full.total().expect("fits")),
            ],
        );
        assert_eq!(
            line,
            "ENG03_RAW case=1/List/true/false engine=sumie sample=7 record_ns=1 submit_ns=2 copy_ns=3 completion_ns=4 total_ns=10"
        );
        // Vello appends its copy to the draw encoder: no separate copy stage is printed.
        let integrated = raw("ENG03_RAW", &head, 0, &[("submit_ns", 5), ("total_ns", 5)]);
        assert!(!integrated.contains("copy_ns"), "{integrated}");
        assert!(
            integrated.ends_with(" sample=0 submit_ns=5 total_ns=5"),
            "{integrated}"
        );
    }

    #[test]
    fn a_summary_prints_percentiles_only_when_claimed() {
        let head = [
            ("case", "1/List/true/false".to_owned()),
            ("boundary", "submit".to_owned()),
        ];
        let claimed = summary(
            "ENG03_STATS",
            &head,
            1000,
            &claim(true, true, Some([7, 8, 9])),
        );
        assert_eq!(
            claimed,
            "ENG03_STATS case=1/List/true/false boundary=submit n=1000 p50_ns=7 p95_ns=8 p99_ns=9"
        );
        let withheld = summary("ENG03_STATS", &head, 40, &claim(true, false, None));
        assert_eq!(
            withheld,
            "ENG03_STATS case=1/List/true/false boundary=submit n=40 tails=withheld reason=samples,load"
        );
        assert!(!withheld.contains("p99_ns"));
    }

    #[test]
    fn an_aggregate_needs_at_least_one_case_and_no_overflow() {
        assert_eq!(summed(Vec::new()), None);
        assert_eq!(summed([[1, 2, 3]]), Some([1, 2, 3]));
        assert_eq!(summed([[1, 2, 3], [10, 20, 30]]), Some([11, 22, 33]));
        assert_eq!(summed([[u64::MAX, 0, 0], [1, 0, 0]]), None);
        assert_eq!(summed([[0, 0, 0]]), Some([0, 0, 0]));
    }
}
