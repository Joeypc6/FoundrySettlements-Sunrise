# Jade cases (specs/integrations/jade.md), dot-sourced by the dedicated isolated Jade runner.
$instancePath = (Resolve-Path -LiteralPath $instance).Path
$marker = Join-Path $instancePath '.jade-proof-instance'
if (-not $jadeProofToken -or -not (Test-Path -LiteralPath $marker -PathType Leaf) -or
    [IO.File]::ReadAllText($marker) -cne $jadeProofToken) {
    throw 'The Jade scenario requires a fresh, dedicated instance before writing any profiles.'
}

$evidence = Join-Path (Split-Path -Parent $log) 'evidence/jade'
New-Item -ItemType Directory -Force $evidence | Out-Null
$narrateKey = 'key.keyboard.keypad.5'
$spot = @(0.5, 100.0, 8.5)
$checks = [ordered]@{}
$blocks = @{}

function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Sel([string] $n) { "@e[type=foundry_settlements:colonist,name=$n,limit=1]" }
function Gap($a, $b) { [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[1] - $b[1], 2) + [math]::Pow($a[2] - $b[2], 2)) }
function Looking { Ctl looking-at | ConvertFrom-Json }

# Jade's Narrate Target key says the box's text; the game keeps what its narrator was asked to say.
function Narrated { @((Ctl narration | ConvertFrom-Json).recent) }
function Read-Box {
    $before = (Narrated) -join "`n"
    Ctl key $narrateKey down | Out-Null
    try { Ctl wait 4 | Out-Null } finally { Ctl key $narrateKey up | Out-Null }
    Ctl wait 6 | Out-Null
    $after = Narrated
    if (($after -join "`n") -eq $before) { return '' }
    $after[-1]
}

# Looks away first, so the box and the server's lines are asked for anew.
function Hover([scriptblock] $aim, [string] $expect) {
    $text = ''
    foreach ($try in 1..3) {
        Ctl look 0 -90 | Out-Null
        Ctl wait 15 | Out-Null
        & $aim
        Ctl wait 40 | Out-Null
        $text = Read-Box
        if ($text -match $expect) { break }
    }
    Note "box: $text"
    $text
}

function Aim-Colonist([string] $n, [switch] $Stay) {
    if (-not $Stay) {
        # Isolate the target in the open before reading the nearest entity ID.
        try {
            Cmd "execute positioned 0.5 100 8.5 run tp @e[type=foundry_settlements:colonist,name=!$n,distance=..8] 14.5 100 8.5" | Out-Null
        } catch {
            if ("$_" -notmatch 'No entity was found') { throw }
        }
        Cmd "tp $(Sel $n) $($spot[0]) $($spot[1]) $($spot[2])" | Out-Null
    }
    foreach ($back in 1.8, 2.4, 1.3) {
        Go $spot[0] $spot[1] ($spot[2] + $back) 180 35
        $hit = (Ctl entities 8 foundry_settlements:colonist | ConvertFrom-Json).entities |
            Where-Object { (Gap $_.pos $spot) -lt 1 } |
            Sort-Object { Gap $_.pos $spot } | Select-Object -First 1
        if (-not $hit) { continue }
        Ctl look-at-entity $hit.id | Out-Null
        Ctl wait 4 | Out-Null
        $at = Looking
        if ($at.kind -eq 'entity' -and $at.entity.id -eq $hit.id) { return }
        if ($Stay) {
            # The prone hitbox is at floor height. Aim below the standing target point.
            Ctl look 180 ([math]::Round([math]::Atan2(1.35, $back) * 180 / [math]::PI, 2)) | Out-Null
            Ctl wait 4 | Out-Null
            $at = Looking
            if ($at.kind -eq 'entity' -and $at.entity.id -eq $hit.id) { return }
        }
    }
    throw "The crosshair never reached $n"
}

function Free-At([int] $x, [int] $y, [int] $z) { ((Block $x $y $z).block -match ':(cave_)?air\b') -and ((Block $x ($y + 1) $z).block -match ':(cave_)?air\b') }

function Aim-Block($pos) {
    if ($blocks.ContainsKey("$pos")) {
        $from = $blocks["$pos"]
        Go $from[0] $from[1] $from[2] 0 0
        Ctl look-at block $pos[0] $pos[1] $pos[2] | Out-Null
        return
    }
    foreach ($o in @(@(0, 0, 1), @(1, 0, 0), @(-1, 0, 0), @(0, 0, -1), @(0, 0, 2), @(2, 0, 0), @(-2, 0, 0), @(0, 0, -2), @(1, 0, 1), @(-1, 0, 1), @(1, 0, -1), @(-1, 0, -1), @(0, 1, 1), @(1, 1, 0), @(-1, 1, 0), @(0, 1, -1))) {
        $x = $pos[0] + $o[0]; $y = $pos[1] + $o[1]; $z = $pos[2] + $o[2]
        if (-not (Free-At $x $y $z)) { continue }
        Go ($x + 0.5) $y ($z + 0.5) 0 0
        Ctl look-at block $pos[0] $pos[1] $pos[2] | Out-Null
        Ctl wait 4 | Out-Null
        $at = Looking
        if ($at.kind -eq 'block' -and (@($at.block.pos) -join ' ') -eq ($pos -join ' ')) {
            $blocks["$pos"] = @(($x + 0.5), $y, ($z + 0.5))
            return
        }
    }
    throw "No spot to look at the block at $($pos -join ' ')"
}

