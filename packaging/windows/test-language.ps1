# Exercise real installer prompts without changing Windows, WSL or the Start menu.
# Run in a fresh process with pwsh -NoProfile -File packaging/windows/test-language.ps1
$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot 'install.ps1'
$env:AIXLARITY_YES = $null
$disk = [IO.File]::ReadAllText($installer)
$online = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes((Join-Path $PSScriptRoot '../../docs/install.ps1')))
if ($online[0] -eq [char]0xFEFF -or $disk -ne $online) { throw 'Invoke-Expression needs the same script without a byte-order mark' }
function wsl.exe {
    if ($args[0] -eq '--list') {
        if ($scenario -eq 'v1') { return '* Ubuntu    Stopped   1' }
        if ($scenario -eq 'v2') { return '* Ubuntu    Running   2' }
        return
    }
    if ($scenario -ne 'v2' -or $args[0] -ne '--distribution') {
        throw "Unexpected call to WSL: $args"
    }
    $script:command = "$args"
    # Stop before creating a shortcut or downloading an icon.
    $script:LASTEXITCODE = 1
}
function Read-Host([string] $Prompt) {
    $script:question = $Prompt
    return 'n'
}
function Write-Host([string] $Message) {
    $script:screen += "$Message`n"
}
function Get-UICulture { return [pscustomobject]@{ Name = 'zh-Hant-TW' } }
foreach ($tag in @('zh-TW', 'ZH_tw', 'zh-Hant', 'en', 'zho', '')) {
    $env:AIXLARITY_LANG = $tag
    $tw = $tag -notin @('en', 'zho')
    foreach ($scenario in @('empty', 'v1', 'v2')) {
        $script:question = $script:screen = $script:command = ''
        if ($scenario -eq 'v2') { Invoke-Expression $online } else { . $installer }
        switch ($scenario) {
            'empty' {
                $expected = if ($tw) { '要安裝 Ubuntu 嗎' } else { 'Install Ubuntu?' }
                if (-not $question.Contains($expected) -or -not $question.EndsWith('[y/N]') -or $command) { throw "Consent: $tag $question" }
            }
            'v1' {
                $expected = if ($tw) { '無法建立沙箱' } else { 'cannot make cages' }
                if (-not $screen.Contains($expected) -or -not $screen.Contains('wsl --set-version Ubuntu 2')) { throw "WSL1: $tag $screen" }
            }
            'v2' {
                $expected = if ($tw) { '安裝未完成' } else { 'It was not installed' }
                $lang = if ($tw) { 'zh-TW' } else { 'en' }
                if (-not $screen.Contains($expected) -or -not $command.Contains("AIXLARITY_LANG=$lang ")) { throw "WSL2: $tag $screen" }
            }
        }
    }
}
Write-Output '18 Windows installer locale and approval checks passed.'
