# A hut's keep-minimum and a hauler's delivery against the network (#233): network-490.ps1 with FOUNDRY_PART=supply.

function In-Chest([string] $item) {
    $data = (Cmd 'data get block 8 100 -8 Items').chat -join ' '
    $sum = 0
    foreach ($entry in [regex]::Matches($data, "\{[^{}]*id: `"$item`"[^{}]*\}")) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
# The requests window as the player sees it; its text is kept in the log.
function Requests-Window([string] $label) {
    Say 'foundry menu requests' | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot $label
    $text = "$(Ctl ui) $(Ctl narration)"
    Note "$label text: $text"
    Ctl close | Out-Null
    $text
}

Expect '1 no request while the network holds the minimum', '2 the smith asks once it is taken out', '3 the request is withdrawn when it is back', `
    '4 a hauler stores a drop into the network, not the chest'
try {
    Say 'foundry build medievaloak.networkhub1 0 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Say 'foundry grant technology/hittingiron' | Out-Null
    Say 'foundry build medievaloak.smith1 24 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 40 | Out-Null
    $hub = Terminal-In 0 0
    $smith = Terminal-In 24 0
    if (-not $hub -or -not $smith) { throw "Terminals: hub $hub, smith $smith" }
    Run-Cable $smith $hub
    Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
    Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
    $drive = Find-Drive
    Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
    Ctl wait 100 | Out-Null
    Cmd 'setblock 8 100 -8 minecraft:chest' | Out-Null
    Say 'foundry zone stockpile 7 100 -9 9 100 -7' | Out-Null

    Put-In $smith 'minecraft:iron_ingot' 4 '40-iron-in'
    Put-In $smith 'minecraft:coal' 4 '41-coal-in'
    if ((In-Net 'minecraft:iron_ingot') -ne 4 -or (In-Net 'minecraft:coal') -ne 4) { throw 'The iron and coal did not reach the network' }
    Ctl wait 200 | Out-Null
    $stocked = Requests-Window '50-requests-stocked'
    foreach ($i in 1..2) {
        if (-not (Open-Terminal $smith "42-take-$i")) { Ctl wait 40 | Out-Null; if (-not (Open-Terminal $smith "42-take-$i")) { throw 'The terminal opens no screen' } }
        Grid-Click
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
    }
    if ((In-Net 'minecraft:iron_ingot') -or (In-Net 'minecraft:coal')) { throw 'The iron and coal are still in the network' }
    Ctl wait 200 | Out-Null
    $short = Requests-Window '51-requests-short'
    Put-In $smith 'minecraft:iron_ingot' 4 '43-iron-back'
    Put-In $smith 'minecraft:coal' 4 '44-coal-back'
    Ctl wait 200 | Out-Null
    $back = Requests-Window '52-requests-back'
    $asks = { param($t) $t -match 'Iron Ingot x4' -and $t -match 'Coal x4' }
    $read = & $asks $short
    $checks['1 no request while the network holds the minimum'] = $read -and $stocked -notmatch 'Iron Ingot x|Coal x'
    $checks['2 the smith asks once it is taken out'] = $read
    $checks['3 the request is withdrawn when it is back'] = $read -and $back -notmatch 'Iron Ingot x|Coal x'

    # A drop on colony land goes to storage; the network comes before the chest.
    Cmd 'tp @s 0 100 -12' | Out-Null
    Ctl wait 20 | Out-Null
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $hauler = $Matches[1]
    Say "foundry hire $hauler haul" | Out-Null
    Say "foundry needs $hauler 100 100" | Out-Null
    Cmd 'summon minecraft:item 6.5 100 -5.5 {Item:{id:"minecraft:oak_sapling",count:7},PickupDelay:32767s}' | Out-Null
    $stored = Sprint-Until { (In-Net 'minecraft:oak_sapling') -eq 7 } 3000
    Note "saplings: network $(In-Net 'minecraft:oak_sapling'), chest $(In-Chest 'minecraft:oak_sapling')"
    Say "foundry info $hauler" | Out-Null
    $checks['4 a hauler stores a drop into the network, not the chest'] = $stored -and (In-Chest 'minecraft:oak_sapling') -eq 0
    if (-not (Open-Terminal $smith '60-terminal-sapling')) { Note 'no terminal screen for the last shot' }
} catch { Note "supply stopped: $_" }
