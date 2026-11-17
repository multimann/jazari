<#
.SYNOPSIS
  Builds the class-refs probe in Flash 8: which classes Flash 8's compiler
  publishes for a frame script (tests/fixtures/MANIFEST.md, class-refs).

.DESCRIPTION
  Copies tests\fixtures\class-refs\frame1.as and its classes\ into
  <WorkDir>\cls\ (Flash 8's default class path "." is the folder of the FLA)
  and runs builder.jsfl there: a new document whose frame 1 holds frame1.as,
  saved as cls.fla, reopened and published to flash8.swf, the Output panel
  saved to compile.txt. Then capture-trace.ps1 plays cls.fla in Test Movie
  (the classes copied beside it too) and leaves the trace in
  <WorkDir>\cap\cls\trace.txt. Both runs take the Flash lock. The fixture is
  not touched: copy flash8.swf and trace.txt (as flash8-trace.txt) into it
  by hand when a rebuild is meant to replace them.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File tools\oracle\fixtures\class-refs\build.ps1
#>
param(
    [string] $WorkDir = '',
    [int] $TimeoutSec = 150
)
$ErrorActionPreference = 'Stop'
$oracle = Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')
. (Join-Path $oracle 'flash-lock.ps1')
$repo = Get-JazariRoot
if (-not $WorkDir) { $WorkDir = Join-Path $repo 'target\oracle\class-refs' }
$fixture = Join-Path $repo 'tests\fixtures\class-refs'
$out = Join-Path $WorkDir 'cls'
$cap = Join-Path $WorkDir 'cap\cls'
foreach ($d in $out, $cap) {
    if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force }
    New-Item -ItemType Directory -Force $d | Out-Null
    Copy-Item -Path (Join-Path $fixture 'classes\*') -Destination $d -Recurse
}
Copy-Item -LiteralPath (Join-Path $fixture 'frame1.as') -Destination (Join-Path $out 'frame1.as')

$uri = (ConvertTo-FileUri $out) + '/'
$jsfl = Join-Path $WorkDir 'build.jsfl'
$prelude = "var OUT = `"$uri`";`r`nvar LOG = `"${uri}build.log`";`r`n"
$builder = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'builder.jsfl')
Set-Content -LiteralPath $jsfl -Value ($prelude + $builder) -Encoding ASCII
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $oracle 'run-jsfl.ps1') -Script $jsfl -Log (Join-Path $out 'build.log') -TimeoutSec $TimeoutSec
if ($LASTEXITCODE -ne 0) { throw "the build failed ($LASTEXITCODE)" }
Write-Host '----- compiler output -----'
Get-Content -LiteralPath (Join-Path $out 'compile.txt')
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $oracle 'capture-trace.ps1') -Name cls -FixturesRoot $WorkDir -WorkDir (Join-Path $WorkDir 'cap') -NoInstall
if ($LASTEXITCODE -ne 0) { throw "the trace capture failed ($LASTEXITCODE)" }
