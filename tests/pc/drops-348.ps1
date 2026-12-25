# What comes off a body lands in a live game (#348), run by pc-driver.ps1. $env:DROPS_PART:
#   live  (default, fresh flat world) burial shed, a hauler's strip and vanished remains; save and reload: nothing twice.
#   seed  run on a tree from BEFORE the fix (fresh flat world): a strip leaves the gear stuck; the save is kept.
#   stuck run on the fixed tree with -World <seed run folder>\seed\<world>: the stuck gear comes out once.

$part = if ($env:DROPS_PART) { $env:DROPS_PART } else { 'live' }
$evidence = Join-Path $PSScriptRoot '../evidence/drops-348'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
$grave = '-4 100 4'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { if (((Ctl screen) -join ' ') -notmatch '\bplaying\b') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Rejoin {
    foreach ($try in 1..3) { try { Close-Screen; Ctl pause | Out-Null; break } catch { if ($try -eq 3) { throw }; Ctl wait 20 | Out-Null } }
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
}
function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=$name,limit=1]" }
function Recruit([int] $count) {
    $names = @()
    foreach ($i in 1..$count) {
        if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
        $names += $Matches[1]
    }
    foreach ($n in $names) {
        Say "foundry schedule $n day" | Out-Null
        Say "foundry priority $n haul 0" | Out-Null
        Say "foundry priority $n doctor 0" | Out-Null
    }
    $names
}
# Item entities of one kind; a selector that matches none answers with a failure.
function Ground([string] $item) {
    try { $t = Text "execute if entity @e[type=minecraft:item,nbt={Item:{id:`"minecraft:$item`"}}]" } catch {
        if ("$_" -notmatch 'Test failed') { throw }
        return 0
    }
    if ($t -match 'count:\s*(\d+)') { [int] $Matches[1] } else { throw "Unread count: $t" }
}
# Every gear piece used here is unstackable, so each entry in a chest is one piece.
function In-Chest([string] $item) {
    try { $t = Text "data get block $chest Items" } catch { if ("$_" -notmatch 'not a block entity') { throw }; return 0 }
    [regex]::Matches($t, "id: `"minecraft:$item`"").Count
}
# A colonist puts on better armour and keeps a sword, so what it picked up may be worn or held.
function Worn([string] $name, [string] $item) {
    try { $t = Text "data get entity $(Selector $name) equipment" } catch { return 0 }
    [regex]::Matches($t, "id: `"minecraft:$item`"").Count
}
# Off the ground and in exactly one place: the chest, or the hauler's pack, hands or armour.
function Held-Once([string[]] $items, [string] $label) {
    $ok = $true
    foreach ($item in $items) {
        $g = Ground $item; $c = In-Chest $item; $p = In-Pack $hauler $item; $w = Worn $hauler $item; $u = On-Player $item
        Note "$label - $item`: ground $g, chest $c, pack $p, worn $w, player $u"
        if ($g -or $u -or ($c + $p + $w) -ne 1) { $ok = $false }
    }
    $ok
}
function None-Lying([string[]] $items) { @($items | Where-Object { (Ground $_) -gt 0 }).Count -eq 0 }
function In-Pack([string] $name, [string] $item) {
    $line = Text "foundry debug pack $name"
    if ($line -notmatch 'pack \[(.*)\]') { throw "No pack in: $line" }
    if ($Matches[1] -match "(^| )minecraft:$item=(\d+)") { [int] $Matches[2] } else { 0 }
}
function On-Player([string] $item) {
    try { $t = Text "clear @s minecraft:$item 0" } catch { return 0 }
    if ($t -match 'Found (\d+)') { [int] $Matches[1] } else { 0 }
}
# Everywhere a piece can be: "ground chest pack player".
function Where-Is([string] $item) { "$(Ground $item) $(In-Chest $item) $(In-Pack $hauler $item) $(On-Player $item)" }
function All-Are([string[]] $items, [string] $want, [string] $label) {
    $ok = $true
    foreach ($item in $items) {
        $got = Where-Is $item
        Note "$label - $item (ground chest pack player): $got, wanted $want"
        if ($got -ne $want) { $ok = $false }
    }
    $ok
}
function Owner-Of([string] $item) {
    try { Text "data get entity @e[type=minecraft:item,nbt={Item:{id:`"minecraft:$item`"}},limit=1] Item" } catch { "none ($_)" }
}
function Body-Of([string] $n) {
    if ((Say 'foundry corpses') -match "$n \((\w+)(, carried)?\) at (-?\d+) (-?\d+) (-?\d+)") { , @([int] $Matches[3], [int] $Matches[4], [int] $Matches[5]) }
}
function Corpse-Id([string] $n) {
    if ((Say 'foundry corpse list') -notmatch "Body (\d+): $n,") { throw "No corpse id for $n" }
    [int] $Matches[1]
}
function Die([string] $n, [string] $at, [hashtable] $gear) {
    foreach ($slot in $gear.Keys) { Cmd "item replace entity $(Selector $n) $slot with minecraft:$($gear[$slot])" | Out-Null }
    Cmd "tp $(Selector $n) $at" | Out-Null
    Ctl wait 20 | Out-Null
    Cmd "kill $(Selector $n)" | Out-Null
    if (-not (Wait-Until { $null -ne (Body-Of $n) } 200 10)) { throw "$n left no corpse" }
}
# The body's window: a low block shape, so the click names no face. From three blocks off: nearer, the player picks
# the gear up, and in creative a click with armour in hand puts a second copy on.
function Body-Window([string] $n, [string] $label) {
    $body = Body-Of $n
    if (-not $body) { throw "No body for $n" }
    try { Cmd 'clear @s' | Out-Null } catch { }
    Go ($body[0] + 0.5) $body[1] ($body[2] - 3) 0 30
    Ctl interact $body[0] $body[1] $body[2] | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    Close-Screen
}
function Chest-Shot([string] $label) {
    Go 4.5 100 2.5 0 40
    Ctl interact 4 100 4 up | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    Close-Screen
}
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; $checks["$name group ran to its end"] = $false }
    finally { try { Close-Screen } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }

if ($part -ne 'stuck') {
    Cmd 'tp @s 0 101 0' | Out-Null
    Ctl wait 40 | Out-Null
    Flat-Site
    Try-Cmd 'kill @e[type=minecraft:item]'
    Go 0.5 100 0.5 0 0
    Say 'foundry found DropTest' | Out-Null
    Say 'foundry learn outpost' | Out-Null
    Say 'foundry corpse stripping on' | Out-Null
}

if ($part -eq 'seed') {
    Run-Group 'seed' {
        $hauler, $victim = @(Recruit 2)
        Note "hauler $hauler, victim $victim"
        Cmd "setblock $chest minecraft:chest" | Out-Null
        Say "foundry zone stockpile $chest $chest" | Out-Null
        Die $victim '9 100 9' @{ 'weapon.mainhand' = 'iron_sword'; 'armor.chest' = 'iron_chestplate' }
        Say "foundry corpse dontstrip $(Corpse-Id $victim) off" | Out-Null
        Say "foundry priority $hauler haul 1" | Out-Null
        Ctl wait 800 | Out-Null
        Say "foundry priority $hauler haul 0" | Out-Null
        Body-Window $victim '01-seed-body-window'
        $body = Body-Of $victim
        Go ($body[0] + 0.5) $body[1] ($body[2] - 2.5) 0 30
        # A command strips whatever a body still wears, so "none near you" says the hauler's strip took it all.
        $checks['seed: the hauler took everything off the body'] = (Say 'foundry corpse strip') -match 'No corpse with gear'
        $checks['seed: the gear is nowhere (stuck)'] = All-Are @('iron_sword', 'iron_chestplate') '0 0 0 0' 'seed'
        Rejoin
        $checks['seed: still nowhere after a save and reload'] = All-Are @('iron_sword', 'iron_chestplate') '0 0 0 0' 'seed after reload'
        Close-Screen
        Ctl pause | Out-Null
        Ctl click-button 'Save and Quit' | Out-Null
        Ctl wait-for screen title --timeout 120 | Out-Null
        $keep = Join-Path (Split-Path $log) 'seed'
        New-Item -ItemType Directory -Force $keep | Out-Null
        Copy-Item -LiteralPath "$instance\saves\$world" (Join-Path $keep $world) -Recurse
        Set-Content (Join-Path $keep 'names.txt') "$hauler $victim" -Encoding ascii
        Note "save kept in $(Join-Path $keep $world)"
    }
}

if ($part -eq 'stuck') {
    $names = (Get-Content (Join-Path (Split-Path $drv.worldKind) 'names.txt') -Raw).Trim() -split ' '
    $hauler, $victim = $names
    Note "hauler $hauler, victim $victim, world $world"
    Run-Group 'stuck' {
        Go 9.5 101 6.5 0 35
        Ctl wait 100 | Out-Null
        $checks['stuck: gear from the old save lands, one of each'] = All-Are @('iron_sword', 'iron_chestplate') '1 0 0 0' 'first load'
        $owner = Owner-Of 'iron_chestplate'
        Note "chestplate on the ground: $owner"
        $checks['stuck: the chestplate names its owner'] = $owner -match $victim
        Evidence-Shot '10-stuck-gear-landed'
        Rejoin
        Go 9.5 101 6.5 0 35
        $checks['stuck: still one of each after a save and reload'] = All-Are @('iron_sword', 'iron_chestplate') '1 0 0 0' 'after reload'
        Evidence-Shot '11-stuck-gear-after-reload'
        Body-Window $victim '12-stuck-body-window'
        Say "foundry priority $hauler haul 1" | Out-Null
        $taken = Wait-Until { None-Lying @('iron_sword', 'iron_chestplate') } 2400 40
        Ctl wait 600 | Out-Null
        Say "foundry priority $hauler haul 0" | Out-Null
        $checks['stuck: the hauler takes each once'] = $taken -and (Held-Once @('iron_sword', 'iron_chestplate') 'taken')
        Rejoin
        $checks['stuck: nothing twice after another reload'] = Held-Once @('iron_sword', 'iron_chestplate') 'taken after reload'
        Chest-Shot '13-stuck-chest'
        Go 0.5 101 -2.5 0 25
        Cmd "tp $(Selector $hauler) 0.5 100 1.5 180 0" | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '14-stuck-hauler'
    }
}

if ($part -eq 'live') {
    $hauler, $buried, $stripped, $rotted = @(Recruit 4)
    Note "hauler $hauler, buried $buried, stripped $stripped, rotted $rotted"
    $all = 'golden_helmet', 'iron_sword', 'iron_chestplate', 'diamond_boots', 'stone_axe'

    Run-Group 'burial' {
        Cmd "setblock $grave foundry_settlements:grave" | Out-Null
        Die $buried '-8 100 8' @{ 'armor.head' = 'golden_helmet' }
        Go 0.5 101 -6.5 0 25
        Say "foundry priority $hauler haul 1" | Out-Null
        $done = Wait-Until { $null -eq (Body-Of $buried) } 2400 40
        Say "foundry priority $hauler haul 0" | Out-Null
        Ctl wait 60 | Out-Null
        $checks['burial: the body is laid to rest'] = $done
        $checks['burial: what it wore drops beside the grave, once'] = All-Are @('golden_helmet') '1 0 0 0' 'buried'
        $owner = Owner-Of 'golden_helmet'
        Note "helmet on the ground: $owner"
        $checks['burial: the helmet names its owner'] = $owner -match $buried
        Go -3.5 101 1.5 0 35
        Evidence-Shot '20-burial-drop'
    }

    Run-Group 'strip' {
        Die $stripped '9 100 9' @{ 'weapon.mainhand' = 'iron_sword'; 'armor.chest' = 'iron_chestplate' }
        Say "foundry corpse dontstrip $(Corpse-Id $stripped) off" | Out-Null
        Go 9.5 101 3.5 0 20
        Say "foundry priority $hauler haul 1" | Out-Null
        $done = Wait-Until { (Ground 'iron_sword') -ge 1 -and (Ground 'iron_chestplate') -ge 1 } 1600 20
        Say "foundry priority $hauler haul 0" | Out-Null
        $checks['strip: the hauler''s strip puts both on the ground'] = $done -and (All-Are @('iron_sword', 'iron_chestplate') '1 0 0 0' 'stripped')
        $owner = Owner-Of 'iron_chestplate'
        Note "chestplate on the ground: $owner"
        $checks['strip: the chestplate names its owner'] = $owner -match $stripped
        Go 9.5 101 6.5 0 35
        Evidence-Shot '30-strip-drop'
        Body-Window $stripped '31-stripped-body-window'
    }

    Run-Group 'vanished' {
        Die $rotted '-9 100 -9' @{ 'armor.feet' = 'diamond_boots'; 'weapon.mainhand' = 'stone_axe' }
        Go -8.5 101 -12.5 0 30
        Evidence-Shot '40-before-rot'
        $checks['vanished: nothing comes off a body left alone'] = All-Are @('diamond_boots', 'stone_axe') '0 0 0 0' 'before rot'
        Say 'foundry rot set 100000' | Out-Null
        $gone = Wait-Until { $null -eq (Body-Of $rotted) } 800 20
        Say 'foundry rot set 1' | Out-Null
        Ctl wait 60 | Out-Null
        $checks['vanished: the remains are gone'] = $gone
        $checks['vanished: what they wore and held is on the ground, once'] = All-Are @('diamond_boots', 'stone_axe') '1 0 0 0' 'vanished'
        $owner = Owner-Of 'diamond_boots'
        Note "boots on the ground: $owner"
        $checks['vanished: the boots name their owner'] = $owner -match $rotted
        Evidence-Shot '41-remains-gone'
    }

    Run-Group 'reload' {
        Go 0.5 101 -6.5 0 25
        Rejoin
        $checks['reload: all five pieces still lie there once each'] = All-Are $all '1 0 0 0' 'after reload'
        Go 9.5 101 6.5 0 35
        Evidence-Shot '50-after-reload'
        Cmd "setblock $chest minecraft:chest" | Out-Null
        Say "foundry zone stockpile $chest $chest" | Out-Null
        Say "foundry needs $hauler 100 100" | Out-Null
        Say "foundry priority $hauler haul 1" | Out-Null
        $taken = Wait-Until { None-Lying $all } 3600 100
        Ctl wait 600 | Out-Null
        Say "foundry priority $hauler haul 0" | Out-Null
        $checks['reload: the hauler takes all five, once each'] = $taken -and (Held-Once $all 'taken')
        Rejoin
        $checks['reload: nothing twice after taking and reloading'] = Held-Once $all 'taken after reload'
        Chest-Shot '51-chest'
        Go 0.5 101 -2.5 0 25
        Cmd "tp $(Selector $hauler) 0.5 100 1.5 180 0" | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '52-hauler'
    }
}

foreach ($k in $checks.Keys) { Note ("DROPS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
