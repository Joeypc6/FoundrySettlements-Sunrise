# #230: the raised stack sizes (75, and 99 for silver and gold) stay through a shift-click, a hopper and Save and Quit.
# It ends with the tutorial's lamp step beside a lamp nothing reaches (#667), for the picture of its hint.
$ns = 'foundry_settlements'
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { if ((Screen-Name) -ne 'playing') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
# The stack sizes of one item in a block's `Items` or a player's `Inventory`, largest first, as "75,5".
function Stacks([string] $target, [string] $item) {
    $said = (Cmd "data get $target").chat -join ' '
    $sizes = foreach ($entry in [regex]::Matches($said, "\{[^{}]*`"$item`"[^{}]*\}")) { if ($entry.Value -match 'count: (\d+)') { [int] $Matches[1] } }
    @($sizes | Sort-Object -Descending) -join ','
}
function Same([string] $label, [string] $got, [string] $want) { Check "$label (got '$got', wanted '$want')" ($got -eq $want) }

$filled = [ordered] @{ 'minecraft:oak_planks' = 75; 'minecraft:iron_ingot' = 75; "$ns`:silver" = 99; 'minecraft:gold_ingot' = 99 }
$shelf = 'block 0 100 0 Items'
$bin = 'block 3 99 0 Items'
$pack = 'entity @s Inventory'

Flat-Site
Go 0.5 100 -2.5 0 40
# Fails when there is nothing to clear.
if ((Cmd 'data get entity @s Inventory').chat -join ' ' -match 'id:') { Cmd 'clear @s' | Out-Null }
Cmd 'setblock 0 100 0 minecraft:chest' | Out-Null
$slot = 0
foreach ($item in $filled.Keys) { Cmd "item replace block 0 100 0 container.$slot with $item $($filled[$item])" | Out-Null; $slot++ }
foreach ($item in $filled.Keys) { Same "the chest holds $item" (Stacks $shelf $item) "$($filled[$item])" }

# A shift-click takes the whole raised stack across.
Ctl interact 0 100 0 | Out-Null
Ctl wait 15 | Out-Null
Shot 'chest'
Ctl click-slot 300 shift | Out-Null
Ctl wait 15 | Out-Null
Close-Screen
Same 'a shift-click moves 75 planks into the inventory' (Stacks $pack 'minecraft:oak_planks') '75'
Same 'and leaves none behind' (Stacks $shelf 'minecraft:oak_planks') ''

# Given items pile up to the raised size.
Cmd 'give @s minecraft:copper_ingot 150' | Out-Null
Same 'two full stacks of copper' (Stacks $pack 'minecraft:copper_ingot') '75,75'

# A hopper, one item at a time, goes past 64.
Cmd 'setblock 3 99 0 minecraft:chest' | Out-Null
Cmd 'setblock 3 101 0 minecraft:chest' | Out-Null
Cmd 'item replace block 3 101 0 container.0 with minecraft:oak_log 40' | Out-Null
Cmd 'item replace block 3 101 0 container.1 with minecraft:oak_log 40' | Out-Null
Cmd 'setblock 3 100 0 minecraft:hopper[facing=down]' | Out-Null
Wait-Until { (Stacks $bin 'minecraft:oak_log') -eq '75,5' } 900 40 | Out-Null
Same 'the hopper fills a stack to 75' (Stacks $bin 'minecraft:oak_log') '75,5'

# Save and Quit and back: nothing is cut or lost.
Ctl pause | Out-Null
Ctl click-button 'Save and Quit' | Out-Null
Ctl wait-for screen title --timeout 60 | Out-Null
Ctl open $world | Out-Null
Ctl wait-ready 90 | Out-Null
Ctl wait 60 | Out-Null
foreach ($item in $filled.Keys | Where-Object { $_ -ne 'minecraft:oak_planks' }) { Same "after the reload the chest holds $item" (Stacks $shelf $item) "$($filled[$item])" }
Same 'after the reload the planks in the inventory' (Stacks $pack 'minecraft:oak_planks') '75'
Same 'after the reload the copper in the inventory' (Stacks $pack 'minecraft:copper_ingot') '75,75'
Same 'after the reload the logs below the hopper' (Stacks $bin 'minecraft:oak_log') '75,5'
Ctl interact 0 100 0 | Out-Null
Ctl wait 15 | Out-Null
Shot 'chest-after-reload'
Close-Screen

# The lamp step with a lamp that nothing reaches.
Cmd 'clear @s' | Out-Null
Go 0.5 100 -4.5 0 30
Say 'foundry found Lamp' | Out-Null
Cmd "give @s $ns`:electric_light 1" | Out-Null
Go -5.5 100 -2.5 0 40
Ctl place -6 100 0 --item "$ns`:electric_light" | Out-Null
Ctl wait 60 | Out-Null
$said = ''
for ($i = 0; $i -lt 60 -and $said -notmatch 'Tutorial: Connect a machine\.'; $i++) { $said = Say 'foundry tutorial skip' }
Check "the tutorial is at the lamp step" ($said -match 'Tutorial: Connect a machine\.')
Say 'foundry tutorial' | Out-Null
Ctl wait 20 | Out-Null
Shot 'lamp-hint'
Close-Screen
