# Prints one version's section of CHANGELOG.md, for the GitHub release page.
param([Parameter(Mandatory)][string]$Version, [string]$Changelog = "CHANGELOG.md")
$ErrorActionPreference = "Stop"

$text = [IO.File]::ReadAllText((Resolve-Path $Changelog)) -replace "`r`n", "`n"
$pattern = "(?ms)^## $([regex]::Escape($Version)) \([^\n]*\)\n(.*?)(?=^## |\z)"
$match = [regex]::Match($text, $pattern)
if (-not $match.Success -or -not $match.Groups[1].Value.Trim()) {
    throw "CHANGELOG.md has no '## $Version (date)' section, or it is empty."
}
$match.Groups[1].Value.Trim()
