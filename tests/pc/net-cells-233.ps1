# Freezer cells and the normal cell's veto (#233): network-490.ps1 with FOUNDRY_PART=cells (AE2 installed).

# The {...} entries of the first list after `entity data` or `block data`, nested braces and strings skipped over.
function Nbt-Entries([string] $command) {
    $t = (Cmd $command).chat -join ' '
    $head = $t.IndexOf(' data: ')
    if ($head -lt 0) { throw "No data: $t" }
    $depth = 0; $from = -1; $quote = $null; $out = @()
    for ($i = $t.IndexOf('[', $head) + 1; $i -lt $t.Length; $i++) {
        $c = [string] $t[$i]
        if ($quote) { if ($c -eq '\') { $i++ } elseif ($c -eq $quote) { $quote = $null }; continue }
        if ($c -eq '"' -or $c -eq "'") { $quote = $c; continue }
        if ($c -eq '{') { if ($depth -eq 0) { $from = $i }; $depth++ }
        elseif ($c -eq '}') { $depth--; if ($depth -eq 0) { $out += $t.Substring($from, $i - $from + 1) } }
        elseif ($c -eq ']' -and $depth -eq 0) { break }
    }
    $out
}
# An entry without its nested compounds: its own id, count and Slot.
function Outer([string] $entry) {
    $depth = 0; $out = New-Object System.Text.StringBuilder
    foreach ($c in $entry.ToCharArray()) {
        if ($c -eq '{') { $depth++ } elseif ($c -eq '}') { $depth-- } elseif ($depth -eq 1) { [void] $out.Append($c) }
    }
    $out.ToString()
}
function Inventory {
    foreach ($entry in (Nbt-Entries 'data get entity @s Inventory')) {
        $top = Outer $entry
        if ($top -notmatch '\bid: "([^"]+)"') { continue }
        $id = $Matches[1]
        $count = if ($top -match '\bcount: (\d+)') { [int] $Matches[1] } else { 1 }
        $slot = if ($top -match '\bSlot: (\d+)b') { [int] $Matches[1] } else { -1 }
        [pscustomobject] @{ id = $id; count = $count; slot = $slot; text = $entry }
    }
}
function Held([string] $id) { @(Inventory | Where-Object { $_.id -eq $id }) }
# The rot (0..1) a stack carries: food, a body part (age in days of four) or a bagged body; 0 when fresh.
function Rot-Of($stack) {
    if (-not $stack) { throw 'No stack to read the rot of' }
    if ($stack.text -match 'foundry_settlements:spoil"?: \{[^{}]*?\brot: ([\d.E-]+)f') { return [double] $Matches[1] }
    if ($stack.text -match 'foundry_settlements:part"?: \{[^{}]*?\bage: ([\d.E-]+)f') { return [double] $Matches[1] / 4 }
    if ($stack.text -match 'foundry_settlements:bagged"?: \{[^{}]*?\brot: ([\d.E-]+)f') { return [double] $Matches[1] }
    0.0
}
function Token-Of($stack) { if ($stack.text -match '\btoken: "([0-9a-f]+)"') { $Matches[1] } else { throw "No token: $($stack.text)" } }
# The item ids the cell in drive slot `n` holds, sorted and joined.
function Cell-Keys([int] $n) {
    $entry = @(Nbt-Entries "data get block $($drive -join ' ') Items" | Where-Object { (Outer $_) -match "\bSlot: ${n}b" })[0]
    if (-not $entry) { throw "No cell in drive slot $n" }
    if ($entry -notmatch '\bk: \[([^\]]*)\]') { return '' }
    (@([regex]::Matches($Matches[1], '"([^"|]+)\|') | ForEach-Object { $_.Groups[1].Value } | Sort-Object) -join ',')
}
function Add-Cell([int] $n, [string] $id) {
    Cmd "item replace block $($drive -join ' ') container.$n with $id" | Out-Null
    Ctl wait 60 | Out-Null
}
# Puts the stack of hotbar slot `n` into the network from hotbar slot 0; a refused stack goes back.
function Insert([int] $n, [string] $label) {
    Cmd "item replace entity @s hotbar.0 from entity @s hotbar.$n" | Out-Null
    Cmd "item replace entity @s hotbar.$n with minecraft:air" | Out-Null
    $id = @(Inventory | Where-Object { $_.slot -eq 0 })[0].id
    if (-not $id) { throw "Nothing in hotbar.$n for $label" }
    if (-not (Open-Terminal $hub $label)) { Ctl wait 40 | Out-Null; if (-not (Open-Terminal $hub $label)) { throw "The terminal opens no screen for $label" } }
    Ctl click-slot 0 shift | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot "$label-after"
    Ctl close | Out-Null
    $left = @(Inventory | Where-Object { $_.slot -eq 0 })[0]
    if ($left) {
        Cmd "item replace entity @s hotbar.$n from entity @s hotbar.0" | Out-Null
        Cmd 'item replace entity @s hotbar.0 with minecraft:air' | Out-Null
    }
    Note "${label}: $id $(if ($left) { 'refused' } else { 'taken' })"
    $null -eq $left
}
function Game-Time { $text = (Cmd 'time query gametime').chat -join ' '; if ($text -notmatch '(\d+)\D*$') { throw "No game time: $text" }; [long] $Matches[1] }
# Puts a stack in hotbar slot `n` at 30 percent rot.
function Stale([int] $n, [string] $item, [int] $count) {
    Cmd "item replace entity @s hotbar.$n with $item $count" | Out-Null
    Ctl select ($n + 1) | Out-Null
    Ctl wait 5 | Out-Null
    Say 'foundry parts age 30' | Out-Null
}

Expect '1 a normal cell takes stone and refuses food, a body part and a body', '2 a food cell takes the food and nothing else', '3 an organ cell takes the body part and not the body', `
    '4 a corpse cell takes the body', '5 each cell holds only its own kind', '6 time passed for what the player holds', '7 nothing rotted in the cells', '8 taking out gives the same things back', '9 the bag lays the same body down'
try {
    Say 'foundry build medievaloak.networkhub1 0 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 40 | Out-Null
    $hub = Terminal-In 0 0
    if (-not $hub) { throw 'The hub has no terminal' }
    Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
    Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
    $drive = Find-Drive
    Add-Cell 0 'ae2:item_storage_cell_1k'

    # A body to bag: a recruit whose heart is destroyed.
    Cmd 'tp @s 0 100 -12' | Out-Null
    Ctl wait 20 | Out-Null
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $dead = $Matches[1]
    Say "foundry body hit $dead stab 100 heart" | Out-Null
    $corpse = $null
    if (-not (Wait-Until { (Say 'foundry corpses') -match "$dead \(\w+\) at (-?\d+) (-?\d+) (-?\d+)" } 200 10)) { throw "$dead left no corpse" }
    if ((Say 'foundry corpses') -notmatch "$dead \(\w+\) at (-?\d+) (-?\d+) (-?\d+)") { throw 'The corpse is gone' }
    $corpse = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
    Ctl wait 40 | Out-Null
    Try-Cmd 'clear @s'
    Cmd 'item replace entity @s hotbar.1 with foundry_settlements:body_bag' | Out-Null
    Go ($corpse[0] + 0.5) $corpse[1] ($corpse[2] - 0.8) 0 50
    Ctl close | Out-Null
    Ctl select 2 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot '60-corpse'
    Ctl interact $corpse[0] $corpse[1] $corpse[2] up | Out-Null
    Ctl wait 20 | Out-Null
    if (-not (Held 'foundry_settlements:bagged_body').Count) { throw 'The bag did not take the body' }
    Try-Cmd 'kill @e[type=minecraft:item]'

    Stale 2 'minecraft:bread' 8
    Stale 3 'foundry_settlements:part_heart' 1
    Cmd 'item replace entity @s hotbar.4 with minecraft:stone 3' | Out-Null
    # Controls the player keeps: they must rot while the others sit in the cells.
    Stale 6 'minecraft:cooked_beef' 5
    Stale 7 'foundry_settlements:part_liver' 1
    Ctl select 9 | Out-Null
    $before = @{
        bread = Rot-Of (Held 'minecraft:bread')[0]
        heart = Rot-Of (Held 'foundry_settlements:part_heart')[0]
        body = Rot-Of (Held 'foundry_settlements:bagged_body')[0]
        token = Token-Of (Held 'foundry_settlements:bagged_body')[0]
    }
    Note "before: bread rot $($before.bread), heart $($before.heart), $dead's body $($before.body)"

    # 1: only AE2's own cell in the drive.
    $stone = Insert 4 '61-normal-stone'
    $bread = Insert 2 '61-normal-bread'
    $heart = Insert 3 '61-normal-heart'
    $body = Insert 1 '61-normal-body'
    $checks['1 a normal cell takes stone and refuses food, a body part and a body'] = $stone -and -not $bread -and -not $heart -and -not $body -and (Cell-Keys 0) -eq 'minecraft:stone'

    # 2 to 4: one freezer cell more each time; what has no cell of its kind is still refused.
    Add-Cell 1 'foundry_settlements:food_storage_cell_1k'
    $heart = Insert 3 '62-food-heart'
    $body = Insert 1 '62-food-body'
    $bread = Insert 2 '62-food-bread'
    $checks['2 a food cell takes the food and nothing else'] = $bread -and -not $heart -and -not $body -and (Cell-Keys 1) -eq 'minecraft:bread'
    Add-Cell 2 'foundry_settlements:organ_storage_cell_1k'
    $body = Insert 1 '63-organ-body'
    $heart = Insert 3 '63-organ-heart'
    $checks['3 an organ cell takes the body part and not the body'] = $heart -and -not $body -and (Cell-Keys 2) -eq 'foundry_settlements:part_heart'
    Add-Cell 3 'foundry_settlements:corpse_storage_cell_1k'
    $body = Insert 1 '64-corpse-body'
    $checks['4 a corpse cell takes the body'] = $body -and (Cell-Keys 3) -eq 'foundry_settlements:bagged_body'
    $held = @(0..3 | ForEach-Object { Cell-Keys $_ })
    Note "cells 0 to 3 hold: $($held -join ' | ')"
    $checks['5 each cell holds only its own kind'] = ($held -join ' | ') -eq 'minecraft:stone | minecraft:bread | foundry_settlements:part_heart | foundry_settlements:bagged_body'
    if (-not (Open-Terminal $hub '70-all-in')) { throw 'The terminal opens no screen' }
    Ctl close | Out-Null
    Go ($drive[0] + 0.5) $drive[1] ($drive[2] - 1.5) 0 25
    Evidence-Shot '71-drive'

    # A game day passes.
    $beef = Rot-Of (Held 'minecraft:cooked_beef')[0]
    $liver = Rot-Of (Held 'foundry_settlements:part_liver')[0]
    $start = Game-Time
    # In pieces: the client cannot catch up with a whole day at once.
    foreach ($piece in 1..6) {
        $goal = (Game-Time) + 4000
        Cmd 'tick sprint 4000' | Out-Null
        while ((Game-Time) -lt $goal -and (Get-Date) -lt $deadline.AddSeconds(-90)) { Ctl wait 40 | Out-Null }
        Try-Cmd 'tick sprint stop'
        Catch-Up
    }
    $passed = (Game-Time) - $start
    Ctl wait 100 | Out-Null
    $beefNow = Rot-Of (Held 'minecraft:cooked_beef')[0]
    $liverNow = Rot-Of (Held 'foundry_settlements:part_liver')[0]
    Note "after $passed ticks, held: cooked beef $beef -> $beefNow, liver $liver -> $liverNow"
    $checks['6 time passed for what the player holds'] = $passed -ge 24000 -and $beefNow -ge $beef + 0.04 -and $liverNow -ge $liver + 0.04

    # Each click takes the first thing the terminal lists; closing puts it in the inventory.
    foreach ($i in 1..4) {
        if (-not (Open-Terminal $hub "80-take-$i")) { Ctl wait 40 | Out-Null; if (-not (Open-Terminal $hub "80-take-$i")) { throw 'The terminal opens no screen' } }
        Grid-Click
        $taken = Carried
        Note "took $($taken.count) $($taken.item)"
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
    }
    $b = (Held 'minecraft:bread')[0]; $h = (Held 'foundry_settlements:part_heart')[0]; $c = (Held 'foundry_settlements:bagged_body')[0]; $s = (Held 'minecraft:stone')[0]
    $after = @{ bread = Rot-Of $b; heart = Rot-Of $h; body = Rot-Of $c }
    Note "out: bread $($b.count) rot $($after.bread), heart $($h.count) rot $($after.heart), body rot $($after.body), stone $($s.count)"
    $checks['7 nothing rotted in the cells'] = $checks['6 time passed for what the player holds'] -and [math]::Abs($after.bread - $before.bread) -le 0.015 -and `
        [math]::Abs($after.heart - $before.heart) -le 0.015 -and [math]::Abs($after.body - $before.body) -le 0.015
    $checks['8 taking out gives the same things back'] = $b.count -eq 8 -and $h.count -eq 1 -and $c.count -eq 1 -and $s.count -eq 3 -and (Token-Of $c) -eq $before.token -and `
        -not (@(0..3 | ForEach-Object { Cell-Keys $_ }) -join '')
    Go ($hub[0] + 0.5) $hub[1] ($hub[2] - 3.5) 0 20
    Ctl select 9 | Out-Null
    Evidence-Shot '81-taken-out'

    # The bag from the cell still holds the same colonist.
    $slot = $c.slot
    if ($slot -ne 1) {
        $from = if ($slot -le 8) { "hotbar.$slot" } else { "inventory.$($slot - 9)" }
        Cmd "item replace entity @s hotbar.1 from entity @s $from" | Out-Null
        Cmd "item replace entity @s $from with minecraft:air" | Out-Null
    }
    Cmd 'fill 6 99 -14 8 99 -12 minecraft:stone' | Out-Null
    Go 7.5 100 -14.5 0 50
    Ctl close | Out-Null
    Ctl select 2 | Out-Null
    Ctl wait 10 | Out-Null
    Ctl interact 7 99 -13 up | Out-Null
    Ctl wait 60 | Out-Null
    Evidence-Shot '90-laid-down'
    $listed = Say 'foundry corpses'
    $checks['9 the bag lays the same body down'] = $listed -match "$dead \(\w+\) at 7 100 -13" -and (Held 'foundry_settlements:body_bag').Count -eq 1
} catch { Note "cells stopped: $_" }
