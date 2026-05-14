$ErrorActionPreference = "Stop"

Write-Host "Shutting down WSL..."
wsl --shutdown
Start-Sleep -Seconds 3

Write-Host "Testing WSL..."
wsl -e bash -lc "whoami; uname -a"
