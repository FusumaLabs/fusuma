#!/usr/bin/env nu
# Audit remains authoritative for vulnerabilities. This checks warning drift;
# it does not suppress advisories or replace the separate cargo deny gate.
const ROOT = (path self | path dirname | path join '..' '..')

export def verify [audit: record, baseline: record, deny: record, config: record] {
    if ($config | get -o advisories.ignore | default []) != [] {
        error make {msg: 'cargo audit advisory ignores are not allowed'}
    }
    let vulns = $audit.vulnerabilities
    if $vulns.found != false or $vulns.count != 0 or ($vulns.list | length) != 0 {
        error make {msg: 'cargo audit reported vulnerabilities'}
    }
    let expected = $baseline.warning
    let keys = [id package version kind]
    for row in $expected {
        if (($row | columns | sort) != ($keys | sort)) or ($keys | any {|k| (($row | get $k | describe) != 'string') or (($row | get $k | str trim) == '') }) {
            error make {msg: 'invalid maintenance baseline entry'}
        }
    }
    if (($expected | get id | uniq | length) != ($expected | length)) { error make {msg: 'duplicate maintenance ID'} }
    let ignored = ($deny | get advisories.ignore)
    if ($ignored | any {|r| (($r | describe) !~ '^record') or (($r | get -o reason | default '' | str trim) == '') }) {
        error make {msg: 'cargo deny ignores require an ID and reason'}
    }
    let ignore_ids = ($ignored | get id | sort)
    if $ignore_ids != ($expected | get id | sort) { error make {msg: 'cargo deny ignores differ from reviewed maintenance IDs'} }
    mut actual = []
    for kind in ($audit.warnings | columns) {
        for w in ($audit.warnings | get $kind) {
            if $w.kind != $kind or $w.advisory.package != $w.package.name { error make {msg: 'inconsistent audit warning'} }
            $actual = ($actual | append {id: $w.advisory.id, package: $w.package.name, version: $w.package.version, kind: $kind})
        }
    }
    if ($actual | sort-by id package version kind) != ($expected | sort-by id package version kind) {
        error make {msg: 'audit warning inventory drift: review advisory, lockfile, exposure and baseline'}
    }
}

def main [] {
    cd $ROOT
    # The preceding audit workflow refreshes the database; never silently fetch
    # from this guard or ignore a failed audit command.
    let result = (do { ^cargo audit --no-fetch --format json } | complete)
    if $result.exit_code != 0 { error make {msg: $'cargo audit failed: ($result.stderr)'} }
    let report = ($result.stdout | from json)
    verify $report (open scripts/ci/dependency_maintenance.toml) (open deny.toml) (open .cargo/audit.toml)
    print 'PASS: reviewed maintenance warnings match; vulnerability audit remains separate.'
}
