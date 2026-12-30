#!/usr/bin/env nu
# A deterministic inventory of caller-supplied packaging inputs, not an image builder or attestation.

def artifact [path: string] {
    if ($path | path type) != 'file' { error make {msg: 'artifact must be a regular file, not a symlink'} }
    let before = (ls -ld $path | first | get size | into int)
    if $before <= 0 { error make {msg: 'artifact must be nonempty'} }
    let digest = (open --raw $path | hash sha256)
    if ($path | path type) != 'file' or (ls -ld $path | first | get size | into int) != $before {
        error make {msg: 'artifact changed while hashing'}
    }
    {bytes: $before sha256: $digest}
}

# The source identity and epoch are operator declarations, not checked against Git or the artifacts.
export def manifest [commit: string, epoch: int, lockfile: string, archive: string, package: string] {
    if $commit !~ '^[0-9a-f]{40}$' or $commit == ('0' | fill -a right -c '0' -w 40) or $epoch <= 0 {
        error make {msg: 'expected nonzero lowercase 40-hex source commit and positive source epoch'}
    }
    let lock = (artifact $lockfile)
    let source = (artifact $archive)
    let deb = (artifact $package)
    if $lock.sha256 == $source.sha256 or $lock.sha256 == $deb.sha256 or $source.sha256 == $deb.sha256 {
        error make {msg: 'lockfile, source archive and package must be distinct content'}
    }
    {
        schema: 'fusuma-librem5-package-inventory-v1'
        target_intent: 'pureos-librem5-phosh-aarch64'
        source_commit_claim: $commit
        source_epoch_claim: $epoch
        cargo_lock: $lock
        vendored_source_archive: $source
        deb_package: $deb
        verification: 'unverified-operator-inventory'
    }
}

def main [--commit: string, --epoch: int, --lockfile: string, --archive: string, --package: string] {
    if $commit == null or $epoch == null or $lockfile == null or $archive == null or $package == null {
        error make {msg: 'supply --commit --epoch --lockfile --archive --package'}
    }
    manifest $commit $epoch $lockfile $archive $package | to json --indent 2
}
