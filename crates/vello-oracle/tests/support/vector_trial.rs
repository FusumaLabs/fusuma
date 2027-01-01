//! Opt-in Sumie path-trial comparison on the parent fixture; not the Vello cohort protocol.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Trial {
    admission: bool,
    compact: bool,
}

impl Trial {
    fn parse(name: &str) -> Option<Self> {
        let (admission, compact) = match name {
            "off" => (false, false),
            "admission" => (true, false),
            "compact" => (false, true),
            "both" => (true, true),
            _ => return None,
        };
        Some(Self { admission, compact })
    }

    fn apply(self, renderer: &mut sumie::gpu::Gpu) {
        renderer.set_path_cache_admission_trial(self.admission);
        renderer.set_compact_path_trial(self.compact);
    }
}

fn configuration() -> (Case, Trial, String) {
    let name = std::env::var("VECTOR_TRIAL").expect("VECTOR_TRIAL=off|admission|compact|both");
    let trial = Trial::parse(&name).expect("invalid VECTOR_TRIAL");
    let case = std::env::var("VECTOR_CASE").expect("VECTOR_CASE must select one fixture");
    let case = CASES
        .into_iter()
        .find(|c| c.name() == case)
        .expect("invalid VECTOR_CASE");
    (case, trial, name)
}

#[test]
fn regression_trial_configurations_are_explicit() {
    assert_eq!(
        Trial::parse("off"),
        Some(Trial {
            admission: false,
            compact: false
        })
    );
    assert_eq!(
        Trial::parse("admission"),
        Some(Trial {
            admission: true,
            compact: false
        })
    );
    assert_eq!(
        Trial::parse("compact"),
        Some(Trial {
            admission: false,
            compact: true
        })
    );
    assert_eq!(
        Trial::parse("both"),
        Some(Trial {
            admission: true,
            compact: true
        })
    );
    assert_eq!(Trial::parse("on"), None);
    assert_eq!(Trial::parse(""), None);
    assert_eq!(
        CASES
            .iter()
            .map(|case| case.name())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        6
    );
}

// Draw the entire warmup and measured trajectory on the same device, with separate renderer
// state. Exact comparison is stricter than the inter-engine fixture tolerance. The second
// renderer owns the shared-device error callback, so its status covers both submissions.
fn exact_parity(case: Case, trial: Trial, count: usize) {
    let mut baseline = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required for trial parity");
    let mut candidate =
        sumie::gpu::Gpu::with_device(baseline.device().clone(), baseline.queue().clone(), W, H)
            .expect("second renderer on shared device");
    trial.apply(&mut candidate);
    let baseline_target = shown(baseline.device(), baseline.texture().format());
    let candidate_target = shown(candidate.device(), candidate.texture().format());
    for i in 0..WARM + count {
        let scene = paths(case, i);
        draw(&mut baseline, &scene);
        let index = present_sumie(&baseline, &baseline_target);
        wait_for(baseline.device(), index);
        draw(&mut candidate, &scene);
        let index = present_sumie(&candidate, &candidate_target);
        wait_for(candidate.device(), index);
        assert_eq!(
            presented_image(baseline.device(), baseline.queue(), &baseline_target),
            presented_image(candidate.device(), candidate.queue(), &candidate_target),
            "trial pixel mismatch case={} frame={i}",
            case.name(),
        );
        candidate
            .status()
            .expect("shared device failed during parity");
    }
    println!(
        "TRIAL_PARITY case={} frames={} admission={} compact={} info={}",
        case.name(),
        WARM + count,
        trial.admission,
        trial.compact,
        adapter_hex(candidate.device())
    );
}

#[test]
#[ignore = "manual required-GPU trial parity smoke, no timing"]
fn regression_trial_shared_device_parity() {
    let (case, trial, _) = configuration();
    exact_parity(case, trial, PHASES);
}

// Instrumented binaries do not contain the primary trial timing test.
#[cfg(not(feature = "gpu-profile"))]
#[test]
#[ignore = "manual isolated GPU trial; exact parity precedes uninstrumented timing"]
fn benchmark_path_trial() {
    let (case, trial, name) = configuration();
    let count = frames();
    exact_parity(case, trial, count);
    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required");
    trial.apply(&mut r);
    report_adapter(case, r.device());
    println!(
        "TRIAL_CONFIG case={} trial={} profile=false completion=external_copy_wait",
        case.name(),
        name
    );
    let target = shown(r.device(), r.texture().format());
    measure(
        &mut r,
        |r| {
            let index = present_sumie(r, &target);
            wait_for(r.device(), index);
            Some(1)
        },
        |r, _| r.status().expect("GPU failed"),
        case,
        "sumie",
        "gpu",
        count,
    );
    r.status().expect("GPU failed");
}

