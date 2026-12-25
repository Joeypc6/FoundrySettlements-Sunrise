# River flood against a player's changes and a second colony (#443), dot-sourced by the maintainer's game driver in
# -Mode scenario. Fresh creative superflat world, English locale. The driver supplies $world.

$evidence = Join-Path $PSScriptRoot '../evidence/flood-edits'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Is-Flood([string] $pos) { Is-Block $pos 'foundry_settlements:flood_water' }
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Counts($from, $to) { (Ctl blocks $from[0] $from[1] $from[2] $to[0] $to[1] $to[2] | ConvertFrom-Json).counts }
function Cells($from, $to) { [int] (Counts $from $to).'foundry_settlements:flood_water' }
function Rejoin {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
}
function Game-Time { [long] (Cmd 'time query gametime').result }
function Held { try { (Cmd 'data get entity @s SelectedItem.id').chat -join ' ' } catch { 'nothing' } }
# Stands on a barrier one block over the flood, two blocks north of the cell, and uses `item` on the cell's floor.
function Use-On([string] $item, [int] $x, [int] $z, [int] $y = 99) {
    Cmd "setblock $x 101 $($z - 2) minecraft:barrier" | Out-Null
    Cmd "item replace entity @s weapon.mainhand with minecraft:$item" | Out-Null
    Cmd "tp @s $($x + 0.5) 102 $($z - 1.5) 0 60" | Out-Null
    Ctl wait 10 | Out-Null
    Ctl look-at block $x $y $z up | Out-Null
    Ctl wait 5 | Out-Null
    Ctl mouse right click | Out-Null
    Ctl wait 20 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false', 'foundry config initial_colony_size 1', 'foundry config min_colony_distance 1') { Try-Cmd $c }
Cmd 'tp @s 0 101 -20' | Out-Null
Ctl wait 40 | Out-Null
foreach ($x in -32, -16, 0, 16, 32) {
    Try-Cmd "fill $x 100 -32 $($x + 15) 106 40 minecraft:air"
    Try-Cmd "fill $x 98 -32 $($x + 15) 99 40 minecraft:stone"
}
Try-Cmd 'fill -30 99 8 30 99 12 minecraft:water'
Try-Cmd 'fillbiome -30 96 8 30 103 12 minecraft:river'
Go 0.5 100 -20.5 0 0
Say 'foundry found Flood' | Out-Null
foreach ($i in 1..2) { Say 'foundry recruit' | Out-Null }
Ctl wait 40 | Out-Null
# The neighbour: chunks x 16..63 from z 0 on, east of the cells used here.
Cmd 'tp @s 40.5 101 24.5' | Out-Null
Ctl wait 40 | Out-Null
$neighbour = Say 'foundry debug colony Neighbour'
Note $neighbour
Cmd 'tp @s 0.5 101 -20.5' | Out-Null
Ctl wait 20 | Out-Null

Note (Say 'foundry event fire river_flood')
Ctl wait 200 | Out-Null
$west = Cells @(-32, 99, 0) @(-17, 101, 39)
$foreign = Cells @(16, 99, 0) @(31, 101, 39)
$near = Cells @(9, 99, 0) @(15, 101, 39)
Note "flood cells: west $west, neighbour's land $foreign, within 7 of it $near"
$checks['the flood reaches west'] = $west -gt 0
$checks['the neighbour''s land stays dry'] = $neighbour -match 'Founded Neighbour' -and $west -gt 0 -and $foreign -eq 0 -and $near -eq 0

# Cells the player changes, all on the bank and wet first.
$spots = @{ water = -12, 6; block = -8, 6; torch = -4, 6; fence = 0, 6; powder = 4, 6; bucket = 8, 7; sponge = -18, 7; dispenser = -22, 7 }
$wet = @($spots.Values | Where-Object { Is-Flood "$($_[0]) 100 $($_[1])" }).Count
Note "spots wet before the changes: $wet of $($spots.Count)"
$checks['every spot is wet before the changes'] = $wet -eq $spots.Count

Cmd 'gamemode survival' | Out-Null
# The bucket is aimed at the floor: its own ray stops at a source on the way.
$edits = @(
    @{ name = 'an empty bucket gets nothing'; item = 'bucket'; at = 'bucket'; ok = { $h = Held; Note "hand after the bucket: $h"; $h -match '"minecraft:bucket"' -and (Is-Flood '8 100 7') } },
    @{ name = 'the player water is in'; item = 'water_bucket'; at = 'water'; ok = { Is-Block '-12 100 6' 'minecraft:water' } },
    @{ name = 'the player block is in'; item = 'stone'; at = 'block'; ok = { Is-Block '-8 100 6' 'minecraft:stone' } },
    @{ name = 'the player torch is in'; item = 'torch'; at = 'torch'; ok = { Is-Block '-4 100 6' 'minecraft:torch' } },
    @{ name = 'the player fence is in and dry'; item = 'oak_fence'; at = 'fence'; ok = { Is-Block '0 100 6' 'minecraft:oak_fence[waterlogged=false]' } },
    @{ name = 'concrete powder stays powder'; item = 'red_concrete_powder'; at = 'powder'; ok = { Is-Block '4 100 6' 'minecraft:red_concrete_powder' } },
    @{ name = 'a sponge takes nothing'; item = 'sponge'; at = 'sponge'; ok = { Ctl wait 20 | Out-Null; (Is-Block '-18 100 7' 'minecraft:sponge') -and (Is-Flood '-19 100 7') -and (Is-Flood '-17 100 7') } }
)
foreach ($edit in $edits) {
    $checks[$edit.name] = $false
    try {
        Use-On $edit.item $spots[$edit.at][0] $spots[$edit.at][1]
        $checks[$edit.name] = [bool] (& $edit.ok)
    } catch { Note "$($edit.name): $_" }
}
Cmd 'gamemode creative' | Out-Null
try {
    # The dispenser stands dry over the bank and faces down into a flooded cell.
    Cmd 'setblock -22 101 7 minecraft:dispenser[facing=down]' | Out-Null
    Cmd 'item replace block -22 101 7 container.0 with minecraft:bucket' | Out-Null
    Cmd 'setblock -22 102 7 minecraft:redstone_block' | Out-Null
    Ctl wait 40 | Out-Null
    $inside = (Cmd 'data get block -22 101 7 Items').chat -join ' '
    Note "dispenser: $inside"
    $dropped = try { (Cmd 'data get entity @e[type=minecraft:item,x=-22,y=99,z=7,distance=..3,limit=1] Item.id').chat -join ' ' } catch { 'nothing' }
    Note "dropped by the dispenser: $dropped"
    $checks['a dispenser''s bucket gets nothing'] = $inside -notmatch '_bucket"' -and $dropped -notmatch '_bucket"' -and "$inside $dropped" -match '"minecraft:bucket"' -and (Is-Flood '-22 100 7')
} catch { Note "dispenser: $_" }

Camera 0.5 105 -1.5 0 45
Evidence-Shot '10-changes-in-the-flood'
Camera -2.5 102 3.5 0 30
Evidence-Shot '15-edge-to-the-river'
Cmd 'gamemode spectator' | Out-Null
Go -15.5 99 7.5 -90 0
Ctl wait 20 | Out-Null
Evidence-Shot '20-under-the-surface'
Go -15.5 99 7.5 0 0
Ctl wait 20 | Out-Null
Evidence-Shot '22-under-facing-the-river'
Note "entities near the underwater camera: $(Ctl entities 40)"
Cmd 'gamemode creative' | Out-Null

# Wading with fire: the flood puts it out.
try {
    Cmd 'gamemode survival' | Out-Null
    Cmd 'effect give @s minecraft:resistance 20 4 true' | Out-Null
    Cmd 'tp @s -15.5 100 7.5' | Out-Null
    Ctl wait 10 | Out-Null
    $fire = try { [int] (Cmd 'data get entity @s Fire').result } catch { -99 }
    Note "fire ticks standing in the flood: $fire"
    $checks['a player in the flood does not burn'] = $fire -le 0
    Cmd 'gamemode creative' | Out-Null
} catch { Note "wade: $_"; Try-Cmd 'gamemode creative' }

# The end passes while the player is far away.
Cmd 'gamemode spectator' | Out-Null
Cmd 'tp @s 600.5 100 600.5' | Out-Null
Ctl wait 100 | Out-Null
Note "flood cell seen from far away: $(Is-Flood '-19 100 7')"
$from = Game-Time
Cmd 'tick sprint 74000' | Out-Null
while ((Game-Time) - $from -lt 74000 -and (Seconds-Left) -gt 150) { Ctl sleep 3 }
Try-Cmd 'tick sprint stop'
Note "ticks passed far away: $((Game-Time) - $from)"
Cmd 'tp @s 0.5 108 -2.5 0 42' | Out-Null
Ctl wait 600 | Out-Null
Cmd 'gamemode creative' | Out-Null
Rejoin
$left = Cells @(-32, 99, -24) @(31, 101, 39)
Note "flood cells 30 s after coming back: $left"
$checks['dry after the end passed far away'] = $left -eq 0
$checks['the player water stays'] = Is-Block '-12 100 6' 'minecraft:water'
$checks['the player block stays'] = Is-Block '-8 100 6' 'minecraft:stone'
$checks['the player torch stays'] = Is-Block '-4 100 6' 'minecraft:torch'
$checks['the player fence stays'] = Is-Block '0 100 6' 'minecraft:oak_fence'
$checks['the powder stays powder'] = Is-Block '4 100 6' 'minecraft:red_concrete_powder'
$checks['the sponge stays dry'] = Is-Block '-18 100 7' 'minecraft:sponge'
Camera 0.5 105 -1.5 0 45
Evidence-Shot '30-after-the-end'

# Fluid of no event: removed at its next look.
Cmd 'setblock 20 101 -20 foundry_settlements:flood_water' | Out-Null
Cmd 'setblock -20 101 -20 foundry_settlements:event_lava' | Out-Null
$nether = $false
try {
    Cmd 'execute in minecraft:the_nether run forceload add 0 0' | Out-Null
    Ctl wait 100 | Out-Null
    Cmd 'execute in minecraft:the_nether run setblock 4 100 4 foundry_settlements:event_lava' | Out-Null
    Cmd 'execute in minecraft:the_nether run setblock 8 100 8 foundry_settlements:flood_water' | Out-Null
    $nether = $true
} catch { Note "nether: $_" }
$placed = (Is-Block '20 101 -20' 'foundry_settlements:flood_water') -and (Is-Block '-20 101 -20' 'foundry_settlements:event_lava')
Ctl wait 800 | Out-Null
$checks['stray flood water goes'] = $placed -and (Is-Block '20 101 -20' 'minecraft:air')
$checks['stray event lava goes'] = $placed -and (Is-Block '-20 101 -20' 'minecraft:air')
$checks['strays go in the nether'] = $nether -and ((Cmd 'execute in minecraft:the_nether if block 4 100 4 minecraft:air').chat -join ' ') -match 'Test passed' -and ((Cmd 'execute in minecraft:the_nether if block 8 100 8 minecraft:air').chat -join ' ') -match 'Test passed'

$bad = @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match '(?i)callback.*(disabled|failed|panic)|disabled.*callback|panicked|/ERROR\].*foundry' })
$bad | Select-Object -First 8 | ForEach-Object { Note "log: $_" }
$checks['no disabled callback or error in the log'] = $bad.Count -eq 0
foreach ($k in $checks.Keys) { Note ("FLOODEDITS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
