# Easy random events proof (#173), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh creative superflat world, English locale. About 10 minutes: sprints carry the waits.

$evidence = Join-Path $PSScriptRoot '../evidence/events-173'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
# The event starts at the next pass; a pass is one second.
function Fire([string] $event) { Note (Say "foundry event fire $event"); Ctl wait 60 | Out-Null }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'
Go 0.5 100 -6.5 0 25
Say 'foundry found Events' | Out-Null
Cmd 'setblock 0 100 6 foundry_settlements:town_hall' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
# A hut of the first tier takes two guards.
Finish-Hut 'guard_hut' -12 99 10 0 0.5 100 0.5 | Out-Null
Finish-Hut 'guard_hut' 12 99 10 0 0.5 100 0.5 | Out-Null
foreach ($n in $names) { Say "foundry hire $n guard" | Out-Null }
Ctl wait 100 | Out-Null

# Eclipse: at noon nobody carries a light; under the eclipse the guards light their torches.
$before = Say 'foundry debug light'
Note $before
Fire 'eclipse'
Ctl wait 200 | Out-Null
$during = Say 'foundry debug light'
Note $during
$checks['eclipse darkens noon'] = ($before -notmatch 'CarriedTorch') -and ($during -match 'CarriedTorch')
Evidence-Shot '10-eclipse'
Cmd 'tick sprint 31000' | Out-Null
Ctl wait 200 | Out-Null

# Short circuit: the only power part in range is a cable lying in water.
Try-Cmd 'fill 3 100 3 5 100 5 minecraft:glass'
Cmd 'setblock 4 99 4 foundry_settlements:copper_cable_1x' | Out-Null
foreach ($p in '5 99 4', '3 99 4', '4 99 5', '4 99 3', '4 100 4') { Cmd "setblock $p minecraft:water" | Out-Null }
Ctl wait 40 | Out-Null
Fire 'short_circuit'
$checks['short circuit burns the soaked cable'] = Is-Block '4 99 4' 'foundry_settlements:burnt_cable'
Evidence-Shot '20-short-circuit'
Try-Cmd 'fill 3 99 3 5 100 5 minecraft:air'
Try-Cmd 'fill 3 99 3 5 99 5 minecraft:stone'

# Power storm: the light goes dark while the storm lasts and comes back after it.
Cmd 'setblock -8 100 0 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
Cmd 'fill -7 100 0 -6 100 0 foundry_settlements:tin_cable_1x' | Out-Null
Cmd 'setblock -6 100 1 foundry_settlements:electric_light' | Out-Null
Cmd 'item replace entity @s weapon.mainhand with minecraft:coal 8' | Out-Null
Go -7.5 100 -1.5 0 45
Ctl interact -8 100 0 up | Out-Null
Ctl wait 100 | Out-Null
$checks['light on before the storm'] = Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=true]'
Fire 'power_storm'
$checks['power storm darkens the light'] = Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=false]'
Evidence-Shot '30-power-storm'
Cmd 'tick sprint 12500' | Out-Null
Ctl wait 300 | Out-Null
$checks['light back after the storm'] = Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=true]'

# Meteorite, far outside the claim: ore is left in the crater.
Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
Go 300.5 -58 300.5 0 45
Ctl wait-ready | Out-Null
Note (Say 'foundry event fire meteorite here')
Cmd 'tp @s 300 -40 290 0 60' | Out-Null
Ctl wait 80 | Out-Null
Evidence-Shot '40-meteorite'
$ore = try { (Cmd 'fill 292 -64 292 308 -56 308 minecraft:stone replace minecraft:iron_ore').chat -join ' ' } catch { "$_" }
Note "meteorite ore: $ore"
$checks['meteorite leaves ore'] = $ore -match 'filled'

# Crop blight: one planted wheat dies at once.
Go 0.5 100 -6.5 0 25
Ctl wait-ready | Out-Null
Try-Cmd 'fill 8 99 -2 10 99 0 minecraft:farmland[moisture=7]'
Try-Cmd 'fill 8 100 -2 10 100 0 minecraft:wheat[age=3]'
Fire 'crop_blight'
$gone = 0
foreach ($x in 8..10) { foreach ($z in -2..0) { if (Is-Block "$x 100 $z" 'minecraft:air') { $gone++ } } }
Note "wheat gone: $gone"
$checks['blight takes a crop'] = $gone -ge 1
Go 9.5 103 -5.5 0 45
Evidence-Shot '50-blight'

# Sky lights and feast.
Cmd 'time set 14000' | Out-Null
Go 0.5 100 -12.5 0 -30
Fire 'night_lights'
Ctl wait 100 | Out-Null
Evidence-Shot '60-night-lights'
Cmd 'time set 12000' | Out-Null
Go 0.5 104 -4.5 0 30
Fire 'colony_feast'
Ctl wait 300 | Out-Null
Evidence-Shot '61-feast'
Cmd 'time set 6000' | Out-Null

# Barrels, animals and letters: one picture each.
Go 0.5 110 -20.5 0 30
Fire 'supply_crates'
Ctl wait 60 | Out-Null
Evidence-Shot '70-supply-crates'
foreach ($i in 0..1) { Cmd "summon minecraft:cow $(6 + $i) 100 8" | Out-Null }
foreach ($e in 'animals_join', 'animal_self_tame', 'heat_wave', 'cold_snap', 'social_letter', 'masterwork') { Fire $e }
Evidence-Shot '71-letters'
Cmd 'summon minecraft:cow 8 100 8' | Out-Null
Fire 'mad_animal'
Evidence-Shot '72-mad-animal'
Cmd 'time set night' | Out-Null
Ctl wait 60 | Out-Null
Evidence-Shot '73-calm-at-night'
Cmd 'time set 6000' | Out-Null

# A wedding: its letter and the festival light.
Note (Say "foundry kin $($names[0]) $($names[1]) lover")
Cmd 'tick sprint 11d' | Out-Null
Ctl wait 2400 | Out-Null
Go 0.5 104 -6.5 0 30
Evidence-Shot '80-wedding'

# The Events tab lists what happened.
Note (Say 'foundry hall')
Ctl wait 10 | Out-Null
try { Ctl click-button 'Events' | Out-Null } catch { Note "Events tab: $_" }
Ctl wait 20 | Out-Null
Evidence-Shot '90-events-tab'

foreach ($k in $checks.Keys) { Note ("EVENTS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
