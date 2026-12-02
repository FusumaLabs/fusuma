# Fusuma — task runner
# Recipes run in Nushell; anything longer than a line lives in scripts/*.nu (tested).
# Install: cargo install just nu git-cliff   — then `just install-tools`
# Usage:   just <task>

set shell := ["nu", "-c"]

# ── Default ───────────────────────────────────────────────────────────────────

default:
    @just --list

# ── Tool checks ───────────────────────────────────────────────────────────────

_check-git-cliff:
    @nu scripts/tools.nu check git-cliff

# Install the development tools (git-cliff, cargo-audit/deny/fuzz/llvm-cov/outdated/machete)
install-tools:
    nu scripts/tools.nu install

# ── Build ─────────────────────────────────────────────────────────────────────

# Check without building
check:
    cargo check --workspace

# Build (dev)
build:
    cargo build --workspace

# Release build of the library
build-release:
    cargo build --release

# Run an example with every feature on (e.g. just example basic); list them with just examples
example name *args:
    cargo run -q --all-features --example {{ name }} -- {{ args }}

# List the examples (their [[example]] names, which can differ from the file names)
examples:
    @do { ^cargo run -q --example } | complete | get stderr | lines | where {|l| $l starts-with "    " } | str trim | str join (char nl)

# ── Test & quality ────────────────────────────────────────────────────────────

# Rust tests
test:
    cargo test --workspace --all-features

# sumie's chip tier: no allocator, including its fixed-storage RGB565 scene and seeded reference test.
test-sumie-chip:
    cargo test --release -p sumie --no-default-features --lib --test chip

# Nushell script tests
test-nu:
    nu scripts/tests/run_all.nu

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

# Clippy, warnings are errors
clippy:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Rust and Nu tests
test-all-nu: test test-nu
    @echo "✅ All Rust and Nu tests passed!"

# Line coverage (needs cargo-llvm-cov); writes target/llvm-cov/html
coverage:
    cargo llvm-cov --workspace --html
    @echo "→ target/llvm-cov/html/index.html"

# Docs for the workspace, warnings are errors (what docs.rs would reject)
doc:
    $env.RUSTDOCFLAGS = "-D warnings"; cargo doc --no-deps --workspace

# Secrets anywhere in the git history (brew install gitleaks); CI runs it on every push.
# A false positive goes in .gitleaksignore, by the fingerprint gitleaks prints.
secrets:
    gitleaks git --redact --no-banner .

# Everything CI runs (fmt check, clippy, tests, versions, nu tests)
check-all: fmt
    nu scripts/ci/quality_gate.nu

# Security: known vulnerabilities (cargo install cargo-audit)
audit:
    cargo audit

# Security: licenses, advisories, bans, sources (cargo install cargo-deny)
deny:
    cargo deny check

# Dependencies nothing uses (cargo install cargo-machete; the gate runs it too)
unused-deps:
    cargo machete

# Fuzz one target (e.g. just fuzz parse 60); needs nightly + cargo-fuzz
fuzz target secs="60":
    cargo +nightly fuzz run {{ target }} -- -max_total_time={{ secs }}

# Every fuzz target for a short while
fuzz-all secs="30":
    nu scripts/ci/fuzz_all.nu --secs {{ secs }}

# The checks before a layout or toolkit commit: silence (and the Node line) is a pass
layout-gate:
    @nu scripts/ci/layout_gate.nu

# List the fuzz targets
fuzz-list:
    cargo +nightly fuzz list

# Security + fuzz locally, like the nightly workflows
nightly-local: audit deny fuzz-all

# ── Dependencies ──────────────────────────────────────────────────────────────

# Update Cargo.lock and fuzz/Cargo.lock (semver-compatible only)
update:
    nu scripts/ci/deps_update.nu update

# Show outdated dependencies (needs cargo-outdated)
outdated:
    cargo outdated --workspace

# What the nightly workflow does: update, full gate, commit and push if green
update-deps: update check-all
    nu scripts/ci/deps_update.nu commit (git config user.name) (git config user.email)

# ── Nightly workflows on demand ───────────────────────────────────────────────

# Run a GitHub workflow now (deps-update | security | fuzz | ci), needs gh
gh-run workflow="deps-update":
    gh workflow run {{ workflow }}.yml
    @echo "✅ Dispatched {{ workflow }} — gh run watch"

# Run a Gitea workflow now (deps-update | security | fuzz); needs GITEA_URL + GITEA_TOKEN
gitea-run workflow="deps-update":
    nu scripts/gitea_run.nu {{ workflow }}

# The nightly dependency update, now, on both hosts
deps-update-now: (gh-run "deps-update")
    -just gitea-run deps-update

# Security audit workflow, now, on both hosts
security-now: (gh-run "security")
    -just gitea-run security

# Fuzz workflow, now, on both hosts
fuzz-now: (gh-run "fuzz")
    -just gitea-run fuzz

# Web screenshot workflow, now, on both hosts
screenshots-now: (gh-run "screenshots")
    -just gitea-run screenshots

