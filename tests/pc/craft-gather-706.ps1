# A craft order gathers its raw materials (#706): an iron pickaxe from ore and a tree, an order nobody can fill, and
# a cancel. Flat world, run by pc-driver.ps1. Screenshots must be looked at.

$evidence = Join-Path $PSScriptRoot '../evidence/craft-gather-706'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
foreach ($name in 'the order names what is gathered first', 'the miner takes the ore', 'the lumberjack takes the logs', 'the iron pickaxe is made and stored',
    'no coal was ever needed', 'an order nobody can fill names the raw material', 'the waiting order is listed with a cancel button',
    'cancel removes the order', 'the cancelled sword is never made') { $checks[$name] = $false }
$chest = '2 100 0'
$started = Get-Date

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Chest-Data { (Cmd "data get block $chest").chat -join ' ' }
function Stored([string] $item) { (Chest-Data) -match "`"$([regex]::Escape($item))`"" }
function Block-Id([string] $pos) {
    $p = $pos -split ' '
    $read = Block ([int] $p[0]) ([int] $p[1]) ([int] $p[2])
    $id = "$($read.block) $($read.state)".Trim()
    if (-not $id) { throw "No block read at $pos" }
    $id
}
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Answer([string] $command) { try { Say $command } catch { "$_" } }
function Await([int] $seconds, [scriptblock] $done) {
    $until = (Get-Date).AddSeconds($seconds)
    while (-not (& $done)) {
        if ((Get-Date) -gt $until) { Note "gave up after $seconds s"; return }
        Ctl wait 10 | Out-Null
    }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Try-Cmd 'fill -12 100 -12 12 108 12 minecraft:air'
Cmd 'fill -12 99 -12 12 99 12 minecraft:stone' | Out-Null
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd 'setblock 4 100 0 minecraft:crafting_table' | Out-Null
Cmd 'setblock -2 100 0 minecraft:furnace' | Out-Null
Cmd 'fill 8 100 8 10 100 8 minecraft:iron_ore' | Out-Null
Cmd 'fill 7 102 -10 9 104 -8 minecraft:oak_leaves' | Out-Null
Cmd 'fill 8 100 -9 8 103 -9 minecraft:oak_log' | Out-Null
Cmd "item replace block $chest container.0 with minecraft:stone_pickaxe" | Out-Null
Cmd "item replace block $chest container.1 with minecraft:wooden_axe" | Out-Null

Say 'foundry found GatherTest' | Out-Null
$names = @()
foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say "foundry zone stockpile $chest $chest" | Out-Null
foreach ($n in $names) { foreach ($work in 'operate', 'craft', 'mine', 'lumber') { Say "foundry priority $n $work 1" | Out-Null } }
Cmd 'setblock 0 104 11 minecraft:barrier' | Out-Null
Cmd 'tp @s 0.5 105 11.5 180 35' | Out-Null
Ctl wait 200 | Out-Null
Say 'foundry recipes stats' | Out-Null

# 1. The order, its message, the gathering and the item. Ordered as the zones are marked, before the miners start.
try {
    Say 'foundry zone mine 8 100 8 10 100 10' | Out-Null
    Say 'foundry zone forest 6 100 -11 10 100 -7' | Out-Null
    $answer = Answer 'foundry craft make minecraft:iron_pickaxe 1'
    Evidence-Shot '10-gather-message'
    Note "order: $answer"
    $checks['the order names what is gathered first'] = $answer -match 'will craft' -and $answer -match 'First it gathers' -and $answer -match '(raw.iron|iron.ingot)'
    Await 240 { Stored 'minecraft:iron_pickaxe' }
    $checks['the miner takes the ore'] = @('8 100 8', '9 100 8', '10 100 8' | Where-Object { (Block-Id $_) -notmatch 'iron_ore' }).Count -eq 3
    $checks['the lumberjack takes the logs'] = (Block-Id '8 100 -9') -notmatch 'oak_log'
    $data = Chest-Data
    Note $data
    $checks['the iron pickaxe is made and stored'] = $data -match '"minecraft:iron_pickaxe"'
    $checks['no coal was ever needed'] = $checks['the iron pickaxe is made and stored'] -and $data -notmatch '"minecraft:coal"'
    Say 'foundry roster' | Out-Null
    Evidence-Shot '11-pickaxe-made'
} catch { Note "part 1 stopped: $_" }

# 2. Nobody can get gold here.
try {
    $answer = Answer 'foundry craft make minecraft:golden_pickaxe 1'
    Note "order: $answer"
    Evidence-Shot '20-nobody-can-get'
    $checks['an order nobody can fill names the raw material'] = $answer -match 'nobody can get' -and $answer -match 'gold'
} catch { Note "part 2 stopped: $_" }

# 3. A second order that has to wait for ore, cancelled from the list of missing items.
try {
    Cmd 'fill 8 100 10 9 100 10 minecraft:iron_ore' | Out-Null
    $answer = Answer 'foundry craft make minecraft:iron_sword 1'
    Note "order: $answer"
    Say 'foundry menu zones' | Out-Null
    Say 'foundry debug press MakeList' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot '30-waiting-order'
    $pressed = Answer 'foundry debug press CraftCancel'
    $checks['the waiting order is listed with a cancel button'] = $answer -match 'will craft' -and $pressed -match 'Pressed CraftCancel'
    Ctl wait 20 | Out-Null
    Evidence-Shot '31-cancelled'
    $again = Answer 'foundry debug press CraftCancel'
    $checks['cancel removes the order'] = $checks['the waiting order is listed with a cancel button'] -and $again -match 'no CraftCancel button'
    Ctl close | Out-Null
    Ctl wait 900 | Out-Null
    $data = Chest-Data
    Note $data
    $checks['the cancelled sword is never made'] = $checks['cancel removes the order'] -and $data -notmatch '"minecraft:iron_sword"'
} catch { Note "part 3 stopped: $_" }

Note "run took $([int] ((Get-Date) - $started).TotalSeconds) s"
foreach ($k in $checks.Keys) { Note ("GATHER $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