#[cfg(feature = "gpu-profile")]
#[test]
#[ignore = "separate instrumented traffic pass, not a latency measurement"]
fn profile_path_trial() {
    let (case, trial, name) = configuration();
    let count = frames();
    exact_parity(case, trial, count);
    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required");
    trial.apply(&mut r);
    report_adapter(case, r.device());
    let target = shown(r.device(), r.texture().format());
    for i in 0..WARM {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
        r.status().expect("GPU failed");
    }
    let before = r.trace();
    let sent = r.sent();
    for i in WARM..WARM + count {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
        r.status().expect("GPU failed");
    }
    let after = r.trace();
    println!(
        "TRIAL_COUNTERS case={} trial={} profile=true frames={} completion=external_copy_wait path_hits={} path_misses={} path_clipped={} path_cpu_fallbacks={} atlas_uploads={} atlas_bytes={} atlas_rotations={} path_quad_bytes={} other_quad_bytes={} quad_bytes={} mask_bytes={} staged_bytes={} sent_bytes={} draws={} runs={}",
        case.name(),
        name,
        count,
        after.path_hits - before.path_hits,
        after.path_misses - before.path_misses,
        after.path_clipped - before.path_clipped,
        after.path_cpu_fallbacks - before.path_cpu_fallbacks,
        after.atlas_uploads - before.atlas_uploads,
        after.atlas_bytes - before.atlas_bytes,
        after.atlas_rotations - before.atlas_rotations,
        after.path_quad_bytes - before.path_quad_bytes,
        after.other_quad_bytes - before.other_quad_bytes,
        after.quad_bytes - before.quad_bytes,
        after.mask_bytes - before.mask_bytes,
        after.staged_bytes - before.staged_bytes,
        r.sent() - sent,
        after.draw_submits - before.draw_submits,
        after.runs - before.runs
    );
    // Kept separate so existing trial-counter parsers remain unchanged.
    println!(
        "COVERAGE_WORK case={} trial={} profile=true frames={} segments={} tile_box_16={} saturated={}",
        case.name(),
        name,
        count,
        after
            .path_coverage_segments
            .saturating_sub(before.path_coverage_segments),
        after
            .path_coverage_tiles
            .saturating_sub(before.path_coverage_tiles),
        after.path_coverage_segments == u64::MAX || after.path_coverage_tiles == u64::MAX
    );
}

// A real 32-phase animation should settle after probation rather than
// permanently missing on overloaded admission sets. This is separate from
// the pixel-parity and uninstrumented throughput runs above.
#[cfg(feature = "gpu-profile")]
#[test]
#[ignore = "required-GPU admission convergence regression"]
fn regression_admission_cycle_settles() {
    let case = CASES
        .into_iter()
        .find(|case| case.name() == "tiny-cycle")
        .expect("tiny-cycle fixture");
    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required");
    Trial {
        admission: true,
        compact: false,
    }
    .apply(&mut r);
    let target = shown(r.device(), r.texture().format());
    for i in 0..(PHASES * 2) {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
    }
    let before = r.trace();
    for i in (PHASES * 2)..(PHASES * 3) {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
    }
    let after = r.trace();
    assert_eq!(
        after.path_misses - before.path_misses,
        0,
        "warm cycle must converge"
    );
    assert_eq!(after.path_hits - before.path_hits, (PHASES * 32) as u64);
    r.status().expect("GPU failed");
}

#[cfg(feature = "gpu-profile")]
#[path = "admission_receipt.rs"]
mod admission_receipt;

// A fresh renderer, separate from both timing and the existing traffic pass. Each
// row is keyed by set, including unused sets; zero rows cannot disappear silently.
#[cfg(feature = "gpu-profile")]
#[test]
#[ignore = "separate required-GPU admission set distribution, not timing"]
fn profile_admission_sets() {
    use admission_receipt::{Snapshot, window};

    let (case, trial, name) = configuration();
    assert!(
        trial.admission,
        "set distribution requires admission or both"
    );
    let count = frames();
    exact_parity(case, trial, count);
    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required");
    trial.apply(&mut r);
    report_adapter(case, r.device());
    let target = shown(r.device(), r.texture().format());
    for i in 0..WARM {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
        r.status().expect("GPU failed");
    }
    let read = |r: &sumie::gpu::Gpu| -> [Snapshot; 256] {
        std::array::from_fn(|set| {
            let trace = r
                .path_cache_admission_set_trace(set)
                .expect("admission enabled and set in range");
            Snapshot {
                observations: trace.observations,
                repeats: trace.repeats,
                collisions: trace.collisions,
                evictions: trace.evictions,
                occupied: trace.occupied,
            }
        })
    };
    let before = read(&r);
    let misses_before = r.trace().path_misses;
    for i in WARM..WARM + count {
        draw(&mut r, &paths(case, i));
        let index = present_sumie(&r, &target);
        wait_for(r.device(), index);
        r.status().expect("GPU failed");
    }
    let after = read(&r);
    let misses = r
        .trace()
        .path_misses
        .checked_sub(misses_before)
        .expect("path misses reset");
    let rows = std::array::from_fn::<_, 256, _>(|set| {
        window(before[set], after[set]).expect("invalid admission counters")
    });
    let observations = rows
        .iter()
        .try_fold(0_u64, |sum, row| sum.checked_add(row.observations))
        .expect("observation total overflow");
    assert!(
        observations <= misses,
        "admission observations cannot exceed path misses"
    );
    println!(
        "ADMISSION_SETS_BEGIN case={} trial={} profile=true frames={} warm={} sets=256 ways=7 completion=external_copy_wait path_misses={} observations={} scope=kept_admission_only",
        case.name(),
        name,
        count,
        WARM,
        misses,
        observations
    );
    for (set, (row, warm)) in rows.iter().zip(before.iter()).enumerate() {
        println!(
            "ADMISSION_SET set={} warm_observations={} warm_repeats={} warm_collisions={} warm_evictions={} occupied_before={} observations={} repeats={} collisions={} evictions={} occupied_after={}",
            set,
            warm.observations,
            warm.repeats,
            warm.collisions,
            warm.evictions,
            row.occupied_before,
            row.observations,
            row.repeats,
            row.collisions,
            row.evictions,
            row.occupied_after
        );
    }
    println!(
        "ADMISSION_SETS_END case={} trial={} rows=256",
        case.name(),
        name
    );
}