# Compare the web showcase in a headless browser with the native renderer (needs a Chromium and ImageMagick)
web-shots *args:
    nu scripts/web_shots.nu {{ args }}

# ── Changelog ─────────────────────────────────────────────────────────────────

# Regenerate CHANGELOG.md from all tags
changelog: _check-git-cliff
    git-cliff --output CHANGELOG.md

# Preview the next release's changelog
changelog-preview: _check-git-cliff
    @git-cliff --unreleased

# Prepend only the unreleased commits to CHANGELOG.md
changelog-unreleased: _check-git-cliff
    git-cliff --unreleased --prepend CHANGELOG.md

# Show the latest release's entry
changelog-latest: _check-git-cliff
    @git-cliff --latest

# ── Version & release ─────────────────────────────────────────────────────────

# Current version (Cargo.toml)
version:
    @nu scripts/version.nu

# Check Cargo.toml and EXTRA_MANIFESTS agree (and a tag, if given)
check-versions tag="":
    nu scripts/ci/check_versions.nu {{ tag }}

# Validate that a version gives a valid vX.Y.Z tag
validate-tag version:
    nu scripts/ci/validate_tag.nu "v{{ version }}"

# What would be released, without changing anything
release-preview: _check-git-cliff
    @print $"Current version: (nu scripts/version.nu)\n"
    @git-cliff --unreleased
    @echo "Ships: fusuma-render, fusuma-anim, sumie (crates.io, docs on docs.rs)"

# Everything in check-all plus a release build and the docs
check-release: check-all build-release doc
    @echo "✅ Release gate passed"

# Dry-run the crates.io publish of every crate in scripts/project.nu
publish-dry:
    nu scripts/ci/publish_crate.nu --dry-run

# Bump Cargo.toml (+ EXTRA_MANIFESTS) + Cargo.lock, regenerate the changelog, commit and tag
bump version: _check-git-cliff check-all
    nu scripts/bump_version.nu --yes --skip-checks {{ version }}

# Bump, tag and push to GitHub — starts the Release workflow
release version: (bump version)
    git push --follow-tags origin (git branch --show-current)
    @print "✅ v{{ version }} pushed — the Release workflow publishes to crates.io."

# First release of the version already in Cargo.toml (no bump), pushed to GitHub
release-initial: _check-git-cliff check-all
    nu scripts/release_initial.nu
    git push --follow-tags origin (git branch --show-current)

# Bump, tag and push to every remote — starts the Release workflows on both hosts
release-all version: (bump version) push-all

# Bump, tag and push to Gitea only
release-gitea-starscream version: (bump version)
    git push --follow-tags gitea-starscream (git branch --show-current)

# Bump, tag and push to Gitea only
release-gitea-microlab version: (bump version)
    git push --follow-tags gitea-microlab (git branch --show-current)

release-codeberg version: (bump version)
    git push --follow-tags codeberg (git branch --show-current)

# First release, pushed to every remote
release-initial-all: _check-git-cliff check-all
    nu scripts/release_initial.nu
    nu scripts/remotes.nu push

# Re-run the GitHub Release workflow for an existing tag (e.g. just release-retrigger 0.1.0)
release-retrigger version:
    gh workflow run release.yml --field tag=v{{ version }}


# ── Git remotes (GitHub = origin, Gitea = gitea-starscream, Codeberg = codeberg; no mirroring) ─────

# Push the current branch + tags to every configured remote (continues on failure)
push-all:
    nu scripts/remotes.nu push

# Show all configured remotes
remotes:
    @git remote -v

# Push the current branch to GitHub
push:
    git push origin (git branch --show-current)

# Push the current branch to Gitea Starscream
push-gitea-starscream:
    git push gitea-starscream (git branch --show-current)

# Push the current branch to Gitea Microlab
push-gitea-microlab:
    git push gitea-microlab (git branch --show-current)

# Push the current branch to Codeberg
push-codeberg:
    git push codeberg (git branch --show-current)

# Push all tags to GitHub
push-tags:
    git push origin --tags

# Push all tags to every remote (continues on failure)
push-tags-all:
    nu scripts/remotes.nu push-tags

# Latest commit + tags to every remote, after the gate (no bump)
push-release-all: check-all push-all

# Force-push the current branch to every remote (no lease — be sure!)
push-all-force:
    nu scripts/remotes.nu push --force

# Pull the current branch from GitHub
pull:
    git pull origin (git branch --show-current)

# Pull the current branch from Gitea Starscream
pull-gitea-starscream:
    git pull gitea-starscream (git branch --show-current)

# Pull the current branch from Gitea Microlab
pull-gitea-microlab:
    git pull gitea-microlab (git branch --show-current)

# Pull the current branch from Codeberg
pull-codeberg:
    git pull codeberg (git branch --show-current)

# Pull the current branch from every remote (continues on failure)
pull-all:
    nu scripts/remotes.nu pull

# Force-sync Gitea Starscream with this checkout (branch + tags) — the nightlies diverge
sync-gitea-starscream:
    git push gitea-starscream (git branch --show-current) --force
    git push gitea-starscream --tags --force