# The lowest block of a kind inside a building's box (x0 x1 z0 z1).
function Block-In([string] $kind, [int[]] $box) {
    Ctl tp (($box[0] + $box[1]) / 2) 106 (($box[2] + $box[3]) / 2) | Out-Null
    Ctl wait-ready | Out-Null
    $found = @((Ctl find-block $kind 24 | ConvertFrom-Json).nearest | Where-Object { $_.pos[0] -ge $box[0] -and $_.pos[0] -le $box[1] -and $_.pos[2] -ge $box[2] -and $_.pos[2] -le $box[3] })
    if (-not $found) { throw "No $kind in box $($box -join ' ')" }
    $p = ($found | Sort-Object { $_.pos[1] } | Select-Object -First 1).pos
    Note "$kind at $($p -join ' ')"
    , @([int]$p[0], [int]$p[1], [int]$p[2])
}

function Jade-Profile([int] $n, [string] $off) {
    if ($off) { Set-Content "$instance/config/jade/profile-$n.json" "{`"$off`": `"false`"}" -Encoding ascii }
    Ctl chat "/jadec use_profile $n" | Out-Null
    Ctl wait 30 | Out-Null
    $m = Ctl messages 4
    if ($m -notmatch "Jade profile #$n") { throw "Jade did not switch to profile ${n}: $m" }
}

function Case([string] $name, [scriptblock] $body) {
    try { $checks[$name] = [bool](@(& $body)[-1]) } catch { Note "$name ERROR: $_ ($($_.InvocationInfo.PositionMessage))"; $checks[$name] = $false }
    Note ("JADE $name " + $(if ($checks[$name]) { 'PASS' } else { 'FAIL' }))
}

Flat-Site
Cmd 'effect give @s minecraft:instant_health 1 4 true' | Out-Null
Ctl options-set narrator 3 | Out-Null
$narrator = Ctl narration | ConvertFrom-Json
if ($narrator.status -ne 'system' -or -not $narrator.active) { throw "The narrator can't record Jade's box: $($narrator.status), active $($narrator.active)" }

Go 0.5 100 -3.5 0 5
Say 'foundry found Ashford' | Out-Null
Cmd 'setblock 8 100 40 minecraft:chest' | Out-Null
Say 'foundry zone stockpile 7 100 39 9 100 43' | Out-Null
foreach ($n in 1..4) { Say 'foundry recruit' | Out-Null }
foreach ($r in 'masonry', 'stamina', 'medicine') { Say "foundry learn $r" | Out-Null }
Finish-Hut 'medievaloak.doctor1' 0 100 30 0 -12 100 40 | Out-Null
Finish-Hut 'medievaloak.residence1' -22 100 -12 0 8 100 40 | Out-Null
Finish-Hut 'farm_hut' 20 100 -10 0 8 100 40 | Out-Null
Ctl wait 100 | Out-Null
Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:slowness 900 255 true' | Out-Null
Say 'foundry rooms' | Out-Null

$colonistLines = 'Level \d+ .+ of Ashford'

Case 'colonist' {
    $good = $false
    foreach ($try in 1..3) {
        $info = Say 'foundry info Ada'
        if ($info -notmatch 'Doing: ([^|]+)') { throw "No task in: $info" }
        $task = $Matches[1].Trim().TrimEnd('.')
        $t = Hover { Aim-Colonist 'Ada' } $colonistLines
        $good = ($t -match '\bAda\b') -and ($t -match $colonistLines) -and ($t -match [regex]::Escape($task)) -and ($t -match 'Food \d+, rest \d+') -and ($t -match '\b(miserable|unhappy|content|happy|joyful)\b') -and ($t -notmatch '(?i)nitwit')
        if ($good) { break }
        Note "task '$task' not matched yet"
    }
    Evidence-Shot 'colonist'
    $good
}

Case 'wounded_health' {
    Aim-Colonist 'Cora'
    Say 'foundry body hit Cora blunt 5 left_arm' | Out-Null
    try {
        $t = Hover { Aim-Colonist 'Cora' } 'Health (\d{1,2})%'
        Evidence-Shot 'colonist-wounded'
        ($t -match '\bCora\b') -and ($t -match 'Health \d{1,2}%') -and ($t -notmatch 'Downed|Nitwit')
    } finally { Say 'foundry body heal Cora' | Out-Null }
}

