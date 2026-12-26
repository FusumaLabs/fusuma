#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/dependency_maintenance.nu [verify]

const ROOT = (path self | path dirname | path join '..' '..')

def fixture [] {
    let baseline = (open ($ROOT | path join scripts ci dependency_maintenance.toml))
    let warnings = ($baseline.warning | each {|w| {kind: $w.kind, package: {name: $w.package, version: $w.version}, advisory: {id: $w.id, package: $w.package}} })
    {baseline: $baseline, deny: (open ($ROOT | path join deny.toml)), config: {advisories: {ignore: []}}, audit: {vulnerabilities: {found: false, count: 0, list: []}, warnings: {unmaintained: $warnings}}}
}

def 'test reviewed warnings pass, including the real policy files' [] {
    let f = (fixture)
    verify $f.audit $f.baseline $f.deny $f.config
}

def 'test warning identity, kind, duplicates, disappearance and new warnings fail' [] {
    let f = (fixture)
    let a = $f.audit
    assert error {|| verify ($a | upsert warnings.unmaintained.0.package.version '9.9.9') $f.baseline $f.deny $f.config }
    assert error {|| verify ($a | upsert warnings.unmaintained.0.advisory.package 'other') $f.baseline $f.deny $f.config }
    let extra = ($a.warnings.unmaintained.0 | upsert kind unsound | upsert advisory.id 'RUSTSEC-2000-0001')
    assert error {|| verify ($a | upsert warnings.unsound [$extra]) $f.baseline $f.deny $f.config }
    assert error {|| verify ($a | upsert warnings.unmaintained.0.advisory.id 'RUSTSEC-2000-0001') $f.baseline $f.deny $f.config }
    assert error {|| verify ($a | upsert warnings.unmaintained ($a.warnings.unmaintained | skip 1)) $f.baseline $f.deny $f.config }
    assert error {|| verify ($a | upsert warnings.unmaintained ($a.warnings.unmaintained | append $a.warnings.unmaintained.0)) $f.baseline $f.deny $f.config }
}

def 'test vulnerabilities and undisclosed suppressions fail' [] {
    let f = (fixture)
    assert error {|| verify ($f.audit | upsert vulnerabilities.found true) $f.baseline $f.deny $f.config }
    assert error {|| verify $f.audit $f.baseline $f.deny {advisories: {ignore: ['RUSTSEC-2000-0001']}} }
    assert error {|| verify $f.audit $f.baseline ($f.deny | upsert advisories.ignore ($f.deny.advisories.ignore | skip 1)) $f.config }
    assert error {|| verify $f.audit ($f.baseline | upsert warning ($f.baseline.warning | append $f.baseline.warning.0)) $f.deny $f.config }
    assert error {|| verify $f.audit $f.baseline ($f.deny | upsert advisories.ignore.0.reason '') $f.config }
}

def 'test security workflows run both audit and drift guard' [] {
    for workflow in ['.github/workflows/security.yml' '.gitea/workflows/security.yml'] {
        let w = (open --raw ($ROOT | path join $workflow))
        assert ($w | str contains 'run: cargo audit')
        assert ($w | str contains 'run: nu scripts/ci/dependency_maintenance.nu')
        assert ($w | str contains 'scripts/ci/dependency_maintenance*')
    }
}

def main [] { run-tests }
