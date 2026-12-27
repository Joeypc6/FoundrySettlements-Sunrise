# Chest lids, villager trade and modded food (#337), dot-sourced by the maintainer's game driver in -Mode scenario, in a
# fresh superflat scratch world with an English locale. Barrel lids are read from the block state; sound is not checked.
# FOUNDRY_MODDED_FOOD names another mod's food item; without it that case is not run.
# FOUNDRY_PART=moves runs actions-moves-337.ps1 instead, deeds actions-deeds-337.ps1.

if ($env:FOUNDRY_PART -eq 'moves') { . (Join-Path $PSScriptRoot 'actions-moves-337.ps1'); return }
if ($env:FOUNDRY_PART -eq 'deeds') { . (Join-Path $PSScriptRoot 'actions-deeds-337.ps1'); return }

$evidence = Join-Path $PSScriptRoot '../evidence/actions'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Chest-Has([string] $item) { ((Cmd 'data get block 3 100 3 Items').chat -join ' ') -match "minecraft:$item`"" }
function Uses([string] $kind, [int] $offer) {
    # The game leaves out `uses` while it is 0 and `data get` then fails, so ask with Ctl.
    $text = (Ctl command "data get entity @e[type=minecraft:$kind,limit=1] Offers.Recipes[$offer].uses" | ConvertFrom-Json).chat -join ' '
    if ($text -match 'data:\s*(\d+)') { [int] $Matches[1] } else { 0 }
}
function Offer([string] $buy, [int] $pay, [string] $sell, [int] $get) {
    "{buy:{id:`"minecraft:$buy`",count:$pay},sell:{id:`"minecraft:$sell`",count:$get},maxUses:16,uses:0,priceMultiplier:0f}"
}
# A failing `execute if` is a failed command, so ask with Ctl: Cmd would throw.
function Passes([string] $c) { ((Ctl command $c | ConvertFrom-Json).chat -join ' ') -match 'Test passed' }
# Ticks until `done`, shooting the chest (up to six times) while a colonist stands beside it; false past the limit.
function Wait-Haul([string] $label, [scriptblock] $done, [int] $limit) {
    $shots = 0
    for ($spent = 0; $spent -lt $limit; $spent += 4) {
        if ($shots -lt 6 -and (Passes 'execute if entity @e[type=foundry_settlements:colonist,x=3,y=100,z=3,distance=..2.5]')) {
            $shots++
            Evidence-Shot "$label-$shots"
        }
        if (& $done) { Ctl wait 4 | Out-Null; Evidence-Shot "$label-after"; return $true }
        Ctl wait 4 | Out-Null
    }
    $false
}
# A guide page is chat text: every line of the language's page must arrive.
function Guide-In([string] $lang, [string] $page) {
    $keys = Get-Content -LiteralPath (Join-Path $PSScriptRoot "../../assets/foundry_settlements/lang/$lang.json") -Raw -Encoding UTF8 | ConvertFrom-Json
    $expected = @(0..4 | ForEach-Object { $keys."guide.foundry_settlements.$page.$_" })
    $mark = "mark-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    Cmd "say $mark" | Out-Null
    Ctl wait 5 | Out-Null
    Ctl chat "/foundry guide $page" | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot "07-guide-$page-$lang"
    $all = @((Ctl messages 60 | ConvertFrom-Json).chat)
    $since = @()
    foreach ($line in $all) { if ($line -match $mark) { break }; $since += $line }
    $missing = @($expected | Where-Object { $text = $_; -not $text -or -not @($since | Where-Object { $_.Contains($text) }).Count })
    Note "guide $page ${lang}: $($missing.Count) of $($expected.Count) lines missing"
    $all.Count -gt $since.Count -and $missing.Count -eq 0
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:grass_block'
Try-Cmd 'fill -16 100 -16 16 104 16 minecraft:air'
# Looking south-east, at the stockpile chest.
Go 1.0 100 1.0 -45 22
Say 'foundry found Lids' | Out-Null
Cmd 'setblock 3 100 3 minecraft:chest' | Out-Null
Say 'foundry zone stockpile 3 100 3 3 100 3' | Out-Null
# Some colonists are born unable to do plain labor, hauling among it: recruit until one can.
$name = $null
foreach ($i in 1..6) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $who = $Matches[1]
    if ((Say "foundry info $who") -notmatch 'Incapable of:[^|]*plain labor') { $name = $who; break }
}
if (-not $name) { throw 'No recruit can haul' }
Say "foundry needs $name 100 100" | Out-Null

Cmd 'summon minecraft:item -8 100 8 {Item:{id:"minecraft:cobblestone",count:16}}' | Out-Null
$checks['a colonist hauls into the chest'] = Wait-Haul '01-lid-open' { Chest-Has 'cobblestone' } 900
Ctl wait 40 | Out-Null
Evidence-Shot '02-lid-closed'

