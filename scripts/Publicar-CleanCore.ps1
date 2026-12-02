[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$Repo = 'b95rodrigo/CleanCore'
$Root = Split-Path -Parent $PSScriptRoot
function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed (exit $LASTEXITCODE)." }
}
foreach ($exe in @('git','gh')) {
    if (-not (Get-Command $exe -ErrorAction SilentlyContinue)) { throw "Install $exe and add it to PATH." }
}
Invoke-Checked gh @('auth','status','--hostname','github.com')
$Login = Invoke-Checked gh @('api','user','--hostname','github.com','--jq','.login')
if ($Login -ne 'b95rodrigo') { throw 'Authenticate as b95rodrigo.' }
Push-Location $Root
try {
    if (Test-Path .git) { throw 'Use a fresh extracted source directory without .git.' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    $Tag = "v$version"
    if ($Tag -ne 'v0.2.15') { throw 'Unexpected version.' }
    Invoke-Checked gh @('auth','setup-git','--hostname','github.com')
    $refs = @(Invoke-Checked git @('ls-remote',"https://github.com/$Repo.git"))
    if ($refs.Count -ne 0) { throw 'Remote is not empty. No files or refs were changed. Review it manually.' }
    Invoke-Checked git @('init','-b','main')
    $GitName = & git config user.name
    if ($LASTEXITCODE -ne 0 -or -not $GitName) { Invoke-Checked git @('config','user.name',$Login) }
    $GitEmail = & git config user.email
    if ($LASTEXITCODE -ne 0 -or -not $GitEmail) { Invoke-Checked git @('config','user.email','187798829+b95rodrigo@users.noreply.github.com') }
    Invoke-Checked git @('add','--all')
    Invoke-Checked git @('update-index','--chmod=+x','packaging/linux/build-deb.sh')
    Invoke-Checked git @('commit','-m','Import CleanCore v0.2.15 with Brazilian Portuguese and SHA-256 updates')
    Invoke-Checked git @('remote','add','origin',"https://github.com/$Repo.git")
    Invoke-Checked git @('tag','-a',$Tag,'-m','CleanCore v0.2.15 - Brazilian Portuguese')
    Invoke-Checked git @('push','--atomic','-u','origin','main',$Tag)
    Write-Host "Track release build: https://github.com/$Repo/actions"
} finally { Pop-Location }
