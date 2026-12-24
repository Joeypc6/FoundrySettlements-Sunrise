# Break and place orders (#522), dot-sourced by the maintainer's game driver in -Mode scenario. Needs AE2 for
# the modded pickaxe. Stone by hand takes 150 ticks, so a gap under 100 ticks means the tool's speed counted.

$evidence = Join-Path $PSScriptRoot '../evidence/tools-522'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '2 100 0'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Game-Tick {
    if (((Cmd 'time query gametime').chat -join ' ') -notmatch '(\d+)') { throw 'No game time' }
    [long] $Matches[1]
}
function Block-At([int] $x, [int] $y, [int] $z, [string] $id) {
    $read = Ctl blocks $x $y $z $x $y $z | ConvertFrom-Json
    [bool] @($read.blocks | Where-Object { $_[3] -match "^$id(\[|$)" }).Count
}
function Chest-Has([string] $item) { ((Cmd "data get block $chest").chat -join ' ').Contains("`"$item`"") }
function Wait-Until([scriptblock] $done, [int] $limit) {
    foreach ($poll in 1..$limit) {
        if (& $done) { return $true }
        Ctl wait 2 | Out-Null
    }
    $false
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -10 100 -10 10 105 10 minecraft:air'
Try-Cmd 'fill -10 99 -10 10 99 10 minecraft:grass_block'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
$pickaxe = 'ae2:certus_quartz_pickaxe'
try { Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null } catch { Note "no AE2: $_" }
$checks['modded pickaxe available'] = Chest-Has $pickaxe
if (-not $checks['modded pickaxe available']) {
    $pickaxe = 'minecraft:iron_pickaxe'
    Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null
}
Cmd "item replace block $chest container.1 with minecraft:cobblestone 4" | Out-Null

Say 'foundry found ToolTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
Say "foundry zone stockpile $chest $chest" | Out-Null
Say "foundry needs $($Matches[1]) 100 100" | Out-Null
Ctl wait 100 | Out-Null

# a: an area order, broken with the pickaxe from stock at its own speed.
Cmd 'fill -4 100 0 -4 100 1 minecraft:stone' | Out-Null
$answer = Say 'foundry order break -4 100 0 -4 100 1'
Note $answer
$checks['area order accepted'] = $answer -match '2 added, 0 skipped'
$mark = @{ first = $null }
$done = Wait-Until {
    $left = @(@(0, 1) | Where-Object { Block-At -4 100 $_ 'minecraft:stone' }).Count
    if ($left -lt 2 -and $null -eq $mark.first) { $mark.first = Game-Tick }
    $left -eq 0
} 600
$gap = if ($done -and $null -ne $mark.first) { (Game-Tick) - $mark.first } else { -1 }
Note "ticks between the first and the second block: $gap"
$checks['both blocks broken'] = $done
$checks['dug at the tool speed, not by hand'] = $done -and $gap -lt 100
Evidence-Shot '10-area'

# b: its own tool before a better one in stock.
Cmd "item replace block $chest container.5 with minecraft:diamond_pickaxe" | Out-Null
Cmd 'setblock -4 100 3 minecraft:stone' | Out-Null
Note (Say 'foundry order break -4 100 3')
$done = Wait-Until { -not (Block-At -4 100 3 'minecraft:stone') } 600
Ctl wait 60 | Out-Null
$checks['third block broken'] = $done
$checks['carried pickaxe used, the diamond one stayed in stock'] = $done -and (Chest-Has 'minecraft:diamond_pickaxe')

# c: a place order takes the block from stock.
$answer = Say 'foundry order place minecraft:cobblestone -4 100 0'
Note $answer
$checks['block placed'] = Wait-Until { Block-At -4 100 0 'minecraft:cobblestone' } 600
Evidence-Shot '20-placed'

# d, e: rights.
Cmd 'setblock 90 100 0 minecraft:stone' | Out-Null
$answer = Say 'foundry order break 90 100 0'
Note $answer
$checks['outside the claim refused'] = $answer -match 'Protected'
$answer = Say "foundry order break $chest"
Note $answer
$checks['colony stock refused'] = $answer -match 'part of the colony'

# f: a cancelled order leaves the block.
Cmd 'setblock -8 100 -8 minecraft:stone' | Out-Null
$answer = Say 'foundry order break -8 100 -8'
Note $answer
if ($answer -match '#(\d+)') { Note (Say "foundry order cancel $($Matches[1])") }
Ctl wait 200 | Out-Null
$checks['cancelled block stays'] = Block-At -8 100 -8 'minecraft:stone'

# g: by look.
Cmd 'setblock 0 101 4 minecraft:stone' | Out-Null
Go 0.5 100 1.5 0 0
Ctl wait 10 | Out-Null
Ctl look-at block 0 101 4 | Out-Null
Ctl wait 5 | Out-Null
$answer = Say 'foundry order break'
Note $answer
$checks['order by look accepted'] = $answer -match 'Block order #'
$checks['looked-at block broken'] = Wait-Until { -not (Block-At 0 101 4 'minecraft:stone') } 600
Evidence-Shot '30-end'
Note (Say 'foundry roster')

foreach ($k in $checks.Keys) { Note ("TOOLS522 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
