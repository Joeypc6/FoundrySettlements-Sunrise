param([Parameter(Mandatory)][string]$SettingsHome)

$ErrorActionPreference = 'Stop'
$scenario = Join-Path $PSScriptRoot 'jade.ps1'
$errors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile($scenario, [ref]$null, [ref]$errors)
if ($errors) { throw ($errors -join [Environment]::NewLine) }
foreach ($fn in $ast.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.FunctionDefinitionAst] }) {
    . ([scriptblock]::Create($fn.Extent.Text))
}

function Assert($condition, [string]$message) {
    if (-not $condition) { throw $message }
}
function Go { }
function Note { }
function Cmd { throw 'The downed replay must not teleport the named target.' }
function Read-Box { 'Ada. Level 1 colonist of Ashford. Pick up Pale Moss Carpet. Food 99, rest 99. Recreation 99. joyful. Foundry Settlements' }

$colonistLines = 'Level \d+ .+ of Ashford'
$full = Read-Box
Assert (Full-Colonist-Box $full @('Storing cargo', 'Pick up Pale Moss Carpet')) 'Task transition should match the post-hover task.'
Assert (-not (Full-Colonist-Box $full @('Storing cargo'))) 'An unrelated task must fail.'
Assert (-not (Full-Colonist-Box ($full + '. Nitwit') @('Pick up Pale Moss Carpet'))) 'Nitwit must fail.'
Assert (-not (Full-Colonist-Box 'Ada. Foundry Settlements' @('Pick up Pale Moss Carpet'))) 'The disabled tooltip cannot pass enabled proof.'
'PASS task transition, missing details, mismatched task, and Nitwit'

$script:blockCalls = 0
function Ctl {
    switch ($args[0]) {
        'blocks' {
            $script:blockCalls++
            if ($script:blockCalls -eq 1) { '{"blocks":[]}' }
            elseif ($script:blockCalls -eq 2) {
                '{"blocks":[[-20,103,-13,"foundry_settlements:single_bed[part=foot,facing=south]"],[-20,103,-12,"foundry_settlements:single_bed[part=head,facing=south]"]]}'
            } else { '{"blocks":[]}' }
        }
        'wait' { }
        default { throw "Unexpected controller action $args" }
    }
}
$bed = Bedroom-Bed
Assert (($bed -join ',') -eq '-20,103,-13') 'The loaded room query should find the saved Foundry bed.'
$missing = $false
try { Bedroom-Bed | Out-Null } catch { $missing = "$_" -match 'bedroom contains no visible' }
Assert $missing 'A missing bed must fail explicitly.'
Assert (Test-Bedroom-Box 'Single Bed. Bedroom: mediocre (32). Beauty -0.4 - Space 100 - Clean: Slightly dirty. Foundry Settlements') 'The restored room card needs the full bedroom details.'
Assert (-not (Test-Bedroom-Box 'Single Bed. Foundry Settlements')) 'The disabled room card cannot pass enabled proof.'
'PASS delayed bed fixture, missing bed, and hidden versus restored room card'

$colonistIds = @{ Bram = 42 }
$script:point = @()
function Ctl {
    switch ($args[0]) {
        'entities' {
            '{"entities":[{"id":99,"pos":[0.5,100,8.5],"distance":1},{"id":42,"pos":[8.5,100,11.5],"distance":9}]}'
        }
        'look-at' { $script:point = @($args[1],$args[2],$args[3]) }
        'looking-at' { '{"kind":"entity","entity":{"id":42}}' }
        'wait' { }
        'look' { }
        default { throw "Unexpected controller action $args" }
    }
}
Assert ((Aim-Colonist Bram -Stay) -eq 42) 'Downed proof must use the previously acquired colonist ID.'
Assert ($point[0] -eq 8.5 -and $point[2] -eq 11.5 -and $point[1] -lt 100.5) 'Downed aim must follow the tracked position and low hitbox.'
$script:aimAttempts = 0
$t = Hover {
    if ((++$script:aimAttempts) -eq 1) { throw 'crosshair missed in round 1' }
    42
} 'Level'
Assert ($t -eq $full -and $aimAttempts -eq 2) 'A single target miss should permit a bounded retry.'
'PASS displaced downed colonist and bounded hover retry'