# Force-sync Gitea Microlab with this checkout (branch + tags) — the nightlies diverge
sync-gitea-microlab:
    git push gitea-microlab (git branch --show-current) --force
    git push gitea-microlab --tags --force

# Regenerate .forgejo/workflows (Codeberg) from .gitea/workflows
forgejo-sync:
    nu scripts/forgejo_sync.nu

# Add the missing remotes
setup-remotes:
    nu scripts/remotes.nu setup

# Remove build artifacts
clean:
    cargo clean
    rm -rf dist

# ── Fonts (crates/fusuma-fonts) ───────────────────────────────────────────────

# The font families and presets of the catalog
fonts-list:
    nu scripts/fonts.nu list

# Download, instance and subset a family of the catalog (all missing ones without family=)
fonts-fetch family="":
    nu scripts/fonts.nu fetch --family "{{ family }}"

# Download the Lucide font and its names, and write crates/fusuma-icons/src/names.rs
icons-fetch:
    nu scripts/icons.nu fetch

# ── Design files (design/, OpenPencil and Figma) ─────────────────────────────

# The palette tokens (design/palettes) are the source: make the Rust from them, then the other tokens and the spec from the theme,
# then build the .fig (needs bun) and check it
design:
    nu scripts/design.nu generate
    nu scripts/design.nu tokens
    nu scripts/design.nu build
    nu scripts/design.nu verify

# ── Showcase (examples/gallery, examples/showcase-esp) ───────────────────────

# Run the showcase in a window, release build (short for showcase-desktop); pixels: auto, rgba8, rgb565 or gpu
showcase pixels="auto":
    cargo run --release -p fusuma-showcase-desktop {{ if pixels == "gpu" { "--features gpu" } else { "" } }} -- --pixels {{ pixels }}

# Run the showcase in a window as a chip would draw it: RGB565, each of its pixels a square of screen pixels.
# A board's screen: just showcase-chip --size 480x480; a round one: just showcase-chip --size 466x466 --round
showcase-chip *args:
    FUSUMA_SETTINGS="{{ justfile_directory() }}/examples/showcase-desktop/fusuma.toml" cargo run --release -p fusuma-showcase-desktop -- --pixels rgb565 {{ args }}

# Render every showcase page to PNG on the host (docs/screenshots)
showcase-shots:
    FUSUMA_SHOWCASE_PNG="{{ justfile_directory() }}/docs/screenshots" cargo test --release -p fusuma-gallery

# Draw every component of the reference (the examples in the docs of `fusuma`) to PNG, dark and light (docs/components)
component-shots:
    mkdir docs/components
    FUSUMA_DOC_PNG="{{ justfile_directory() }}/docs/components" cargo test --release -p fusuma --all-features --doc

# Which showcase board is connected (asks the chip); e.g. just showcase-esp-detect /dev/ttyACM0
showcase-esp-detect port="":
    nu scripts/showcase.nu detect --port "{{ port }}"

# Build the ESP showcase firmware for a board (p4-7in, s3-amoled-206); needs the ESP toolchain
showcase-esp-build board features="":
    nu scripts/showcase.nu build --board "{{ board }}" --features "{{ features }}"

# Build for the connected board and flash its ota_0 slot (the factory app stays); board="" detects it.
# e.g. just showcase-esp /dev/ttyACM0, or just showcase-esp /dev/ttyACM0 text
showcase-esp port="" features="" board="":
    nu scripts/showcase.nu install --port "{{ port }}" --features "{{ features }}" --board "{{ board }}"

# Read the whole flash of the connected board to ~/.fusuma/backups (with a checksum), before flashing anything over it
showcase-esp-backup port="" board="":
    nu scripts/showcase.nu backup --port "{{ port }}" --board "{{ board }}"

# Write a backup made by showcase-esp-backup over the whole flash again
showcase-esp-restore-flash file port="":
    nu scripts/showcase.nu restore-flash --file "{{ file }}" --port "{{ port }}"

# Boot the board's factory app again
showcase-esp-restore port="":
    nu scripts/showcase.nu restore --port "{{ port }}"

# Read what the board logs, without resetting it (a reset wipes its statistics)
showcase-esp-log port="/dev/ttyACM0" seconds="15":
    nu -c "^stty -F {{ port }} 115200 raw -echo -hupcl; ^timeout {{ seconds }} cat {{ port }}"

# Build the showcase for the browser (wasm + sumie, one canvas): needs the wasm32 target and wasm-bindgen
showcase-web-build *args:
    nu scripts/web.nu build {{ args }}

# Build it and serve it at http://localhost:8080/index.html
showcase-web port="8080":
    nu scripts/web.nu build
    nu scripts/web.nu serve --port {{ port }}

# Run the components showcase in the terminal (Ctrl+C quits); e.g. just showcase-tui --ascii, or --dump 80x24 Navigation
showcase-tui *args:
    cargo run -q -p fusuma-showcase-tui -- {{ args }}

# Run the components showcase in a window; the pixel format is chosen for you, or: just showcase-desktop --pixels rgb565
showcase-desktop *args:
    cargo run -q -p fusuma-showcase-desktop -- {{ args }}
