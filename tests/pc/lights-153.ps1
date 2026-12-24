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
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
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
# Raiders start 48 to 96 blocks out and need ground at this height there (core/raids.rs spawn_point).
Try-Cmd 'fill -88 99 -88 88 99 88 minecraft:stone'

Go 0.5 100 0.5 0 0
Say 'foundry found Lights' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$guard = $Matches[1]
# A guard is hired into a guard hut.
Finish-Hut 'guard_hut' -12 99 10 0 -1 100 0 | Out-Null
Note (Say "foundry hire $guard guard")

# 1. A guard on patrol at night carries a torch and lights the way.
Ctl wait 200 | Out-Null
$report = Say 'foundry debug light'
$carries = "$guard\: carries Carried(Torch|Lantern) \((14|15)\), light here (1[0-5])"
$checks['guard carries a light at night'] = $report -match $carries
function Guard-Pos {
    $seen = @((Ctl entities 96 foundry_settlements:colonist | ConvertFrom-Json).entities)
    if (-not $seen.Count) { throw 'No colonist entity near the player' }
    , $seen[0].pos
}
# The same camera with the carried light on and off: only the guard's light differs.
$at = Guard-Pos
Camera $at[0] 106 ($at[2] - 7) 0 40
Evidence-Shot '10-guard-light'
Say 'foundry config lights_dynamic false' | Out-Null
Ctl wait 30 | Out-Null
Evidence-Shot '11-guard-no-light'
$checks['no carried light with lights_dynamic off'] = -not ((Say 'foundry debug light') -match $carries)
Say 'foundry config lights_dynamic true' | Out-Null
Ctl wait 30 | Out-Null

# 2. Dyed lamps: one lamp, one colour per picture (several colours side by side add up to white).
Cmd 'setblock 2 100 4 foundry_settlements:colored_lamp' | Out-Null
Go 2.5 100 2.5 0 45
Use-On 'minecraft:purple_dye' '2 100 4'
$checks['dye colours a lamp'] = Is-Block '2 100 4' 'foundry_settlements:colored_lamp[color=purple]'
Use-On 'foundry_settlements:lighting_tool' '2 100 4'
$checks['lighting tool steps the colour'] = Is-Block '2 100 4' 'foundry_settlements:colored_lamp[color=blue]'
Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
Camera 2.5 104 -3.5 0 30
$n = 20
foreach ($colour in 'red', 'lime', 'blue') {
    Cmd "setblock 2 100 4 foundry_settlements:colored_lamp[color=$colour]" | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot "$n-lamp-$colour"
    $n++
}
Cmd 'setblock 2 100 4 minecraft:air' | Out-Null

# 3. The raid alarm turns red when a raid starts and off when it ends.
Cmd 'setblock 6 100 4 foundry_settlements:raid_alarm_light' | Out-Null
Ctl wait 40 | Out-Null
$checks['alarm off before the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=false]'
Camera 6.5 103 -1.5 0 28
Ctl wait 20 | Out-Null
Evidence-Shot '30-alarm-off'
$raid = Say 'foundry debug raid now 1'
$checks['the raid starts'] = $raid -match 'raid started with [1-9]'
Ctl wait 40 | Out-Null
$checks['alarm on during the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=true]'
Evidence-Shot '31-alarm-a'
Ctl wait 5 | Out-Null
Evidence-Shot '32-alarm-b'
Ctl wait 5 | Out-Null
Evidence-Shot '33-alarm-c'
Note (Say 'foundry raid end')
Ctl wait 40 | Out-Null
$checks['alarm off after the raid'] = Is-Block '6 100 4' 'foundry_settlements:raid_alarm_light[lit=false]'
Evidence-Shot '34-alarm-over'

# 4. Gameplay light is the server's value: the same with the client extra off and on.
# The options screen pauses the game, so no game ticks pass while it is open.
# The pinned engine keeps the Extras dynamic lights switch on the Video+ screen, Quality tab.
function Widgets($pattern) { @((Ctl ui | ConvertFrom-Json).widgets | Where-Object { $_.label -match $pattern }) }
function Press($pattern) {
    $found = @(Widgets $pattern)
    if ($found.Count -ne 1) { throw "No single '$pattern' button: $(Ctl ui)" }
    Ctl click $found[0].id | Out-Null
    Ctl sleep 1 | Out-Null
}
function Extras-Setting {
    $file = @(Get-ChildItem -LiteralPath $lab -Recurse -Filter 'sunrise-extras.txt' | Select-Object -First 1)
    if ($file.Count -and (Get-Content -LiteralPath $file[0].FullName -Raw) -match '(?m)^dynamicLights:(\w+)') { $Matches[1] } else { 'not saved' }
}
# The list rows of the Video+ screen are not in `ui`: the switch (second column, third row) is pressed by point.
function Extras-Toggle($picture) {
    Ctl options video | Out-Null
    Ctl sleep 1 | Out-Null
    Press '^Video\+'
    if (@(Widgets '^Quality$')[0].enabled) { Press '^Quality$' }  # the screen reopens on its last tab
    Ctl click-at 400 114 | Out-Null
    Ctl sleep 1 | Out-Null
    Shot "38-video-plus-$picture"
    for ($i = 0; $i -lt 5 -and (Ctl ui | ConvertFrom-Json).screen -ne 'playing'; $i++) { Ctl close | Out-Null; Ctl sleep 1 | Out-Null }
    Ctl wait 20 | Out-Null
    $saved = Extras-Setting
    Note "Video+ picture $picture, saved dynamicLights: $saved"
    $saved
}
function Light-Here { if ((Say 'foundry debug light') -match "$guard\: carries (\S+) \((\d+)\), light here (\d+)") { "$($Matches[1]) $($Matches[2])" } else { 'none' } }
$off = Light-Here
$saved = Extras-Toggle 'on'
$checks['the client extra is on for the comparison'] = $saved -eq 'true'
$on = Light-Here
$checks['same carried light with the client extra on'] = $on -eq $off -and $off -ne 'none'
$checks['the client extra is off again'] = (Extras-Toggle 'off') -eq 'false'
Evidence-Shot '40-end'

foreach ($k in $checks.Keys) { Note ("LIGHTS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