$instance = Split-Path -Parent $SettingsHome
function Get-Content {
    if ($args -contains "$instance/options.txt") { 'guiScale:2'; return }
    throw "Unexpected Get-Content $args"
}
$mid = Jade-Home-Midpoint $SettingsHome
Assert (($mid -join ',') -eq '560,315') 'Round-1 settings center should reflect 2240x1260 at scale 2.'
Assert ($mid[0] + 60 -eq 620) 'The click should be centered on the actual Plugin Settings button.'
'PASS round-1 screenshot-derived coordinates'
$toggle = $ast.Find({
    param($node)
    $node -is [Management.Automation.Language.CommandAst] -and
        $node.GetCommandName() -eq 'Case' -and $node.CommandElements[1].Value -eq 'toggle_colonist_off'
}, $false)
Assert ($null -ne $toggle) 'Could not find the actual colonist toggle case.'
$body = [scriptblock]::Create($toggle.CommandElements[2].ScriptBlock.EndBlock.Extent.Text)

$profileSwitch = ${function:Jade-Profile}

function Jade-Profile([int] $n) {
    $script:profile = $n
    $script:profileSequence += $n
}
function Hover([scriptblock] $aim, [string] $expect) {
    if ($script:profile -eq 1) {
        Assert ('Ada. Foundry Settlements' -cmatch $expect) 'The disabled hover must wait for the exact base tooltip.'
        Assert ('Ada. joyful. Foundry Settlements' -cnotmatch $expect) 'The disabled hover must wait past a leaked card.'
        return $script:disabledTooltip
    }
    $script:restoredTooltip
}
function Evidence-Shot { }
function Current-Task { 'Pick up Pale Moss Carpet' }

function Replay-Colonist-Toggle([string] $disabled, [string] $restored) {
    $script:disabledTooltip = $disabled
    $script:restoredTooltip = $restored
    $script:profile = 0
    $script:profileSequence = @()
    $passed = & $body
    Assert (($profileSequence -join ',') -eq '1,0') 'The scenario must restore the enabled profile.'
    $passed
}

$baseTooltip = 'Ada. Foundry Settlements'
Assert (Replay-Colonist-Toggle $baseTooltip $full) 'The exact disabled tooltip and full restored card should pass.'
Assert (-not (Replay-Colonist-Toggle $baseTooltip $baseTooltip)) 'The restored profile must show the full card.'
Assert (-not (Replay-Colonist-Toggle 'Ada. Pick up Pale Moss Carpet. Foundry Settlements' $full)) 'A task-only leak must fail.'
Assert (-not (Replay-Colonist-Toggle 'Ada. joyful. Foundry Settlements' $full)) 'A mood-only leak must fail.'
Assert (-not (Replay-Colonist-Toggle 'Ada. Pick up Pale Moss Carpet. joyful. Foundry Settlements' $full)) 'A combined task and mood leak must fail.'
'PASS exact disabled tooltip and full restoration'
'PASS rejects a missing restored card and independent task, mood, and combined leaks'

$jadeOptions = @('plugin_foundry_settlements.colonist','plugin_foundry_settlements.building','plugin_foundry_settlements.room')
$jadeProfiles = @('', $jadeOptions[0], $jadeOptions[1], $jadeOptions[2])
$script:reply = ''
$script:saved = ''
function Ctl {
    Assert ($args[0] -eq 'command' -and $args[1] -eq 'jadec use_profile 3') 'Use the SDK native-client command response.'
    $script:reply
}
function Get-Content {
    Assert ($args -contains "$instance/config/jade/jade.json") 'Verify the active Jade settings file.'
    $script:saved
}
$script:reply = '{"success":true,"chat":["Jade profile #3"]}'
$script:saved = '{"profile":"3","enable_profiles":"true","plugin_foundry_settlements.colonist":"true","plugin_foundry_settlements.building":"true","plugin_foundry_settlements.room":"false"}'
& $profileSwitch 3
foreach ($failure in 'missing acknowledgment','stale acknowledgement','wrong saved value') {
    $script:reply = '{"success":true,"chat":["Jade profile #3"]}'
    $script:saved = '{"profile":"3","enable_profiles":"true","plugin_foundry_settlements.colonist":"true","plugin_foundry_settlements.building":"true","plugin_foundry_settlements.room":"false"}'
    switch ($failure) {
        'missing acknowledgment' { $script:reply = '{"success":true,"chat":["  - joined the camp"]}' }
        'stale acknowledgement' { $script:saved = $script:saved.Replace('"profile":"3"','"profile":"2"') }
        'wrong saved value' { $script:saved = $script:saved.Replace('settlements.room":"false"','settlements.room":"true"') }
    }
    $failed = $false
    try { & $profileSwitch 3 } catch { $failed = "$_" -match 'acknowledge|persist' }
    Assert $failed "Switch proof accepted $failure."
}

