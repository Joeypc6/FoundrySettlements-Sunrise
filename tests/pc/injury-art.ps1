# Injury looks (#219 to #224), dot-sourced by the maintainer's game driver as a scenario, in a fresh superflat scratch
# world with an English locale. PASS and FAIL lines compare what each body is drawn with; how it looks is judged on the
# screenshots, next to the composites docs/art/injury-219.png to injury-224.png. At most 10 minutes.

$evidence = Join-Path $PSScriptRoot '../evidence/injury-art'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$at = '0.5 100 3.5'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Gore([string] $word) { Ctl chat "/foundry_gore $word" | Out-Null; Ctl wait 10 | Out-Null }
function Looks { Say "foundry debug wound show $ada" }
function Hurt([string] $kind, [int] $amount, [string] $part) { Say "foundry body hit $ada $kind $amount $part" | Out-Null }
function Bleed([string] $line) { if ($line -match 'bleed (\d+)') { [int] $Matches[1] } else { -1 } }
function Marks([string] $line) { $line -replace '; bleed.*$' }
function Limp([string] $line) { if ($line -match 'limp (\d+)') { [int] $Matches[1] } else { -1 } }
# Healed, fed and back in front of the camera, facing it.
function Fresh([string[]] $clothes) {
    Say "foundry body heal $ada" | Out-Null
    Say "foundry needs $ada 100 100" | Out-Null
    Say "foundry dress $ada clear" | Out-Null
    foreach ($g in $clothes) { Say "foundry dress $ada $g" | Out-Null }
    Cmd "tp $sel $at 180 0" | Out-Null
}
function Both-Sides([string] $label) {
    Ctl wait 30 | Out-Null
    Go 0.5 100 1.2 0 15
    Evidence-Shot "$label-front"
    Go 0.5 100 5.8 180 15
    Evidence-Shot "$label-back"
}
# An animal of its own for each look, side on to the camera.
function Animal([string] $kind, [int] $x, [string] $label, [string[]] $wounds) {
    Cmd "summon minecraft:$kind $x.5 100 20.5 {NoAI:1b,PersistenceRequired:1b,Rotation:[90f,0f],Tags:[`"$label`"]}" | Out-Null
    Go "$x.5" 100 17.6 0 22
    foreach ($w in $wounds) { Say "foundry debug wound mob $w" | Out-Null }
    Ctl wait 45 | Out-Null
    Evidence-Shot $label
    Go "$x.5" 100 23.4 180 22
    Evidence-Shot "$label-other-side"
    $seen = Say 'foundry debug wound show'
    # The face, from ahead of the animal.
    Go ($x - 2.2) 100 20.5 -90 30
    Evidence-Shot "$label-face"
    $seen
}

Flat-Site
Try-Cmd 'fill -20 99 -4 20 99 30 minecraft:smooth_stone'
Go 0.5 100 0.5 0 15
Say 'foundry found Wounds' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$ada = $Matches[1]
# A tag, not the name: a downed colonist's name gets a suffix.
Cmd "tag @e[type=foundry_settlements:colonist,name=$ada,limit=1] add art" | Out-Null
$sel = '@e[type=foundry_settlements:colonist,tag=art,limit=1]'
Cmd "data merge entity $sel {NoAI:1b}" | Out-Null
# Else they bandage their own cuts before the picture is taken.
Say "foundry medicine $ada no_care" | Out-Null
Gore 'on'
$cloth = 'wool_shirt', 'wool_trousers'

# ART_PART=legs: a leg mark sits on the front, the back or the outer side, so only these four views show them all.
if ($env:ART_PART -eq 'legs') {
    function Four-Sides([string] $label) {
        Both-Sides $label
        Go -1.8 100 3.5 -90 15
        Evidence-Shot "$label-left"
        Go 2.8 100 3.5 90 15
        Evidence-Shot "$label-right"
    }
    foreach ($kind in 'cut', 'burn') {
        Fresh @()
        foreach ($p in 'left_leg', 'right_leg') { foreach ($n in 1..3) { Hurt $kind 2 $p } }
        if ($kind -eq 'cut') { Say "foundry body age $ada 4" | Out-Null }
        $line = Looks
        $word = @{ cut = 'Cut'; burn = 'Burn' }[$kind]
        $checks["both legs carry three $kind marks"] = ([regex]::Matches($line, "LeftLeg $word")).Count -eq 3 -and ([regex]::Matches($line, "RightLeg $word")).Count -eq 3
        Four-Sides "90-legs-$kind"
    }
    foreach ($k in $checks.Keys) { Note ("INJURY-ART $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
    $ok = -not ($checks.Values -contains $false)
    return
}

# Before.
Fresh @()
$checks['an unhurt body shows nothing'] = (Looks) -match 'marks -; bleed 0; limp 0; holds -'
Both-Sides '00-before'
Fresh $cloth
Both-Sides '01-before-clothed'

# #220: frostbite.
Fresh @()
foreach ($p in 'nose', 'left_ear', 'right_ear', 'left_hand', 'right_foot') { Hurt 'frostbite' 2 $p }
$line = Looks
$checks['#220 mild frost sits on nose, ear, hand and foot'] = @('Nose', 'LeftEar', 'RightEar', 'LeftHand', 'RightFoot' | Where-Object { $line -match "$_ Frostbite(,|;)" }).Count -eq 5
Both-Sides '10-frost-mild'
Fresh @()
foreach ($p in 'nose', 'left_ear', 'right_ear', 'left_hand', 'right_arm', 'right_foot') { Hurt 'frostbite' 7 $p }
$line = Looks
$checks['#220 severe frost is told apart'] = $line -match 'Nose Frostbite severe' -and $line -match 'LeftHand Frostbite severe'
Both-Sides '11-frost-severe'
Fresh @()
Hurt 'frostbite' 6 'left_finger'
$line = Marks (Looks)
$checks['#220 fingers alone'] = $line -match 'LeftFinger Frostbite severe' -and $line -notmatch 'LeftHand|LeftArm'
Both-Sides '12-frost-fingers'
Fresh @()
Hurt 'frostbite' 6 'right_toe'
$line = Marks (Looks)
$checks['#220 toes alone'] = $line -match 'RightToe Frostbite severe' -and $line -notmatch 'RightFoot|RightLeg'
Both-Sides '13-frost-toes'
Fresh @()
$checks['#220 healed frost is gone'] = (Looks) -match 'marks -'

# #224: bleeding, drops and spots, then the bandage. #221: the dry cuts it leaves.
Fresh @()
Hurt 'cut' 2 'left_arm'
$slow = Looks
Both-Sides '20-bleed-slow'
Hurt 'cut' 9 'torso'
Hurt 'cut' 8 'right_leg'
$fast = Looks
# A colonist bandages their own bleeding, so the first cut is read as it was made.
$checks['#224 the wounds that bleed are open'] = $slow -match 'LeftArm Bleeding' -and $fast -match 'Torso Bleeding severe' -and $fast -match 'RightLeg Bleeding'
$checks['#224 worse bleeding drips faster'] = (Bleed $slow) -gt 0 -and (Bleed $fast) -gt (Bleed $slow)
Ctl wait 60 | Out-Null
Go 0.5 100 1.2 0 40
Evidence-Shot '21-bleed-fast-ground'
Gore 'off'
Both-Sides '22-gore-off-bleeding'
Go 0.5 100 1.2 0 40
Evidence-Shot '23-gore-off-ground'
Gore 'on'
Ctl wait 40 | Out-Null
Go 0.5 100 1.2 0 40
Say "foundry debug wound tend $ada" | Out-Null
$line = Looks
$checks['#224 tended wounds stop bleeding and wear bandages'] = (Bleed $line) -eq 0 -and $line -match 'Torso \w+ severe tended'
Evidence-Shot '24-just-tended-ground'
Ctl wait 110 | Out-Null
Evidence-Shot '25-spots-gone'
Both-Sides '26-bandaged'

# #221: several cuts, skin and clothing.
Fresh @()
foreach ($n in 1..3) { Hurt 'cut' 2 'torso' }
Hurt 'cut' 6 'right_arm'
Hurt 'cut' 2 'left_leg'
# Small cuts clot in four hours and heal in six.
Say "foundry body age $ada 4" | Out-Null
$line = Looks
$checks['#221 each cut has its own mark'] = ([regex]::Matches($line, 'Torso Cut')).Count -eq 3
Both-Sides '30-cuts'
Gore 'off'
Both-Sides '30b-gore-off-cuts'
Gore 'on'
foreach ($g in $cloth) { Say "foundry dress $ada $g" | Out-Null }
Both-Sides '31-cuts-clothed'
Say "foundry debug wound scar $ada" | Out-Null
Say "foundry dress $ada clear" | Out-Null
$line = Looks
$checks['#221 healed cuts leave a scar'] = $line -match 'Torso Scar(,|;)' -and $line -notmatch 'Cut|Bleeding'
Both-Sides '32-scars'

# #221: a neck wound. The hand stays up until the walk has died away, so it is read standing still.
Fresh @()
Hurt 'cut' 6 'neck'
$checks['#221 a neck cut is listed on the neck'] = (Marks (Looks)) -match 'Neck (Cut|Bleeding)'
Ctl wait 240 | Out-Null
Both-Sides '33-neck-at-rest'

# #222: burns, skin and clothing, then their scars.
Fresh @()
foreach ($p in 'torso', 'left_arm', 'head') { Hurt 'burn' 2 $p }
$checks['#222 light burns'] = (Looks) -match 'Torso Burn(,|;)'
Both-Sides '40-burns-light'
Fresh @()
foreach ($p in 'torso', 'left_arm', 'right_leg') { Hurt 'burn' 9 $p }
$checks['#222 severe burns are told apart'] = (Looks) -match 'Torso Burn severe'
Both-Sides '41-burns-severe'
foreach ($g in $cloth) { Say "foundry dress $ada $g" | Out-Null }
Both-Sides '42-burns-clothed'
Gore 'off'
Both-Sides '43-gore-off-burns'
Gore 'on'
Say "foundry debug wound scar $ada" | Out-Null
Say "foundry dress $ada clear" | Out-Null
$checks['#222 healed burns leave a burn scar'] = (Looks) -match 'Torso Scar severe'
Both-Sides '44-burn-scars'

# #223: infection grows and is cured.
Fresh @()
Hurt 'burn' 4 'torso'
Say "foundry debug wound infect $ada 25" | Out-Null
$checks['#223 a young infection shows'] = (Looks) -match 'Torso Infection(,|;)'
Both-Sides '50-infection-mild'
Say "foundry debug wound infect $ada 80" | Out-Null
$checks['#223 a bad infection is told apart'] = (Looks) -match 'Torso Infection severe'
Both-Sides '51-infection-severe'
Gore 'off'
Both-Sides '53-gore-off-infection'
Gore 'on'
Say "foundry debug wound infect $ada 0" | Out-Null
$checks['#223 cured, the hue is gone'] = (Looks) -notmatch 'Infection'
Both-Sides '52-infection-cured'
Fresh @()
Hurt 'cut' 9 'torso'
Say "foundry debug wound infect $ada 80" | Out-Null
$checks['#223 an infected wound still bleeds'] = (Looks) -match 'Torso Bleeding severe' -and (Looks) -match 'Torso Infection severe'
Gore 'off'
Both-Sides '54-gore-off-infected-bleeding'
Gore 'on'

# #219: the hand on the wound. A body holds it only while it walks, so it walks to the camera, then away from it.
Cmd "data merge entity $sel {NoAI:0b}" | Out-Null
foreach ($case in @('head', 'Head'), @('neck', 'Neck'), @('torso', 'Belly'), @('left_arm', 'LeftArm'), @('right_arm', 'RightArm')) {
    Fresh $cloth
    Hurt 'stab' 4 $case[0]
    $checks["#219 a wounded $($case[0]) is held"] = (Looks) -match "holds $($case[1])"
    Go 0.5 100 4.5 0 15
    Cmd "tp $sel 0.5 100 9.5 180 0" | Out-Null
    Say "foundry move $ada 0 100 4" | Out-Null
    foreach ($n in 1..2) { Ctl wait 10 | Out-Null; Evidence-Shot "60-holds-$($case[0])-$n" }
    Go 0.5 100 1.2 0 15
    Cmd "tp $sel 0.5 100 3.5 0 0" | Out-Null
    Say "foundry move $ada 0 100 12" | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot "61-holds-$($case[0])-behind"
}
Go 0.5 100 2.6 0 15

# #219: the limp of a colonist.
Fresh @()
Hurt 'blunt' 14 'left_leg'
$checks['#219 a hurt leg limps'] = (Limp (Looks)) -gt 0
Go -1 100 1 0 12
Cmd "tp $sel -3 100 6" | Out-Null
Say "foundry move $ada 8 100 6" | Out-Null
foreach ($n in 1..4) { Ctl wait 8 | Out-Null; Evidence-Shot "62-limp-$n" }
Say "foundry release $ada" | Out-Null

# #219: bite and stab. Each blow gets a picture of its own; the flinch lasts a third of a second.
Fresh $cloth
Cmd "data merge entity $sel {NoAI:1b}" | Out-Null
Cmd 'summon minecraft:wolf 1.9 100 3.5 {NoAI:1b,Tags:["biter"],Rotation:[90f,0f]}' | Out-Null
Go 0.5 100 0.9 0 15
foreach ($n in 1..4) {
    Ctl wait 25 | Out-Null
    Cmd "damage $sel 2 minecraft:mob_attack by @e[tag=biter,limit=1]" | Out-Null
    Evidence-Shot "63-bite-$n"
}
$checks['#219 the wolf bit'] = (Say "foundry body list $ada") -match 'Bite'
Try-Cmd 'tp @e[tag=biter] 0 100 -25'
Cmd "tp $sel 0 100 -20" | Out-Null

# The four-legged animals: every look, both sides.
$checks['before: a sound cow shows nothing'] = (Animal 'cow' -18 '70-cow-before' @()) -match 'marks -; bleed 0; limp 0'
$line = Animal 'cow' -14 '71-cow-frost' @('frost head', 'frost nose', 'deep_frost front_left_leg', 'frost rear_right_foot', 'deep_frost torso')
$checks['#220 frost on a cow'] = $line -match 'nose Frost' -and $line -match 'front_left_leg Frost\w* severe'
$line = Animal 'cow' -10 '72-cow-cuts' @('cut torso', 'cut torso', 'deep_cut torso', 'cut front_right_leg', 'cut head')
$checks['#221 several cuts on a cow'] = ([regex]::Matches($line, 'torso Cut')).Count -ge 2
$line = Animal 'cow' -6 '73-cow-burns' @('burn torso', 'deep_burn rear_left_leg', 'burn head')
$checks['#222 burns on a cow'] = $line -match 'torso Burn' -and $line -match 'rear_left_leg Burn severe'
$line = Animal 'cow' -2 '74-cow-bleeding' @('bleed torso', 'bleed front_left_leg')
$checks['#224 a cow bleeds'] = (Bleed $line) -gt 0
Gore 'off'
Go -2.5 100 17.6 0 22
Evidence-Shot '75-cow-gore-off'
Gore 'on'
foreach ($p in 'torso', 'front_left_leg') { Say "foundry debug wound mob bandage $p" | Out-Null }
Ctl wait 45 | Out-Null
$checks['#224 a bandaged cow stops bleeding'] = (Bleed (Say 'foundry debug wound show')) -eq 0
Evidence-Shot '76-cow-bandaged'
$line = Animal 'cow' 2 '77-cow-scars' @('scar torso', 'burn_scar rear_left_leg')
$checks['scars on a cow'] = $line -match 'Scar'
$line = Animal 'cow' 6 '78-cow-lame' @('lame front_left_leg')
$checks['#219 a hurt leg makes a cow limp'] = (Limp $line) -gt 0
$line = Animal 'cow' 10 '78b-cow-neck' @('deep_cut neck')
$checks['#221 a neck cut on a cow'] = $line -match 'neck Cut'
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:wheat'
Go 14.5 100 16.5 60 15
Cmd 'data merge entity @e[tag=78-cow-lame,limit=1] {NoAI:0b}' | Out-Null
foreach ($n in 1..4) { Ctl wait 10 | Out-Null; Evidence-Shot "79-cow-limp-$n" }
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:air'

# Raiders: bites, stick blows to the legs, then the way they walk.
Try-Cmd 'difficulty easy'
Go 0.5 100 -8.5 0 15
Note (Say 'foundry debug raider barbarian melee')
$foe = '@e[tag=foundry_raid_probe,limit=1]'
Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}" | Out-Null
Cmd "tp $foe 0.5 100 -5.5 180 0" | Out-Null
Go 0.5 100 -7.8 0 15
Ctl wait 25 | Out-Null
Evidence-Shot '80-raider-before'
Try-Cmd "tp @e[tag=biter] 1.9 100 -5.5"
Cmd "attribute $foe minecraft:max_health base set 40" | Out-Null
Cmd "data merge entity $foe {Health:40f}" | Out-Null
# A real bite: the wolf is hurt in the raider's name and goes for it. `/damage` lends the hit no attacker to read.
Cmd 'data merge entity @e[tag=biter,limit=1] {NoAI:0b}' | Out-Null
Cmd "damage @e[tag=biter,limit=1] 1 minecraft:mob_attack by $foe" | Out-Null
$health = 40.0; $shots = 0
foreach ($n in 1..25) {
    Ctl wait 8 | Out-Null
    if ((Cmd "data get entity $foe Health").chat -join ' ' -match '(\d+(\.\d+)?)f') { $health = [double] $Matches[1] }
    if ($health -lt 40 -and $shots -lt 3) { $shots++; Evidence-Shot "81-raider-bitten-$shots" }
    if ($health -le 30) { break }
}
Note "raider health after the wolf: $health"
Cmd 'data merge entity @e[tag=biter,limit=1] {NoAI:1b}' | Out-Null
Try-Cmd 'tp @e[tag=biter] 0 100 -25'
Ctl wait 10 | Out-Null
$line = Say 'foundry debug wound show'
$checks['a raider shows its wounds'] = $health -lt 40 -and $line -match '(Bleeding|Cut)' -and (Bleed $line) -gt 0
Ctl wait 25 | Out-Null
Evidence-Shot '82-raider-wounds'
Go 3 100 -5.5 90 15
Evidence-Shot '82-raider-wounds-right-side'
Go 0.5 100 -3.2 180 15
Evidence-Shot '82-raider-wounds-back'
Go 0.5 100 -7.8 0 15
# A fresh raider for the limp, so no bite can have caused it.
Try-Cmd "kill $foe"
Ctl wait 25 | Out-Null
Note (Say 'foundry debug raider barbarian melee')
Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}" | Out-Null
Cmd "tp $foe 0.5 100 -5.5 180 0" | Out-Null
Ctl wait 25 | Out-Null
$checks['before: a fresh raider does not limp'] = (Limp (Say 'foundry debug wound show')) -eq 0
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:stick'
Go 0.5 100 -7.5 0 30
foreach ($n in 1..8) {
    Ctl look-at 0.39 100.45 -5.5 | Out-Null
    Ctl wait 3 | Out-Null
    Ctl attack | Out-Null
    Ctl wait 25 | Out-Null
    $line = Say 'foundry debug wound show'
    if ((Limp $line) -gt 0) { break }
}
$checks['#219 a raider with a hurt leg limps'] = (Limp $line) -gt 0
Cmd "tp $sel 12.5 100 -5.5" | Out-Null
Go 3 100 -11.5 0 10
Cmd "data merge entity $foe {NoAI:0b}" | Out-Null
foreach ($n in 1..4) { Ctl wait 10 | Out-Null; Evidence-Shot "83-raider-limp-$n" }
Try-Cmd "tp $foe 0 -200 0"
Try-Cmd 'difficulty peaceful'

foreach ($k in $checks.Keys) { Note ("INJURY-ART $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
