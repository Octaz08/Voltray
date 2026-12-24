# Makes Voltray.msix from the layout folder next to this script (see
# build_store.sh). Not signed: the Microsoft Store signs what it hands out.
# -Sdk: the folder with makepri.exe and makeappx.exe (Windows SDK, or NuGet's
# Microsoft.Windows.SDK.BuildTools).
param([Parameter(Mandatory)][string]$Sdk)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$layout = Join-Path $here 'layout'
$pri = Join-Path $layout 'resources.pri'
if (Test-Path $pri) { Remove-Item $pri }
# The list of pictures by size, in one file.
& "$Sdk\makepri.exe" new /pr $layout /cf "$here\priconfig.xml" /of $pri /mn "$layout\AppxManifest.xml" /o
if ($LASTEXITCODE) { throw "makepri: $LASTEXITCODE" }
& "$Sdk\makeappx.exe" pack /d $layout /p "$here\Voltray.msix" /o
if ($LASTEXITCODE) { throw "makeappx: $LASTEXITCODE" }
Get-FileHash "$here\Voltray.msix" -Algorithm SHA256 | Format-List
