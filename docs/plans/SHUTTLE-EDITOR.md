# Shuttle editor admission schedules

The manual GitHub-hosted `shuttle-editor.yml` lane runs the **actual** atomic
transition functions included from `editor_bridge/atomic_state.rs`, using
Shuttle 0.8.1 atomics instead of `std` atomics. Production still uses `std`,
the same orderings and `Admission::new()` remains `const`. The isolated harness
has its own locked dependencies and does not add Shuttle to the desktop crate.

Five admission tests each request 1,000 randomized schedules: queued start versus
close and finish, cancellation versus request start, close and cancellation against
the real two-stage start order, failed-enqueue rollback versus close, and a late
old-request cancellation racing a fresh independent session start after the old
queued session closes. The latter uses seed 7 and asserts that old work cannot
start while the fresh request runs and the fresh session can be queued again.
An ordinary test checks deterministic `std` transitions. Four additional tests each
request 1,000 randomized schedules with seed 7 of the actual `reactive/work.rs`
source, compiled with Shuttle mutexes, atomics and thread spawn through
`work_sync`: `Jobs` wake
versus poll, late wake versus cancellation, a `blocking` result versus first poll,
and waking the most recently registered waker. The host callback and stored wakers
use the standard `Arc` required by `Wake`; Shuttle instruments the mutexes and
atomics they contain. The lane requires all ten tests to execute and runs the
existing native bridge integration suite separately. Shuttle's schedule is
bounded; a successful run is not an exhaustive proof, performance benchmark,
or substitute for native device tests. Failure logs must be retained for
scheduler reproduction. The first four admission tests use Shuttle's unseeded
random scheduler; the replacement-session and work tests use seed 7.

The native bridge suite checks real host disconnect, session close and reply
handling on `std` threads. Its guard-blind mock app also isolates the real
`Host::service` snapshot gate and reply publication: a request enqueued before
same-value generation change or focus-epoch change is rejected with a current
snapshot, and a request using that snapshot can succeed. Production apps must
still validate guards at their own mutation point. Shuttle does **not** instrument the real `mpsc`
channel, reply delivery, Android JNI, session publication (including
`ArcSwapOption`), focus changes, editor generation, coalescing, GPU scheduling,
or OS threads in external libraries. Android publication and native IME behavior remain separate tests.
Shuttle 0.8.1 models weaker atomics as sequentially consistent: these runs do not
verify the correctness of the production Acquire/Release memory orderings. The
work tests also do not model OS scheduling, host event loops, panicking or
abandoned workers, or every possible future. Tsubo and Sumie's CPU core
layout/rendering paths are not made concurrent by this harness; do not infer
coverage for GPU queues.

Dispatch with the full SHA on a clean exact checkout after this workflow is
present on the default branch. The helper uses offline, locked Cargo commands
following the hosted runner's locked fetch. On Gitea, the stub explicitly fails
as unavailable. Hosted tool execution has not yet been verified.