$script:saved = '{"profile":"0","enable_profiles":"true"}'
$script:profileWrites = @{}
function Set-Content {
    param([Parameter(ValueFromPipeline)] [string]$Value, [string]$LiteralPath, [string]$Encoding)
    process { $script:profileWrites[$LiteralPath] = $Value | ConvertFrom-Json }
}
Initialize-Jade-Profiles
Assert ($profileWrites.Count -eq 4) 'Expected four separate fixture profiles.'
foreach ($n in 0..3) {
    $fixture = $profileWrites["$instance/config/jade/profile-$n.json"]
    foreach ($key in $jadeOptions) {
        $expect = if ($key -eq $jadeProfiles[$n]) { 'false' } else { 'true' }
        Assert ($fixture.$key -ceq $expect) "Wrong fixture for $key in profile $n."
    }
}
'PASS native switch acknowledgement, persisted options, and four separate fixtures'

function Cmd([string] $Command) {
    switch -Exact ($Command) {
        'time query minecraft:day' {
            $script:clockQueries++
            if ($script:clockFailure -eq 'query error') { throw 'World command failed: timeline unavailable' }
            if ($script:clockFailure -eq 'missing result') { return @{ success = $true } }
            return @{ success = $true; result = $script:clockTick }
        }
        { $_ -in @('time set noon', 'time set midnight') } {
            $script:clockSets += $Command
            $marker = if ($Command -eq 'time set noon') { 'noon' } else { 'midnight' }
            $wanted = if ($marker -eq 'noon') { 6000 } else { 18000 }
            if ($script:clockTick -eq $wanted) {
                throw "World command failed: $Command (Clock minecraft:overworld is already at time marker minecraft:$marker)"
            }
            if ($script:clockFailure -eq 'set error') { throw 'World command failed: server denied the time command' }
            if ($script:clockFailure -ne 'postcondition') { $script:clockTick = $wanted }
            return @{ success = $true; result = $script:clockTick }
        }
        default { throw "Unexpected clock command: $Command" }
    }
}
function Ctl { Assert ($args[0] -eq 'wait') 'Only bounded tick waits are expected while waking Ada.' }
function Say {
    "Ada - level 1 colonist - content (0) - traits: $script:traits | Doing: Storing cargo | Skills: Hauler 1 (1 xp) | Health 20/20"
}
function Current-Task { $script:awakeTask }

$script:clockSets = @()
$script:clockQueries = 0
$script:clockTick = 6000
$script:clockFailure = ''
$script:awakeTask = 'Storing cargo'
$script:traits = 'Greedy'
Prepare-Awake-Colonist
Prepare-Awake-Colonist
Assert ($clockSets.Count -eq 0 -and $clockQueries -eq 4) 'Round 3 already at noon must pass both awake checks without setting time.'
'PASS round-3 noon no-op replay checks server time twice without issuing time set'

$script:traits = 'Night Owl'
Prepare-Awake-Colonist
Prepare-Awake-Colonist
Assert (($clockSets -join ',') -eq 'time set midnight') 'Repeated night checks should set midnight exactly once.'
$script:traits = 'Brawler'
Prepare-Awake-Colonist
Prepare-Awake-Colonist
Assert (($clockSets -join ',') -eq 'time set midnight,time set noon') 'Repeated day checks should set noon exactly once.'

foreach ($fixture in @(
    @{ mode = 'query error'; reason = 'timeline unavailable' },
    @{ mode = 'missing result'; reason = 'Could not verify' },
    @{ mode = 'set error'; reason = 'denied the time command' },
    @{ mode = 'postcondition'; reason = 'did not reach noon' },
    @{ mode = 'sleeping'; reason = 'did not wake' }
)) {
    $script:clockTick = 1000
    $script:clockFailure = $fixture.mode
    $script:awakeTask = if ($fixture.mode -eq 'sleeping') { 'Sleeping' } else { 'Storing cargo' }
    $failed = $false
    try { Prepare-Awake-Colonist } catch { $failed = "$_" -match $fixture.reason }
    Assert $failed "Awake preparation accepted $($fixture.mode)."
}
'PASS repeated midnight and noon, clock failures, invalid result, missed postcondition, and sleeping actor'

function Get-ToggleCase([string]$name) {
    $body = ($ast.EndBlock.Statements | ForEach-Object {
        $_.Find({ param($node)
            $node -is [Management.Automation.Language.CommandAst] -and
                $node.GetCommandName() -eq 'Case' -and $node.CommandElements[1].Value -eq $name
        }, $false)
    } | Select-Object -First 1).CommandElements[2].ScriptBlock.EndBlock.Extent.Text
    [scriptblock]::Create($body)
}
function Hover([scriptblock] $aim, [string] $expect) {
    $which = switch -Regex ($aim.ToString()) {
        '\$hut\b' { 'hut' }
        '\$station\b' { 'station' }
        '\$bed\b' { 'bed' }
    }
    if ($script:profile -eq 0) { return $script:on[$which] }
    $script:off[$which]
}

