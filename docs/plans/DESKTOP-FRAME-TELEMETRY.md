# Desktop frame attempt telemetry

Optional instrumentation for the winit desktop host, **not** a frame-presentation or benchmark result. Build with `fusuma-platform-desktop/frame-telemetry` and set `FUSUMA_FRAME_TRACE=1`. Without the feature the instrumentation is not compiled; with the feature but without the variable it emits nothing. It records no text, titles, coordinates, keys or application data.

Example on an authorized interactive desktop, from a clean checkout with its exact lock inputs already available:

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 cargo run --release --offline --locked \
  -p fusuma-showcase-desktop --features fusuma-platform-desktop/frame-telemetry \
  2>frame-trace.log
```

Interact with a pointer and close the window normally. For GPU, add `fusuma-platform-desktop/gpu` to the features and select a GPU renderer in the app's settings; record the chosen backend/device separately. This does not claim that a particular machine or device was exercised.

Each `FUSUMA_FRAME_TRACE` line is one attempted host `State::step`, not one displayed frame. `session` distinguishes recreated host states within a process; IDs reset across processes. `inputs` is the ordered first/last ID, count and nanosecond timestamps of **pointer events actually delivered through this host's pointer method** since the previous step. Batched events are associated with the next attempt, not proven to have caused it. Other inputs (keyboard, IME, accessibility, editor bridge and host wakeups) are not traced. Any pending pointer batch is logged when the state is dropped. A forced redraw or retry can have no input. Retries are new attempts and are not linked to the earlier composed image.

All timestamps use a single monotonic `Instant` origin per host state. `start_ns` is entry to `step`; `canvas_end_ns` is after `Canvas::frame*` returns. That interval includes application tick/update, reconciliation, layout, paint, hosted-surface composition and CPU copying or GPU submission as applicable; the generic `App` API does **not** expose separate stage boundaries. `end_ns` is at attempt exit, after the presenter call when made. The gap from an input timestamp to `start_ns` includes both input dispatch and event-loop wait. `redrawn` means a damage region was returned, not complete-surface damage. `force` and `retry` are the actual call flags.

`partial` means the attempt returned early with an error or unwound before an outcome was recorded; `canvas_end_ns=None` also covers failure before canvas completion. `no_draw_or_canvas_error` includes no visual change *and* errors swallowed/logged by the existing CPU canvas path, so it must not be interpreted as a success rate. `no_surface` means no nonzero surface. `gpu_occluded` and `gpu_timeout` are not successful presents. `gpu_present_queued` means the GPU present was queued, and `soft_present_requested` means the softbuffer call returned successfully; neither establishes display scanout, compositor presentation time, latency to photons or GPU execution completion. A failed present is `partial`. A process kill or abort can lose the final record.

The synchronous stderr output perturbs the event loop, and this probe is unsuitable for performance comparisons without quantifying its overhead. Capture raw output, source SHA, build features, backend, device, power, thermals, and workload. Do not mix its intervals with existing GPU timestamps or claim end-to-end physical latency.
