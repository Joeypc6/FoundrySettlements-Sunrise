# Dynamic and coloured lights proof (#153), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh creative superflat world, English locale. Sunrise Extras dynamic lights stay at their default (off).

$evidence = Join-Path $PSScriptRoot '../evidence/lights'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Use-On([string] $item, [string] $pos) {
    Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null
    Ctl wait 5 | Out-Null
    $p = $pos -split ' '
    Ctl interact $p[0] $p[1] $p[2] up | Out-Null
    Ctl wait 10 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 18000', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'

Go 0.5 100 0.5 0 0
Say 'foundry found Lights' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$guard = $Matches[1]
# A guard is hired into a guard hut.
Finish-Hut 'guard_hut' -12 99 10 0 0.5 100 0.5 | Out-Null
Note (Say "foundry hire $guard guard")

# 1. A guard on patrol at night carries a torch and lights the way.
Ctl wait 200 | Out-Null
$report = Say 'foundry debug light'
Note $report
$checks['guard carries a light at night'] = $report -match "$guard\: carries Carried(Torch|Lantern) \((14|15)\), light here (1[0-5])"
Go 0.5 106 -9.5 0 35
Ctl wait 40 | Out-Null
Evidence-Shot '10-guard-night'

# 2. Dyed lamps.
$x = -4
foreach ($colour in 'blue', 'red', 'lime') {
    Cmd "setblock $x 100 4 foundry_settlements:colored_lamp[color=$colour]" | Out-Null
    $x += 2
}
Cmd 'setblock 2 100 4 foundry_settlements:colored_lamp' | Out-Null
Go 2.5 100 2.5 0 45
Use-On 'minecraft:purple_dye' '2 100 4'
$checks['dye colours a lamp'] = Is-Block '2 100 4' 'foundry_settlements:colored_lamp[color=purple]'
Use-On 'foundry_settlements:lighting_tool' '2 100 4'
$checks['lighting tool steps the colour'] = Is-Block '2 100 4' 'foundry_settlements:colored_lamp[color=blue]'
Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
Go -0.5 103 -4.5 0 20
Ctl wait 40 | Out-Null
Evidence-Shot '20-lamps'

# 3. The raid alarm turns red when a raid starts and off when it ends.
Cmd 'setblock 6 100 4 foundry_settlements:raid_alarm_light' | Out-Null
Ctl wait 40 | Out-Null
$checks['alarm off before the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=false]'
Note (Say 'foundry debug raid now 1')
Ctl wait 40 | Out-Null
$checks['alarm on during the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=true]'
Go 6.5 103 -3.5 0 25
Ctl wait 10 | Out-Null
Evidence-Shot '30-alarm-a'
Ctl wait 8 | Out-Null
Evidence-Shot '31-alarm-b'
Note (Say 'foundry raid end')
Ctl wait 40 | Out-Null
$checks['alarm off after the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=false]'

# 4. Gameplay light is the server's value: the same with the client extra off.
$report = Say 'foundry debug light'
Note $report
Note 'Sunrise Extras dynamic lights are off (the default); the light values above are what the server uses.'
$checks['gameplay light without the client extra'] = $report -match "$guard\: carries Carried(Torch|Lantern) \((14|15)\), light here (1[0-5])"
Evidence-Shot '40-end'

foreach ($k in $checks.Keys) { Note ("LIGHTS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
