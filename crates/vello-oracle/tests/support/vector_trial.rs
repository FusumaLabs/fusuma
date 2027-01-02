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

// ---- Admission cycle cardinalities and one mixed stream/recurring cohort ----

/// Paths drawn per frame by every cohort: one fixed draw budget keeps the rows comparable.
const COHORT_PATHS: usize = 32;
/// Measured frames per cohort: one lap of the 32-phase reference fixture.
const COHORT_FRAMES: usize = PHASES;
/// The fixture band's grid, mirrored from `paths` for the tiny case by `band_path`.
const COHORT_COLUMNS: usize = 8;
const COHORT_ROWS: usize = 4;
const COHORT_WIDTH: i32 = 30;
const COHORT_HEIGHT: i32 = 30;
const COHORT_SEGMENTS: usize = 4;
/// The filter's exposed set count: `path_cache_admission_set_trace` is `None` past it.
#[cfg(feature = "gpu-profile")]
const ADMISSION_SETS: usize = 256;

/// A recurring working set drawn at the fixed path budget. `streamed` paths of every frame are
/// one-shot; the rest repeat with `period` frames between repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cohort {
    period: usize,
    streamed: usize,
}

impl Cohort {
    fn label(self) -> String {
        if self.streamed == 0 {
            format!("cycle-{}", self.period)
        } else {
            format!("mixed-{}", self.period)
        }
    }

    fn recurring_per_frame(self) -> usize {
        COHORT_PATHS - self.streamed
    }

    /// Distinct recurring fingerprints over one lap of the cohort.
    fn distinct(self) -> usize {
        self.recurring_per_frame() * self.period
    }

    /// The fixture's tiny band with one phase per path: one-shot paths take the frame number,
    /// which is unique inside any window this receipt draws, and recurring paths take it modulo
    /// the period. Ordering and geometry stay `paths`' own (see the guard test below).
    fn scene(self, frame: usize) -> Vec<Vec<PathCmd>> {
        assert!(
            self.streamed.is_multiple_of(COHORT_ROWS),
            "one-shot paths fill whole columns"
        );
        let streamed_columns = self.streamed / COHORT_ROWS;
        let mut scene = Vec::with_capacity(COHORT_PATHS);
        for row in 0..COHORT_ROWS {
            for column in 0..COHORT_COLUMNS {
                let phase = if column < streamed_columns {
                    frame
                } else {
                    frame % self.period
                };
                scene.push(band_path(
                    column,
                    row,
                    COHORT_WIDTH,
                    COHORT_HEIGHT,
                    COHORT_SEGMENTS,
                    phase,
                ));
            }
        }
        scene
    }
}

/// Two cardinalities beyond the 32-phase reference (64 and 224 recurring fingerprints instead of
/// 1,024) plus one mixed cohort: half the frame recurs every four frames, half is one-shot.
const COHORTS: [Cohort; 4] = [
    Cohort {
        period: 2,
        streamed: 0,
    },
    Cohort {
        period: 7,
        streamed: 0,
    },
    Cohort {
        period: PHASES,
        streamed: 0,
    },
    Cohort {
        period: 4,
        streamed: COHORT_PATHS / 2,
    },
];

// The cohort scenes are the reference fixture's own geometry, one phase per path. This ties the
// fixed-budget cohorts to `paths` and keeps the one-shot half provably non-repeating.
#[test]
fn regression_cycle_cohort_matches_the_reference_fixture() {
    let reference = CASES
        .into_iter()
        .find(|case| case.name() == "tiny-cycle")
        .expect("tiny-cycle fixture");
    let lap = Cohort {
        period: PHASES,
        streamed: 0,
    };
    for frame in 0..PHASES + 2 {
        assert_eq!(
            lap.scene(frame),
            paths(reference, frame),
            "cohort lap differs from the reference fixture at frame {frame}"
        );
    }
    // Every cohort keeps the fixed draw budget and stays inside the reference working set.
    for cohort in COHORTS {
        assert_eq!(
            cohort.scene(0).len(),
            COHORT_PATHS,
            "{} draws the fixed budget",
            cohort.label()
        );
        assert!(
            cohort.distinct() <= lap.distinct(),
            "{} exceeds the reference working set",
            cohort.label()
        );
    }
    // Split the mixed scene into its one-shot and recurring halves, by the same column rule.
    let mixed = COHORTS
        .into_iter()
        .find(|cohort| cohort.streamed != 0)
        .expect("mixed cohort");
    let streamed_columns = mixed.streamed / COHORT_ROWS;
    let split = |scene: Vec<Vec<PathCmd>>| {
        let mut one_shot = Vec::new();
        let mut recurring = Vec::new();
        for (index, path) in scene.into_iter().enumerate() {
            if index % COHORT_COLUMNS < streamed_columns {
                one_shot.push(path);
            } else {
                recurring.push(path);
            }
        }
        (one_shot, recurring)
    };
    let (first_shot, first_recurring) = split(mixed.scene(0));
    let (later_shot, later_recurring) = split(mixed.scene(mixed.period));
    assert_eq!(first_shot.len(), mixed.streamed);
    assert_eq!(first_recurring.len(), mixed.recurring_per_frame());
    assert_eq!(
        first_recurring, later_recurring,
        "the recurring half repeats exactly on its period"
    );
    assert_ne!(
        first_shot, later_shot,
        "the one-shot half moves between frames"
    );
    let unique: std::collections::BTreeSet<u64> = (0..mixed.period * 2 + COHORT_FRAMES)
        .map(|frame| geometry_hash(&split(mixed.scene(frame)).0))
        .collect();
    assert_eq!(
        unique.len(),
        mixed.period * 2 + COHORT_FRAMES,
        "one-shot frames must not repeat inside the drawn window"
    );
    let recurring: std::collections::BTreeSet<u64> = (0..mixed.period)
        .map(|frame| geometry_hash(&split(mixed.scene(frame)).1))
        .collect();
    assert_eq!(recurring.len(), mixed.period, "the recurring half cycles");
}

