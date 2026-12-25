# Break and place orders (#522), run by pc-driver.ps1 with AE2 as an extra mod. Not scripted: under water, in the air, ranks. Speed is compared on ender
# chests (hardness 22.5): a nearly worn wooden pickaxe is the control, then the AE2 pickaxe. The wear read
# from the colonist's hand shows which tool dug.

$evidence = Join-Path $PSScriptRoot '../evidence/tools-522'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
foreach ($name in 'control: the wooden pickaxe dug both blocks and wore out', 'modded pickaxe available', 'area order accepted',
    'both blocks broken', 'dug at the modded tool speed', 'the modded pickaxe took two points of wear', 'block placed from stock',
    'carried pickaxe used, the diamond one stayed in stock', 'outside the claim refused', 'colony stock refused', 'order cancelled',
    'cancelled block stays while the crew works', 'order by look accepted', 'looked-at block broken',
    'control: Endermen took both blocks without an order', 'Endermen left every block with a break order',
    'copper pickaxe dug at its own speed', 'copper pickaxe took iron ore', 'mining fatigue slows the dig',
    'a broken building block is recorded for repair', 'no order into a cell awaiting repair',
    'a cell nothing can rebuild takes a place order', 'shears cut cobwebs far faster than a hand',
    'placed by look', 'placed by area', 'an area over 64 is refused', 'a changed block is left alone',
    'restricted zone refused', 'a cancelled place order returns the fetched block', 'replies name the block in English and German') { $checks[$name] = $false }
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
# A failing `execute if` is a failed command, so ask with Ctl.
function Passes([string] $c) { ((Ctl command $c | ConvertFrom-Json).chat -join ' ') -match 'Test passed' }
# A refused command makes Cmd throw, so a refusal is asked with Ctl.
function Ask([string] $c) { $text = (Ctl command $c | ConvertFrom-Json).chat -join ' | '; Note "/$c -> $text"; $text }
# The damage on `item`: in the colonist's hand, else on its stack in the chest (an idle colonist puts tools back).
function Tool-Damage([string] $item) {
    foreach ($try in 1..100) {
        $hand = Hand-Text
        if ($hand.Contains("`"$item`"")) { Note "$item in hand: $hand"; return (Wear $hand) }
        $data = Chest-Text
        $at = $data.IndexOf("id: `"$item`"")
        if ($at -ge 0) {
            $depth = 0
            for ($start = $at - 1; $start -ge 0; $start--) {
                if ($data[$start] -eq '}') { $depth++ } elseif ($data[$start] -eq '{') { if (-not $depth) { break }; $depth-- }
            }
            $depth = 0
            for ($end = $start + 1; $end -lt $data.Length; $end++) {
                if ($data[$end] -eq '{') { $depth++ } elseif ($data[$end] -eq '}') { if (-not $depth) { break }; $depth-- }
            }
            $entry = $data.Substring($start, $end - $start + 1)
            Note "$item in the chest: $entry"
            return (Wear $entry)
        }
        Ctl wait 10 | Out-Null
    }
    Note "$item is neither in hand nor in the chest"
    -1
}
function Damaged-Count {
    $report = Say 'foundry repair'
    if ($report -match 'no damaged blocks') { return 0 }
    if ($report -notmatch '(\d+) damaged blocks') { throw "No repair report: $report" }
    [int] $Matches[1]
}
function Order-Id([string] $answer) { if ($answer -notmatch '#(\d+)') { throw "No order number in: $answer" }; $Matches[1] }
function Cobble-In-Stock {
    $sum = 0
    foreach ($entry in [regex]::Matches((Chest-Text), '\{[^{}]*id: "minecraft:cobblestone"[^{}]*\}')) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
# Empty hands make `data get` fail, so only a positive read of this text is evidence.
function Hand-Text { try { (Cmd 'data get entity @e[type=foundry_settlements:colonist,limit=1] equipment.mainhand').chat -join ' ' } catch { Note "hand: $_"; '' } }
function Wear([string] $text) { if ($text -match 'minecraft:damage"?\s*:\s*(\d+)') { [int] $Matches[1] } else { 0 } }
function Poll([scriptblock] $done, [int] $limit) {
    # The client's copy of the world trails the server, so a fresh block is not there at once.
    Ctl wait 6 | Out-Null
    foreach ($try in 1..$limit) {
        if (& $done) { return $true }
        Ctl wait 2 | Out-Null
    }
    $false
}
# Orders two blocks at $z and $z+1 broken; gap is the ticks between the first and the second coming down.
function Dig-Pair([int] $z, [string] $block = 'minecraft:ender_chest', [scriptblock] $between = {}) {
    Cmd "fill -4 100 $z -4 100 $($z + 1) $block" | Out-Null
    Ctl wait 10 | Out-Null
    $answer = Say "foundry order break -4 100 $z -4 100 $($z + 1)"
    $mark = @{ first = $null }
    $done = Poll {
        $left = @(@($z, ($z + 1)) | Where-Object { Block-At -4 100 $_ $block }).Count
        if ($left -lt 2 -and $null -eq $mark.first) { $mark.first = Game-Tick; & $between | Out-Null }
        $left -eq 0
    } 900
    $gap = if ($done -and $null -ne $mark.first) { (Game-Tick) - $mark.first } else { -1 }
    [pscustomobject] @{ answer = $answer; done = $done; gap = $gap }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
# The floor comes first: a player sent into empty air falls and founds the colony far below.
Try-Cmd 'fill -10 100 -10 10 105 10 minecraft:air'
Cmd 'fill -10 99 -10 10 99 10 minecraft:grass_block' | Out-Null
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd "item replace block $chest container.1 with minecraft:cobblestone 4" | Out-Null

Say 'foundry found ToolTest' | Out-Null

# h: an Enderman may take a claim's block, but not one a break order waits for. A barrier pen holds four of them.
try {
    $ordered = @(@(-9, 4), @(-9, 6), @(-9, 8), @(-5, 4), @(-5, 6), @(-5, 8))
    $free = @(@(-7, 4), @(-7, 8))
    Try-Cmd 'difficulty easy'
    Cmd 'time set 18000' | Out-Null
    Cmd 'fill -10 99 3 -4 104 9 minecraft:barrier hollow' | Out-Null
    foreach ($c in @($ordered + $free)) { Cmd "setblock $($c[0]) 100 $($c[1]) minecraft:dirt" | Out-Null }
    $ids = @($ordered | ForEach-Object { Order-Id (Say "foundry order break $($_[0]) 100 $($_[1])") })
    foreach ($n in 1..4) { Cmd 'summon minecraft:enderman -6.5 100 6.5 {PersistenceRequired:1b}' | Out-Null }
    Cmd 'tick sprint 8000' | Out-Null
    $taken = $false
    for ($spent = 0; $spent -lt 6000 -and -not $taken; $spent += 100) {
        Ctl wait 100 | Out-Null
        $taken = @($free | Where-Object { Block-At $_[0] 100 $_[1] 'minecraft:dirt' }).Count -eq 0
    }
    # The two with free hands get more time at the ordered blocks.
    Ctl wait 600 | Out-Null
    Try-Cmd 'tick sprint stop'
    $left = @($ordered | Where-Object { Block-At $_[0] 100 $_[1] 'minecraft:dirt' }).Count
    Note "endermen: ordered blocks left $left of 6, both free blocks taken $taken"
    $checks['control: Endermen took both blocks without an order'] = $taken
    $checks['Endermen left every block with a break order'] = $taken -and $left -eq 6
    Go -6.5 100 0.5 0 20
    Evidence-Shot '00-endermen'
    foreach ($id in $ids) { Ask "foundry order cancel $id" | Out-Null }
} catch { Note "TOOLS522 enderman group FAIL: $_" }
Try-Cmd 'tick sprint stop'
Try-Cmd 'kill @e[type=minecraft:enderman]'
Try-Cmd 'fill -10 99 3 -4 104 9 minecraft:air'
Try-Cmd 'fill -10 99 3 -4 99 9 minecraft:grass_block'
Try-Cmd 'difficulty peaceful'
Try-Cmd 'time set 1000'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd 'tp @s 0 101 0' | Out-Null
# The two taken blocks are recorded for repair; forget them before the repair checks below.
Say 'foundry repair clear' | Out-Null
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

# a2: copper has its own speed, and is good enough for iron ore. Three uses: two chests and the ore.
try {
    Cmd "item replace block $chest container.0 with minecraft:copper_pickaxe[minecraft:damage=187]" | Out-Null
    $copper = Dig-Pair -4
    Note "copper pickaxe, ticks between blocks $($copper.gap)"
    $checks['copper pickaxe dug at its own speed'] = $copper.done -and $null -ne $wood -and $copper.gap -gt 0 -and $copper.gap -lt 0.65 * $wood.gap
    Cmd 'setblock -4 100 -4 minecraft:iron_ore' | Out-Null
    Note (Say 'foundry order break -4 100 -4')
    $broke = Poll { -not (Block-At -4 100 -4 'minecraft:iron_ore') } 600
    Ctl wait 100 | Out-Null
    $pack = Say "foundry debug pack $colonist"
    $got = (Passes 'execute if entity @e[type=minecraft:item,nbt={Item:{id:"minecraft:raw_iron"}}]') -or (Chest-Has 'minecraft:raw_iron') -or $pack -match 'raw_iron'
    Note "iron ore broken $broke, raw iron $got"
    $checks['copper pickaxe took iron ore'] = $broke -and $got -and $pack -match 'pack \[' -and $pack -notmatch 'copper_pickaxe'
} catch { Note "TOOLS522 copper group FAIL: $_" }

# b: the same two blocks with the modded pickaxe from stock.
$pickaxe = 'ae2:certus_quartz_pickaxe'
try {
    try { Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null } catch { Note "no AE2: $_" }
    $checks['modded pickaxe available'] = Chest-Has $pickaxe
    if (-not $checks['modded pickaxe available']) {
        $pickaxe = 'minecraft:iron_pickaxe'
        Cmd "item replace block $chest container.0 with $pickaxe" | Out-Null
    }
    # A diamond pickaxe reaches the stock after the first block: the second still takes the carried one.
    $fast = Dig-Pair 0 'minecraft:ender_chest' { Cmd "item replace block $chest container.5 with minecraft:diamond_pickaxe" }
    Note "modded: $pickaxe, ticks between blocks $($fast.gap)"
    $checks['area order accepted'] = $fast.answer -match '2 added, 0 skipped'
    $checks['both blocks broken'] = $fast.done
    # Speed 6 against 2 gives a third of the digging time; 0.65 leaves room for planning and walking.
    $checks['dug at the modded tool speed'] = $null -ne $wood -and $wood.gap -gt 0 -and $fast.gap -gt 0 -and $fast.gap -lt 0.65 * $wood.gap
    Ctl wait 10 | Out-Null
    Note (Say "foundry debug pack $colonist")
    $checks['the modded pickaxe took two points of wear'] = (Tool-Damage $pickaxe) -eq 2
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

# d: its own tool before a better one in stock, read from the modded pair above.
try {
    $checks['carried pickaxe used, the diamond one stayed in stock'] = $checks['the modded pickaxe took two points of wear'] -and
        (Chest-Has 'minecraft:diamond_pickaxe') -and (Tool-Damage 'minecraft:diamond_pickaxe') -eq 0
} catch { Note "TOOLS522 own-tool group FAIL: $_" }
Try-Cmd "item replace block $chest container.5 with minecraft:air"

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

# k: an effect on the colonist slows its digging, as it would a player's.
try {
    Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:mining_fatigue 600 0' | Out-Null
    $slow = Dig-Pair 6
    Note "mining fatigue: ticks between blocks $($slow.gap), without it $($fast.gap)"
    $checks['mining fatigue slows the dig'] = $slow.done -and $fast.gap -gt 0 -and $slow.gap -gt 1.8 * $fast.gap
} catch { Note "TOOLS522 effect group FAIL: $_" }
Try-Cmd 'effect clear @e[type=foundry_settlements:colonist]'

# l: by look and by area, the area limit, restricted zones, a changed target, a cancelled fetch, translated replies.
try {
    Cmd "item replace block $chest container.1 with minecraft:cobblestone 8" | Out-Null
    Go 0.5 100 -6.5 0 35
    Ctl wait 10 | Out-Null
    Ctl look-at block 0 99 -4 | Out-Null
    Ctl wait 5 | Out-Null
    $answer = Say 'foundry order place minecraft:cobblestone'
    Note "by look: $answer"
    $checks['placed by look'] = $answer -match 'Block order #' -and (Poll { Block-At 0 100 -4 'minecraft:cobblestone' } 600)
    $answer = Say 'foundry order place minecraft:cobblestone 4 100 -6 5 100 -6'
    Note "by area: $answer"
    $checks['placed by area'] = $answer -match '2 added, 0 skipped' -and
        (Poll { (Block-At 4 100 -6 'minecraft:cobblestone') -and (Block-At 5 100 -6 'minecraft:cobblestone') } 900)
    $answer = Ask 'foundry order break -4 100 -9 4 101 -4'
    $checks['an area over 64 is refused'] = $answer -match 'holds 108 blocks; the limit is 64'
    Cmd 'setblock 6 100 6 minecraft:stone' | Out-Null
    Say 'foundry order break 6 100 6' | Out-Null
    Cmd 'setblock 6 100 6 minecraft:dirt' | Out-Null
    Ctl wait 300 | Out-Null
    $checks['a changed block is left alone'] = Block-At 6 100 6 'minecraft:dirt'
    Say 'foundry zone restricted 6 100 -9 8 101 -7' | Out-Null
    Cmd 'setblock 7 100 -8 minecraft:stone' | Out-Null
    $answer = Ask 'foundry order break 7 100 -8'
    Note "restricted: $answer"
    $checks['restricted zone refused'] = $answer -match 'estricted' -and $answer -notmatch 'Block order #'
    $before = Cobble-In-Stock
    $answer = Say 'foundry order place minecraft:cobblestone -9 100 -9'
    $id = Order-Id $answer
    $fetched = Poll { (Cobble-In-Stock) -eq $before - 1 } 600
    Say "foundry order cancel $id" | Out-Null
    $back = $fetched -and (Poll { (Cobble-In-Stock) -eq $before } 600)
    Note "cancel: stock $before, fetched $fetched, returned $back"
    $checks['a cancelled place order returns the fetched block'] = $back -and -not (Block-At -9 100 -9 'minecraft:cobblestone')
    Cmd 'setblock 8 100 8 minecraft:stone' | Out-Null
    $english = Say 'foundry order break 8 100 8'
    Say "foundry order cancel $(Order-Id $english)" | Out-Null
    Ctl options-set lang de_de | Out-Null
    Ctl wait 100 | Out-Null
    $german = Say 'foundry order break 8 100 8'
    Evidence-Shot '40-reply-de_de'
    Say "foundry order cancel $(Order-Id $german)" | Out-Null
    Note "en: $english"
    Note "de: $german"
    $checks['replies name the block in English and German'] = $english -match 'break Stone ' -and $german -match 'Stein' -and
        "$english $german" -notmatch 'minecraft:'
    # Screenshots for the Arabic and Turkish speaker; no line judges them.
    foreach ($lang in 'ar_sa', 'tr_tr') {
        Ctl options-set lang $lang | Out-Null
        Ctl wait 100 | Out-Null
        $answer = Say 'foundry order break 8 100 8'
        Note "${lang}: $answer"
        Evidence-Shot "40-reply-$lang"
        Say "foundry order cancel $(Order-Id $answer)" | Out-Null
    }
} catch { Note "TOOLS522 order group FAIL: $_" }
Ctl options-set lang en_us | Out-Null
Ctl wait 100 | Out-Null

# i: a building block broken on order is damage to repair; one that nothing can rebuild leaves the cell free.
try {
    Cmd "item replace block $chest container.7 with minecraft:iron_axe" | Out-Null
    Cmd "item replace block $chest container.8 with minecraft:iron_pickaxe" | Out-Null
    Cmd 'fill 11 99 -14 38 99 14 minecraft:grass_block' | Out-Null
    Say 'foundry build medievaloak.build1 24 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 40 | Out-Null
    $read = (Ctl blocks 14 99 -10 34 103 10 | ConvertFrom-Json).blocks
    $solid = @{}
    foreach ($cell in $read) { if ($cell[3] -notmatch '^minecraft:(air|cave_air)$') { $solid["$($cell[0]) $($cell[1]) $($cell[2])"] = $true } }
    Note "build1 region: $($solid.Count) blocks, planks at y $(@($read | Where-Object { $_[3] -match '^minecraft:oak_planks' } | ForEach-Object { $_[1] } | Sort-Object -Unique) -join ',')"
    # A wall block in reach from the ground with an open side, nearest the stockpile first.
    $walls = @($read | Where-Object {
            $x = [int] $_[0]; $y = [int] $_[1]; $z = [int] $_[2]
            $_[3] -match '^minecraft:(oak_planks|cobblestone|oak_log)(\[|$)' -and $y -ge 100 -and $y -le 101 -and
            (-not $solid["$($x - 1) $y $z"] -or -not $solid["$($x + 1) $y $z"] -or -not $solid["$x $y $($z - 1)"] -or -not $solid["$x $y $($z + 1)"])
        } | Sort-Object { [int] $_[0] }, { [int] $_[2] }, { [int] $_[1] })
    if ($walls.Count -lt 2) { throw "Only $($walls.Count) open wall cells" }
    $a = "$($walls[0][0]) $($walls[0][1]) $($walls[0][2])"
    $b = "$($walls[1][0]) $($walls[1][1]) $($walls[1][2])"
    Note "wall cells: $a ($($walls[0][3])) and $b ($($walls[1][3]))"
    $clean = Damaged-Count
    Note (Say "foundry order break $a")
    $broke = Poll { Passes "execute if block $a minecraft:air" } 900
    Ctl wait 20 | Out-Null
    $count = Damaged-Count
    Note "damaged blocks: $clean before, $count after"
    $checks['a broken building block is recorded for repair'] = $broke -and $count -eq $clean + 1
    $answer = Ask "foundry order place minecraft:oak_planks $a"
    Note "into the lost cell: $answer"
    $checks['no order into a cell awaiting repair'] = $checks['a broken building block is recorded for repair'] -and
        $answer -match 'part of the colony' -and $answer -notmatch 'Block order #'
    Cmd "setblock $b minecraft:budding_amethyst" | Out-Null
    Note (Say "foundry order break $b")
    $broke = Poll { Passes "execute if block $b minecraft:air" } 900
    Ctl wait 20 | Out-Null
    $second = Damaged-Count
    Note "damaged blocks after the second: $second"
    $answer = Ask "foundry order place minecraft:oak_planks $b"
    Note "into the cell nothing rebuilds: $answer"
    $checks['a cell nothing can rebuild takes a place order'] = $broke -and $second -eq $count + 1 -and $answer -match 'Block order #'
    Evidence-Shot '50-repair'
} catch { Note "TOOLS522 repair group FAIL: $_" }

# j: shears on cobweb. By hand each would take 400 ticks.
try {
    Cmd "item replace block $chest container.6 with minecraft:shears" | Out-Null
    $webs = Dig-Pair -7 'minecraft:cobweb'
    Ctl wait 10 | Out-Null
    Note "shears: ticks between cobwebs $($webs.gap)"
    $checks['shears cut cobwebs far faster than a hand'] = $webs.done -and $webs.gap -ge 0 -and $webs.gap -lt 120 -and (Tool-Damage 'minecraft:shears') -eq 2
} catch { Note "TOOLS522 shears group FAIL: $_" }

foreach ($k in $checks.Keys) { Note ("TOOLS522 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
