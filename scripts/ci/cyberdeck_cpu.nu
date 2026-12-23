# Paired CPU baseline on a disposable hosted VM, not release or physical GPU evidence.
def main [output: path] {
    mkdir $output
    let revision = (^git rev-parse HEAD | str trim)
    let host = (^uname -smr | str trim)
    let compiler = (^rustc -Vv | str trim)
    ^lscpu | save ($output | path join 'cpu.txt')
    {
        revision: $revision
        host: $host
        compiler: $compiler
        runner_image: ($env.ImageVersion? | default 'unknown')
        run: ($env.GITHUB_RUN_ID? | default 'local')
        scope: 'hosted CPU, non-exclusive, no cross-host or release claim'
        rounds: 500
    } | to json | save ($output | path join 'provenance.json')
    with-env {
        FUSUMA_LIST_REV: $revision
        FUSUMA_LIST_HOST: $'hosted non-exclusive ($host); ($compiler | lines | first)'
        FUSUMA_LIST_MODE: paired
        FUSUMA_LIST_SAMPLES: '500'
        CARGO_BUILD_JOBS: '2'
    } {
        ^cargo test --release --locked -p vello-oracle --test cyberdeck_list_profile -- --ignored --nocapture --test-threads 1 o+e> ($output | path join 'paired.log')
    }
}
