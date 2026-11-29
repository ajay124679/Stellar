# Adds or removes Stellar's folder on the *user* PATH (no admin rights needed).
# Used by the installer and uninstaller. PowerShell is used instead of NSIS's
# own string handling, which can truncate long PATH values.
param(
  [Parameter(Mandatory)][ValidateSet('add', 'remove')][string]$Action,
  [Parameter(Mandatory)][string]$Dir
)
$ErrorActionPreference = 'Stop'
$key = Get-Item -Path 'HKCU:\Environment'
# Keep %VARIABLES% unexpanded, exactly as the user wrote them.
$current = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$want = $Dir.TrimEnd('\')
$parts = @($current -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ine $want) })
if ($Action -eq 'add') { $parts += $want }
$updated = $parts -join ';'
if ($updated -ne $current) {
  Set-ItemProperty -Path 'HKCU:\Environment' -Name 'Path' -Value $updated -Type ExpandString
}
