# Compatibility packaging wrapper. Local compilation: node nexus.mjs build.
# Default is the FAMILY installer (personal profile, no admin-brain/owner-laptop). -Admin adds admin-brain; -OwnerLaptop adds owner-laptop.
param([string]$Target = "", [string]$Bundles = "", [string]$Profile = "personal", [switch]$Yes, [switch]$Admin, [switch]$OwnerLaptop)
$cliArgs = @("$PSScriptRoot/../nexus.mjs", "package", "--profile", $Profile)
if ($Target) { $cliArgs += @("--target", $Target) }
if ($Bundles) { $cliArgs += @("--bundles", $Bundles) }
if ($Yes) { $cliArgs += "--yes" }
if ($Admin) { $cliArgs += "--admin-brain" }
if ($OwnerLaptop) { $cliArgs += "--owner-laptop" }
& node @cliArgs
exit $LASTEXITCODE
