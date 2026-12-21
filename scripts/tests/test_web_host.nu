#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/web_host.nu [source-valid preflight-valid browser-run-valid artifacts-valid browser-valid ARTIFACTS CPU_STEPS]

const SHA = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
const DIGEST = 'cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc'

def valid-source [] { {expected: $SHA, actual: $SHA, status: ''} }
def valid-artifacts [] { $ARTIFACTS | each {|file| {path: $file, sha256: $DIGEST} } }
def valid-browser [] {
    let steps = ($CPU_STEPS | each {|name| {name: $name, outcome: 'pass'} } |
        upsert 0.detail {renderer: 'sumie', textFieldFid: '23'})
    {schema: 1, run_id: '23', attempt: '2', outcome: 'pass', browserErrors: [],
     cases: {host_ready: {outcome: 'pass'}, cpu_suite: {outcome: 'pass'},
       chromium_accessibility_tree: {outcome: 'pass'}, browser_trusted_outside_backspace: {outcome: 'pass'},
       deadline_private_module: {outcome: 'pass'}},
     cpu: {outcome: 'pass', aborted: false, steps: $steps},
     ax: [{ignored: false, role: {value: 'textbox'}, name: {value: 'Text field'}}],
     deadline: {state: 'pass', text: 'PASS: callback retired'},
     trustedKey: {outsideValue: 'ab', hostBefore: 'Hello', hostAfter: 'Hello', outsideFocused: true, trustedBackspace: true}}
}

def 'test web host: exact clean source and run identity' [] {
    let src = (valid-source)
    let before = {schema: 1, source: $src, run_id: '23', attempt: '2'}
    assert (source-valid $src)
    assert (not (source-valid ($src | update status ' M file')))
    assert (not (source-valid ($src | update actual 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb')))
    assert (not (source-valid ($src | update expected '')))
    assert (preflight-valid $before $src '23' '2')
    assert (not (preflight-valid $before $src '24' '2'))
    assert (not (preflight-valid $before $src '' '2'))
}

def 'test web host: all exact package hashes must persist' [] {
    let a = (valid-artifacts)
    assert (artifacts-valid $a $a)
    assert (not (artifacts-valid $a ($a | skip 1)))
    assert (not (artifacts-valid $a ($a | update 0.sha256 'dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd')))
    assert (not (artifacts-valid [] []))
}

def 'test web host: incomplete and failed browser evidence never passes' [] {
    let good = (valid-browser)
    assert (browser-valid $good)
    assert (browser-run-valid $good '23' '2')
    assert (not (browser-run-valid $good '24' '2'))
    assert (not (browser-run-valid $good '23' '3'))
    assert (not (browser-valid ($good | update outcome 'fail')))
    assert (not (browser-valid ($good | update cases.cpu_suite.outcome 'skip')))
    assert (not (browser-valid ($good | update cpu.steps.0.detail.renderer 'sumie-gpu')))
    assert (not (browser-valid ($good | update cpu.steps.2.outcome 'fail')))
    assert (not (browser-valid ($good | update cpu.steps.2.name 'wrong')))
    assert (not (browser-valid ($good | update ax.0.name.value '')))
    assert (not (browser-valid ($good | update ax.0.ignored true)))
    assert (not (browser-valid ($good | update deadline.state 'running')))
    assert (not (browser-valid ($good | update trustedKey.trustedBackspace false)))
    assert (not (browser-valid ($good | update browserErrors ['exception'])))
    assert (not (browser-valid ($good | update browserErrors null)))
    assert (not (browser-valid {}))
}

def main [] { run-tests }
