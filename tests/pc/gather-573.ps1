# What a colonist breaks or shears goes into its pack at once (#573), run by pc-driver.ps1 on a fresh flat world:
# two farmers side by side, a miner, a rancher, then a full pack. Haulers are off and the walking pickup only takes
# items older than 200 ticks, so a young item can reach a pack only through the pickup at the block.
# GATHER_PART=prove lays 20 wheat that nobody may pick up beside the farm: the two harvest counts must then FAIL.

$evidence = Join-Path $PSScriptRoot '../evidence/gather-573'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
$everyone = New-Object Collections.ArrayList

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { if (((Ctl screen) -join ' ') -notmatch '\bplaying\b') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=$name,limit=1]" }
function Is([string] $at, [string] $state) {
    try { Cmd "execute if block $at $state" | Out-Null; $true } catch { if ("$_" -notmatch 'Test failed') { throw }; $false }
}
# A recruit who is to do $able work is asked until one can: some backstories never will.
function Recruit([string] $work, [string] $able) {
    foreach ($try in 1..6) {
        if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
        $n = $Matches[1]
        Say "foundry schedule $n day" | Out-Null
        foreach ($w in 'haul', 'doctor', 'build', 'farm', 'mine', 'ranch', 'cook', 'lumber') { Try-Cmd "foundry priority $n $w 0" }
        [void] $everyone.Add($n)
        if ($able) { try { Cmd "foundry priority $n $able 1" | Out-Null; Cmd "foundry priority $n $able 0" | Out-Null } catch { Note "$n cannot $able"; continue } }
        if ($work) { Say "foundry priority $n $work 1" | Out-Null }
        return $n
    }
    throw "No recruit can $able"
}
# Dropped items of one kind: the pieces, not the entities, as the server holds them (the client's copy of a
# stack's count can trail a merge).
function Ground([string] $item) {
    $query = "execute as @e[type=minecraft:item,nbt={Item:{id:`"minecraft:$item`"}}] run data get entity @s Item.count"
    $server = 0
    foreach ($line in (Ctl command $query | ConvertFrom-Json).chat) { if ($line -match 'entity data: (\d+)') { $server += [int] $Matches[1] } }
    $client = 0
    foreach ($e in ((Ctl entities 32 minecraft:item | ConvertFrom-Json).entities)) { if ($e.item.item -eq "minecraft:$item") { $client += [int] $e.item.count } }
    if ($client -ne $server) { Note "ground $item`: server $server, client $client" }
    $server
}
function In-Pack([string] $name, [string] $item) {
    $line = Text "foundry debug pack $name"
    if ($line -notmatch 'pack \[(.*)\]') { throw "No pack in: $line" }
    if ($Matches[1] -match "(^| )minecraft:$item=(\d+)") { [int] $Matches[2] } else { 0 }
}
function In-Chest([string] $item) {
    $sum = 0
    foreach ($m in [regex]::Matches((Text "data get block $chest Items"), '\{[^{}]*\}')) {
        if ($m.Value.Contains("`"minecraft:$item`"") -and $m.Value -match 'count: (\d+)') { $sum += [int] $Matches[1] }
    }
    $sum
}
function Cut-Count { @($cells | Where-Object { -not (Is "$_ 100 8" 'minecraft:wheat[age=7]') }).Count }
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; $checks["$name group ran to its end"] = $false }
    finally { try { Close-Screen } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Flat-Site
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 101 0.5 0 20
Say 'foundry found GatherTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
Cmd "setblock $chest minecraft:chest" | Out-Null
$tools = 'shears', 'stone_pickaxe', 'stone_pickaxe'
for ($slot = 0; $slot -lt $tools.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($tools[$slot])" | Out-Null }
$zoned = Say "foundry zone stockpile $chest $chest"
if ($zoned -notmatch 'Zone #(\d+)') { throw "No zone: $zoned" }
$stockZone = $Matches[1]
$farmer1 = Recruit '' 'farm'
$farmer2 = Recruit '' 'farm'
Note "farmers $farmer1 $farmer2"

Run-Group 'harvest' {
    $cells = -10..-5
    foreach ($x in $cells) {
        Cmd "setblock $x 99 8 minecraft:farmland" | Out-Null
        Cmd "setblock $x 100 8 minecraft:wheat[age=7]" | Out-Null
    }
    Say 'foundry zone farm -10 99 8 -5 99 8' | Out-Null
    Say "foundry priority $farmer1 farm 1" | Out-Null
    Say "foundry priority $farmer2 farm 1" | Out-Null
    if ($env:GATHER_PART -eq 'prove') { Cmd 'summon minecraft:item -12 100 8 {Item:{id:"minecraft:wheat",count:20},PickupDelay:32767}' | Out-Null }
    # A table, so what the wait block writes is what the checks read.
    $t = @{ seen = -1; right = $true; onGround = 0; last = 0; a = 0; b = 0 }
    $done = Wait-Until {
        $cut = Cut-Count
        $c = In-Chest 'wheat'; $a = In-Pack $farmer1 'wheat'; $b = In-Pack $farmer2 'wheat'; $g = Ground 'wheat'
        # A deposit or a cut between two reads would count a piece twice or not at all: read again.
        if ((In-Chest 'wheat') -ne $c -or (Cut-Count) -ne $cut) { return $false }
        $total = $a + $b + $g + $c
        if ($cut -ne $t.seen) { Note "cut $cut`: packs $a + $b, ground $g, chest $c" }
        $t.seen = $cut
        $t.a = [Math]::Max($t.a, $a); $t.b = [Math]::Max($t.b, $b); $t.onGround = [Math]::Max($t.onGround, $g)
        # A cell gives one or two wheat, and none of it may ever go missing again.
        if ($total -lt $cut -or $total -gt 2 * $cut -or $total -lt $t.last) { $t.right = $false }
        $t.last = $total
        $cut -eq $cells.Count
    } 1600 5
    $checks['harvest: all six cells cut'] = $done
    $checks['harvest: packs + ground + chest holds one or two wheat per cell cut, never less than before'] = $done -and $t.right
    $checks['harvest: nothing is left on the ground'] = $done -and $t.onGround -eq 0 -and (Ground 'wheat_seeds') -eq 0
    $checks['harvest: two colonists side by side both got wheat into their packs'] = $t.a -gt 0 -and $t.b -gt 0
    Note "wheat: most in a pack $farmer1 $($t.a), $farmer2 $($t.b); on the ground at most $($t.onGround)"
    Go -7.5 101 3.5 0 25
    Evidence-Shot '10-harvested'
    Go 0.5 101 0.5 0 20
}
Say "foundry priority $farmer1 farm 0" | Out-Null
Say "foundry priority $farmer2 farm 0" | Out-Null

if ($env:GATHER_PART -ne 'prove') {
Run-Group 'mine' {
    $miner = Recruit '' 'mine'
    $cells = '8 100 8', '9 100 8', '8 100 9', '9 100 9'
    foreach ($p in $cells) { Cmd "setblock $p minecraft:stone" | Out-Null }
    Say 'foundry zone mine 8 100 8 9 100 9' | Out-Null
    Say "foundry priority $miner mine 1" | Out-Null
    $t = @{ seen = -1; right = $true; onGround = 0 }
    $dug = { @($cells | Where-Object { -not (Is $_ 'minecraft:stone') }).Count }
    $done = Wait-Until {
        $cut = & $dug
        $c = In-Chest 'cobblestone'; $a = In-Pack $miner 'cobblestone'; $g = Ground 'cobblestone'
        if ((In-Chest 'cobblestone') -ne $c -or (& $dug) -ne $cut) { return $false }
        if ($cut -ne $t.seen) { Note "dug $cut`: pack $a, ground $g, chest $c" }
        $t.seen = $cut
        $t.onGround = [Math]::Max($t.onGround, $g)
        if ($a + $g + $c -ne $cut) { $t.right = $false }
        $cut -eq $cells.Count
    } 2400 5
    $checks['mine: all four stones dug'] = $done
    $checks['mine: pack + ground + chest = the stone dug, at every step'] = $done -and $t.right
    $checks['mine: nothing is left on the ground'] = $done -and $t.onGround -eq 0
    Go 8.5 101 3.5 0 25
    Evidence-Shot '20-mined'
    Go 0.5 101 0.5 0 20
    Say "foundry priority $miner mine 0" | Out-Null
}

Run-Group 'shear' {
    foreach ($wall in '-13 100 -13 -7 100 -13', '-13 100 -7 -7 100 -7', '-13 100 -12 -13 100 -8', '-7 100 -12 -7 100 -8') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'summon minecraft:sheep -10 100 -10 {Tags:["t_sheep"],Color:0b}' | Out-Null
    $rancher = Recruit '' 'ranch'
    Say 'foundry zone pasture -12 100 -12 -8 100 -8' | Out-Null
    Say "foundry priority $rancher ranch 1" | Out-Null
    $done = Wait-Until { (Text 'data get entity @e[tag=t_sheep,limit=1] Sheared') -match '\b1b' } 2000 5
    $a = In-Pack $rancher 'white_wool'; $g = Ground 'white_wool'; $c = In-Chest 'white_wool'
    Note "shorn: pack $a, ground $g, chest $c"
    $checks['shear: the sheep is shorn'] = $done
    $checks['shear: the wool is in the pack, none on the ground'] = $done -and $g -eq 0 -and ($a + $c) -ge 1 -and ($a + $c) -le 3
    Go -10.5 101 -4.5 180 20
    Evidence-Shot '30-shorn'
    Go 0.5 101 0.5 0 20
    Say "foundry priority $rancher ranch 0" | Out-Null
}

# No stockpile from here on, so nothing leaves a pack.
Say "foundry unzone $stockZone" | Out-Null

Run-Group 'nearly full pack' {
    # Room for 2 clay balls; a clay block drops 4 in one stack, so 2 go in and 2 stay lying.
    $digger = Recruit '' 'mine'
    # Nothing can be fetched any more: put the shovel clay needs in its hand.
    Cmd "item replace entity $(Selector $digger) weapon.mainhand with minecraft:stone_shovel" | Out-Null
    Note (Say "foundry debug fillpack $digger clay_ball 2")
    Cmd 'setblock 8 100 8 minecraft:clay' | Out-Null
    Say "foundry priority $digger mine 1" | Out-Null
    $done = Wait-Until { -not (Is '8 100 8' 'minecraft:clay') } 1600 5
    $g = Ground 'clay_ball'; $a = In-Pack $digger 'clay_ball'
    Note "nearly full pack: dug $done, pack clay $a, ground clay $g"
    $checks['nearly full pack: the part that fits goes in, the rest stays on the ground'] = $done -and $a -eq 64 -and $g -eq 2
    Go 8.5 101 4.5 0 35
    Evidence-Shot '40-nearly-full-pack'
    Say "foundry priority $digger mine 0" | Out-Null
}

Run-Group 'full pack' {
    $full = Recruit '' 'farm'
    Say "foundry debug fillpack $full" | Out-Null
    # Others may pick a drop up once it is 10 seconds old, so every place a wheat can be is counted.
    $others = { $sum = In-Chest 'wheat'; foreach ($n in $everyone) { if ($n -ne $full) { $sum += In-Pack $n 'wheat' } }; $sum }
    $before = Ground 'wheat'; $heldBefore = & $others
    foreach ($x in -10, -9) { Cmd "setblock $x 100 8 minecraft:wheat[age=7]" | Out-Null }
    Say "foundry priority $full farm 1" | Out-Null
    $t = @{ lay = 0 }
    $done = Wait-Until {
        $t.lay = [Math]::Max($t.lay, (Ground 'wheat') - $before)
        -not (Is '-10 100 8' 'minecraft:wheat[age=7]') -and -not (Is '-9 100 8' 'minecraft:wheat[age=7]')
    } 1600 5
    $g = Ground 'wheat'; $held = & $others; $a = In-Pack $full 'wheat'
    $t.lay = [Math]::Max($t.lay, $g - $before)
    Note "full pack: cut $done, full pack wheat $a, ground $before -> $g (most new $($t.lay)), others and chest $heldBefore -> $held"
    $total = $g - $before + $held - $heldBefore
    $checks['full pack: what does not fit stays on the ground'] = $done -and $a -eq 0 -and $t.lay -ge 1
    $checks['full pack: ground, other packs and chest hold one or two wheat per cell cut'] = $done -and $total -ge 2 -and $total -le 4
    Go -8.5 101 4.5 0 30
    Evidence-Shot '50-full-pack'
}
}

foreach ($k in $checks.Keys) { Note ("GATHER $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
