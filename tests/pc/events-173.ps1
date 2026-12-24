# Easy random events proof (#173), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh creative superflat world, English locale. One run per part, set EVENTS173_PART to 1 or 2:
#   1: short circuit, taming, mad animal, animals join, the letter events, meteorite, power storm
#   2: night lights, colony feast, eclipse, birthdays and a wedding, the Events tab
# Supply crates and crop blight are proven by events-438.ps1.

$part = if ($env:EVENTS173_PART) { $env:EVENTS173_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/events-173'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Is-Entity([string] $selector) {
    try { ((Cmd "execute if entity $selector").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Told([string] $text) { (@((Ctl messages 60 | ConvertFrom-Json).chat) -join ' ') -match [regex]::Escape($text) }
# The event starts at the next pass; a pass is one second.
function Fire([string] $event, [string] $letter) {
    Note (Say "foundry event fire $event")
    Ctl wait 60 | Out-Null
    $checks["$event letter"] = Told $letter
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

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
# Animals and crates arrive 34 blocks from the camp centre (core/traders.rs edge_spot) and need ground there.
Try-Cmd 'fill -64 99 -64 64 99 64 minecraft:stone'
Go 0.5 100 -6.5 0 25
Say 'foundry found Events' | Out-Null
Cmd 'setblock 0 100 6 foundry_settlements:town_hall' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}

if ($part -eq '1') {
    # Short circuit: the only power part in range is a cable lying in water.
    Try-Cmd 'fill 3 100 3 5 100 5 minecraft:glass'
    Cmd 'setblock 4 99 4 foundry_settlements:copper_cable_1x' | Out-Null
    foreach ($p in '5 99 4', '3 99 4', '4 99 5', '4 99 3', '4 100 4') { Cmd "setblock $p minecraft:water" | Out-Null }
    Ctl wait 40 | Out-Null
    Fire 'short_circuit' 'caused a short circuit'
    $checks['short circuit burns the soaked cable'] = Is-Block '4 99 4' 'foundry_settlements:burnt_cable'
    Camera 4.5 103 -0.5 0 40
    Evidence-Shot '20-short-circuit'
    Try-Cmd 'fill 3 99 3 5 100 5 minecraft:air'
    Try-Cmd 'fill 3 99 3 5 99 5 minecraft:stone'

    # A wild animal tames itself: it is the only wild one.
    Go 0.5 100 -6.5 0 25
    Cmd 'summon minecraft:cow 6 100 -2 {Tags:["ev_tame"]}' | Out-Null
    Ctl wait 20 | Out-Null
    Fire 'animal_self_tame' 'tamed itself'
    $data = try { Say 'foundry debug animal ev_tame' } catch { "$_" }
    $checks['the wild animal joins the colony'] = $data -match '"owner":\{"Colony"'

    # Mad animal: the other cow turns hostile and calms at night.
    Cmd 'summon minecraft:cow -6 100 -2 {Tags:["ev_mad"]}' | Out-Null
    Ctl wait 20 | Out-Null
    Fire 'mad_animal' 'gone mad'
    $checks['the wild animal goes mad'] = Is-Entity '@e[tag=ev_mad,tag=foundry.mad]'
    $mad = @((Ctl entities 64 minecraft:cow | ConvertFrom-Json).entities)
    if ($mad.Count) { Aim 0.5 103 -10.5 $mad[0].pos }
    Evidence-Shot '72-mad-animal'
    Cmd 'time set night' | Out-Null
    Ctl wait 60 | Out-Null
    $checks['the mad animal calms at night'] = (Is-Entity '@e[tag=ev_mad]') -and -not (Is-Entity '@e[tag=ev_mad,tag=foundry.mad]')
    Cmd 'time set 6000' | Out-Null

    # Animals join: two to five more herd animals than before.
    function Herd { @(foreach ($type in 'sheep', 'cow', 'pig', 'chicken', 'wolf') { @((Ctl entities 96 "minecraft:$type" | ConvertFrom-Json).entities) }) }
    $before = @((Herd).id)
    Fire 'animals_join' 'joined the colony'
    Ctl wait 40 | Out-Null
    $new = @(Herd | Where-Object { $before -notcontains $_.id })
    Note "new herd animals: $($new.Count)"
    $checks['two to five animals join'] = $new.Count -ge 2 -and $new.Count -le 5
    if ($new.Count) { Aim $new[0].pos[0] 103 ($new[0].pos[2] - 8) $new[0].pos }
    Evidence-Shot '73-animals-join'

    # Weather and letter events.
    Go 0.5 100 -6.5 0 25
    Fire 'heat_wave' 'heat wave'
    Fire 'cold_snap' 'cold snap'
    Fire 'social_letter' 'milestone'
    Fire 'masterwork' 'masterwork piece'
    Evidence-Shot '71-letters'

    # Meteorite, outside the claim: ore is left in the crater.
    Go 300.5 -58 300.5 0 45
    Ctl wait-ready | Out-Null
    Fire 'meteorite here' 'meteorite struck'
    Ctl wait 40 | Out-Null
    $found = Ctl blocks 295 -66 295 305 -59 305 | ConvertFrom-Json
    $ore = @($found.counts.PSObject.Properties | Where-Object { $_.Name -match '_ore$' })
    Note "meteorite ore: $(($ore | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ', ')"
    $checks['meteorite leaves ore'] = $ore.Count -ge 1
    Camera 300.5 -53 293.5 0 48
    Evidence-Shot '40-meteorite'

    # Power storm: the light goes dark while the storm lasts and comes back after it.
    Go 0.5 100 -6.5 0 25
    Ctl wait-ready | Out-Null
    Cmd 'setblock -8 100 0 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
    Cmd 'fill -7 100 0 -6 100 0 foundry_settlements:tin_cable_1x' | Out-Null
    Cmd 'setblock -6 100 1 foundry_settlements:electric_light' | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with minecraft:coal_block' | Out-Null
    Go -7.5 100 -1.5 0 45
    Ctl wait 20 | Out-Null
    Ctl interact -8 100 0 up | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Ctl wait 100 | Out-Null
    $checks['light on before the storm'] = Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=true]'
    # From high up: whoever stands by the generator does not hide the light.
    Aim -5.5 105 -2.5 @(-5.5, 100.5, 1.5)
    Evidence-Shot '29-before-storm'
    Fire 'power_storm' 'knocked out the electric grid'
    $checks['power storm darkens the light'] = Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=false]'
    Evidence-Shot '30-power-storm'
    # The storm lasts 3600 to 12000 ticks; a sprint returns at once, so watch the clock and the light.
    function Game-Time { [long] (Cmd 'time query gametime').result }
    $start = Game-Time
    Cmd 'tick sprint 12500' | Out-Null
    $back = $false
    while ((Game-Time) - $start -lt 12500 -and (Seconds-Left) -gt 90) {
        if (Is-Block '-6 100 1' 'foundry_settlements:electric_light[lit=true]') { $back = $true; break }
        Ctl sleep 3
    }
    Note "light back after $((Game-Time) - $start) ticks: $back"
    $checks['light back after the storm'] = $back
    Try-Cmd 'tick sprint stop'
    # The client trails a sprint by a while.
    Ctl wait-ready | Out-Null
    $seen = Wait-Until { (Ctl block -6 100 1) -match 'lit=true' } 600
    Note "client block after the storm: $(Ctl block -6 100 1)"
    $checks['the player sees the light back'] = $seen
    Ctl wait 40 | Out-Null
    Evidence-Shot '31-after-storm'
} else {
    # The feast needs a town hall the colony knows: `setblock` places the block without registering it.
    Cmd 'setblock 0 100 6 minecraft:air' | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:town_hall' | Out-Null
    Go 0.5 100 3.5 0 50
    Ctl wait 10 | Out-Null
    Ctl interact 0 99 6 up | Out-Null
    Ctl wait 20 | Out-Null
    $checks['the town hall is placed by hand'] = Is-Block '0 100 6' 'foundry_settlements:town_hall'
    try { Ctl close | Out-Null } catch { Note "close: $_" }
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Go 0.5 100 -6.5 0 25
    # A hut of the first tier takes two guards.
    Finish-Hut 'guard_hut' -12 99 10 0 -1 100 0 | Out-Null
    Finish-Hut 'guard_hut' 12 99 10 0 -1 100 0 | Out-Null
    # The third stays free: a guard on post cannot host the feast.
    foreach ($n in $names[0..1]) { Say "foundry hire $n guard" | Out-Null }

    # Night lights: the same view before and during.
    Cmd 'time set 18000' | Out-Null
    Camera 0.5 112 -18.5 0 38
    Ctl wait 100 | Out-Null
    Evidence-Shot '59-night'
    Fire 'night_lights' 'night sky'
    Ctl wait 100 | Out-Null
    Evidence-Shot '60-night-lights'
    Note (Say "foundry menu $($names[0]) mood")
    Ctl wait 20 | Out-Null
    Evidence-Shot '62-night-lights-mood'
    Ctl close | Out-Null

    # Colony feast in the afternoon: from 12000 colonists turn in and none is free to host.
    Cmd 'time set 9000' | Out-Null
    Ctl wait 100 | Out-Null
    Note (Say "foundry info $($names[2])")
    Fire 'colony_feast' 'colony feast'
    # Only a colonist who comes to the feast gets its thought.
    $checks['a colonist goes to the feast'] = Wait-Until { (Say "foundry thoughts $($names[2])") -match 'Attended colony feast' } 600 40
    Ctl wait 100 | Out-Null
    Camera 0.5 107 -6.5 0 32
    Evidence-Shot '61-feast'
    Note (Say "foundry menu $($names[2]) mood")
    Ctl wait 20 | Out-Null
    Evidence-Shot '63-feast-mood'
    Ctl close | Out-Null

    # Eclipse at noon: nobody carries a light before it; under it the guards light their torches.
    Cmd 'time set 6000' | Out-Null
    Ctl wait 100 | Out-Null
    $before = Say 'foundry debug light'
    Evidence-Shot '09-noon'
    Fire 'eclipse' 'eclipse has darkened'
    Ctl wait 200 | Out-Null
    $during = Say 'foundry debug light'
    $checks['eclipse darkens noon'] = ($before -notmatch 'CarriedTorch') -and ($during -match 'CarriedTorch')
    Evidence-Shot '10-eclipse'

    # Birthdays and a wedding take up to 60 days: run the daily social pass ahead.
    Note (Say "foundry kin $($names[0]) $($names[1]) lover")
    Note (Say 'foundry debug days 60')
    Ctl wait 60 | Out-Null
    $checks['a birthday is announced'] = Told "'s birthday"
    $checks['the couple marries'] = Told 'got married'
    Evidence-Shot '80-wedding'

    # The Events tab lists what happened.
    Go 0.5 100 1.5 0 30
    Note (Say 'foundry hall')
    Ctl wait 10 | Out-Null
    Evidence-Shot '89-hall'
    # The twelfth icon of the tab strip (GUI pixels); strip buttons are not in `Ctl ui`.
    Ctl click-at 125 263 | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot '90-events-tab'
    Add-Type -AssemblyName System.Drawing
    $a = New-Object System.Drawing.Bitmap "$log.89-hall.png"; $b = New-Object System.Drawing.Bitmap "$log.90-events-tab.png"
    $changed = 0
    for ($px = 330; $px -lt 1000; $px += 3) { for ($py = 190; $py -lt 530; $py += 3) { if ($a.GetPixel($px, $py) -ne $b.GetPixel($px, $py)) { $changed++ } } }
    $a.Dispose(); $b.Dispose()
    $checks['the Events tab opens'] = $changed -gt 100
}

foreach ($k in $checks.Keys) { Note ("EVENTS173 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
