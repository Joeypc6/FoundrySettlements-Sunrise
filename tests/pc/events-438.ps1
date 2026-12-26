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
# One line per delivered crate: 'foundry: crate at [x, y, z] got n stacks'.
function Crate-Lines { @(Get-Content -LiteralPath "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match 'foundry: crate ' }) }
function Crate-Spots([int] $after) {
    Crate-Lines | Select-Object -Skip $after | ForEach-Object {
        if ($_ -match 'crate at \[(-?\d+), (-?\d+), (-?\d+)\] got \d+ stacks') { , @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3]) }
    }
}
function Falling-Count { try { if (((Cmd 'execute if entity @e[type=minecraft:falling_block]').chat -join ' ') -match 'count: (\d+)') { return [int] $Matches[1] } } catch { }; 0 }
function Holds-Loot($spot) {
    $held = try { (Cmd "data get block $($spot[0]) $($spot[1]) $($spot[2]) Items").chat -join ' ' } catch { "$_" }
    Note "barrel contents: $held"
    $held -match 'id: "minecraft:\w+"'
}
# Every crate sent is one log line, one barrel there, with loot, and no other barrel in range.
function Check-Crates([string] $on, [int] $sent, $spots) {
    $found = Ctl find-block minecraft:barrel 64 | ConvertFrom-Json
    Note "crates sent ($on): $sent; barrels in range: $($found.count); delivered at: $(($spots | ForEach-Object { $_ -join ' ' }) -join ', ')"
    $distinct = @($spots | ForEach-Object { $_ -join ' ' } | Sort-Object -Unique).Count
    $there = @($spots | Where-Object { Is-Block "$($_[0]) $($_[1]) $($_[2])" 'minecraft:barrel' }).Count
    $checks["one barrel per crate ($on)"] = $sent -ge 3 -and $spots.Count -eq $sent -and $distinct -eq $sent -and $there -eq $sent -and [int] $found.count -eq $sent
    $full = @($spots | Where-Object { Holds-Loot $_ }).Count
    $checks["every barrel holds loot ($on)"] = $spots.Count -gt 0 -and $full -eq $spots.Count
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
$lines = @(Crate-Lines).Count
Note (Say 'foundry event fire supply_crates')
# `Ctl entities` lists only mobs, items and orbs: falling blocks and bolts are read from the server.
function Entity-Pos([string] $type) {
    try {
        $said = (Cmd "data get entity @e[type=minecraft:$type,limit=1] Pos").chat -join ' '
        if ($said -match '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { return , @([double]$Matches[1], [double]$Matches[2], [double]$Matches[3]) }
    } catch { }
}
$falling = $null
foreach ($poll in 1..60) {
    $falling = Entity-Pos 'falling_block'
    if ($falling) { break }
}
# The picture first, with the game frozen; the count and the aim take longer than the fall.
Try-Cmd 'tick freeze'
# Where it hangs now; it fell on since the sighting.
$hangs = Entity-Pos 'falling_block'
if ($hangs) { $falling = $hangs }
# Close to the crate and without the chat over it.
if ($falling) { Aim $falling[0] 104 ($falling[2] - 16) $falling }
Ctl key f1 tap | Out-Null
Evidence-Shot '10-crates-falling'
Ctl key f1 tap | Out-Null
$sent = Falling-Count
Try-Cmd 'tick unfreeze'
Note "falling crate seen at: $falling"
$checks['crates fall from the sky'] = $null -ne $falling
$checks['crates letter'] = Letter 'Supply crates have fallen'
# A landed crate is filled on the first pass after its fall time.
Ctl wait 300 | Out-Null
$spots = @(Crate-Spots $lines)
Check-Crates 'stone' $sent $spots
if ($spots.Count) {
    $spot = $spots[0]
    Aim ($spot[0] + 0.5) 103 ($spot[2] - 5.5) @(($spot[0] + 0.5), ($spot[1] + 0.5), ($spot[2] + 0.5))
    Evidence-Shot '11-barrels'
    # What the player finds: the open barrel.
    Go ($spot[0] + 0.5) 101 ($spot[2] + 0.5) 0 90
    Ctl interact $spot[0] $spot[1] $spot[2] up | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot '12-barrel-open'
    try { Ctl close | Out-Null } catch { Note "close: $_" }
}

# The same over a glass floor: the crate breaks through, one barrel where the glass was and none above it.
foreach ($s in $spots) { Try-Cmd "setblock $($s[0]) $($s[1]) $($s[2]) minecraft:air" }
Cmd 'fill -64 99 -64 64 99 64 minecraft:glass replace minecraft:stone' | Out-Null
Camera 0.5 104 -8.5 0 15
$lines = @(Crate-Lines).Count
Note (Say 'foundry event fire supply_crates')
foreach ($poll in 1..60) { if ($sent = Falling-Count) { break } }
Ctl wait 300 | Out-Null
$glass = @(Crate-Spots $lines)
Check-Crates 'glass' $sent $glass
$checks['a crate breaks through glass'] = $glass.Count -gt 0 -and @($glass | Where-Object { $_[1] -eq 99 }).Count -eq $glass.Count
$checks['no second barrel above the glass'] = $checks['a crate breaks through glass'] -and @($glass | Where-Object { Is-Block "$($_[0]) 100 $($_[2])" 'minecraft:air' }).Count -eq $glass.Count
if ($glass.Count) {
    $spot = $glass[0]
    Aim ($spot[0] + 0.5) 103 ($spot[2] - 5.5) @(($spot[0] + 0.5), ($spot[1] + 1.0), ($spot[2] + 0.5))
    Ctl key f1 tap | Out-Null
    Evidence-Shot '13-barrels-through-glass'
    Ctl key f1 tap | Out-Null
}
Crate-Lines | ForEach-Object { Note "log: $($_ -replace '^.*?\]: ', '')" }
Cmd 'fill -64 99 -64 64 99 64 minecraft:stone replace minecraft:glass' | Out-Null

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
# A pass runs every second and a bolt lasts under one, so ask again and again for up to $seconds.
function Next-Bolt([int] $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        $bolt = Entity-Pos 'lightning_bolt'
        if ($bolt) { return , $bolt }
    }
}
$first = Next-Bolt 40
$checks['storm letter'] = Letter 'A dry lightning storm hangs over'
Note "first bolt: $first"
$checks['lightning strikes'] = $null -ne $first
if ($first) {
    Aim 0.5 106 -8.5 @($first[0], ($first[1] + 6), $first[2])
    $seen = 0
    foreach ($i in 0..3) {
        $next = Next-Bolt 20
        if ($next) { Evidence-Shot "30-storm-$seen"; Note "bolt at $next"; $seen++ }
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
# Check by eye: 10 to 12 falling crate, barrels and loot; 20 blight marks; 30 strikes; 40 the three events and their letters.
