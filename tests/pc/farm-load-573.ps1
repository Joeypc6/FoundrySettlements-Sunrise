# One farmer and a field of 20 ripe wheat (#573), run by pc-driver.ps1 on a fresh flat world: it brings the harvest
# in a few loads, sows again with the seeds it picked up, and with no food in stock stores every harvest at once.

$evidence = Join-Path $PSScriptRoot '../evidence/farm-load-573'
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
function Recruit([string] $work) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $n = $Matches[1]
    Say "foundry schedule $n day" | Out-Null
    foreach ($w in 'haul', 'doctor', 'build', 'farm', 'mine', 'ranch', 'cook', 'lumber') { Try-Cmd "foundry priority $n $w 0" }
    if ($work) { Say "foundry priority $n $work 1" | Out-Null }
    $n
}
# Dropped items of one kind near the player: the pieces, not the entities.
function Ground([string] $item) {
    $sum = 0
    foreach ($e in ((Ctl entities 32 minecraft:item | ConvertFrom-Json).entities)) { if ($e.item.item -eq "minecraft:$item") { $sum += [int] $e.item.count } }
    $sum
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
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; $checks["$name group ran to its end"] = $false }
    finally { try { Close-Screen } catch { Note "group $name cleanup: $_" } }
}
# Harvests the cells and counts each delivery to the chest, until all of them are cut and the pack is empty.
function Bring-In([string[]] $cells, [string] $farmer) {
    $t = @{ loads = (New-Object Collections.ArrayList); chest = (In-Chest 'wheat'); start = (In-Chest 'wheat'); right = $true; last = 0; onGround = 0 }
    $done = Wait-Until {
        $cut = @($cells | Where-Object { -not (Is $_ 'minecraft:wheat[age=7]') }).Count
        $c = In-Chest 'wheat'; $a = In-Pack $farmer 'wheat'; $g = Ground 'wheat'
        if ((In-Chest 'wheat') -ne $c -or @($cells | Where-Object { -not (Is $_ 'minecraft:wheat[age=7]') }).Count -ne $cut) { return $false }
        if ($c -gt $t.chest) { [void] $t.loads.Add($c - $t.chest); Note "load $($t.loads.Count): $($c - $t.chest) wheat, $cut of $($cells.Count) cut" }
        $t.chest = $c
        $total = $c - $t.start + $a + $g
        if ($total -lt $cut -or $total -gt 2 * $cut -or $total -lt $t.last) { $t.right = $false; Note "count off: $cut cut, chest +$($c - $t.start), pack $a, ground $g" }
        $t.last = $total
        $t.onGround = [Math]::Max($t.onGround, $g)
        $cut -eq $cells.Count -and $a -eq 0
    } 5000 5
    $t.done = $done
    $t
}
function Sow([string[]] $cells) { foreach ($p in $cells) { Cmd "setblock $p minecraft:wheat[age=7]" | Out-Null } }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule random_tick_speed 0', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Flat-Site
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 101 0.5 0 20
Say 'foundry found FarmTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd "item replace block $chest container.0 with minecraft:bread 64" | Out-Null
Say "foundry zone stockpile $chest $chest" | Out-Null
$field = foreach ($x in -10..-6) { foreach ($z in 8..11) { "$x 100 $z" } }
foreach ($x in -10..-6) { foreach ($z in 8..11) { Cmd "setblock $x 99 $z minecraft:farmland" | Out-Null } }
Sow $field
Say 'foundry zone farm -10 99 8 -6 99 11' | Out-Null
$farmer = Recruit ''

Run-Group 'fed' {
    Say "foundry priority $farmer farm 1" | Out-Null
    $t = Bring-In $field $farmer
    $checks['fed: all 20 crops cut and the pack emptied'] = $t.done
    $checks['fed: every harvested wheat is in the chest'] = $t.done -and $t.right -and $t.last -eq ($t.chest - $t.start) -and (Ground 'wheat') -eq 0
    Note "fed: $($t.loads.Count) loads [$($t.loads -join ' ')], $($t.chest - $t.start) wheat for 20 crops"
    $checks['fed: the harvest comes in at most three loads'] = $t.done -and $t.loads.Count -ge 1 -and $t.loads.Count -le 3
    $sown = Wait-Until { @($field | Where-Object { Is $_ 'minecraft:air' }).Count -eq 0 } 3000 20
    $checks['fed: all 20 cells are sown again from the picked seeds'] = $sown
    Go -8.5 102 3.5 0 30
    Evidence-Shot '10-field-sown-again'
    Go 4.5 101 1.5 0 30
    Cmd "tp @s 4.5 101 2.5 0 40" | Out-Null
    Evidence-Shot '20-chest'
    Go 0.5 101 0.5 0 20
    Say "foundry priority $farmer farm 0" | Out-Null
}

Run-Group 'hungry' {
    # No meal in stock: the colony is short of food, so each harvest is stored at once.
    foreach ($slot in 0..26) {
        if ((Text "data get block $chest Items") -match "Slot: ${slot}b, [^}]*`"minecraft:bread`"") { Cmd "item replace block $chest container.$slot with minecraft:air" | Out-Null }
    }
    $few = $field | Select-Object -First 6
    Sow $few
    Say "foundry priority $farmer farm 1" | Out-Null
    $t = Bring-In $few $farmer
    Note "hungry: $($t.loads.Count) loads [$($t.loads -join ' ')] for 6 crops, $(In-Chest 'bread') bread in stock"
    $checks['hungry: every harvested wheat is in the chest'] = $t.done -and $t.right -and $t.last -eq ($t.chest - $t.start)
    $checks['hungry: each of the six harvests is stored on its own'] = $t.done -and $t.loads.Count -ge 5
    Say "foundry priority $farmer farm 0" | Out-Null
}

foreach ($k in $checks.Keys) { Note ("FARM $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
