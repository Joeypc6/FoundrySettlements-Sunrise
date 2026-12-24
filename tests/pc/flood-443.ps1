# River flood proof with a restart in the middle (#443), dot-sourced by the maintainer's game driver in
# -Mode scenario. Fresh creative superflat world, English locale. The driver supplies $world.

$evidence = Join-Path $PSScriptRoot '../evidence/flood'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
# Ground cells between the camp and the river.
$banks = '-4 100 7', '0 100 7', '4 100 7', '0 100 6'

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
# Every water block of the whole platform, the river's own included, so that none can stay behind unseen.
function Water { [int] (Ctl blocks -32 99 -24 31 101 39 | ConvertFrom-Json).counts.'minecraft:water' }
# Water the client shows in a vanilla trough outside the flood; tells a stale client from a fault in the drain.
function Trough([int] $x) { [int] (Ctl blocks $x 99 -30 ($x + 2) 99 -30 | ConvertFrom-Json).counts.'minecraft:water' }
function Flooded { $n = 0; foreach ($p in $banks) { if (Is-Block $p 'minecraft:water') { $n++ } }; $n }

function Game-Time { [long] (Cmd 'time query gametime').result }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 -20' | Out-Null
Ctl wait 40 | Out-Null
foreach ($x in -32, -16, 0, 16) {
    Try-Cmd "fill $x 100 -32 $($x + 15) 106 40 minecraft:air"
    Try-Cmd "fill $x 98 -32 $($x + 15) 99 40 minecraft:stone"
}
Try-Cmd 'fill -30 99 8 30 99 12 minecraft:water'
Try-Cmd 'fillbiome -30 96 8 30 103 12 minecraft:river'
Go 0.5 100 -20.5 0 0
Say 'foundry found Flood' | Out-Null
foreach ($i in 1..2) { Say 'foundry recruit' | Out-Null }
Ctl wait 100 | Out-Null

# A player's torch in the flood's way: water would wash it off, so the flood keeps seven blocks clear of it.
# Far enough along the bank that the banks checked here still flood.
Cmd 'setblock -14 100 7 minecraft:torch' | Out-Null
# A plant in the way: the water takes its cell and must give it back.
Cmd 'setblock 4 99 6 minecraft:grass_block' | Out-Null
Cmd 'setblock 4 100 6 minecraft:short_grass' | Out-Null
Camera 0.5 108 -2.5 0 42
Evidence-Shot '05-before'
$river = Water
Note "water blocks before: $river"
$checks['dry before'] = (Flooded) -eq 0
$fired = Game-Time
Note (Say 'foundry event fire river_flood')
Ctl wait 200 | Out-Null
$during = Flooded
Note "flooded bank cells: $during of $($banks.Count)"
$checks['river floods its banks'] = $during -ge 1
$wet = Water
Note "water blocks during: $wet"
$checks['the player torch stays'] = Is-Block '-14 100 7' 'minecraft:torch'
$under = Is-Block '4 100 6' 'minecraft:water'
$checks['the water takes the plant cell'] = $under
$checks['the water keeps clear of the torch'] = $during -ge 1 -and -not (Is-Block '-13 100 7' 'minecraft:water') -and -not (Is-Block '-14 100 6' 'minecraft:water')
Camera 0.5 108 -2.5 0 42
Evidence-Shot '10-flooded'

# Restart while the water stands.
Ctl pause | Out-Null
Ctl click-button 'Save and Quit' | Out-Null
Ctl wait-for screen title --timeout 120 | Out-Null
Ctl open $world | Out-Null
Ctl wait-for screen playing --timeout 120 | Out-Null
Ctl wait-ready | Out-Null
Ctl wait 200 | Out-Null
$checks['water still there after the restart'] = $during -ge 1 -and (Flooded) -eq $during -and (Water) -gt $river
Camera 0.5 108 -2.5 0 42
Evidence-Shot '20-after-restart'

# A flood lasts one to three days: with a day nearly gone it must still stand.
Cmd "tick sprint $([math]::Max(1, 23000 - ((Game-Time) - $fired)))" | Out-Null
while ((Game-Time) - $fired -lt 23000 -and (Seconds-Left) -gt 180) { Ctl sleep 3 }
Try-Cmd 'tick sprint stop'
$age = (Game-Time) - $fired
Note "flood age: $age ticks"
$checks['water still stands with a day nearly gone'] = $age -ge 23000 -and $age -lt 24000 -and $during -ge 1 -and (Flooded) -eq $during

Cmd 'fill 20 99 -30 22 99 -30 minecraft:water' | Out-Null
Ctl wait 40 | Out-Null
Note "trough shown before the sprint: $(Trough 20)"

# Past the longest flood: the banks are dry again and the river is untouched.
Cmd 'tick sprint 72400' | Out-Null
foreach ($poll in 1..120) {
    if ((Flooded) -eq 0) { break }
    Ctl wait 100 | Out-Null
}
# Removed by a vanilla command while the sprint still runs.
Cmd 'fill 20 99 -30 22 99 -30 minecraft:stone' | Out-Null
# The client lags behind a running sprint.
Try-Cmd 'tick sprint stop'
Ctl wait-ready | Out-Null
$checks['drained'] = $during -ge 1 -and (Flooded) -eq 0
$checks['river keeps its water'] = Is-Block '0 99 10' 'minecraft:water'
# This count is the player's client, which trails a sprint: give it up to a minute to take in the drain.
$since = Get-Date
$null = Wait-Until { (Water) -eq $river } 1200 40
$left = Water
Note "trough removed during the sprint, client still shows: $(Trough 20)"
Cmd 'fill 26 99 -30 28 99 -30 minecraft:water' | Out-Null
Ctl wait 100 | Out-Null
Note "trough added after the sprint, client shows: $(Trough 26) of 3"
Note "water blocks after: $left (before: $river), $([int] ((Get-Date) - $since).TotalSeconds) s after the sprint"
$checks['no water is left behind'] = $left -eq $river
if ($left -ne $river) {
    # Tells a client that missed the changes from water still in the world.
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Note "water blocks after a rejoin: $(Water)"
}
$checks['the player torch stays after draining'] = Is-Block '-14 100 7' 'minecraft:torch'
$checks['the plant is back'] = $under -and (Is-Block '4 100 6' 'minecraft:short_grass')
Camera 0.5 108 -2.5 0 42
Evidence-Shot '30-drained'

foreach ($k in $checks.Keys) { Note ("FLOOD $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# After a full PASS, the natural weight in data/foundry_settlements/foundry_events/river_flood.json can go from 0 to 0.5.
