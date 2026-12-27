# Medicine PC proof (#417 and #89, FEATURES rows NEW-MED1 to NEW-MED3). A flat world, at most 10 minutes; one
# CHECK PASS/FAIL line per check. Run: pc-driver.ps1 -Tree <worktree> -Scenario <worktree>\tests\pc\medicine-417.ps1

$evidence = Join-Path $PSScriptRoot '../evidence/medicine-417'
New-Item -ItemType Directory -Force $evidence | Out-Null
$store = '4 100 0'
# Tend quality of a doctor at skill 10, day light, standing patient, no Medicine research: 1.1 x potency x 0.75..1.25.
$ranges = @{ none = @(0.24, 0.42); herbal = @(0.49, 0.83); medicine = @(0.82, 1.30); advanced = @(1.31, 1.50) }
$items = @{ herbal = 'foundry_settlements:herbal_medicine'; medicine = 'foundry_settlements:medicine'; advanced = 'foundry_settlements:advanced_medicine' }

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# The camera stands three blocks north of the colonist, wherever it has walked; a shot it cannot frame is noted.
function Frame([string] $name) {
    try {
        $text = (Cmd "data get entity @e[tag=fs_$name,limit=1] Pos").chat -join ' '
        if ($text -notmatch '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { throw "No position: $text" }
        Go ([double] $Matches[1]) ([double] $Matches[2]) ([double] $Matches[3] - 3) 0 20
    } catch { Note "frame ${name}: $_" }
}
function Chest-Text { (Cmd "data get block $store").chat -join ' ' }
function Stored([string] $item) { (Chest-Text).Contains("`"$item`"") }
function Put([int] $slot, [string] $item) { Cmd "item replace block $store container.$slot with $item" | Out-Null }
function Wounds([string] $name) { (Cmd "foundry body list $name").chat -join ' | ' }
function Keep-Awake { foreach ($n in $script:names) { Say "foundry needs $n 100 100" | Out-Null } }
function Hit([string] $name) { Say "foundry body hit $name cut 6 torso" | Out-Null }
function Tended([string] $name, [int] $polls) {
    foreach ($poll in 1..$polls) {
        Ctl wait 20 | Out-Null
        $line = Wounds $name
        if ($line -match 'tended (\d+\.\d+)') { return [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture) }
        if ($poll % 10 -eq 0) { Keep-Awake }
    }
    -1.0
}
function In-Range([double] $q, [string] $tier) { $q -ge $ranges[$tier][0] -and $q -le $ranges[$tier][1] }
function Stock-Three { Put 0 $items.herbal; Put 1 $items.medicine; Put 2 $items.advanced }
function Clear-Chest { foreach ($slot in 0..26) { Try-Cmd "item replace block $store container.$slot with minecraft:air" } }
function Open-Window([string] $c) { Say $c | Out-Null; Ctl wait 30 | Out-Null }
function Close-Window { Ctl close | Out-Null; Ctl wait 20 | Out-Null }
function Press([string] $button) { Note (Say "foundry debug press $button"); Ctl wait 15 | Out-Null }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4 true', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null
foreach ($y in 100, 108) { Try-Cmd "fill -16 $y -16 20 $($y + 7) 16 minecraft:air" }
Try-Cmd 'fill -16 99 -16 20 99 16 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 100 0.5 0 0

Say 'foundry found MedTest' | Out-Null
# A backstory may refuse a kind of work (a Mercenary never doctors), so recruit until two can doctor, farm and smith.
function Takes([string] $name) {
    foreach ($work in 'doctor', 'farm', 'smith') {
        try { Cmd "foundry priority $name $work 1" | Out-Null } catch { Note "setup: $_"; return $false }
        Cmd "foundry priority $name $work 0" | Out-Null
    }
    $true
}
$names = @()
$able = @()
while ($names.Count -lt 5 -or $able.Count -lt 2) {
    if ($names.Count -ge 9) { throw "No two of $($names.Count) recruits can doctor, farm and smith" }
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "Recruit failed: $joined" }
    $name = $Matches[1]
    $names += $name
    # A recruit with the Night Owl trait sleeps all day.
    Say "foundry schedule $name day" | Out-Null
    if (Takes $name) { $able += $name }
}
$a, $e = $able[0], $able[1]
$b, $c, $d = @($names | Where-Object { $_ -ne $a -and $_ -ne $e })[0..2]
Note "doctor $a; patients $b $c $d; farmer and smith $e"
foreach ($n in $names) { Cmd "tag @e[type=foundry_settlements:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
Cmd "setblock $store minecraft:chest" | Out-Null
Say "foundry zone stockpile $store $store" | Out-Null
foreach ($n in $names) { Say "foundry priority $n doctor 0" | Out-Null }
Say "foundry priority $a doctor 1" | Out-Null
Say "foundry skill set $a doctor 10" | Out-Null
Say 'foundry medicine default colonist advanced' | Out-Null
Keep-Awake

# Part 1 (#417): one item of each tier, used up by one tending; better medicine tends better.
foreach ($tier in 'herbal', 'medicine', 'advanced') {
    Put 0 $items[$tier]
    Note "$tier before: $(Say 'foundry debug light')"
    Hit $b
    $q = Tended $b 60
    Note "$tier : $(Wounds $b)"
    Note "$tier after: $(Say 'foundry debug light')"
    Check "$tier tends inside its range (got $q)" (In-Range $q $tier)
    Check "$tier item is used up" (-not (Stored $items[$tier]))
    Frame $b
    Evidence-Shot "1-$tier"
    Say "foundry body heal $b" | Out-Null
}
Hit $b
$q = Tended $b 60
Check "no medicine left: bare hands at low quality (got $q)" (In-Range $q 'none')
Say "foundry body heal $b" | Out-Null

# Part 1b (#89, #416): the rule set on the Health tab. A rule that follows the default steps to "no care", then
# "no medicine", then "herbal": three presses, and only herbal may be used although all three lie there.
Open-Window "foundry menu $b health"
Evidence-Shot '1b-health-tab'
foreach ($press in 1..3) { Press 'MedicineRule' }
Evidence-Shot '1b-health-tab-herbal'
Close-Window
Stock-Three
Hit $b
$q = Tended $b 60
Note "picker: $(Wounds $b)"
# The doctor fills its pack from the chest, so what is left in it says nothing; the quality shows what was used.
Check "the Health tab's rule is what the doctor follows: herbal (got $q)" (In-Range $q 'herbal')
Say "foundry body heal $b" | Out-Null
Clear-Chest

# Part 1c (#89, #416): the colony default on the town hall's Orders page. From "no care" one press is "no medicine".
Say 'foundry medicine default colonist no_care' | Out-Null
Open-Window 'foundry menu zones'
Press 'MedicineDefault'
Evidence-Shot '1c-defaults-page'
Close-Window
Stock-Three
Hit $e
$q = Tended $e 60
Note "default: $(Wounds $e)"
Check "the Orders page's default reaches a colonist who follows it: bare hands (got $q)" (In-Range $q 'none')
Say "foundry body heal $e" | Out-Null
Say 'foundry medicine default colonist advanced' | Out-Null
Clear-Chest

# Part 2 (#89): three patients wounded alike, three rules. A doctor's pack goes before stock and may lack a tier,
# so a second doctor with an empty pack takes this turn: it packs one of each grade from the chest.
Say "foundry priority $a doctor 0" | Out-Null
Say "foundry skill set $e doctor 10" | Out-Null
Say "foundry priority $e doctor 1" | Out-Null
Say "foundry medicine $b no_medicine" | Out-Null
Say "foundry medicine $c herbal" | Out-Null
Say "foundry medicine $d advanced" | Out-Null
Put 0 $items.herbal
Put 1 $items.medicine
Put 2 $items.advanced
foreach ($n in $b, $c, $d) { Hit $n }
$qb = Tended $b 60
$qc = Tended $c 60
$qd = Tended $d 60
foreach ($n in $b, $c, $d) { Note "$n : $(Wounds $n)" }
Check "no_medicine rule: bare hands (got $qb)" (In-Range $qb 'none')
Check "herbal rule: herbal only (got $qc)" (In-Range $qc 'herbal')
Check "advanced rule: advanced (got $qd)" (In-Range $qd 'advanced')
Frame $d
Evidence-Shot '2-rules'
foreach ($n in $b, $c, $d) { Say "foundry body heal $n" | Out-Null }
Say "foundry priority $e doctor 0" | Out-Null
Say "foundry priority $a doctor 1" | Out-Null

Say "foundry medicine $b no_care" | Out-Null
Hit $b
$q = Tended $b 30
Check 'no_care rule: nobody tends' ($q -lt 0 -and (Wounds $b) -match 'untended')

# Part 3 (#89): the rule survives a save and reload.
Ctl pause | Out-Null
Ctl click-button 'Save and Quit' | Out-Null
Ctl wait-for screen title --timeout 120 | Out-Null
Ctl open $world | Out-Null
Ctl wait-for screen playing --timeout 120 | Out-Null
Ctl wait-ready | Out-Null
Ctl wait 100 | Out-Null
Keep-Awake
$q = Tended $b 30
Check 'no_care rule survives a reload' ($q -lt 0 -and (Wounds $b) -match 'untended')
Say "foundry body heal $b" | Out-Null
Clear-Chest
Stock-Three
Hit $c
$qc = Tended $c 60
Check "herbal rule survives a reload (got $qc)" (In-Range $qc 'herbal')
Say "foundry body heal $c" | Out-Null
# The pack goes before the chest, so a tend cannot show the advanced rule here; its Health tab does.
Open-Window "foundry menu $d health"
Evidence-Shot '3-advanced-after-reload'
Close-Window
Say "foundry medicine $b smart" | Out-Null

# Part 4 (#89): a Farmer 4 plants healing herbs and harvests herbal medicine.
# The platform floats: without a floor the water, and the harvest's drops with it, would fall out of reach.
Cmd 'fill 7 98 -6 13 98 -4 minecraft:stone' | Out-Null
Cmd 'fill 8 99 -5 12 99 -5 minecraft:water' | Out-Null
Cmd 'fill 8 99 -4 12 99 -3 minecraft:farmland' | Out-Null
Say "foundry skill set $e farm 4" | Out-Null
Say "foundry priority $e farm 1" | Out-Null
for ($slot = 3; $slot -lt 27; $slot++) { Try-Cmd "item replace block $store container.$slot with minecraft:air" }
Put 3 'minecraft:wooden_hoe'
Put 4 'foundry_settlements:healing_herb_seeds 16'
Say 'foundry zone farm 8 99 -4 12 99 -3' | Out-Null
$planted = @()
foreach ($poll in 1..60) {
    Ctl wait 20 | Out-Null
    $planted = @((Ctl blocks 8 100 -4 12 100 -3 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match 'healing_herb' })
    if ($planted.Count -ge 3) { break }
    if ($poll % 10 -eq 0) { Keep-Awake }
}
Check 'farmer 4 plants healing herbs' ($planted.Count -gt 0)
Go 10.5 100 -9 0 25
Evidence-Shot '4-herbs-planted'
foreach ($cell in $planted) { Try-Cmd "setblock $($cell[0]) $($cell[1]) $($cell[2]) foundry_settlements:healing_herb[age=7]" }
function Ripe-Left { @((Ctl blocks 8 100 -4 12 100 -3 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match 'healing_herb.*age=7' }).Count }
$ripe = -1
foreach ($poll in 1..45) {
    Ctl wait 20 | Out-Null
    $ripe = Ripe-Left
    if ($ripe -eq 0) { break }
    if ($poll % 10 -eq 0) { Keep-Awake }
}
Check "the farmer harvests the ripe herbs ($ripe of $($planted.Count) left)" ($ripe -eq 0)
# Off farm work the farmer puts the harvest away; it keeps one dose as its own pack.
Say "foundry priority $e farm 0" | Out-Null
foreach ($poll in 1..30) {
    Ctl wait 20 | Out-Null
    if (Stored $items.herbal) { break }
    if ($poll % 10 -eq 0) { Keep-Awake }
}
Note "after the harvest ($($planted.Count) ripe plants, one dose each): $(Chest-Text)"
Check 'ripe healing herbs become herbal medicine in stock' (Stored $items.herbal)

# Part 5 (#89): Medicine research and the fabrication bench make industrial medicine.
Say 'foundry learn medicine' | Out-Null
Cmd 'setblock -4 100 4 foundry_settlements:fabrication_bench' | Out-Null
foreach ($slot in 0..26) { Try-Cmd "item replace block $store container.$slot with minecraft:air" }
Put 5 'foundry_settlements:herbal_medicine'
Put 6 'foundry_settlements:cloth_bolt'
Put 7 'minecraft:glowstone_dust'
Say "foundry skill set $e smith 4" | Out-Null
Say "foundry priority $e smith 1" | Out-Null
Ctl wait 200 | Out-Null
Note (Say 'foundry fabricate medicine 1')
foreach ($poll in 1..150) {
    Ctl wait 20 | Out-Null
    if (Stored $items.medicine) { break }
    if ($poll % 10 -eq 0) { Keep-Awake }
}
# The farmer may still carry a dose of its own, so the ingredients must be gone too.
Check 'the bench makes medicine' ((Stored $items.medicine) -and -not (Stored 'foundry_settlements:cloth_bolt') -and -not (Stored 'minecraft:glowstone_dust'))
Note (Chest-Text)
Go -3.5 100 1.5 0 30
Evidence-Shot '5-bench'

# The guide page and the icons.
Open-Window 'foundry guide medicine'
Evidence-Shot '6-guide'
Close-Window
$hot = @($items.herbal, $items.medicine, $items.advanced, 'foundry_settlements:healing_herb_seeds')
foreach ($slot in 0..3) { Try-Cmd "item replace entity @s hotbar.$slot with $($hot[$slot])" }
Go 0.5 100 0.5 0 0
Evidence-Shot '6-icons'
