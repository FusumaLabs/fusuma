#!/usr/bin/env nu
# Compose the existing read-only verifiers. This does not produce archives,
# an index, approval, a registry stage, or a release receipt.
use git_attribution.nu [verify-attribution]
use archive_identity.nu [verify-archives]
use index_identity.nu [verify-index]
use third_party_adapter.nu [verify-third-party]
use archive_contents.nu [verify-archive-contents]

# Inputs must be trusted, bounded, and stable throughout the checks. The
# returned live record can be passed directly to a consumer of
# verify-archive-contents; serializing it is not an authenticated receipt.
export def verify-candidate-inputs [receipt: path, registry: path, output: path, source: path, revision: string, version: string, manifest: path, third_party: path] {
    let attributed = (verify-attribution $receipt $registry $output $source $revision $version)
    let archives = (verify-archives $attributed $manifest)
    let indexed = (verify-index $archives)
    let inventory = (verify-third-party $indexed $third_party)
    verify-archive-contents $inventory
}

# CLI is only a read-only candidate-input preflight; it does not save the live
# record, reserve the output, run Cargo, or establish that a package shipped.
def main [--receipt: path, --registry: path, --output: path, --source: path, --revision: string, --manifest: path, --third-party: path] {
    if $receipt == null or $registry == null or $output == null or $source == null or $revision == null or $manifest == null or $third_party == null {
        error make {msg: 'required: --receipt --registry --output --source --revision --manifest --third-party'}
    }
    let checked = (verify-candidate-inputs $receipt $registry $output $source $revision '0.5.0' $manifest $third_party)
    print $'PASS input content consistency only: ($checked.contents | length) archives; no Cargo resolution, signatures, publication or release qualification'
}
