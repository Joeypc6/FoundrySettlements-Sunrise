# Power grid proof (#432, #148), dot-sourced by the maintainer's game driver in -Mode scenario. The automated form
# of ../recipes/power-432.md: grid, overvoltage, too many amps, cut cable and Electrician repair. Fresh creative
# superflat world, English locale.

$evidence = Join-Path $PSScriptRoot '../evidence/power'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
# A coal block outlasts the whole run; one coal ran the MV generator dry before the last check.
function Fuel([string] $pos) {
    Cmd 'item replace entity @s weapon.mainhand with minecraft:coal_block' | Out-Null
    $p = $pos -split ' '
    Go ([double] $p[0] + 0.5) 100 ([double] $p[2] - 1.5) 0 45
    Ctl wait 10 | Out-Null
    Ctl interact $p[0] $p[1] $p[2] up | Out-Null
    Ctl wait 10 | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
}
function Wait-Block([string] $pos, [string] $state, [int] $polls = 60) {
    foreach ($poll in 1..$polls) {
        if (Is-Block $pos $state) { return $true }
        Ctl wait 20 | Out-Null
    }
    $false
}
# The multimeter's line for the freezer.
function Freezer-On([int] $x, [int] $y, [int] $z) {
    Go ($x + 0.5) ($y + 1) ($z + 0.5) 0 90
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:multimeter' | Out-Null
    Ctl wait 10 | Out-Null
    Ctl interact $x $y $z up | Out-Null
    Ctl wait 10 | Out-Null
    $said = "$(Ctl messages 5)"
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Note $said
    $said -match 'Electric Freezer \(\w+, ON\)'
}
function Told([string] $text) { (@((Ctl messages 60 | ConvertFrom-Json).chat) -join ' ') -match [regex]::Escape($text) }
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Burnt-Count([string[]] $cells) { $n = 0; foreach ($c in $cells) { if (Is-Block $c 'foundry_settlements:burnt_cable') { $n++ } }; $n }
function Mended([string[]] $cells) { foreach ($c in $cells) { if (-not (Is-Block $c 'foundry_settlements:tin_cable_1x')) { return $false } }; $true }
# No spare 1x cable while a burn is read: the Electrician can mend it before the check looks.
function Spare-Cable([string] $item) { Cmd "item replace block 4 100 8 container.1 with $item" | Out-Null }
function Page-Differs([string] $one, [string] $other) {
    Add-Type -AssemblyName System.Drawing
    $a = New-Object System.Drawing.Bitmap "$log.$one.png"; $b = New-Object System.Drawing.Bitmap "$log.$other.png"
    try {
        $changed = 0
        for ($px = 330; $px -lt 1000; $px += 3) { for ($py = 190; $py -lt 530; $py += 3) { if ($a.GetPixel($px, $py) -ne $b.GetPixel($px, $py)) { $changed++ } } }
        $changed -gt 100
    } finally { $a.Dispose(); $b.Dispose() }
}
function Power-Tab([string] $label) {
    Note (Say 'foundry hall')
    Ctl wait 10 | Out-Null
    Shot "$label-hall"
    # The thirteenth icon of the strip of a powered colony (GUI pixels); strip buttons are not in `Ctl ui`.
    Ctl click-at 125 268 | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    $checks["the Power tab opens ($label)"] = Page-Differs "$label-hall" $label
    try { Ctl key escape tap | Out-Null } catch { Note "close: $_" }
    Ctl wait 10 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 8' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -8 100 -8 16 106 20 minecraft:air'
Try-Cmd 'fill -8 99 -8 16 99 20 minecraft:stone'
Go 0.5 100 8.5 0 0
Say 'foundry found Power' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$worker = $Matches[1]
Note (Say "foundry hire $worker electrician")
Cmd 'setblock 4 100 8 minecraft:chest' | Out-Null
Say 'foundry zone stockpile 3 100 7 5 100 9' | Out-Null
Cmd 'item replace block 4 100 8 container.0 with foundry_settlements:tin_cable_4x 8' | Out-Null
Cmd 'item replace block 4 100 8 container.1 with foundry_settlements:tin_cable_1x 8' | Out-Null
# The multimeter draws from a charged LV battery in the inventory; not the held slot, which the fuel overwrites.
Cmd 'item replace entity @s hotbar.8 with foundry_settlements:battery_lv[foundry_settlements:battery={eu:100000L,stamp:0L}]' | Out-Null

# Proof 1: MV generator, copper, transformer, 7 tin cables, freezer and two lights.
Cmd 'setblock 0 100 0 foundry_settlements:combustion_generator_mv[facing=east]' | Out-Null
Cmd 'fill 1 100 0 3 100 0 foundry_settlements:copper_cable_1x' | Out-Null
Cmd 'setblock 4 100 0 foundry_settlements:transformer_lv_mv[facing=west]' | Out-Null
Cmd 'fill 5 100 0 11 100 0 foundry_settlements:tin_cable_4x' | Out-Null
Cmd 'setblock 12 100 0 foundry_settlements:electric_freezer' | Out-Null
Cmd 'setblock 10 100 1 foundry_settlements:electric_light' | Out-Null
Cmd 'setblock 11 100 1 foundry_settlements:electric_light' | Out-Null
Fuel '0 100 0'
$checks['grid lights on'] = (Wait-Block '10 100 1' 'foundry_settlements:electric_light[lit=true]') -and (Is-Block '11 100 1' 'foundry_settlements:electric_light[lit=true]')
$checks['the freezer runs'] = Freezer-On 12 100 0
$checks['grid has no burnt cables'] = (Burnt-Count @('1 100 0', '2 100 0', '3 100 0', '5 100 0', '8 100 0', '11 100 0')) -eq 0
Camera 6.5 105 -6.5 0 40
Evidence-Shot '10-grid'
Power-Tab '11-power-tab'

# Proof 4: the player breaks a tin cable; the Electrician lays a new one from the chest.
Cmd 'item replace block 4 100 8 container.0 with minecraft:air' | Out-Null
Go 8.5 100 2.5 180 40
Ctl break 8 100 0 | Out-Null
$checks['the player broke the cable'] = Is-Block '8 100 0' 'minecraft:air'
$checks['cut cable puts the lights out'] = Wait-Block '10 100 1' 'foundry_settlements:electric_light[lit=false]' 30
Power-Tab '40-cut-warning'
$checks['the cut cable still waits when the tab is read'] = Is-Block '8 100 0' 'minecraft:air'
Cmd 'item replace block 4 100 8 container.0 with foundry_settlements:tin_cable_4x 8' | Out-Null
$checks['electrician replaces the cut cable'] = Wait-Block '8 100 0' 'foundry_settlements:tin_cable_4x' 90
$checks['lights back'] = Wait-Block '10 100 1' 'foundry_settlements:electric_light[lit=true]' 30

# Proof 2: MV straight into LV tin cable.
Spare-Cable 'minecraft:air'
Cmd 'setblock 0 100 4 foundry_settlements:combustion_generator_mv[facing=east]' | Out-Null
Cmd 'fill 1 100 4 2 100 4 foundry_settlements:tin_cable_1x' | Out-Null
Cmd 'setblock 3 100 4 foundry_settlements:electric_light' | Out-Null
Fuel '0 100 4'
Ctl wait 60 | Out-Null
$burnt = (Burnt-Count @('1 100 4', '2 100 4')) -ge 1
$checks['overvoltage burns a cable'] = $burnt -and (Told 'from overvoltage')
Camera 1.5 103 1.5 0 45
Evidence-Shot '20-overvoltage'
Cmd 'setblock 0 100 4 minecraft:air' | Out-Null
Spare-Cable 'foundry_settlements:tin_cable_1x 8'
$repaired = $false
foreach ($poll in 1..90) {
    if (Mended @('1 100 4', '2 100 4')) { $repaired = $true; break }
    Ctl wait 20 | Out-Null
}
$checks['electrician replaces the burnt cable'] = $burnt -and $repaired

# Proof 3: two LV generators into one 1x tin line. The loads go in after both are fuelled: both buffers are
# empty then, so two packets want the line in one tick.
Spare-Cable 'minecraft:air'
Cmd 'setblock 0 100 12 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
Cmd 'setblock 1 100 11 foundry_settlements:combustion_generator_lv[facing=south]' | Out-Null
Cmd 'fill 1 100 12 3 100 12 foundry_settlements:tin_cable_1x' | Out-Null
Fuel '0 100 12'
Fuel '1 100 11'
Go 2.5 101 9.5 0 20
Cmd 'setblock 4 100 12 foundry_settlements:electric_freezer' | Out-Null
Cmd 'setblock 3 100 13 foundry_settlements:electric_light' | Out-Null
Ctl wait 100 | Out-Null
$burnt = (Burnt-Count @('1 100 12', '2 100 12', '3 100 12')) -ge 1
$checks['too many amps burns a cable'] = $burnt -and (Told 'from too many amps')
Camera 2.5 103 9.5 0 45
Evidence-Shot '30-over-amps'
Cmd 'setblock 1 100 11 minecraft:air' | Out-Null
Spare-Cable 'foundry_settlements:tin_cable_1x 8'
$repaired = $false
foreach ($poll in 1..90) {
    if (Mended @('1 100 12', '2 100 12', '3 100 12')) { $repaired = $true; break }
    Ctl wait 20 | Out-Null
}
$checks['electrician replaces the over-amped cable'] = $burnt -and $repaired

foreach ($k in $checks.Keys) { Note ("POWER $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
# Check by eye: 11-power-tab shows MV/LV lines, Stored and "No warnings"; 40-cut-warning the waiting Electrician line.
# The #148 live-wire and Build-menu checks stay manual (end of ../recipes/power-432.md).
