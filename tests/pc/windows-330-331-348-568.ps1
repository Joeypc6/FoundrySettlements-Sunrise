# Zone overlay (#330), butcher table (#331), corpse loot (#348) and research search and queue (#568), dot-sourced by the
# maintainer's game driver in -Mode scenario. Fresh flat-enough world, op player, 1280x720 window (the clicks by position
# assume 640x360 GUI pixels). At most 10 minutes. PASS/FAIL lines cover what the server or the game answers; a press the
# server merely accepted is never a PASS by itself. The screenshots named `look-*` must be looked at: overlay layers,
# the zone and work-spot names, the always-shown overlay with every tool closed, the butcher rows (nearby stock, idle
# cooks) and every GUI scale. No sound is played here.

$evidence = Join-Path $PSScriptRoot '../evidence/windows-330'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# The answer to a press, a refusal included: what it did is checked separately.
function Press([string] $button, [int] $nth = 0) {
    $answer = try { Say "foundry debug press $button $nth" } catch { "$_" }
    Note "press $button ${nth}: $answer"
    Ctl wait 20 | Out-Null
    $answer
}
function No-Button([string] $answer, [string] $button) { $answer -match "has no $button button" }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Gui-Size { (Ctl ui | ConvertFrom-Json).gui_size -join 'x' }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
# A real mouse press on a drawn window, at GUI pixels of the 640x360 window.
function Click-At([int] $x, [int] $y) { Note "click $x $y"; Ctl click-at $x $y | Out-Null; Ctl wait 20 | Out-Null }
# Sleeps, not tick waits: the options screens pause the game.
function Close-All { foreach ($i in 1..6) { if ((Screen-Name) -eq 'playing') { return }; Ctl close | Out-Null; Ctl sleep 0.5 } }
function Open-At([int] $x, [int] $y, [int] $z) { Ctl interact $x $y $z | Out-Null; Ctl wait 20 | Out-Null }
function Inventory-Data { (Cmd 'data get entity @s Inventory').chat -join ' ' }
function Held([string] $id) { ([regex]::Matches((Inventory-Data), [regex]::Escape("`"$id`""))).Count }
function Stacks { ([regex]::Matches((Inventory-Data), 'Slot: \d+b')).Count }
function Chest-Data { (Cmd 'data get block -6 100 -6').chat -join ' ' }
# Throws when unreadable, so that two failed reads never compare as "unchanged".
function Bills {
    $answer = Say 'foundry debug bills'
    if ($answer -notmatch 'Butcher bills: meat \d+ limit \d+, hides \d+ target \d+, bones \d+ target \d+\.') { throw "Unreadable bills: $answer" }
    Note $Matches[0]
    $Matches[0]
}
function Widgets { @((Ctl ui | ConvertFrom-Json).widgets) }
function Click-Widget([string] $label) {
    $widget = Widgets | Where-Object { "$($_.label)" -like $label } | Select-Object -First 1
    if (-not $widget) { throw "No widget '$label': $((Widgets).label -join ', ')" }
    Ctl click $widget.id | Out-Null
    Ctl sleep 1
}
# Options > Mods > this mod > Config, then the "Always show zones" switch; returns its label before and after.
function Switch-Always-Show {
    Ctl options mods | Out-Null
    Ctl sleep 1
    $search = Widgets | Where-Object { $_.kind -eq 'field' } | Select-Object -First 1
    if (-not $search) { throw 'No search box on the Mods screen' }
    Ctl click $search.id | Out-Null
    Ctl type 'Foundry Settlements' | Out-Null
    Ctl sleep 1
    Click-Widget 'Config'
    $label = { "$((Widgets | Where-Object { "$($_.label)" -like 'Always show zones*' } | Select-Object -First 1).label)" }
    $before = & $label
    Click-Widget 'Always show zones*'
    $after = & $label
    Note "setting: '$before' -> '$after'"
    Close-All
    @($before, $after)
}
function Scale-Shots([string] $label) {
    foreach ($scale in 2, 3, 4) {
        Ctl options-set guiScale $scale | Out-Null
        Ctl wait 20 | Out-Null
        Note "$label scale ${scale}: $(Gui-Size)"
        Evidence-Shot "look-$label-scale$scale"
    }
    Ctl options-set guiScale 2 | Out-Null
    Ctl wait 10 | Out-Null
}
# A failure in one group is recorded and the others still run.
# WINDOWS_PART (e.g. "330,331") runs only those groups, for a run that would not fit ten minutes.
function Run-Group([string] $name, [scriptblock] $body) {
    if ($env:WINDOWS_PART -and $name -notin "$env:WINDOWS_PART".Split(',')) { return }
    try { & $body }
    catch {
        Note "group ${name}: $_"
        $checks["$name group ran to its end"] = $false
        try { Close-All } catch { Note "cleanup: $_" }
    }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Ctl options-set guiScale 2 | Out-Null
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104, 108) { Try-Cmd "fill -20 $y -20 20 $($y + 3) 20 minecraft:air" }
Try-Cmd 'fill -20 99 -20 20 99 20 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd 'setblock -6 100 -6 minecraft:chest' | Out-Null
Cmd 'item replace block -6 100 -6 container.0 with minecraft:bread 32' | Out-Null
Cmd 'item replace block -6 100 -6 container.1 with minecraft:leather 5' | Out-Null
Cmd 'item replace block -6 100 -6 container.2 with minecraft:bone 3' | Out-Null
Cmd 'setblock 0 100 4 foundry_settlements:butcher_table' | Out-Null
Cmd 'setblock 12 100 12 foundry_settlements:butcher_table' | Out-Null
Cmd 'setblock -2 100 -10 minecraft:smoker[facing=south]' | Out-Null

Go 0.5 100 0.5 0 0
Say 'foundry found WinTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -6 100 -6 -4 100 -4' | Out-Null
Say 'foundry zone farm 4 99 -6 8 99 -4' | Out-Null
Say 'foundry zone pasture -10 100 4 -6 100 8' | Out-Null
$zones = Say 'foundry zones'
Note $zones
$farm = if ($zones -match '#(\d+) Farm') { $Matches[1] } else { '' }
# The camp must have scanned the claim before it knows the tables.
Ctl wait 300 | Out-Null

# #330: rename by command and by clicking the zone, then the overlay with each thing that shows it.
Run-Group '330' {
    Note (Say "foundry debug rename $farm Barley")
    $list = Say 'foundry zones'
    Note $list
    $checks['330 a zone can be renamed'] = $list -match 'Farm \(Barley\)'
    Say 'foundry menu zones' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-330-zone-list-shows-Barley'
    Close-Screen
    Cmd 'setblock 0 107 -14 minecraft:glass' | Out-Null
    Go 0.5 108 -13.5 0 35
    Ctl wait 40 | Out-Null
    Evidence-Shot 'look-330-overlay-off'
    Say 'foundry menu build_3' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-330-build-window-storage'
    Press 'ZoneRename' | Out-Null
    Close-Screen
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-330-overlay-layers-zone-and-work-spot-names'
    # Selecting a zone by clicking it: aim inside the stockpile's box and left-click.
    Go -4.5 101 -8 0 30
    Ctl wait 20 | Out-Null
    Ctl look-at -4.5 100.5 -4.5 | Out-Null
    Ctl wait 10 | Out-Null
    # The zone looked into is outlined white.
    Evidence-Shot 'look-330-aimed-zone-outlined'
    Ctl mouse left click | Out-Null
    Ctl wait 20 | Out-Null
    $screen = Screen-Name
    Note "screen after the zone click: $screen"
    $checks['330 clicking a shown zone opens its name field'] = $screen -eq 'mod'
    Evidence-Shot 'look-330-rename-field'
    if ($screen -eq 'mod') {
        Ctl type Stores | Out-Null
        Ctl key enter tap | Out-Null
        Ctl wait 20 | Out-Null
    }
    $list = Say 'foundry zones'
    Note $list
    $checks['330 the typed name is saved'] = $list -match 'Stockpile \(Stores\)'
    Close-All
    Ctl mouse right click | Out-Null
    Ctl wait 10 | Out-Null
    Go 0.5 108 -13.5 0 35
    Ctl key b down | Out-Null
    Ctl wait 20 | Out-Null
    Close-Screen
    Evidence-Shot 'look-330-overlay-build-key'
    Ctl key b up | Out-Null
    Close-All
    $labels = Switch-Always-Show
    $checks['330 the always-show setting switches'] = $labels[0] -ne '' -and $labels[0] -ne $labels[1]
    Go 0.5 108 -13.5 0 35
    Ctl wait 40 | Out-Null
    Evidence-Shot 'look-330-overlay-setting-on-tools-closed'
    Switch-Always-Show | Out-Null
}

# #331: the server takes the table's clicks and keeps them, refuses them from afar, from outside the camp and for a
# table that is gone, and colonists butcher.
Run-Group '331' {
    Go 0.5 100 1.5 0 30
    Try-Cmd 'clear @s'
    Ctl select 9 | Out-Null
    foreach ($n in $names) { Say "foundry priority $n cook 0" | Out-Null }
    Open-At 0 100 4
    $ownWindow = (Screen-Name) -eq 'container'
    $checks['331 right-click opens the table window'] = $ownWindow
    Evidence-Shot 'look-331-idle-hint-and-nearby-stock'
    Note "bills before: $(Bills)"
    # The meat limit button by mouse; the stock bill sits below the scroll, so it is pressed by command.
    Click-At 443 233
    Press 'ButcherStockBill' 0 | Out-Null
    $checks['331 table clicks change the bills on the server'] = (Bills) -eq 'Butcher bills: meat 1 limit 32, hides 1 target 32, bones 0 target 32.'
    Close-Screen
    Open-At 0 100 4
    Evidence-Shot 'look-331-reopened-shows-limit-32'
    Click-At 443 233
    $kept = Bills
    $checks['331 a changed limit survives closing and reopening'] = $kept -eq 'Butcher bills: meat 1 limit 64, hides 1 target 32, bones 0 target 32.'

    $open = (Screen-Name) -eq 'container'
    Cmd 'tp @s 0.5 100 -16' | Out-Null
    Ctl wait 20 | Out-Null
    Note "window after walking away: $(Screen-Name)"
    Press 'ButcherBill' 1 | Out-Null
    $checks['331 a click from out of range is refused'] = $open -and (Bills) -eq $kept
    Close-All

    Go 12.5 100 10.5 0 30
    Open-At 12 100 12
    $open = (Screen-Name) -eq 'container'
    Cmd 'setblock 12 100 12 minecraft:air' | Out-Null
    Ctl wait 20 | Out-Null
    Note "window after the table went: $(Screen-Name)"
    Press 'ButcherBill' 1 | Out-Null
    $checks['331 a click after the table is gone is refused'] = $open -and (Bills) -eq $kept
    Close-All
    Cmd 'setblock 12 100 12 foundry_settlements:butcher_table' | Out-Null

    # Another owner's camp: the same right-click that opened the player's own table opens nothing.
    Cmd 'tp @s 300 101 300' | Out-Null
    Ctl wait 100 | Out-Null
    Try-Cmd 'fill 296 99 296 304 99 308 minecraft:stone'
    $rival = Say 'foundry debug colony Rival'
    Note $rival
    Cmd 'setblock 300 100 303 foundry_settlements:butcher_table' | Out-Null
    Go 300.5 100 301.5 0 30
    Ctl wait 300 | Out-Null
    Open-At 300 100 303
    Evidence-Shot 'look-331-rival-table-no-window'
    $checks['331 a player outside the camp gets no table window'] = $ownWindow -and $rival -match 'not a member' -and (Screen-Name) -eq 'playing'
    Close-All

    Go 0.5 100 1.5 0 30
    Ctl wait 40 | Out-Null
    Say "foundry priority $($names[0]) cook 1" | Out-Null
    Open-At 0 100 4
    Evidence-Shot 'look-331-one-assigned-cook'
    Close-Screen
    Say "foundry priority $($names[0]) cook 0" | Out-Null
    Say 'foundry config animal_death_down_percent 0' | Out-Null
    Say 'foundry config animal_low_health_down_percent 0' | Out-Null
    Cmd 'summon minecraft:cow 2 100 4 {NoAI:1b}' | Out-Null
    Cmd 'summon minecraft:cow 12 100 10 {NoAI:1b}' | Out-Null
    Ctl wait 20 | Out-Null
    Try-Cmd 'damage @e[type=minecraft:cow,limit=1,x=2,y=100,z=4,sort=nearest] 100 minecraft:mob_attack'
    Try-Cmd 'damage @e[type=minecraft:cow,limit=1,x=12,y=100,z=10,sort=nearest] 100 minecraft:mob_attack'
    Ctl wait 300 | Out-Null
    Open-At 0 100 4
    Scale-Shots '331-near-table-one-corpse'
    Close-Screen
    Go 12.5 100 9.5 0 30
    Open-At 12 100 12
    Evidence-Shot 'look-331-second-table-own-corpse'
    Close-Screen
    Say "foundry priority $($names[0]) cook 1" | Out-Null
    foreach ($poll in 1..60) {
        if ((Chest-Data).Contains('"minecraft:beef"')) { break }
        Ctl wait 40 | Out-Null
    }
    $checks['331 colonists butcher and store the meat'] = (Chest-Data).Contains('"minecraft:beef"')
    # The rows under the bills: hides, bones and what is stored near the table.
    Go 0.5 100 1.5 0 30
    Open-At 0 100 4
    foreach ($page in 1, 2) {
        Ctl scroll-at 320 200 -4 | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot "look-331-scrolled-$page"
    }
    Close-Screen
}

# #348: a dead colonist's body gives one thing, then the rest, each once, and is then empty.
Run-Group '348' {
    $victim = $names[2]
    # The other two stand far off and still: one in front of the body takes the click and opens its own sheet.
    foreach ($other in $names[0], $names[1]) {
        Cmd "data merge entity @e[type=foundry_settlements:colonist,name=$other,limit=1] {NoAI:1b}" | Out-Null
        Cmd "tp @e[type=foundry_settlements:colonist,name=$other,limit=1] -15 100 -15" | Out-Null
    }
    Go 0.5 100 1.5 0 30
    Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$victim,limit=1] weapon.mainhand with minecraft:iron_sword" | Out-Null
    Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$victim,limit=1] weapon.offhand with minecraft:shield" | Out-Null
    Cmd "tp @e[type=foundry_settlements:colonist,name=$victim,limit=1] 4 100 4" | Out-Null
    Cmd "kill @e[type=foundry_settlements:colonist,name=$victim,limit=1]" | Out-Null
    Ctl wait 100 | Out-Null
    $listed = Say 'foundry corpses'
    Note $listed
    if ($listed -notmatch "$victim \([^)]*\) at (-?\d+) (-?\d+) (-?\d+)") { throw "No body for ${victim}: $listed" }
    $body = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
    Try-Cmd 'clear @s'
    # An empty hand, before and after looting: a body does not open for a held stack.
    Ctl select 9 | Out-Null
    Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
    Open-At $body[0] $body[1] $body[2]
    Scale-Shots '348-loot'
    $checks['348 the player holds nothing before looting'] = (Stacks) -eq 0
    Click-At 456 213
    # Which thing is listed first is not assumed: the sword and the shield cannot both have moved with one stack.
    $checks['348 take one moves exactly one stack'] = (Stacks) -eq 1
    Evidence-Shot 'look-348-after-take-one'
    Close-Screen
    Open-At $body[0] $body[1] $body[2]
    Click-At 240 173
    $moved = Stacks
    $checks['348 take all moves the rest, each once'] = $moved -ge 2 -and (Held 'minecraft:iron_sword') -eq 1 -and (Held 'minecraft:shield') -eq 1
    Evidence-Shot 'look-348-after-take-all'
    # Only the body's window has Don't strip: "no Take button" proves nothing on any other window.
    $open = (Screen-Name) -eq 'container' -and (Press 'DontStrip') -match 'Pressed DontStrip'
    $again = Press 'CorpseTakeAll'
    $checks['348 an emptied body offers no second take all'] = $open -and (No-Button $again 'CorpseTakeAll')
    Close-Screen
    Open-At $body[0] $body[1] $body[2]
    $open = (Screen-Name) -eq 'container' -and (Press 'DontStrip') -match 'Pressed DontStrip'
    $one = Press 'CorpseTake' 0
    $all = Press 'CorpseTakeAll'
    Note (Inventory-Data)
    $checks['348 the reopened body is empty'] = $open -and (No-Button $one 'CorpseTake') -and (No-Button $all 'CorpseTakeAll') -and (Stacks) -eq $moved
    Evidence-Shot 'look-348-reopened-empty'
    Close-Screen
}

# #568: queue order, removal by the queue strip, search and Shift-click, and the window at every scale.
Run-Group '568' {
    Go 0.5 100 0.5 0 0
    Say 'foundry menu research' | Out-Null
    Ctl wait 20 | Out-Null
    Scale-Shots '568-research'
    Close-Screen
    Note (Say 'foundry debug queue metallurgy')
    Ctl wait 100 | Out-Null
    $status = Say 'foundry research'
    Note $status
    $checks['568 queuing a topic queues the one it needs first'] = $status -match '(?s)In the queue: Masonry.*In the queue: Metallurgy'
    Say 'foundry menu research' | Out-Null
    Ctl wait 20 | Out-Null
    Scale-Shots '568-queue-strip'
    $size = Gui-Size
    $checks['568 the window is 640x360 GUI pixels for the clicks'] = $size -match '^640(\.0)?x360(\.0)?$'
    # The second note of the strip at the window's top: Metallurgy.
    Ctl click-at 145 62 | Out-Null
    Ctl wait 100 | Out-Null
    $status = Say 'foundry research'
    Note $status
    $removed = $status -match 'In the queue: Masonry' -and $status -notmatch 'In the queue: Metallurgy'
    $checks['568 a click on the queue strip removes that topic only'] = $removed
    Evidence-Shot 'look-568-queue-after-removal'
    # Pan the map away, search, and Shift-click the card that Enter brought to the middle.
    # The drag starts between cards: a press on a card opens its detail panel over the search box.
    Ctl drag-at 178 125 578 225 | Out-Null
    Ctl wait 20 | Out-Null
    Ctl click-at 574 62 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot 'look-568-search-focused'
    Ctl type Metallurgy | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-568-search-fades-others'
    Ctl key enter tap | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-568-search-enter-jumps'
    Ctl key shift down | Out-Null
    Ctl click-at 335 190 | Out-Null
    Ctl key shift up | Out-Null
    Ctl wait 100 | Out-Null
    $status = Say 'foundry research'
    Note $status
    $checks['568 search finds the topic and Shift-click queues it'] = $removed -and $status -match 'In the queue: Metallurgy'
    Evidence-Shot 'look-568-after-shift-click'
    Close-All
    # A topic's note: its text keeps clear of the note's frame.
    Say 'foundry menu research' | Out-Null
    Ctl wait 20 | Out-Null
    Click-At 110 40
    Click-At 105 195
    Evidence-Shot 'look-568-detail-note'
    Close-All
}

foreach ($k in $checks.Keys) { Note ("WINDOWS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
