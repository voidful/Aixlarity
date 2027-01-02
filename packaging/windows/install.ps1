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
	# Keep the file in UTF-8 with a BOM for Windows PowerShell 5.1. The WSL
	# environment can be English even on a desktop using Traditional Chinese.
	$locale = if ($env:AIXLARITY_LANG) { $env:AIXLARITY_LANG } else { (Get-UICulture).Name }
	$language = if ($locale.Trim() -match '^zh([-_.@]|$)') { 'zh-TW' } else { 'en' }
	function Get-AixlarityText([string] $English, [string] $Taiwan) {
		if ($language -eq 'zh-TW') { return $Taiwan }
		return $English
	}
	$again = (Get-AixlarityText 'Then type this line once more: irm https://aixlarity.com/install.ps1 | iex' '再執行一次 irm https://aixlarity.com/install.ps1 | iex')
	$installer = if ($env:AIXLARITY_INSTALLER) { $env:AIXLARITY_INSTALLER } else { 'https://aixlarity.com/install.sh' }

	if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
		Write-Host (Get-AixlarityText 'This needs WSL2, which Windows has since version 2004 of Windows 10. Update Windows first, or use the web version: https://aixlarity.com/web-version/' 'Aixlarity 需要 WSL2，請先將 Windows 10 更新至 2004 版以上，或改用網頁版 https://aixlarity.com/web-version/')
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
		Write-Host (Get-AixlarityText "Your $($known[0].Name) is of the first kind (WSL1), which cannot make cages. This changes it, and can take some minutes:" "$($known[0].Name) 目前使用 WSL1，無法建立沙箱。以下指令會改用 WSL2，可能需要幾分鐘。")
		Write-Host "  wsl --set-version $($known[0].Name) 2"
		Write-Host $again
		return
	}
	if (-not $linux) {
		$answer = if ($env:AIXLARITY_YES) { 'y' } else { Read-Host (Get-AixlarityText 'This needs a Linux inside of Windows (WSL2). Install Ubuntu? Windows asks for your permission, and you choose a name and a password for it [y/N]' 'Aixlarity 需要透過 WSL 2 在 Windows 上執行。要安裝 Ubuntu 嗎？Windows 會請你核准安裝，再設定 Ubuntu 的使用者名稱與密碼 [y/N]') }
		if ($answer -notmatch '^[yY]') {
			return
		}
		wsl.exe --install --distribution Ubuntu
		Write-Host (Get-AixlarityText "If Windows wants to be restarted now, do that. $again" "如果 Windows 要求重新啟動，請先重新啟動電腦。$again")
		return
	}

	Write-Host (Get-AixlarityText "Installing in $($linux.Name)" "正在 $($linux.Name) 安裝 Aixlarity")
	wsl.exe --distribution $linux.Name -- sh -c "(curl -fsSL $installer || wget -qO- $installer) | AIXLARITY_LANG=$language AIXLARITY_YES=$env:AIXLARITY_YES sh"
	if ($LASTEXITCODE -ne 0) {
		Write-Host (Get-AixlarityText 'It was not installed. What is missing stands above.' '安裝未完成。請參考上方訊息，補齊必要的工具後再試一次。')
		return
	}

	# A window of its own, without that of a terminal behind it if this Windows can do that.
	$quiet = Join-Path $env:ProgramFiles 'WSL\wslg.exe'
	$shell = New-Object -ComObject WScript.Shell
	$entry = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Aixlarity.lnk'))
	$entry.TargetPath = if (Test-Path $quiet) { $quiet } else { (Get-Command wsl.exe).Source }
	$entry.Arguments = "--distribution $($linux.Name) --cd ~ -- sh -c `"exec ~/.local/bin/aixlarity app`""
	$entry.WindowStyle = 7
	$entry.Description = (Get-AixlarityText 'Many coding agents on one project' '讓多個 AI 代理在同一個專案分工，隨時掌握進度')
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
	Write-Host (Get-AixlarityText 'Aixlarity is in the start menu now. Projects open fastest if they are in the home folder of your Linux, not under /mnt/c.' 'Aixlarity 已加入「開始」功能表。建議將專案放在 Linux 家目錄，開啟速度通常比放在 /mnt/c 快。')
}

Install-Aixlarity
