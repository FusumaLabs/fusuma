# Shuttle editor admission schedules

The manual GitHub-hosted `shuttle-editor.yml` lane runs the **actual** atomic
transition functions included from `editor_bridge/atomic_state.rs`, using
Shuttle 0.8.1 atomics instead of `std` atomics. Production still uses `std`,
the same orderings and `Admission::new()` remains `const`. The isolated harness
has its own locked dependencies and does not add Shuttle to the desktop crate.

Four tests each request 1,000 randomized schedules: queued start versus close
and finish, cancellation versus request start, close and cancellation against the
real two-stage start order, and failed-enqueue rollback versus close. A fifth
ordinary test checks deterministic `std` transitions. The lane requires all
five tests to execute and runs the existing native bridge integration suite
separately. Shuttle's schedule is bounded; a successful run is not an exhaustive
proof, performance benchmark, or substitute for native device tests. Failure
logs must be retained for scheduler reproduction; no seed is claimed until the
actual tool's reporting is verified.

The native bridge suite checks real host disconnect, session close and reply
handling on `std` threads. Shuttle does **not** instrument the real `mpsc`
channel, reply delivery, Android JNI, `ArcSwapOption` session publication,
focus changes, editor generation, GPU scheduling, or OS threads in external
libraries. Android publication and native IME behavior remain separate tests.
Tsubo and Sumie's CPU core layout/rendering paths are not made concurrent by
this harness; do not infer coverage for application worker or GPU queues.

Dispatch with the full SHA on a clean exact checkout after this workflow is
present on the default branch. The helper uses offline, locked Cargo commands
following the hosted runner's locked fetch. On Gitea, the stub explicitly fails
as unavailable. Hosted tool execution has not yet been verified.
