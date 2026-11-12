$ErrorActionPreference = 'Stop'

$runtime = Get-AppxPackage -Name 'OpenAI.CodexPrimaryRuntime*' |
    Sort-Object Version -Descending |
    Select-Object -First 1
if (-not $runtime) {
    throw 'Codex desktop runtime package was not found.'
}

$pwshDirectory = Join-Path $runtime.InstallLocation 'dependencies/native/powershell'
if (-not (Test-Path -LiteralPath (Join-Path $pwshDirectory 'pwsh.exe') -PathType Leaf)) {
    throw "Bundled pwsh.exe was not found in $pwshDirectory."
}

# The elevated sandbox cannot start PowerShell through the current user's app alias.
$env:Path = "$pwshDirectory;$env:Path"
& codex.cmd @args
exit $LASTEXITCODE