Cmd 'summon minecraft:item -8 100 -8 {Item:{id:"minecraft:dirt",count:16}}' | Out-Null
# Right-click the chest: without its screen open the case below would prove nothing.
Ctl interact 3 100 3 | Out-Null
Ctl wait 20 | Out-Null
$has = (Ctl screen | ConvertFrom-Json).screen -ne 'playing'
$checks['the player has the chest open'] = $has
$checks['a colonist hauls while a player has the chest open'] = $has -and (Wait-Haul '03-player-open' { Chest-Has 'dirt' } 900) -and (Ctl screen | ConvertFrom-Json).screen -ne 'playing'
Ctl close | Out-Null
Ctl wait 40 | Out-Null
Evidence-Shot '04-closed-after'

Say 'foundry config villages.vanilla true' | Out-Null
# The mod takes the setting over at the end of a tick: a villager summoned in the same one is still converted.
Ctl wait 10 | Out-Null
$farmer = "{NoAI:1b,PersistenceRequired:1b,VillagerData:{profession:`"minecraft:farmer`",level:2,type:`"minecraft:plains`"},Offers:{Recipes:[$(Offer emerald 1 bread 6),$(Offer wheat 20 emerald 1)]}}"
Cmd "summon minecraft:villager 9 100 0 $farmer" | Out-Null
Cmd "summon minecraft:wandering_trader -9 100 0 {NoAI:1b,Offers:{Recipes:[$(Offer emerald 1 glass 3)]}}" | Out-Null
Cmd 'item replace block 3 100 3 container.20 with minecraft:emerald 8' | Out-Null
Cmd 'item replace block 3 100 3 container.21 with minecraft:wheat 40' | Out-Null
Say 'foundry debug trade buy bread 6' | Out-Null
Say 'foundry debug trade sell wheat 20' | Out-Null
Say 'foundry debug trade buy glass 3' | Out-Null
for ($spent = 0; $spent -lt 2400 -and -not ((Chest-Has 'bread') -and (Chest-Has 'glass') -and (Uses villager 1) -gt 0); $spent += 100) { Ctl wait 100 | Out-Null }
Evidence-Shot '05-after-trade'
$checks['a colonist buys from the villager and the offer is used up'] = (Chest-Has 'bread') -and (Uses villager 0) -gt 0
$checks['a colonist sells the surplus to the villager'] = (Uses villager 1) -gt 0
$checks['a colonist buys from the wandering trader'] = (Chest-Has 'glass') -and (Uses wandering_trader 0) -gt 0

# A barrel shows its lid as a block state, so the server itself can be asked.
Cmd 'setblock 3 100 3 minecraft:barrel' | Out-Null
Go 1.0 100 1.0 -45 22
Cmd 'summon minecraft:item -8 100 0 {Item:{id:"minecraft:gravel",count:16}}' | Out-Null
$opened = $false
for ($spent = 0; $spent -lt 1200; $spent += 4) {
    if (Passes 'execute if block 3 100 3 minecraft:barrel[open=true]') { $opened = $true; break }
    Ctl wait 4 | Out-Null
}
if ($opened) { Evidence-Shot '06-barrel-open' }
$checks['a barrel lid opens while a colonist stores into it'] = $opened
Ctl wait 60 | Out-Null
$checks['the barrel lid closes again'] = $opened -and (Passes 'execute if block 3 100 3 minecraft:barrel[open=false]')
$checks['the colonist stored into the barrel'] = Chest-Has 'gravel'
Evidence-Shot '06-barrel-closed'

$food = $env:FOUNDRY_MODDED_FOOD
if ($food) {
    # Only the modded food in the stockpile, or the colonist may eat the bread bought above instead.
    Try-Cmd 'data merge block 3 100 3 {Items:[]}'
    Cmd "item replace block 3 100 3 container.13 with $food 1" | Out-Null
    Say "foundry needs $name 5 100" | Out-Null
    $gone = Wait-Haul '06-modded-food' { ((Cmd 'data get block 3 100 3 Items').chat -join ' ') -notmatch [regex]::Escape($food) } 900
    Ctl wait 100 | Out-Null
    $sheet = Say "foundry info $name"
    Note "after the meal: $sheet"
    $checks['a hungry colonist eats the modded food'] = $gone -and $sheet -match 'food (\d+)' -and [int] $Matches[1] -gt 5
    Ctl key t tap | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot '06-modded-food-sheet'
    Ctl close | Out-Null
} else {
    Note 'ACTIONS modded food NOT RUN: FOUNDRY_MODDED_FOOD is not set'
}

foreach ($lang in 'en_us', 'de_de', 'ar_sa', 'tr_tr') {
    Ctl options-set lang $lang | Out-Null
    Ctl wait 100 | Out-Null
    foreach ($page in 'pens', 'training') {
        $checks["the $page guide page in $lang"] = $false
        try { $checks["the $page guide page in $lang"] = Guide-In $lang $page } catch { Note "guide $page $lang stopped: $_" }
    }
}
Ctl options-set lang en_us | Out-Null

Note 'ACTIONS chest and shulker lids KNOWN ENGINE LIMIT: 206002f7 never sends their block event from a mod; not checked'
foreach ($k in $checks.Keys) { Note ("ACTIONS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
