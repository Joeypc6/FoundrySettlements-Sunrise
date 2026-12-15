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

function Jade-Profile([int] $n, [string] $off) {
    if ($n -eq 1) {
        Assert ($off -eq 'plugin_foundry_settlements.colonist') 'The colonist option must be disabled.'
    }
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
