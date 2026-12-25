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
# The requests window as the player sees it. Its rows are drawn, not widgets, so the pictures are judged by eye.
function Requests-Window([string] $label) {
    Say 'foundry menu requests' | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot $label
    Ctl close | Out-Null
}
function Take-Two([string] $label) {
    foreach ($i in 1..2) {
        if (-not (Open-Terminal $hub "$label-$i")) { Ctl wait 40 | Out-Null; if (-not (Open-Terminal $hub "$label-$i")) { throw 'The terminal opens no screen' } }
        Grid-Click
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
    }
}

# A cable cell may have no open side, and the flat world's floor is one layer over air: without ground under it the
# mod says "No safe way to lay cable" for every hut (s-supply-4 and -5).
Cmd 'fill -40 95 -16 40 98 40 minecraft:dirt' | Out-Null
function Chat-Now { @((Ctl messages 100 | ConvertFrom-Json).chat) }

Expect '1 the iron and coal go into the network before the smith stands', '2 taken out and put back again', '3 a hauler stores a drop into the network, not the chest', '4 the mod plans a cable run to the hut terminals'
$said = @()
try {
    Say 'foundry build medievaloak.networkhub1 0 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 40 | Out-Null
    $hub = Terminal-In 0 0
    if (-not $hub) { throw 'The hub has no terminal' }
    Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
    Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
    $drive = Find-Drive
    Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
    Ctl wait 100 | Out-Null
    Cmd 'setblock 8 100 -8 minecraft:chest' | Out-Null
    Say 'foundry zone stockpile 7 100 -9 9 100 -7' | Out-Null

    # Before the smith exists: a request once withdrawn is not raised again for 2400 ticks.
    Put-In $hub 'minecraft:iron_ingot' 4 '40-iron-in'
    Put-In $hub 'minecraft:coal' 4 '41-coal-in'
    $checks['1 the iron and coal go into the network before the smith stands'] = (In-Net 'minecraft:iron_ingot') -eq 4 -and (In-Net 'minecraft:coal') -eq 4 -and (In-Chest 'minecraft:iron_ingot') -eq 0
    Say 'foundry grant hittingiron' | Out-Null
    Say 'foundry build medievaloak.smith1 24 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 300 | Out-Null
    $said += Chat-Now
    Requests-Window '50-requests-stocked'
    Take-Two '42-take'
    $out = (In-Net 'minecraft:iron_ingot') -eq 0 -and (In-Net 'minecraft:coal') -eq 0
    Ctl wait 300 | Out-Null
    Requests-Window '51-requests-short'
    Put-In $hub 'minecraft:iron_ingot' 4 '43-iron-back'
    Put-In $hub 'minecraft:coal' 4 '44-coal-back'
    $checks['2 taken out and put back again'] = $out -and (In-Net 'minecraft:iron_ingot') -eq 4 -and (In-Net 'minecraft:coal') -eq 4
    Ctl wait 300 | Out-Null
    Requests-Window '52-requests-back'
    Note 'Judge by eye: 50 and 52 show no request; 51 lists Iron ingot x4 and Coal x4 from the smith.'

    # A drop on colony land goes to storage; the network comes before the chest.
    Say 'foundry build medievaloak.haul1 -24 100 0 0' | Out-Null
    Say 'foundry debug complete' | Out-Null
    Ctl wait 40 | Out-Null
    $haulT = Terminal-In -24 0
    if (-not $haulT) { throw 'The Hauler hut has no terminal' }
    # A worker stores through its own hut's terminal only; with no builder here the script lays that cable.
    Run-Cable $haulT $hub
    Ctl wait 100 | Out-Null
    $said += Chat-Now
    if (-not (On-Hub-Grid $haulT)) { throw 'The Hauler terminal is not on the hub grid' }
    Cmd 'tp @s 0 100 -12' | Out-Null
    Ctl wait 20 | Out-Null
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $hauler = $Matches[1]
    Say "foundry hire $hauler haul" | Out-Null
    Say "foundry needs $hauler 100 100" | Out-Null
    Cmd 'summon minecraft:item 6.5 100 -5.5 {Item:{id:"minecraft:oak_sapling",count:7}}' | Out-Null
    $stored = Sprint-Until { (In-Net 'minecraft:oak_sapling') -eq 7 } 3000
    Note "saplings: network $(In-Net 'minecraft:oak_sapling'), chest $(In-Chest 'minecraft:oak_sapling')"
    Say "foundry info $hauler" | Out-Null
    $checks['3 a hauler stores a drop into the network, not the chest'] = $stored -and (In-Chest 'minecraft:oak_sapling') -eq 0
    $said += Chat-Now
    $refused = @($said | Where-Object { $_ -match 'No safe way to lay cable' } | Sort-Object -Unique)
    $wanted = @($said | Where-Object { $_ -match 'builders need infrastructure cable' })
    Note "cable: refused [$($refused -join ' / ')], asked for cable $($wanted.Count -gt 0)"
    $checks['4 the mod plans a cable run to the hut terminals'] = $refused.Count -eq 0 -and $wanted.Count -gt 0
    if (-not (Open-Terminal $hub '60-terminal-sapling')) { Note 'no terminal screen for the last shot' }
} catch { Note "supply stopped: $_" }
