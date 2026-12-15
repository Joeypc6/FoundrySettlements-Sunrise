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
$colonistIds = @{}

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
        try {
            $entityId = & $aim
            Ctl wait 40 | Out-Null
            if ($null -ne $entityId -and -not (Looking-At-Colonist $entityId)) {
                Aim-Tracked-Colonist $entityId @(0.9, 0.28, 0.45, 1.25) | Out-Null
                Ctl wait 12 | Out-Null
                if (-not (Looking-At-Colonist $entityId)) {
                    throw "Lost colonist entity $entityId while waiting for Jade"
                }
            }
        } catch {
            Note "hover attempt ${try}: $_"
            continue
        }
        $text = Read-Box
        if ($text -match $expect) { break }
    }
    Note "box: $text"
    $text
}

function Looking-At-Colonist([int] $id) {
    $at = Looking
    $at.kind -eq 'entity' -and $at.entity.id -eq $id
}

function Nearby-Colonists {
    (Ctl entities 48 foundry_settlements:colonist | ConvertFrom-Json).entities
}

function Aim-Colonist([string] $n, [switch] $Stay) {
    if (-not $Stay) {
        Go $spot[0] $spot[1] ($spot[2] + 2) 180 35
        try {
            Cmd "execute positioned 0.5 100 8.5 run tp @e[type=foundry_settlements:colonist,name=!$n,distance=..8] 14.5 100 8.5" | Out-Null
        } catch {
            if ("$_" -notmatch 'No entity was found') { throw }
        }
        Cmd "tp $(Sel $n) $($spot[0]) $($spot[1]) $($spot[2])" | Out-Null
        if (-not $colonistIds.ContainsKey($n)) {
            foreach ($sample in 1..4) {
                Ctl wait 2 | Out-Null
                $atSpot = @(Nearby-Colonists | Where-Object { (Gap $_.pos $spot) -lt 0.75 })
                if ($atSpot.Count -eq 1) {
                    $colonistIds[$n] = [int]$atSpot[0].id
                    break
                }
            }
        }
    }
    if (-not $colonistIds.ContainsKey($n)) { throw "No tracked entity ID for $n" }
    $heights = if ($Stay) { @(0.28, 0.45, 0.12, 0.65) } else { @(0.9, 1.25, 0.55) }
    Aim-Tracked-Colonist $colonistIds[$n] $heights
}

function Aim-Tracked-Colonist([int] $id, [double[]] $heights) {
    $target = Nearby-Colonists | Where-Object id -eq $id
    if (-not $target) { throw "Colonist entity $id is outside the tracked area" }
    if ($target.distance -gt 3.5) {
        $p = $target.pos
        Go $p[0] $p[1] ($p[2] + 2) 180 35
    }
    foreach ($height in $heights) {
        $target = Nearby-Colonists | Where-Object id -eq $id
        if (-not $target) { throw "Colonist entity $id is outside the tracked area" }
        $p = $target.pos
        Ctl look-at $p[0] ($p[1] + $height) $p[2] | Out-Null
        Ctl wait 2 | Out-Null
        if (Looking-At-Colonist $id) { return $id }
    }
    throw "The crosshair never reached colonist entity $id at $($p -join ' ')"
}

function Bedroom-Bed {
    # The completed residence has its two bed halves on this floor. Query the
    # loaded room volume directly so the result is independent of crosshair
    # position and the 16-nearest cap on find-block.
    Go -20.5 106 -11.5 0 0
    foreach ($attempt in 1..3) {
        $room = Ctl blocks -24 101 -17 -17 105 -8 | ConvertFrom-Json
        foreach ($block in $room.blocks) {
            if ($block[3] -match '^foundry_settlements:single_bed(?:\[|$)') {
                return , @([int]$block[0], [int]$block[1], [int]$block[2])
            }
        }
        Ctl wait 10 | Out-Null
    }
    throw 'The finished residence bedroom contains no visible Foundry single bed in its fixture volume.'
}

