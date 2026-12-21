# Focused hosted native Mac evidence

This opt-in experiment does **not** replace the existing macOS workspace check or any release gate. It runs only `fusuma-anim` library unit tests, with no GUI, renderer, GPU, Metal, input, IME, accessibility or VoiceOver coverage. It does not claim a physical GPU or establish whether a hosted Mac is physical or virtual. No native run has been dispatched or passed for this workflow.

## Trusted route and pinned inputs

`.github/workflows/native-mac-focused.yml` is manual-only and restricts execution to `refs/heads/main` on GitHub's hosted `macos-15` label; it has no self-hosted override. It checks out the dispatch SHA, pins action commits, Nushell 0.116.1 and Rust 1.90.0, and limits Cargo to two jobs. The label is not an immutable OS image: inspect host/toolchain receipt and the hosted-runner image log, availability and billing before dispatch. The pinned Rust version matches the workspace minimum; compatibility with this focused test remains unverified until a real run. No local or remote installation was performed for this patch.

The companion Gitea workflow is deliberately disabled: a Gitea runner label does not prove an approved ephemeral hosted Mac. Do not enable it on an owned or persistent runner without an approved isolation and trust route. Existing GitHub and Gitea required workflows are unchanged.

The Nu entry point requires GitHub-hosted manual `main` context, `RUNNER_OS=macOS`, Darwin/arm64 `uname`, Rust host `aarch64-apple-darwin` and release `1.90.0`, a clean tracked checkout, and `HEAD` equal to `GITHUB_SHA`. It rejects compiler/runner overrides in the environment and Cargo runner settings in the checkout and Cargo home. These checks are defense in depth, not authenticated machine attestation. The exact checkout commit is recorded: a later dispatch on `main` tests that dispatch's commit, not necessarily this patch's base.

## Receipt and failure behavior

The command is `cargo test --locked -p fusuma-anim --lib --target aarch64-apple-darwin -- --nocapture --test-threads=1`. This invokes ordinary native Rust tests, not Darling or a GPU adapter. The fresh evidence directory refuses reuse. A PASS requires exit zero and exactly one libtest summary with a nonzero pass count and zero failed, ignored, measured or filtered tests. Test output, errors, source revision, Rust host/version, command and outcome are retained; a test failure writes a FAIL receipt and fails the job. A preflight/build interruption may leave partial logs or no receipt, and the absence of a PASS receipt is not a pass. Review the log and `target/native-mac-focused/receipt.json`; the artifacts have a seven-day retention. The receipt is workflow-generated rather than independently signed and does not include a test binary digest or uniquely identify a physical machine.

The focused fake-tool test `nu scripts/tests/test_native_mac_focused.nu` covers routing, result parsing, a synthetic entry-point pass, nonzero/ignored tests, prohibited Cargo runner and wrong Rust version. Its PASS is only a parser/driver check, **not** a native macOS run. The separate Darling result in [DARLING-TRIAL.md](DARLING-TRIAL.md) is Linux x86_64 emulation evidence, not native Mac or GPU evidence.
