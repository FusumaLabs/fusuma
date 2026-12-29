//! Opt-in app-thread timing. No timestamp here denotes physical display scanout.

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Inputs {
    first: u64,
    last: u64,
    count: u64,
    first_ns: u128,
    last_ns: u128,
}

#[derive(Default)]
struct Sequence {
    inputs: u64,
    frames: u64,
    pending: Option<Inputs>,
}

impl Sequence {
    fn input(&mut self, now: u128) {
        self.inputs = self.inputs.saturating_add(1);
        match &mut self.pending {
            Some(p) => {
                p.last = self.inputs;
                p.last_ns = now;
                p.count = p.count.saturating_add(1);
            }
            None => {
                self.pending = Some(Inputs {
                    first: self.inputs,
                    last: self.inputs,
                    count: 1,
                    first_ns: now,
                    last_ns: now,
                });
            }
        }
    }

    fn begin(&mut self, now: u128, force: bool, retry: bool) -> Record {
        self.frames = self.frames.saturating_add(1);
        Record {
            frame: self.frames,
            inputs: self.pending.take(),
            start_ns: now,
            canvas_ns: None,
            redrawn: None,
            force,
            retry,
            outcome: "partial",
        }
    }
}

#[derive(Debug)]
struct Record {
    frame: u64,
    inputs: Option<Inputs>,
    start_ns: u128,
    canvas_ns: Option<u128>,
    redrawn: Option<bool>,
    force: bool,
    retry: bool,
    outcome: &'static str,
}

impl Record {
    fn canvas(&mut self, now: u128, redrawn: bool) {
        self.canvas_ns = Some(now);
        self.redrawn = Some(redrawn);
    }
}

pub(crate) struct Trace {
    session: u64,
    start: Instant,
    sequence: Sequence,
    enabled: bool,
}

impl Trace {
    pub(crate) fn new() -> Self {
        Self {
            session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            start: Instant::now(),
            sequence: Sequence::default(),
            enabled: std::env::var_os("FUSUMA_FRAME_TRACE").is_some(),
        }
    }

    pub(crate) fn pointer(&mut self) {
        if self.enabled {
            self.sequence.input(self.start.elapsed().as_nanos());
        }
    }

    pub(crate) fn begin(&mut self, force: bool, retry: bool) -> Option<Frame> {
        self.enabled.then(|| Frame {
            session: self.session,
            origin: self.start,
            record: self
                .sequence
                .begin(self.start.elapsed().as_nanos(), force, retry),
        })
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        if self.enabled && self.sequence.pending.is_some() {
            let _ = writeln!(
                std::io::stderr().lock(),
                "FUSUMA_FRAME_TRACE session={} pending_at_shutdown={:?}",
                self.session,
                self.sequence.pending
            );
        }
    }
}

pub(crate) struct Frame {
    session: u64,
    origin: Instant,
    record: Record,
}

impl Frame {
    pub(crate) fn canvas(&mut self, redrawn: bool) {
        self.record
            .canvas(self.origin.elapsed().as_nanos(), redrawn);
    }

    pub(crate) fn outcome(&mut self, outcome: &'static str) {
        self.record.outcome = outcome;
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let r = &self.record;
        let end = self.origin.elapsed().as_nanos();
        let _ = writeln!(
            std::io::stderr().lock(),
            "FUSUMA_FRAME_TRACE session={} frame={} inputs={:?} start_ns={} canvas_end_ns={:?} end_ns={} redrawn={:?} force={} retry={} outcome={}",
            self.session,
            r.frame,
            r.inputs,
            r.start_ns,
            r.canvas_ns,
            end,
            r.redrawn,
            r.force,
            r.retry,
            r.outcome
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_trace_never_records_and_enabled_trace_records_outcomes() {
        let mut disabled = Trace::new();
        disabled.enabled = false;
        disabled.pointer();
        assert!(disabled.begin(false, false).is_none());
        assert!(disabled.sequence.pending.is_none());

        let mut active = Trace::new();
        active.enabled = true;
        active.pointer();
        let mut frame = active.begin(true, false).unwrap();
        assert_eq!(frame.record.inputs.unwrap().count, 1);
        assert!(frame.record.start_ns >= frame.record.inputs.unwrap().first_ns);
        frame.canvas(true);
        frame.outcome("soft_present_requested");
        assert_eq!(frame.record.redrawn, Some(true));
        assert_eq!(frame.record.outcome, "soft_present_requested");
    }

    #[test]
    fn input_batches_and_incomplete_attempts_are_not_misattributed() {
        let mut s = Sequence::default();
        s.input(10);
        s.input(20);
        let mut a = s.begin(30, false, false);
        assert_eq!(a.frame, 1);
        assert_eq!(
            a.inputs,
            Some(Inputs {
                first: 1,
                last: 2,
                count: 2,
                first_ns: 10,
                last_ns: 20
            })
        );
        assert_eq!(a.outcome, "partial");
        assert_eq!(a.canvas_ns, None);
        a.canvas(40, true);
        assert_eq!((a.canvas_ns, a.redrawn), (Some(40), Some(true)));
        s.input(50);
        let b = s.begin(60, true, true);
        assert_eq!(b.frame, 2);
        assert_eq!(b.inputs.unwrap().first, 3);
        assert!(b.force && b.retry);
        let c = s.begin(70, false, false);
        assert!(c.inputs.is_none());
        assert_eq!(c.frame, 3);
        s.input(80);
        assert_eq!(s.pending.unwrap().first, 4);
    }
}