function Jade-Home-Midpoint([string] $screenshot) {
    $header = [IO.File]::ReadAllBytes($screenshot)
    if ($header.Length -lt 24 -or [Text.Encoding]::ASCII.GetString($header,12,4) -ne 'IHDR') {
        throw 'Jade Configuration screenshot lacks a PNG size header.'
    }
    $width = [uint32]($header[16] * 16777216 + $header[17] * 65536 + $header[18] * 256 + $header[19])
    $height = [uint32]($header[20] * 16777216 + $header[21] * 65536 + $header[22] * 256 + $header[23])
    # The dedicated runner sets guiScale:2; Jade lays its buttons out in GUI pixels.
    $scale = @(Get-Content -LiteralPath "$instance/options.txt" | Where-Object { $_ -eq 'guiScale:2' })
    if ($scale.Count -ne 1 -or $width -lt 640 -or $height -lt 480) {
        throw 'The screenshot and profile must support GUI scale 2.'
    }
    @([int][math]::Floor($width / 4), [int][math]::Floor($height / 4))
}

function Current-Task([string] $name) {
    $info = Say "foundry info $name"
    if ($info -notmatch 'Doing: ([^|]+)') { throw "No task in: $info" }
    $Matches[1].Trim().TrimEnd('.')
}

function Full-Colonist-Box([string] $text, [string[]] $tasks) {
    if ($text -notmatch '\bAda\b' -or $text -notmatch $colonistLines -or
        $text -notmatch 'Food \d+, rest \d+' -or $text -notmatch '\b(miserable|unhappy|content|happy|joyful)\b' -or
        $text -match '(?i)nitwit') { return $false }
    foreach ($task in $tasks) {
        if ($text -match ('(?:^|\. )' + [regex]::Escape($task) + '(?:\. |$)')) { return $true }
    }
    $false
}

function Free-At([int] $x, [int] $y, [int] $z) { ((Block $x $y $z).block -match ':(cave_)?air\b') -and ((Block $x ($y + 1) $z).block -match ':(cave_)?air\b') }

