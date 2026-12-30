# Native Linux mobile packages

This directory supplies **native package recipes**, not completed packages. Alpine/postmarketOS uses `abuild` and produces an `.apk`; Debian-compatible PureOS uses `dpkg-buildpackage` and produces a `.deb`. The Alpine recipe is independent of the shell: Phosh, Sxmo and Plasma Mobile on postmarketOS use the same package. Plasma Mobile on a Debian-compatible distribution uses the Debian recipe; other distributions require their own native recipe. Neither archive format is interchangeable with Android APKs or Ubuntu Touch Click packages.

Both recipes build the existing gallery binary on the **target distribution and architecture**, from a complete vendored workspace, with `--frozen`, two jobs, and the desktop accessibility feature. They install `/usr/bin/fusuma-showcase-mobile` and `/usr/share/applications/org.fusuma.Showcase.desktop` from the single existing template. Dynamic dependencies are discovered by the respective packaging tools; Wayland and xkbcommon are explicitly listed because they can be loaded dynamically. The exact runtime package names and build toolchains must be verified against each target release. Rust and Cargo **1.90 or later** are required; if a distribution does not provide them, provision a supported compiler separately or use an appropriate clean builder. Do not silently substitute an older Rust or an x86 binary for ARM.

## Source input and reproducibility

The recipes target **0.4.0** and reject a workspace that identifies as another version. They cannot be tested with the present 0.3.1 workspace until the release bump. On a clean Linux build host, with GNU tar, Nushell, Git, Rust/Cargo and a **complete offline Cargo cache already installed**, prepare the source from the exact clean release commit. For example, with an absolute, new scratch directory in `$work`:

```nu
let version = '0.4.0'
let sha = 'REPLACE_WITH_EXACT_40_DIGIT_RELEASE_COMMIT'
let work = '/absolute/new/scratch-directory'
if ($work | path exists) { error make {msg: 'scratch directory must not already exist'} }
mkdir $work
let epoch = (git show -s --format=%ct $sha | str trim)
git archive --format=tar --prefix $'fusuma-($version)/' $sha | ^tar -xf - -C $work
let src = ($work | path join $'fusuma-($version)')
cd $src
let vendor_config = (^cargo vendor --locked --offline vendor | complete)
if $vendor_config.exit_code != 0 { error make {msg: 'offline vendor failed; do not build'} }
let original = (open --raw .cargo/config.toml)
$'($original)\n($vendor_config.stdout)' | save --force .cargo/config.toml
cd $work
^tar --sort=name --mtime=$'@($epoch)' --owner=0 --group=0 --numeric-owner -czf $'fusuma-($version)-vendored.tar.gz' $'fusuma-($version)'
```

Record the full source commit, Cargo.lock hash, vendor/config bytes, archive SHA-512, compiler, linker and package-tool versions; independently inspect the archive and all third-party licenses. This recipe makes archive member order, time and ownership deterministic; it does **not** by itself prove byte-identical binaries across builders, authorize package signing, establish origin authenticity, or meet downstream license policy. In particular, audit the vendored crate licenses before redistributing source or binary packages. The package maintainer and changelog identity are placeholders, not a publisher authorization.

## postmarketOS (Phosh, Sxmo, Plasma Mobile)

In a clean Alpine/postmarketOS package-builder environment for the target release and architecture, place the vendored archive and a copy of `alpine/APKBUILD` together. Confirm `pkgver` and archive/source commit agree. Run `abuild checksum` **in that isolated recipe copy** to record the archive's actual SHA-512, review the resulting checksum against the independently recorded digest, then run `abuild -r` with the distribution's normal signing and builder configuration. Inspect the resulting native `.apk` metadata, architecture, dynamically resolved dependencies and installed paths before any device installation. `options="!check"` is explicit: this recipe does not run Rust or device tests. An APK signed by a local key is not a published package.

## PureOS / Librem 5 and compatible Debian-family Plasma Mobile

Extract the same verified archive in an isolated builder for the target PureOS/Debian-compatible release and architecture. From its source root copy `examples/showcase-mobile/linux/packaging/debian` to `./debian` (there must not already be a `debian` directory), then run `dpkg-buildpackage -us -uc -b`. Inspect the resulting `.deb` control metadata and `dpkg-deb --contents`, including architecture and `${shlibs:Depends}` output. The recipe emits an unsigned local binary package, not a distro submission. `override_dh_auto_test` explicitly does not run application or device tests. The placeholder maintainer, copyright and vendored-license entries must be replaced with audited release data before redistribution.

### Librem 5 package inventory toward a derivative

