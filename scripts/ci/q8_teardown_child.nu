#!/usr/bin/env nu
# Only used inside the disposable Q8 teardown container; no renderer or build.
def main [evidence: string] {
    $"($nu.pid)\n" | save --raw ($evidence | path join child-ready.txt)
    sleep 15sec
    'descendant survived' | save --raw ($evidence | path join descendant-escaped.txt)
}