function Aim-Block($pos) {
    if ($blocks.ContainsKey("$pos")) {
        $from = $blocks["$pos"]
        Go $from[0] $from[1] $from[2] 0 0
        Ctl look-at block $pos[0] $pos[1] $pos[2] | Out-Null
        Ctl wait 4 | Out-Null
        $at = Looking
        if ($at.kind -eq 'block' -and (@($at.block.pos) -join ' ') -eq ($pos -join ' ')) { return }
        $blocks.Remove("$pos")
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

$jadeOptions = @(
    'plugin_foundry_settlements.colonist',
    'plugin_foundry_settlements.building',
    'plugin_foundry_settlements.room'
)
$jadeProfiles = @('', $jadeOptions[0], $jadeOptions[1], $jadeOptions[2])
$jadeToggleOnly = $env:FOUNDRY_JADE_TOGGLES_ONLY -eq '1'

function Initialize-Jade-Profiles {
    $active = Get-Content -LiteralPath "$instance/config/jade/jade.json" -Raw | ConvertFrom-Json
    if ($active.profile -cne '0' -or $active.enable_profiles -cne 'true') {
        throw 'Fresh Jade fixture must have profile 0 active and profiles enabled.'
    }
    for ($n = 0; $n -lt $jadeProfiles.Count; $n++) {
        $fixture = [ordered]@{ object_name = 'true'; mod_name = 'true' }
        foreach ($key in $jadeOptions) {
            $fixture[$key] = if ($key -eq $jadeProfiles[$n]) { 'false' } else { 'true' }
        }
        $fixture | ConvertTo-Json -Compress |
            Set-Content -LiteralPath "$instance/config/jade/profile-$n.json" -Encoding ascii
    }
}

function Jade-Profile([int] $n) {
    # SDK846's command operation dispatches native client commands synchronously
    # and returns the client chat lines directly in an integrated world.
    $reply = Ctl command "jadec use_profile $n" | ConvertFrom-Json
    if ($reply.success -ne $true -or $reply.chat -cnotcontains "Jade profile #$n") {
        throw "Jade client did not acknowledge profile $n."
    }
    $active = Get-Content -LiteralPath "$instance/config/jade/jade.json" -Raw | ConvertFrom-Json
    if ($active.profile -cne "$n" -or $active.enable_profiles -cne 'true') {
        throw "Jade acknowledged profile $n but did not persist it as active."
    }
    foreach ($key in $jadeOptions) {
        $expect = if ($key -eq $jadeProfiles[$n]) { 'false' } else { 'true' }
        if ($active.$key -cne $expect) { throw "Jade profile $n did not persist $key=$expect." }
    }
    Note "Jade confirmed profile $n and its three saved toggle values."
}

function Jade-Day-Tick {
    # SDK846 reports the server timeline offset in the command's numeric result.
    $reply = Cmd 'time query minecraft:day'
    if ($reply.success -ne $true -or ($reply.result -isnot [int] -and $reply.result -isnot [long]) -or
        $reply.result -lt 0 -or $reply.result -ge 24000) {
        throw 'Could not verify the server day timeline tick.'
    }
    $reply.result
}

function Prepare-Awake-Colonist {
    $info = Say 'foundry info Ada'
    if ($info -notmatch 'traits: ([^|]+)\|') { throw "Could not read Ada's traits: $info" }
    $awakeTime = if ($Matches[1] -match '\bNight Owl\b') { 'midnight' } else { 'noon' }
    $awakeTick = if ($awakeTime -eq 'midnight') { 18000 } else { 6000 }
    if ((Jade-Day-Tick) -ne $awakeTick) {
        Cmd "time set $awakeTime" | Out-Null
    }
    if ((Jade-Day-Tick) -ne $awakeTick) {
        throw "Server day timeline did not reach $awakeTime (tick $awakeTick)."
    }
    foreach ($attempt in 1..4) {
        Ctl wait 20 | Out-Null
        $task = Current-Task 'Ada'
        if ($task -notmatch '^(Sleeping|Going to bed)$') { return }
    }
    throw "Ada did not wake at $awakeTime."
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
$recruits = if ($jadeToggleOnly) { 1 } else { 4 }
foreach ($n in 1..$recruits) { Say 'foundry recruit' | Out-Null }
if ($jadeToggleOnly) { Prepare-Awake-Colonist }
foreach ($r in 'masonry', 'stamina', 'medicine') { Say "foundry learn $r" | Out-Null }
Finish-Hut 'medievaloak.doctor1' 0 100 30 0 -12 100 40 | Out-Null
Finish-Hut 'medievaloak.residence1' -22 100 -12 0 8 100 40 | Out-Null
Finish-Hut 'farm_hut' 20 100 -10 0 8 100 40 | Out-Null
Ctl wait 100 | Out-Null
Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:slowness 900 255 true' | Out-Null
Say 'foundry rooms' | Out-Null

$colonistLines = 'Level \d+ .+ of Ashford'

if (-not $jadeToggleOnly) {
    Case 'colonist' {
        foreach ($try in 1..3) {
            $before = Current-Task 'Ada'
            $t = Hover { Aim-Colonist 'Ada' } $colonistLines
            $after = Current-Task 'Ada'
            if (Full-Colonist-Box $t @($before, $after)) {
                Evidence-Shot 'colonist'
                return $true
            }
            Note "task before '$before' and after '$after' did not match a full tooltip"
        }
        $false
    }
    Case 'wounded_health' {
        Aim-Colonist 'Cora' | Out-Null
        Say 'foundry body hit Cora blunt 5 left_arm' | Out-Null
        try {
            $t = Hover { Aim-Colonist 'Cora' } 'Health (\d{1,2})%'
            Evidence-Shot 'colonist-wounded'
            ($t -match '\bCora\b') -and ($t -match 'Health \d{1,2}%') -and ($t -notmatch 'Downed|Nitwit')
        } finally { Say 'foundry body heal Cora' | Out-Null }
    }
}

$hut = $null; $station = $null; $bed = $null
try {
    $hut = Block-In 'foundry_settlements:hut_doctor' @(-16, 16, 16, 44)
    $station = Block-In 'minecraft:composter' @(16, 24, -15, -5)

} catch { Note "locating blocks: $_" }
try { $bed = Bedroom-Bed } catch { Note "locating bed: $_" }

function Test-Bedroom-Box([string] $text) {
    ($text -match '\bSingle Bed\b') -and ($text -match 'Bedroom: .+\(-?\d+\)') -and
        ($text -match 'Beauty \S+ - Space \S+ - Clean: \S+')
}

if (-not $jadeToggleOnly) {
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
        if ($null -eq $bed) { throw 'Residence bed fixture unavailable.' }
        $t = Hover { Aim-Block $bed } 'Clean:'
        Evidence-Shot 'room'
        Test-Bedroom-Box $t
    }
}

Initialize-Jade-Profiles
Prepare-Awake-Colonist

Case 'toggle_colonist_off' {
    # With the provider disabled, Jade narrates only Ada's name and the mod name.
    $disabled = 'Ada. Foundry Settlements'
    try {
        Jade-Profile 1
        $t = Hover { Aim-Colonist 'Ada' } ('\A' + [regex]::Escape($disabled) + '\z')
        Evidence-Shot 'toggle-colonist-off'
        $hidden = $t -ceq $disabled
    } finally { Jade-Profile 0 }
    $before = Current-Task 'Ada'
    $back = Hover { Aim-Colonist 'Ada' } $colonistLines
    $after = Current-Task 'Ada'
    Evidence-Shot 'toggle-colonist-on'
    $hidden -and (Full-Colonist-Box $back @($before, $after))
}

Case 'toggle_building_off' {
    try {
        Jade-Profile 2
        $h = Hover { Aim-Block $hut } '\AHospital\. Hospital:'
        Evidence-Shot 'toggle-building-off-hut'
        $s = Hover { Aim-Block $station } '\AComposter\. Storeroom:'
        Evidence-Shot 'toggle-building-off-station'
        $hidden = ($h -match '\AHospital\. Hospital:') -and ($s -match '\AComposter\. Storeroom:') -and
            ($h -notmatch 'level \d|workers|Being built') -and ($s -notmatch 'tier \d|workers|Being built')
    } finally { Jade-Profile 0 }
    $hutBack = Hover { Aim-Block $hut } 'Hospital, level 1'
    Evidence-Shot 'toggle-building-on-hut'
    $stationBack = Hover { Aim-Block $station } 'Farm of Ashford, tier 1'
    Evidence-Shot 'toggle-building-on-station'
    $hidden -and ($hutBack -match '\AHospital\. Hospital, level 1\. \d+ of \d+ workers') -and
        ($stationBack -match '\AComposter\. Farm of Ashford, tier 1\. \d+ of \d+ workers')
}

Case 'toggle_room_off' {
    if ($null -eq $bed) { throw 'Residence bed fixture unavailable.' }
    try {
        Jade-Profile 3
        $disabled = 'Single Bed. Foundry Settlements'
        $t = Hover { Aim-Block $bed } ('\A' + [regex]::Escape($disabled) + '\z')
        Evidence-Shot 'toggle-room-off'
        $hidden = $t -ceq $disabled
    } finally { Jade-Profile 0 }
    $back = Hover { Aim-Block $bed } 'Clean:'
    Evidence-Shot 'toggle-room-on'
    $hidden -and (Test-Bedroom-Box $back)
}

if ($jadeToggleOnly) {
    Ctl save | Out-Null
    $ok = $checks.Count -eq 3 -and -not ($checks.Values -contains $false)
    $automaticChecksPassed = $ok
    return
}

Case 'downed' {
    Aim-Colonist 'Bram' | Out-Null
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
# The driver requests GUI scale 2, but the physical framebuffer can be larger than the requested window.
$pluginSettingsPending = $false
try {
    Ctl chat '/jadec config' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'plugin-settings-home'
    $mid = Jade-Home-Midpoint "$evidence/plugin-settings-home.png"
    Ctl click-at ($mid[0] + 60) $mid[1] | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot 'plugin-settings-00'
    foreach ($page in 1..14) {
        Ctl scroll-at $mid[0] $mid[1] -4 | Out-Null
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