$hut = $null; $station = $null; $bed = $null
try {
    $hut = Block-In 'foundry_settlements:hut_doctor' @(-16, 16, 16, 44)
    $station = Block-In 'minecraft:composter' @(16, 24, -15, -5)
    $bed = Block-In 'foundry_settlements:single_bed' @(-30, -11, -20, -3)
} catch { Note "locating blocks: $_" }

Case 'hut_block' {
    $t = Hover { Aim-Block $hut } 'Hospital, level 1'
    Evidence-Shot 'hut-block'
    ($t -match 'Hospital, level 1') -and ($t -match '\d+ of \d+ workers')
}

Case 'workstation' {
    $t = Hover { Aim-Block $station } 'of Ashford, tier 1'
    Evidence-Shot 'workstation'
    ($t -match 'Farm of Ashford, tier 1') -and ($t -match '\d+ of \d+ workers')
}

Case 'room' {
    $t = Hover { Aim-Block $bed } 'Clean:'
    Evidence-Shot 'room'
    ($t -match 'Bedroom: .+\(-?\d+\)') -and ($t -match 'Beauty \S+ - Space \S+ - Clean: \S+')
}

Case 'toggle_colonist_off' {
    Jade-Profile 1 'plugin_foundry_settlements.colonist'
    try {
        $t = Hover { Aim-Colonist 'Ada' } '\bAda\b'
        Evidence-Shot 'toggle-colonist-off'
        $hidden = ($t -match '\bAda\b') -and ($t -notmatch $colonistLines) -and ($t -notmatch 'Food \d+') -and ($t -notmatch '(?i)nitwit')
    } finally { Jade-Profile 0 }
    $back = Hover { Aim-Colonist 'Ada' } $colonistLines
    $hidden -and ($back -match $colonistLines)
}

Case 'toggle_building_off' {
    Jade-Profile 1 'plugin_foundry_settlements.building'
    try {
        $h = Hover { Aim-Block $hut } 'Hospital'
        Evidence-Shot 'toggle-building-off-hut'
        $s = Hover { Aim-Block $station } 'Composter'
        Evidence-Shot 'toggle-building-off-station'
        $hidden = ($h -match 'Hospital') -and ($h -notmatch 'level \d|workers') -and ($s -match 'Composter') -and ($s -notmatch 'tier \d|workers')
    } finally { Jade-Profile 0 }
    $back = Hover { Aim-Block $hut } 'Hospital, level 1'
    $hidden -and ($back -match 'Hospital, level 1')
}

Case 'toggle_room_off' {
    Jade-Profile 1 'plugin_foundry_settlements.room'
    try {
        $t = Hover { Aim-Block $bed } 'Bed'
        Evidence-Shot 'toggle-room-off'
        $hidden = ($t -match 'Bed') -and ($t -notmatch 'Clean:|Beauty|Bedroom:')
    } finally { Jade-Profile 0 }
    $back = Hover { Aim-Block $bed } 'Clean:'
    $hidden -and ($back -match 'Clean:')
}

Case 'downed' {
    Aim-Colonist 'Bram'
    # The spine has 25 HP. A 24 HP bruise reduces Moving without starting bleeding.
    Say 'foundry body hit Bram blunt 24 spine' | Out-Null
    try {
        $down = 'Downed \(consciousness \d+%\)'
        $t = Hover { Aim-Colonist 'Bram' -Stay } $down
        Evidence-Shot 'colonist-downed'
        ($t -match '\bBram\b') -and ($t -match $down) -and ($t -notmatch 'Nitwit|Health \d+%')
    } finally { Say 'foundry body heal Bram' | Out-Null }
}

# Jade draws this custom screen itself. The vanilla button list is empty.
# The pinned driver uses a 1280x720 window at GUI scale 2.
$pluginSettingsPending = $false
try {
    Ctl chat '/jadec config' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'plugin-settings-home'
    Ctl click-at 380 180 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot 'plugin-settings-00'
    foreach ($page in 1..14) {
        Ctl scroll-at 320 180 -4 | Out-Null
        Ctl wait 5 | Out-Null
        Evidence-Shot ('plugin-settings-{0:00}' -f $page)
    }
    $pluginSettingsPending = $true
    Note 'JADE plugin_settings PENDING: verify Colonists, Buildings and Rooms under Foundry Settlements in the screenshots'
} catch {
    Note "JADE plugin_settings FAIL: $_"
    $checks['plugin_settings'] = $false
} finally {
    Ctl key esc tap | Out-Null
    Ctl wait 10 | Out-Null
    Ctl key esc tap | Out-Null
}

Ctl save | Out-Null
$automaticChecksPassed = -not ($checks.Values -contains $false)
$ok = $automaticChecksPassed -and -not $pluginSettingsPending
