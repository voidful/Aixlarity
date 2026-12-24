# Installs Aixlarity on Windows 10 or 11:
#
#   irm https://aixlarity.com/install.ps1 | iex
#
# Commands that agents write have to run in a cage, and Windows has none that fits. So
# Aixlarity works in the Linux that comes with Windows (WSL2), and its page opens in your
# browser on Windows. This looks whether there is a Linux, asks before it adds one, runs
# https://aixlarity.com/install.sh in it, and puts Aixlarity into the start menu.
#
# To remove: delete the entry in the start menu; in Linux: rm ~/.local/bin/aixlarity

function Install-Aixlarity {
	$ErrorActionPreference = 'Stop'
	# Without this its answers are UTF-16, which looks like letters with gaps.
	$env:WSL_UTF8 = '1'
	$again = 'Then type this line once more: irm https://aixlarity.com/install.ps1 | iex'
	$installer = if ($env:AIXLARITY_INSTALLER) { $env:AIXLARITY_INSTALLER } else { 'https://aixlarity.com/install.sh' }

	if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
		Write-Host 'This needs WSL2, which Windows has since version 2004 of Windows 10. Update Windows first, or use the web version: https://aixlarity.com/web-version/'
		return
	}

	# "* Ubuntu   Running   2", the one that is used by default with a star. Without any
	# Linux it complains, and the PowerShell of Windows would stop here because of that.
	$ErrorActionPreference = 'Continue'
	$known = @(wsl.exe --list --verbose 2>$null | ForEach-Object {
		if ($_ -match '^\s*(\*?)\s*(\S+)\s+\S.*?\s+([12])\s*$') {
			[pscustomobject]@{ Default = $Matches[1] -eq '*'; Name = $Matches[2]; Version = [int]$Matches[3] }
		}
	} | Where-Object { $_.Name -notlike 'docker-desktop*' } | Sort-Object Default -Descending)
	$ErrorActionPreference = 'Stop'
	$linux = $known | Where-Object { $_.Version -eq 2 } | Select-Object -First 1

	if (-not $linux -and $known) {
		Write-Host "Your $($known[0].Name) is of the first kind (WSL1), which cannot make cages. This changes it, and can take some minutes:"
		Write-Host "  wsl --set-version $($known[0].Name) 2"
		Write-Host $again
		return
	}
	if (-not $linux) {
		$answer = if ($env:AIXLARITY_YES) { 'y' } else { Read-Host 'This needs a Linux inside of Windows (WSL2). Install Ubuntu? Windows asks for your permission, and you choose a name and a password for it [y/N]' }
		if ($answer -notmatch '^[yY]') {
			return
		}
		wsl.exe --install --distribution Ubuntu
		Write-Host "If Windows wants to be restarted now, do that. $again"
		return
	}

	Write-Host "Installing in $($linux.Name)"
	wsl.exe --distribution $linux.Name -- sh -c "(curl -fsSL $installer || wget -qO- $installer) | AIXLARITY_YES=$env:AIXLARITY_YES sh"
	if ($LASTEXITCODE -ne 0) {
		Write-Host 'It was not installed. What is missing stands above.'
		return
	}

	# A window of its own, without that of a terminal behind it if this Windows can do that.
	$quiet = Join-Path $env:ProgramFiles 'WSL\wslg.exe'
	$shell = New-Object -ComObject WScript.Shell
	$entry = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Aixlarity.lnk'))
	$entry.TargetPath = if (Test-Path $quiet) { $quiet } else { (Get-Command wsl.exe).Source }
	$entry.Arguments = "--distribution $($linux.Name) --cd ~ -- sh -c `"exec ~/.local/bin/aixlarity app`""
	$entry.WindowStyle = 7
	$entry.Description = 'Many coding agents on one project'
	try {
		$folder = New-Item -ItemType Directory -Force (Join-Path $env:LOCALAPPDATA 'Aixlarity')
		$icon = Join-Path $folder 'aixlarity.ico'
		Invoke-WebRequest -UseBasicParsing 'https://aixlarity.com/favicon.ico' -OutFile $icon
		$entry.IconLocation = $icon
	} catch {
		# It works without a picture, too.
	}
	$entry.Save()
	Write-Host ''
	Write-Host 'Aixlarity is in the start menu now. Projects open fastest if they are in the home folder of your Linux, not under /mnt/c.'
}

Install-Aixlarity