Once an operator has independently assembled the exact vendored archive, `Cargo.lock` and unsigned `.deb`, `nu scripts/linux-mobile/derivative_manifest.nu --commit <40-lowercase-hex> --epoch <source-epoch> --lockfile <path> --archive <path> --package <path>` emits a deterministic JSON inventory. The paths, timestamps and host identity are not included; nonempty regular final path components and distinct content are required. The source commit and epoch are **operator claims**, not checked against Git, `Cargo.lock`, the archive, or the package. Pass `--validate-deb` to require an installed `dpkg-deb` and inspect the same inventoried package: its declared `Package` must be `fusuma-showcase-mobile` and its declared `Architecture` must be `arm64`. Missing tools, unreadable packages, missing or different fields, and a digest/length mismatch fail closed. The JSON adds `deb_declared_metadata`; the verification label remains `unverified-operator-inventory`. These are package **control declarations**, not an executable ABI check. Without the flag the original inventory does not inspect the package format or metadata. Neither mode verifies contents, dependency closure, signature, licenses, provenance or build environment. Hashing and metadata inspection assume stable, trusted files and reader throughout: before/after hashes do not defeat an adversarial swap-and-restore race, and parent directory symlinks are not authenticated. Preserve inputs in an owned read-only staging area and independently verify them; this inventory is not an approval or a secure copy operation.

An independent optional `--staged-payload <path>` records the SHA-256 and length of a caller-supplied staging binary and checks its first 64 bytes for ELF64, little-endian, current versions, `ET_EXEC` or `ET_DYN`, and AArch64 machine ID. This is a fixed-header check, not validation of a complete ELF executable, its ABI compatibility, loader or dependencies. By itself this check does **not bind** the supplied path to the `.deb` payload; the optional narrow binding check below is a separate step. A fabricated header can pass. Like the package inventory, this assumes stable trusted inputs and is not an attestation; a malicious swap-and-restore race is not excluded. `staged_payload.scope` records this limitation, and the overall verification label remains unverified.

An optional narrow binding check compares the staged bytes with the unique regular `usr/bin/fusuma-showcase-mobile` member in the same inventoried `.deb` without writing any package path to disk. Build the trusted local reader with `rustc --edition 2024 -O scripts/linux-mobile/librem_deb_member.rs -o <reader>`, then pass `--validate-deb --staged-payload <file> --bind-reader <reader>` to the inventory command. The reader invokes `dpkg-deb --fsys-tarfile` and scans its output incrementally. It accepts a deliberately restricted POSIX ustar or old-GNU subset: regular files and directories only; canonical relative paths (with at most one leading `./`); octal sizes and valid checksums. PAX, GNU long names and links, sparse entries, symlinks, hardlinks, noncanonical aliases, nonzero padding and unsupported GNU header extensions reject. It requires two zero terminator blocks and zero trailing padding, at most 4,096 members and 256 MiB decompressed tar, and an expected member of 1 byte to 128 MiB. Duplicate expected members reject, including an empty duplicate. The staged file is compared byte-for-byte; the inventory rehashes inputs before and after the reader. A reader failure or `dpkg-deb` failure rejects.

This scope is intentionally narrower than Debian's complete archive grammar; legitimate packages outside it fail closed. The streaming limit bounds the reader's tar consumption, not decompressor resource use or execution time; the existing inventory hash/ELF commands load their input into Nushell memory. Use stable, trusted files, `dpkg-deb`, the Rust compiler and the reader in an owned staging area: they are not authenticated, and swap-and-restore races remain possible. The binding is not complete ELF validation, package provenance, signature verification, executable ABI, or device acceptance. A direct `bsdtar -xOf` digest is insufficient: an archive containing the expected file followed by an empty duplicate can emit the same bytes. The JSON remains `unverified-operator-inventory`, and a fabricated ELF header can still pass.

This is a package-input reproducibility aid only, not a Linux derivative image recipe. It does not construct an image, pin a PureOS base, prove binary reproducibility, or test boot, phone hardware, accessibility or device behavior. A real derivative still needs named, immutable base inputs, audited licenses and packages, deterministic image assembly, independent rebuild comparison and authorized physical-device qualification.

## Acceptance and limits

No package recipe here has yet been built in an actual target distribution. Packaging, installation and a displayed launcher are separate checks. Test physical touch/scroll, keyboard and composition, rotation, scaling and insets, suspend/resume and screen-reader actions on each intended device and shell. Successful compilation, a virtual desktop, synthetic input, a checksum, or a built package alone does not establish those outcomes. Ubuntu Touch/Lomiri has different confinement and Click requirements and is deliberately not claimed by these recipes.
