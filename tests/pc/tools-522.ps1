# Break and place orders (#522), run by pc-driver.ps1 with AE2 as an extra mod. Speed is compared on ender
# chests (hardness 22.5): a nearly worn wooden pickaxe is the control, then the AE2 pickaxe. The wear read
# from the colonist's hand shows which tool dug.

$evidence = Join-Path $PSScriptRoot '../evidence/tools-522'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
foreach ($name in 'control: the wooden pickaxe dug both blocks and wore out', 'modded pickaxe available', 'area order accepted',
    'both blocks broken', 'dug at the modded tool speed', 'the modded pickaxe took two points of wear', 'block placed from stock',
    'carried pickaxe used, the diamond one stayed in stock', 'outside the claim refused', 'colony stock refused', 'order cancelled',
    'cancelled block stays while the crew works', 'order by look accepted', 'looked-at block broken') { $checks[$name] = $false }
$chest = '2 100 0'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Game-Tick {
    if (((Cmd 'time query gametime').chat -join ' ') -notmatch '(\d+)') { throw 'No game time' }
    [long] $Matches[1]
}
function Block-At([int] $x, [int] $y, [int] $z, [string] $id) {
    $state = (Ctl block $x $y $z | ConvertFrom-Json).block
    if (-not $state) { throw "No block read at $x $y $z" }
    "$state" -match "^$id(\[|$)"
}
function Chest-Text { (Cmd "data get block $chest Items").chat -join ' ' }
function Chest-Has([string] $item) { (Chest-Text).Contains("`"$item`"") }
# Empty hands make `data get` fail, so only a positive read of this text is evidence.
function Hand-Text { try { (Cmd 'data get entity @e[type=foundry_settlements:colonist,limit=1] equipment.mainhand').chat -join ' ' } catch { Note "hand: $_"; '' } }
function Wear([string] $text) { if ($text -match 'minecraft:damage"?\s*:\s*(\d+)') { [int] $Matches[1] } else { 0 } }
function Poll([scriptblock] $done, [int] $limit) {
    foreach ($try in 1..$limit) {
        if (& $done) { return $true }
        Ctl wait 2 | Out-Null
    }
    $false
}
# Orders two ender chests at $z and $z+1 broken; gap is the ticks between the first and the second coming down.
function Dig-Pair([int] $z) {
    Cmd "fill -4 100 $z -4 100 $($z + 1) minecraft:ender_chest" | Out-Null
    $answer = Say "foundry order break -4 100 $z -4 100 $($z + 1)"
    $mark = @{ first = $null }
    $done = Poll {
        $left = @(@($z, ($z + 1)) | Where-Object { Block-At -4 100 $_ 'minecraft:ender_chest' }).Count
        if ($left -lt 2 -and $null -eq $mark.first) { $mark.first = Game-Tick }
        $left -eq 0
    } 900
    $gap = if ($done -and $null -ne $mark.first) { (Game-Tick) - $mark.first } else { -1 }
    [pscustomobject] @{ answer = $answer; done = $done; gap = $gap }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -10 100 -10 10 105 10 minecraft:air'
Try-Cmd 'fill -10 99 -10 10 99 10 minecraft:grass_block'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd "item replace block $chest container.1 with minecraft:cobblestone 4" | Out-Null

Say 'foundry found ToolTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$colonist = $Matches[1]
Say "foundry zone stockpile $chest $chest" | Out-Null
Say "foundry needs $colonist 100 100" | Out-Null
Ctl wait 100 | Out-Null

# a: the control. Two uses are left on the wooden pickaxe, so it must be gone after the second block.
$wood = $null
try {
    Cmd "item replace block $chest container.0 with minecraft:wooden_pickaxe[minecraft:damage=57]" | Out-Null
    $wood = Dig-Pair -4
    Note "control: wooden pickaxe, ticks between blocks $($wood.gap)"
    $pack = Say "foundry debug pack $colonist"
    $checks['control: the wooden pickaxe dug both blocks and wore out'] = $wood.done -and $wood.gap -gt 0 -and $pack -match 'pack \[' -and
        $pack -notmatch 'wooden_pickaxe' -and -not (Chest-Has 'minecraft:wooden_pickaxe')
} catch { Note "TOOLS522 control group FAIL: $_" }

# b: the same two blocks with the modded pickaxe from stock.
$pickaxe = 'ae2:certus_quartz_pickaxe'
try {
    try { Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null } catch { Note "no AE2: $_" }
    $checks['modded pickaxe available'] = Chest-Has $pickaxe
    if (-not $checks['modded pickaxe available']) {
        $pickaxe = 'minecraft:iron_pickaxe'
        Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null
    }
    $fast = Dig-Pair 0
    Note "modded: $pickaxe, ticks between blocks $($fast.gap)"
    $checks['area order accepted'] = $fast.answer -match '2 added, 0 skipped'
    $checks['both blocks broken'] = $fast.done
    # Speed 6 against 2 gives a third of the digging time; 0.65 leaves room for planning and walking.
    $checks['dug at the modded tool speed'] = $null -ne $wood -and $wood.gap -gt 0 -and $fast.gap -gt 0 -and $fast.gap -lt 0.65 * $wood.gap
    Ctl wait 10 | Out-Null
    $hand = Hand-Text
    Note "hand: $hand"
    $checks['the modded pickaxe took two points of wear'] = $hand.Contains("`"$pickaxe`"") -and (Wear $hand) -eq 2
    Evidence-Shot '10-area'
} catch { Note "TOOLS522 modded group FAIL: $_" }

# c: a place order takes the block from stock.
try {
    $count = "data get block $chest Items[{id:`"minecraft:cobblestone`"}].count"
    $before = (Cmd $count).chat -join ' '
    Note (Say 'foundry order place minecraft:cobblestone -4 100 0')
    $placed = Poll { Block-At -4 100 0 'minecraft:cobblestone' } 600
    $after = (Cmd $count).chat -join ' '
    Note "stock cobblestone before: $before after: $after"
    $checks['block placed from stock'] = $placed -and $before -match 'block data: 4\b' -and $after -match 'block data: 3\b'
    Evidence-Shot '20-placed'
} catch { Note "TOOLS522 place group FAIL: $_" }

# d: its own tool before a better one in stock.
try {
    Cmd "item replace block $chest container.5 with minecraft:diamond_pickaxe" | Out-Null
    $worn = Wear (Hand-Text)
    Cmd 'setblock -4 100 3 minecraft:stone' | Out-Null
    Note (Say 'foundry order break -4 100 3')
    $done = Poll { -not (Block-At -4 100 3 'minecraft:stone') } 600
    Ctl wait 60 | Out-Null
    $hand = Hand-Text
    Note "hand: $hand"
    $checks['carried pickaxe used, the diamond one stayed in stock'] = $done -and $hand.Contains("`"$pickaxe`"") -and (Wear $hand) -eq ($worn + 1) -and (Chest-Has 'minecraft:diamond_pickaxe')
} catch { Note "TOOLS522 own-tool group FAIL: $_" }

# e: rights.
try {
    Cmd 'setblock 90 100 0 minecraft:stone' | Out-Null
    $answer = Say 'foundry order break 90 100 0'
    $checks['outside the claim refused'] = $answer -match 'Protected'
    $answer = Say "foundry order break $chest"
    $checks['colony stock refused'] = $answer -match 'part of the colony'
} catch { Note "TOOLS522 rights group FAIL: $_" }

# f: a cancelled order leaves the block while a later order is still worked.
try {
    Cmd 'setblock -8 100 -8 minecraft:stone' | Out-Null
    Cmd 'setblock -8 100 -6 minecraft:stone' | Out-Null
    $answer = Say 'foundry order break -8 100 -8'
    if ($answer -notmatch '#(\d+)') { throw "No order number in: $answer" }
    $checks['order cancelled'] = (Say "foundry order cancel $($Matches[1])") -match 'cancelled'
    Say 'foundry order break -8 100 -6' | Out-Null
    $worked = Poll { -not (Block-At -8 100 -6 'minecraft:stone') } 600
    Ctl wait 100 | Out-Null
    $checks['cancelled block stays while the crew works'] = $checks['order cancelled'] -and $worked -and (Block-At -8 100 -8 'minecraft:stone')
} catch { Note "TOOLS522 cancel group FAIL: $_" }

# g: by look.
try {
    Cmd 'setblock 0 101 4 minecraft:stone' | Out-Null
    Go 0.5 100 1.5 0 0
    Ctl wait 10 | Out-Null
    Ctl look-at block 0 101 4 | Out-Null
    Ctl wait 5 | Out-Null
    $answer = Say 'foundry order break'
    $checks['order by look accepted'] = $answer -match 'Block order #'
    $checks['looked-at block broken'] = Poll { -not (Block-At 0 101 4 'minecraft:stone') } 600
    Evidence-Shot '30-end'
    Note (Say 'foundry roster')
} catch { Note "TOOLS522 look group FAIL: $_" }

foreach ($k in $checks.Keys) { Note ("TOOLS522 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