#[cfg(feature = "gpu-profile")]
fn admission_snapshot(r: &sumie::gpu::Gpu) -> [admission_receipt::Snapshot; ADMISSION_SETS] {
    std::array::from_fn(|set| {
        let trace = r
            .path_cache_admission_set_trace(set)
            .expect("admission enabled and set in range");
        admission_receipt::Snapshot {
            observations: trace.observations,
            repeats: trace.repeats,
            collisions: trace.collisions,
            evictions: trace.evictions,
            occupied: trace.occupied,
        }
    })
}

#[cfg(feature = "gpu-profile")]
fn draw_and_wait(
    r: &mut sumie::gpu::Gpu,
    target: &sumie::gpu::wgpu::Texture,
    scene: &[Vec<PathCmd>],
) {
    draw(r, scene);
    let index = present_sumie(r, target);
    wait_for(r.device(), index);
}

// One fresh renderer per cohort, at the same table and the same draw budget. Warm two laps so
// every recurring path is observed twice, measure one lap, then compare the settled cache with a
// renderer whose coverage cache is empty. Nothing here is timed.
#[cfg(feature = "gpu-profile")]
fn run_cohort(cohort: Cohort) {
    use admission_receipt::window;

    let warm = cohort.period * 2;
    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required for the cycle receipt");
    r.set_path_cache_admission_trial(true);
    let target = shown(r.device(), r.texture().format());
    for frame in 0..warm {
        draw_and_wait(&mut r, &target, &cohort.scene(frame));
        r.status().expect("GPU failed during warmup");
    }
    let before = r.trace();
    let sent_before = r.sent();
    let sets_before = admission_snapshot(&r);
    for frame in warm..warm + COHORT_FRAMES {
        draw_and_wait(&mut r, &target, &cohort.scene(frame));
        r.status().expect("GPU failed inside the measured lap");
    }
    let after = r.trace();
    let sent = r.sent() - sent_before;
    let sets_after = admission_snapshot(&r);

    let hits = after.path_hits - before.path_hits;
    let misses = after.path_misses - before.path_misses;
    let clipped = after.path_clipped - before.path_clipped;
    let fallbacks = after.path_cpu_fallbacks - before.path_cpu_fallbacks;
    let uploads = after.atlas_uploads - before.atlas_uploads;
    let rotations = after.atlas_rotations - before.atlas_rotations;
    let atlas_bytes = after.atlas_bytes - before.atlas_bytes;
    let draws = (COHORT_PATHS * COHORT_FRAMES) as u64;
    let recurring = (cohort.recurring_per_frame() * COHORT_FRAMES) as u64;
    let streamed = (cohort.streamed * COHORT_FRAMES) as u64;
    let rows = std::array::from_fn::<_, ADMISSION_SETS, _>(|set| {
        window(sets_before[set], sets_after[set]).expect("invalid admission counters")
    });
    let observations: u64 = rows.iter().map(|row| row.observations).sum();
    let repeats: u64 = rows.iter().map(|row| row.repeats).sum();
    let collisions: u64 = rows.iter().map(|row| row.collisions).sum();
    let evictions: u64 = rows.iter().map(|row| row.evictions).sum();

    assert_eq!(
        clipped,
        0,
        "{}: fixture paths must stay eligible for the complete-path cache",
        cohort.label()
    );
    assert_eq!(
        hits + misses,
        draws,
        "{}: every cohort draws the same fixed budget",
        cohort.label()
    );
    assert_eq!(
        hits,
        recurring,
        "{}: recurring paths must settle to complete-path hits",
        cohort.label()
    );
    assert_eq!(
        misses,
        streamed,
        "{}: one-shot paths must keep missing",
        cohort.label()
    );
    assert_eq!(
        observations,
        misses,
        "{}: each path miss reaches the admission filter exactly once",
        cohort.label()
    );
    assert_eq!(
        repeats,
        0,
        "{}: a settled lap observes no already-present fingerprint",
        cohort.label()
    );
    if cohort.streamed == 0 {
        assert_eq!(
            uploads,
            0,
            "{}: a settled cycle uploads no coverage",
            cohort.label()
        );
    } else {
        assert!(
            uploads <= misses,
            "{}: uploads cannot exceed misses",
            cohort.label()
        );
    }

    // Settled cache parity: the recurring paths are hits now. The same scene drawn on a renderer
    // whose coverage cache is empty computes and uploads every path from scratch; its pixels must
    // be identical.
    let scene = cohort.scene(warm);
    let parity_before = r.trace();
    draw_and_wait(&mut r, &target, &scene);
    let settled = r.trace();
    let settled_pixels = presented_image(r.device(), r.queue(), &target);
    r.status().expect("GPU failed on the parity frame");
    assert_eq!(
        settled.path_hits - parity_before.path_hits,
        cohort.recurring_per_frame() as u64,
        "{}: the parity frame's recurring paths are hits",
        cohort.label()
    );
    assert_eq!(
        settled.path_misses - parity_before.path_misses,
        cohort.streamed as u64,
        "{}: the parity frame's one-shot paths are misses",
        cohort.label()
    );
    let mut fresh = sumie::gpu::Gpu::with_device(r.device().clone(), r.queue().clone(), W, H)
        .expect("second renderer on the shared device");
    fresh.set_path_cache_admission_trial(true);
    let fresh_target = shown(fresh.device(), fresh.texture().format());
    draw_and_wait(&mut fresh, &fresh_target, &scene);
    let fresh_trace = fresh.trace();
    let fresh_pixels = presented_image(fresh.device(), fresh.queue(), &fresh_target);
    assert_eq!(
        fresh_trace.path_misses,
        COHORT_PATHS as u64,
        "{}: an empty cache misses every path",
        cohort.label()
    );
    assert_eq!(
        fresh_trace.path_clipped,
        0,
        "{}: the fresh reference must not clip",
        cohort.label()
    );
    assert_eq!(
        settled_pixels,
        fresh_pixels,
        "{}: settled cache pixels differ from a fresh upload",
        cohort.label()
    );
    fresh.status().expect("shared GPU device failed");

    println!(
        "ADMISSION_CYCLE cohort={} period={} distinct_recurring={} distinct_one_shot={} streamed_per_frame={} warm={} frames={} budget_paths={} table_bytes={} hits={} misses={} clipped={} cpu_fallbacks={} uploads={} rotations={} atlas_bytes={} sent_bytes={} observations={} repeats={} collisions={} evictions={} parity=fresh_upload",
        cohort.label(),
        cohort.period,
        cohort.distinct(),
        streamed,
        cohort.streamed,
        warm,
        COHORT_FRAMES,
        draws,
        sumie::gpu::Gpu::path_cache_admission_table_bytes(),
        hits,
        misses,
        clipped,
        fallbacks,
        uploads,
        rotations,
        atlas_bytes,
        sent,
        observations,
        repeats,
        collisions,
        evictions
    );
}

#[cfg(feature = "gpu-profile")]
#[test]
#[ignore = "required-GPU admission cycle cardinalities and mixed cohort, not timing"]
fn profile_admission_cycle_cohorts() {
    // A separate probe renderer: every cohort then starts from an empty cache on a new device.
    let probe = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required for the cycle receipt");
    println!(
        "ADMISSION_CYCLE_ADAPTER info={}",
        adapter_hex(probe.device())
    );
    println!(
        "ADMISSION_CYCLE_BEGIN cohorts={} sets={} table_bytes={} frames={} budget_paths={} completion=external_copy_wait",
        COHORTS.len(),
        ADMISSION_SETS,
        sumie::gpu::Gpu::path_cache_admission_table_bytes(),
        COHORT_FRAMES,
        COHORT_PATHS
    );
    probe.status().expect("GPU failed");
    drop(probe);
    for cohort in COHORTS {
        run_cohort(cohort);
    }
    println!("ADMISSION_CYCLE_END cohorts={}", COHORTS.len());
}
