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
# The whole platform is counted, the game's own water apart from the events' fluids.
function Counts { (Ctl blocks -32 99 -24 31 101 39 | ConvertFrom-Json).counts }
function River-Water { [int] (Counts).'minecraft:water' }
function Event-Cells {
    $c = Counts
    [int] $c.'foundry_settlements:flood_water' + [int] $c.'foundry_settlements:event_lava'
}
function Rejoin {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 200 | Out-Null
}
function Flooded { $n = 0; foreach ($p in $banks) { if (Is-Block $p 'foundry_settlements:flood_water') { $n++ } }; $n }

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
$river = River-Water
Note "river water before: $river"
$checks['dry before'] = $river -gt 0 -and (Flooded) -eq 0 -and (Event-Cells) -eq 0
$fired = Game-Time
Note (Say 'foundry event fire river_flood')
Ctl wait 200 | Out-Null
$during = Flooded
Note "flooded bank cells: $during of $($banks.Count)"
$checks['river floods its banks'] = $during -ge 1
Note "during: $(River-Water) river water, $(Event-Cells) event cells"
$checks['the player torch stays'] = Is-Block '-14 100 7' 'minecraft:torch'
$under = Is-Block '4 100 6' 'foundry_settlements:flood_water'
$checks['the water takes the plant cell'] = $under
$checks['the water keeps clear of the torch'] = $during -ge 1 -and -not (Is-Block '-13 100 7' 'foundry_settlements:flood_water') -and -not (Is-Block '-14 100 6' 'foundry_settlements:flood_water')
Camera 0.5 108 -2.5 0 42
Evidence-Shot '10-flooded'

# Restart while the water stands.
Rejoin
$checks['water still there after the restart'] = $during -ge 1 -and (Flooded) -eq $during -and (Event-Cells) -gt 0
Camera 0.5 108 -2.5 0 42
Evidence-Shot '20-after-restart'

# A flood lasts one to three days: with a day nearly gone it must still stand.
Cmd "tick sprint $([math]::Max(1, 23000 - ((Game-Time) - $fired)))" | Out-Null
while ((Game-Time) - $fired -lt 23000 -and (Seconds-Left) -gt 180) { Ctl sleep 3 }
Try-Cmd 'tick sprint stop'
$age = (Game-Time) - $fired
Note "flood age: $age ticks"
$checks['water still stands with a day nearly gone'] = $age -ge 23000 -and $age -lt 24000 -and $during -ge 1 -and (Flooded) -eq $during

# Past the longest flood: the banks are dry again and the river is untouched.
Cmd 'tick sprint 72400' | Out-Null
foreach ($poll in 1..120) {
    if ((Flooded) -eq 0) { break }
    Ctl wait 100 | Out-Null
}
# The client lags behind a running sprint.
Try-Cmd 'tick sprint stop'
Ctl wait-ready | Out-Null
$checks['drained'] = $during -ge 1 -and (Flooded) -eq 0
$checks['river keeps its water'] = Is-Block '0 99 10' 'minecraft:water'
# After a long sprint the client shows no block change at all, a plain fill included (seen on this engine), so
# the player rejoins before the water is counted and the last picture taken.
Rejoin
$left = River-Water
$cells = Event-Cells
Note "after: $left river water (before: $river), $cells event cells"
$checks['the river has all its water'] = $left -eq $river
$checks['no event cell is left behind'] = $during -ge 1 -and $cells -eq 0
$checks['the player torch stays after draining'] = Is-Block '-14 100 7' 'minecraft:torch'
$checks['the plant is back'] = $under -and (Is-Block '4 100 6' 'minecraft:short_grass')
$checks['the grass block below it is back'] = $under -and (Is-Block '4 99 6' 'minecraft:grass_block')
Camera 0.5 108 -2.5 0 42
Evidence-Shot '30-drained'

foreach ($k in $checks.Keys) { Note ("FLOOD $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# After a full PASS, the natural weight in data/foundry_settlements/foundry_events/river_flood.json can go from 0 to 0.5.
