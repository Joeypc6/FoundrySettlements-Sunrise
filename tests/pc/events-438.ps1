# Events proof (#438, #172): one good, one bad and one weather event, then the Events tab, dot-sourced by the
# maintainer's game driver in -Mode scenario. The automated form of ../recipes/events-438.md. Fresh creative
# superflat world, English locale.

$evidence = Join-Path $PSScriptRoot '../evidence/events-438'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Aim([double] $x, [double] $y, [double] $z, [double[]] $at) {
    $dx = $at[0] - $x; $dz = $at[2] - $z; $flat = [math]::Sqrt($dx * $dx + $dz * $dz)
    $yaw = [math]::Round([math]::Atan2(-$dx, $dz) * 180 / [math]::PI, 1)
    $pitch = [math]::Round([math]::Atan2($y + 1.62 - $at[1], $flat) * 180 / [math]::PI, 1)
    Camera $x $y $z $yaw $pitch
}
function Letter([string] $text) { (@((Ctl messages 40 | ConvertFrom-Json).chat) -join ' ') -match [regex]::Escape($text) }
# The window is opaque, so its body changes only when another tab opens.
function Page-Differs([string] $one, [string] $other) {
    Add-Type -AssemblyName System.Drawing
    $a = New-Object System.Drawing.Bitmap "$log.$one.png"; $b = New-Object System.Drawing.Bitmap "$log.$other.png"
    try {
        $changed = 0
        for ($px = 330; $px -lt 1000; $px += 3) { for ($py = 190; $py -lt 530; $py += 3) { if ($a.GetPixel($px, $py) -ne $b.GetPixel($px, $py)) { $changed++ } } }
        $changed -gt 100
    } finally { $a.Dispose(); $b.Dispose() }
}
function Wheat-Left { $n = 0; foreach ($x in 6..8) { foreach ($z in 0..2) { if (Is-Block "$x 100 $z" 'minecraft:wheat') { $n++ } } }; $n }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 -6' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
# Events happen 34 blocks from the camp centre (core/traders.rs edge_spot) and need ground there.
Try-Cmd 'fill -64 99 -64 64 99 64 minecraft:stone'
Go 0.5 100 -6.5 0 25
Say 'foundry found Evidence' | Out-Null
Cmd 'setblock 0 100 4 foundry_settlements:town_hall' | Out-Null
foreach ($i in 1..2) { Say 'foundry recruit' | Out-Null }
Try-Cmd 'fill 6 99 0 8 99 2 minecraft:farmland[moisture=7]'
Try-Cmd 'fill 6 100 0 8 100 2 minecraft:wheat[age=3]'
Ctl wait 100 | Out-Null

# Good: supply crates.
Camera 0.5 104 -8.5 0 15
Note (Say 'foundry event fire supply_crates')
$falling = @()
foreach ($poll in 1..30) {
    $falling = @((Ctl entities 64 minecraft:falling_block | ConvertFrom-Json).entities)
    if ($falling.Count) { break }
    Ctl wait 2 | Out-Null
}
if ($falling.Count) { Aim 0.5 104 -8.5 $falling[0].pos }
Note "falling crates seen: $($falling.Count)"
$checks['crates fall from the sky'] = $falling.Count -ge 1
Evidence-Shot '10-crates-falling'
$checks['crates letter'] = Letter 'Supply crates have fallen'
Ctl wait 100 | Out-Null
$found = Ctl find-block minecraft:barrel 64 | ConvertFrom-Json
Note "barrels: $($found | ConvertTo-Json -Compress -Depth 4)"
$spots = @($found.nearest | ForEach-Object { , @($_.pos) })
$checks['three or more barrels land'] = [int] $found.count -ge 3
if ($spots.Count) {
    $spot = $spots[0]
    $held = try { (Cmd "data get block $($spot[0]) $($spot[1]) $($spot[2]) Items").chat -join ' ' } catch { "$_" }
    Note "barrel contents: $held"
    $checks['a barrel holds loot'] = $held -match 'minecraft:\w+'
    Aim ($spot[0] + 0.5) 103 ($spot[2] - 5.5) @(($spot[0] + 0.5), ($spot[1] + 0.5), ($spot[2] + 0.5))
    Evidence-Shot '11-barrels'
}

# Bad: crop blight takes one wheat at once, its marked neighbours after about a minute.
Camera 7.5 103 -4.5 0 40
$before = Wheat-Left
Note (Say 'foundry event fire crop_blight')
Ctl wait 40 | Out-Null
$once = Wheat-Left
$checks['blight letter'] = Letter 'Crop blight has struck'
Evidence-Shot '20-blight'
Ctl wait 1400 | Out-Null
$later = Wheat-Left
Note "wheat: $before before, $once at once, $later after a minute"
$checks['blight takes one at once'] = $once -lt $before
$checks['blight spreads'] = $later -lt $once
Evidence-Shot '21-blight-later'

# Weather: lightning storm. A bolt lives a few ticks: find the storm with the first one, photograph a later one.
Camera 0.5 106 -8.5 0 10
Note (Say 'foundry event fire lightning_storm')
function Next-Bolt([int] $polls) {
    foreach ($poll in 1..$polls) {
        $bolt = @((Ctl entities 96 minecraft:lightning_bolt | ConvertFrom-Json).entities)
        if ($bolt.Count) { return , @($bolt[0].pos) }
        Ctl wait 2 | Out-Null
    }
}
$first = Next-Bolt 200
$checks['storm letter'] = Letter 'A lightning storm is gathering'
Note "first bolt: $first"
$checks['lightning strikes'] = $null -ne $first
if ($first) {
    Aim 0.5 106 -8.5 @($first[0], ($first[1] + 6), $first[2])
    Ctl wait 20 | Out-Null
    $seen = 0
    foreach ($i in 0..3) {
        $next = Next-Bolt 150
        if ($next) { Evidence-Shot "30-storm-$seen"; Note "bolt at $next"; $seen++; Ctl wait 20 | Out-Null }
    }
    $checks['a later strike is photographed'] = $seen -ge 1
}

# The Events tab, newest first, and the season line.
Ctl wait 1200 | Out-Null
Go 0.5 100 1.5 0 30
Note (Say 'foundry hall')
Ctl wait 10 | Out-Null
Evidence-Shot '39-hall'
# The twelfth icon of the tab strip (GUI pixels); the strip buttons are not in `Ctl ui`.
Ctl click-at 125 263 | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot '40-events-tab'
$checks['the Events tab opens'] = Page-Differs '39-hall' '40-events-tab'
try { Ctl key escape tap | Out-Null } catch { Note "close: $_" }
$list = Say 'foundry event list'
Note $list
$checks['season line'] = $list -match 'Season: \w+, day \d+ of \d+'

foreach ($k in $checks.Keys) { Note ("EVENTS438 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# Check by eye: 10/11 falling crates and barrels; 20 blight marks; 30 strikes; 40 the three events and their letters.