$bed = @(1,2,3)
$off = @{
    hut = 'Hospital. Hospital: mediocre (31). Beauty 0.0 - Space 67 - Clean: Clean. Foundry Settlements'
    station = 'Composter. Storeroom: awful (19). Beauty 0.0 - Space 12 - Clean: Clean. Minecraft'
    bed = 'Single Bed. Foundry Settlements'
}
$on = @{
    hut = 'Hospital. Hospital, level 1. 0 of 2 workers . Hospital: mediocre (31). Foundry Settlements'
    station = 'Composter. Farm of Ashford, tier 1. 0 of 2 workers . Storeroom: awful (19). Minecraft'
    bed = 'Single Bed. Bedroom: mediocre (32). Beauty -0.4 - Space 100 - Clean: Slightly dirty. Foundry Settlements'
}
$building = Get-ToggleCase 'toggle_building_off'
$room = Get-ToggleCase 'toggle_room_off'
$script:profileSequence = @()
Assert (& $building) 'Building proof needs both hidden and restored cards.'
Assert (($profileSequence -join ',') -eq '2,0') 'Building must use its own profile and restore 0.'
$script:profileSequence = @()
Assert (& $room) 'Room proof needs both hidden and restored cards.'
Assert (($profileSequence -join ',') -eq '3,0') 'Room must use its own profile and restore 0.'
$off.bed = $on.bed
Assert (-not (& $room)) 'A leaked bedroom card must fail.'
$on.station = $off.station
Assert (-not (& $building)) 'Failure to restore the workstation card must fail.'
'PASS strict building and room cycles, bedroom leak, and lost workstation restoration'

# Exercise every real CASE body with the real switch function, using the SDK-shaped
# command replies and separately persisted profile values.
$script:clockTick = 6000
$script:clockFailure = ''
$script:clockSets = @()
$script:awakeTask = 'Storing cargo'
$script:traits = 'Greedy'
$script:profile = 0
$script:profileSequence = @()
$off.bed = 'Single Bed. Foundry Settlements'
$on.station = 'Composter. Farm of Ashford, tier 1. 0 of 2 workers . Storeroom: awful (19). Minecraft'
function Ctl {
    if ($args[0] -eq 'wait') { return }
    Assert ($args[0] -eq 'command' -and $args[1] -match '^jadec use_profile ([0-3])$') 'Unexpected switch command.'
    $script:profile = [int]$Matches[1]
    $script:profileSequence += $script:profile
    @{ success = $true; chat = @("Jade profile #$script:profile") } | ConvertTo-Json -Compress
}
function Get-Content {
    Assert ($args -contains "$instance/config/jade/jade.json") 'Use persisted switch confirmation.'
    $jade = [ordered]@{ profile = "$script:profile"; enable_profiles = 'true' }
    foreach ($key in $jadeOptions) {
        $jade[$key] = if ($key -eq $jadeProfiles[$script:profile]) { 'false' } else { 'true' }
    }
    $jade | ConvertTo-Json -Compress
}
function Jade-Profile([int] $n) { & $profileSwitch $n }
function Hover([scriptblock] $aim, [string] $expect) {
    $which = switch -Regex ($aim.ToString()) {
        'Aim-Colonist' { 'colonist' }
        '\$hut\b' { 'hut' }
        '\$station\b' { 'station' }
        '\$bed\b' { 'bed' }
    }
    if ($which -eq 'colonist') {
        if ($script:profile -eq 1) { return 'Ada. Foundry Settlements' }
        return 'Ada. Level 1 colonist of Ashford. Storing cargo. Food 100, rest 100. Recreation 100. content. Foundry Settlements'
    }
    if ($script:profile -eq 0) { return $script:on[$which] }
    $script:off[$which]
}
Prepare-Awake-Colonist
Prepare-Awake-Colonist
foreach ($name in 'toggle_colonist_off','toggle_building_off','toggle_room_off') {
    Assert (& (Get-ToggleCase $name)) "Full switch sequence failed at $name."
}
Assert (($profileSequence -join ',') -eq '1,0,2,0,3,0') 'Expected every disable and restore switch in order.'
Assert ($clockSets.Count -eq 0) 'The complete round-3 replay must preserve an already-correct server clock.'
'PASS repeated round-3 awake checks and real switch sequence 1,0,2,0,3,0'
