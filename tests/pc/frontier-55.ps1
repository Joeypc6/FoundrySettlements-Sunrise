# Frontier minimap (#55), tests/recipes/map-frontier.md, dot-sourced by the maintainer's game driver in -Mode
# scenario. Run once with Frontier and once without; markers and areas are judged from the screenshots.

$evidence = Join-Path $PSScriptRoot '../evidence/frontier-55'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function World-Map([string] $label) {
    Try-Cmd 'frontier map'
    Ctl wait 40 | Out-Null
    Evidence-Shot $label
    Ctl key esc tap | Out-Null
    Ctl wait 10 | Out-Null
}
# Every held site of `foundry debug sites` must be what /locate finds from the site itself, chunk for chunk.
function Check-Sites {
    $lines = (Cmd 'foundry debug sites').chat
    $lines | ForEach-Object { Note $_ }
    $held = 0
    $good = 0
    foreach ($line in $lines) {
        if ($line -notmatch '^(\w+): .+ at (-?\d+) ~ (-?\d+) \(') { continue }
        $set = $Matches[1]
        $x = [int] $Matches[2]
        $z = [int] $Matches[3]
        $held++
        $reply = (Cmd "execute positioned $x 64 $z run locate structure #foundry_settlements:$set").chat -join ' '
        Note "$set ${x} ${z}: $reply"
        if ($reply -match '\[(-?\d+), ~, (-?\d+)\]' -and [math]::Floor([int] $Matches[1] / 16) -eq [math]::Floor($x / 16) -and [math]::Floor([int] $Matches[2] / 16) -eq [math]::Floor($z / 16)) { $good++ }
    }
    $script:checks['sites agree with locate'] = $held -gt 0 -and $good -eq $held
    , @($lines)
}
function Light-Fire {
    Cmd 'tp @s 2 100 1' | Out-Null
    Cmd 'setblock 2 100 4 minecraft:oak_planks' | Out-Null
    Ctl wait 10 | Out-Null
    Ctl look-at block 2 100 4 | Out-Null
    Ctl wait 5 | Out-Null
    Note (Say 'foundry blaze ignite 0.5')
    Ctl wait 40 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
$frontier = $true
try { Cmd 'help frontier' | Out-Null } catch { $frontier = $false }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -10 99 -10 10 99 10 minecraft:grass_block'
Try-Cmd 'fill -10 100 -10 10 105 10 minecraft:air'

if (-not $frontier) {
    # Game 3: without Frontier the colony works, and nothing of the minimap is logged.
    Say 'foundry found Plain' | Out-Null
    Ctl wait 100 | Out-Null
    $checks['f roster answers'] = (Say 'foundry roster') -match 'Plain'
    Light-Fire
    Say 'foundry blaze out' | Out-Null
    Check-Sites | Out-Null
    Evidence-Shot 'map-f'
    $logs = (Ctl logs) -join "`n"
    $checks['f no error, panic or minimap line'] = $logs -notmatch 'ERROR|panic|minimap view'
} else {
    Say 'foundry found Home' | Out-Null
    Ctl wait 60 | Out-Null
    Evidence-Shot 'map-a-mini'
    World-Map 'map-a-world'
    Cmd 'tp @s 320 101 0' | Out-Null
    Ctl wait 40 | Out-Null
    Note (Say 'foundry debug colony Other')
    Ctl wait 60 | Out-Null
    World-Map 'map-b-world'
    Cmd 'tp @s 0 101 0' | Out-Null
    Ctl wait 40 | Out-Null
    Light-Fire
    $checks['c fire recorded'] = (Say 'foundry fires') -match '2 100 4'
    Evidence-Shot 'map-c-mini'
    World-Map 'map-c-world'
    Say 'foundry blaze out' | Out-Null
    Ctl wait 60 | Out-Null
    World-Map 'map-c-out'

    Cmd 'tp @s 0 101 0' | Out-Null
    $sites = Check-Sites
    $near = @($sites | ForEach-Object { if ($_ -match ' at (-?\d+) ~ (-?\d+) \((\d+) blocks') { [pscustomobject] @{ x = [int] $Matches[1]; z = [int] $Matches[2]; away = [int] $Matches[3] } } } | Where-Object { $_.away -gt 96 } | Sort-Object away)[0]
    if ($near) {
        World-Map 'map-d-before'
        Cmd "tp @s $($near.x) 150 $($near.z)" | Out-Null
        Try-Cmd 'effect give @s minecraft:slow_falling 600 0 true'
        Ctl wait 200 | Out-Null
        Evidence-Shot 'map-d-mini'
        World-Map 'map-d-world'
        Cmd 'tp @s 0 101 0' | Out-Null
        Ctl wait 40 | Out-Null
        World-Map 'map-d-after'
    }
    $checks['d a site to visit'] = [bool] $near

    Say 'foundry recruit' | Out-Null
    Say 'foundry recruit' | Out-Null
    Try-Cmd 'difficulty normal'
    Note (Say 'foundry debug raid tonight')
    World-Map 'map-g-before'
    Cmd 'time set 12900' | Out-Null
    Cmd 'gamerule advance_time true' | Out-Null
    Ctl wait 400 | Out-Null
    Note (Say 'foundry raids status')
    Evidence-Shot 'map-g-mini'
    World-Map 'map-g-world'
    Try-Cmd 'foundry raid end'
    Try-Cmd 'difficulty peaceful'
    Try-Cmd 'gamerule advance_time false'
    Try-Cmd 'time set 6000'
    Ctl wait 100 | Out-Null
    World-Map 'map-g-after'
    Note 'Judge by eye: map-a (Home 9x9), map-b (Other discovered), map-c (one F, then none), map-d (faction area), map-g (R only during the raid).'
}

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "FRONTIER55 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
