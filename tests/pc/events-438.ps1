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
function Wheat-Left { $n = 0; foreach ($x in 6..8) { foreach ($z in 0..2) { if (Is-Block "$x 100 $z" 'minecraft:wheat') { $n++ } } }; $n }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 -6' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'
Go 0.5 100 -6.5 0 25
Say 'foundry found Evidence' | Out-Null
Cmd 'setblock 0 100 4 foundry_settlements:town_hall' | Out-Null
foreach ($i in 1..2) { Say 'foundry recruit' | Out-Null }
Try-Cmd 'fill 6 99 0 8 99 2 minecraft:farmland[moisture=7]'
Try-Cmd 'fill 6 100 0 8 100 2 minecraft:wheat[age=3]'
Ctl wait 100 | Out-Null

# Good: supply crates.
Note (Say 'foundry event fire supply_crates')
Ctl wait 40 | Out-Null
Evidence-Shot '10-letter-crates'
Go 0.5 112 -24.5 0 35
Ctl wait 100 | Out-Null
Evidence-Shot '11-barrels'

# Bad: crop blight takes one wheat at once, its marked neighbours after about a minute.
Go 7.5 103 -4.5 0 40
$before = Wheat-Left
Note (Say 'foundry event fire crop_blight')
Ctl wait 40 | Out-Null
$once = Wheat-Left
Evidence-Shot '20-blight'
Ctl wait 1400 | Out-Null
$later = Wheat-Left
Note "wheat: $before before, $once at once, $later after a minute"
$checks['blight takes one at once'] = $once -lt $before
$checks['blight spreads'] = $later -lt $once
Evidence-Shot '21-blight-later'

# Weather: lightning storm.
Go 0.5 104 -8.5 0 10
Note (Say 'foundry event fire lightning_storm')
foreach ($i in 0..3) { Ctl wait 60 | Out-Null; Evidence-Shot "30-storm-$i" }

# The Events tab, newest first, and the season line.
Ctl wait 1200 | Out-Null
Go 0.5 100 1.5 0 30
Note (Say 'foundry hall')
Ctl wait 10 | Out-Null
try { Ctl click-button 'Events' | Out-Null } catch { Note "Events tab: $_" }
Ctl wait 20 | Out-Null
Evidence-Shot '40-events-tab'
try { Ctl key escape tap | Out-Null } catch { Note "close: $_" }
$list = Say 'foundry event list'
Note $list
$checks['season line'] = $list -match 'Season: \w+, day \d+ of \d+'

foreach ($k in $checks.Keys) { Note ("EVENTS438 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# Check by eye: 10/11 the crates letter, barrels and marker; 20 the blight letter; 30 strikes; 40 the three events.
