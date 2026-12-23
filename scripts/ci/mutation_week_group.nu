# Select a deterministic shard group from the current Unix week.
def main [] {
    let week = ((date now | format date '%s' | into int) // 604800)
    $'group=($week mod 8)' | save --append $env.GITHUB_OUTPUT
}
