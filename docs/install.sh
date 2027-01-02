#!/bin/sh
# Installs Aixlarity on macOS, on Linux, and on the Linux inside of Windows (WSL2):
#
#   curl -fsSL https://aixlarity.com/install.sh | sh
#
# The program comes from the latest release and is compared with its checksum. If there
# is none that runs here, it is built from its source, which takes some minutes. It goes
# into ~/.local/bin; on a Mac, the app goes into ~/Applications. On Linux this also needs
# bubblewrap and socat, from which the cages for agents are made. Nothing outside of your
# home folder changes before you say yes, and nothing about you is sent anywhere.
#
# To choose:  AIXLARITY_BIN   where the program goes
#             AIXLARITY_YES   if set, everything it would ask is answered with yes
#             AIXLARITY_LANG zh-TW or en, before the terminal locale
#             AIXLARITY_FROM  address of the files of another release
# To remove:  rm ~/.local/bin/aixlarity; rm -r ~/Applications/Aixlarity.app
set -eu

repository=https://github.com/voidful/Aixlarity
from=${AIXLARITY_FROM:-$repository/releases/latest/download}
bin=${AIXLARITY_BIN:-$HOME/.local/bin}

# curl | sh cannot fetch a translation file before asking about installation.
# Choose the same locale as the CLI and never evaluate a translated string.
case ${AIXLARITY_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}} in
[zZ][hH]|[zZ][hH][-_.@]*) chinese=1 ;;
*) chinese=0 ;;
esac
message() { if [ "$chinese" = 1 ]; then printf '%s' "$2"; else printf '%s' "$1"; fi; }
say() { printf '\n%s\n' "$(message "$@")"; }
have() { command -v "$1" >/dev/null 2>&1; }
as_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }
fail() {
	printf '\n%s\n' "$(message "$@")" >&2
	exit 1
}

# This text itself may come through the standard input, so the answer has to come from
# the terminal. Without one nobody has said yes.
ask() {
	[ -z "${AIXLARITY_YES:-}" ] || return 0
	(: </dev/tty) 2>/dev/null || return 1
	printf '\n%s [y/N] ' "$(message "$@")" >/dev/tty
	read -r answer </dev/tty || return 1
	case $answer in [yY]*) ;; *) return 1 ;; esac
}

# "program:package" for each that has to be here
need() {
	missing=
	for pair in "$@"; do
		have "${pair%%:*}" || missing="$missing ${pair#*:}"
	done
	[ -n "$missing" ] || return 0
	if have apt-get; then
		install="apt-get install -y -qq --no-install-recommends"
	elif have dnf; then
		install="dnf install -y -q"
	elif have pacman; then
		install="pacman -S --noconfirm --needed"
	elif have zypper; then
		install="zypper --non-interactive --quiet install"
	else
		fail "Install these with your package manager, then run this once more:$missing" "請先透過套件管理工具安裝下列套件，再重新執行安裝程式。$missing"
	fi
	ask "This needs$missing. Install with 'sudo ${install%% *}'?" "需要安裝${missing}。要使用 'sudo ${install%% *}' 安裝嗎？" ||
		fail "Install these first, then run this once more: sudo $install$missing" "請先執行以下指令安裝必要套件，再重新執行安裝程式。sudo $install$missing"
	say "Installing$missing" "正在安裝$missing"
	! have apt-get || as_root apt-get update -qq
	# shellcheck disable=SC2086 # one word for each package
	as_root env DEBIAN_FRONTEND=noninteractive $install $missing
}

# ---- the program ----

checksum() { if have sha256sum; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# Takes a file of the release, but only as it was when it was released.
fetch() {
	[ -f "$work/SHASUMS256.txt" ] ||
		curl -fsSL -o "$work/SHASUMS256.txt" "$from/SHASUMS256.txt" 2>/dev/null || return 1
	expected=$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1; exit }' "$work/SHASUMS256.txt")
	[ -n "$expected" ] || return 1
	curl -fsSL -o "$work/$1" "$from/$1" 2>/dev/null || return 1
	[ "$(checksum "$work/$1")" = "$expected" ] || fail "$1 is not the file that was released. Nothing was installed." "檔案 $1 的檢查碼與發行版不符，已停止安裝。"
}

# An older release does not know the screen, and a system may be too old for a newer one.
from_release() {
	name=aixlarity-cli-$system-$machine
	fetch "$name" || return 1
	chmod +x "$work/$name"
	"$work/$name" ui --help >/dev/null 2>&1 || return 1
	mv "$work/$name" "$work/aixlarity"
}

from_source() {
	say "There is no finished program for this computer yet, so this builds one. That takes some minutes, but only once." "這台電腦沒有適用的預先編譯版本，將改用原始碼編譯。第一次需要幾分鐘。"
	if [ "$system" = darwin ]; then
		xcode-select -p >/dev/null 2>&1 ||
			fail "Building needs Apple's command line tools. Run this, then the installer once more: xcode-select --install" "編譯需要 Apple 命令列工具。請執行 xcode-select --install，再重新執行安裝程式。"
	else
		need cc:gcc
	fi
	if ! have cargo && [ -x "${CARGO_HOME:-$HOME/.cargo}/bin/cargo" ]; then
		PATH=${CARGO_HOME:-$HOME/.cargo}/bin:$PATH
	fi
	if ! have cargo; then
		ask "Building needs Rust. Install it from rustup.rs into your home folder?" "編譯需要 Rust。要從 rustup.rs 下載 Rust，並安裝到你的家目錄嗎？" ||
			fail "Install Rust from https://rustup.rs first, then run this once more." "請先從 https://rustup.rs 安裝 Rust，再重新執行安裝程式。"
		curl -fsSL https://sh.rustup.rs | sh -s -- -y --quiet --profile minimal
		PATH=${CARGO_HOME:-$HOME/.cargo}/bin:$PATH
	fi
	if [ -f crates/aixlarity-cli/Cargo.toml ]; then
		cargo build --release --locked --bin aixlarity
		cp "${CARGO_TARGET_DIR:-target}/release/aixlarity" "$work/"
	else
		cargo install --locked --git "$repository" --root "$work/built" aixlarity
		mv "$work/built/bin/aixlarity" "$work/"
	fi
}

# In one step, so that a copy that is at work is not cut off.
put_program() {
	if mkdir -p "$bin" 2>/dev/null && [ -w "$bin" ]; then
		cp "$work/aixlarity" "$bin/.aixlarity.new"
		chmod 755 "$bin/.aixlarity.new"
		mv -f "$bin/.aixlarity.new" "$bin/aixlarity"
	else
		ask "Writing to $bin needs administrator privileges. Install there with sudo?" "寫入 $bin 需要系統管理員權限。要使用 sudo 安裝嗎？" ||
			fail "Choose a writable directory with AIXLARITY_BIN, then try again." "請用 AIXLARITY_BIN 指定可寫入的目錄，再重新安裝。"
		as_root install -m 755 "$work/aixlarity" "$bin/aixlarity"
	fi
}

on_path() {
	case ":$PATH:" in *":$bin:"*) return 0 ;; esac
	case ${SHELL##*/} in
	zsh) profile=$HOME/.zshrc ;;
	bash) if [ "$system" = darwin ]; then profile=$HOME/.bash_profile; else profile=$HOME/.bashrc; fi ;;
	*) profile=$HOME/.profile ;;
	esac
	case $bin in
	"$HOME"/*) line="export PATH=\"\$HOME/${bin#"$HOME"/}:\$PATH\"" ;;
	*) line="export PATH=\"$bin:\$PATH\"" ;;
	esac
	if [ -f "$profile" ] && grep -qF "$line" "$profile"; then
		return 1
	fi
	if ask "Your terminal does not look for programs in $bin. Add it in $profile?" "終端機目前不會在 $bin 找執行檔。要在 $profile 把這個路徑加入 PATH 嗎？"; then
		printf '\n%s\n' "$line" >>"$profile"
	else
		say "To start it by its name, add this line to $profile: $line" "若要直接輸入 aixlarity 啟動，請在 $profile 加入這一行：$line"
	fi
	return 1
}

# ---- what only one system needs ----

# macOS warns about an app without a paid signature that came with a browser. This one
# comes with curl and with its checksum.
mac_app() {
	image=Aixlarity-app-mac-$machine.dmg
	fetch "$image" || return 0
	app=$HOME/Applications/Aixlarity.app
	if [ -e "$app" ]; then
		# A matching filename alone cannot identify an existing installation.
		known=$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$app/Contents/Info.plist" 2>/dev/null || true)
		if [ "$known" != ai.aixlarity.app ]; then
			say "$app is another program, so the app was not installed." "已有其他程式使用 ${app}，已保留原程式，略過桌面版安裝。"
			return 0
		fi
	fi
	mkdir "$work/image"
	hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/image" "$work/$image"
	mkdir -p "$HOME/Applications"
	rm -rf "$app.new"
	cp -R "$work/image/Aixlarity.app" "$app.new"
	hdiutil detach -quiet "$work/image"
	rm -rf "$app"
	mv "$app.new" "$app"
	start="Open Aixlarity in ~/Applications, or"
	start_tw="請在 ~/Applications 開啟 Aixlarity，或"
}

cage_works() { bwrap --unshare-all --ro-bind / / --dev /dev --proc /proc true 2>/dev/null; }

# Ubuntu lets no program make a cage before somebody allows it. This is what the
# documentation of Claude Code tells its users to do as well:
# https://code.claude.com/docs/en/sandbox-troubleshooting
allow_cages() {
	[ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null)" = 1 ] || return 0
	ask "This Ubuntu lets no program make a cage, and agents work in one. Allow it for bubblewrap, in /etc/apparmor.d/bwrap?" "Ubuntu 目前不允許建立代理所需的沙箱。要將 bubblewrap 的權限設定寫入 /etc/apparmor.d/bwrap 嗎？" || return 0
	as_root tee /etc/apparmor.d/bwrap >/dev/null <<'PROFILE'
abi <abi/4.0>,
include <tunables/global>

profile bwrap /usr/bin/bwrap flags=(unconfined) {
  userns,
  include if exists <local/bwrap>
}
PROFILE
	as_root apparmor_parser -r /etc/apparmor.d/bwrap
}

linux_cages() {
	cage_works || allow_cages
	cage_works && return
	say "It is installed, but no cage can be made here, and real agents need one. The demo works without." "Aixlarity 已安裝。這裡目前無法建立代理需要的沙箱，你仍可使用內建示範。"
	case $(uname -r) in
	*-Microsoft) say "This is WSL1. In PowerShell: wsl --set-version ${WSL_DISTRO_NAME:-Ubuntu} 2" "你目前使用 WSL 1。請在 PowerShell 執行 wsl --set-version ${WSL_DISTRO_NAME:-Ubuntu} 2" ;;
	*) say "In a container it needs more rights: $repository/blob/main/packaging/codespaces/devcontainer.json" "在容器中執行需要額外權限，請參考 $repository/blob/main/packaging/codespaces/devcontainer.json" ;;
	esac
}

# All in one function: if the connection breaks, no half of this text is run.
main() {
	case $(uname -s) in
	Darwin) system=darwin ;;
	Linux) system=linux ;;
	*) fail "This is for macOS and Linux. On Windows, in PowerShell: irm https://aixlarity.com/install.ps1 | iex" "這個安裝程式適用於 macOS 和 Linux。若使用 Windows，請在 PowerShell 執行 irm https://aixlarity.com/install.ps1 | iex" ;;
	esac
	case $(uname -m) in
	x86_64) machine=x64 ;;
	aarch64 | arm64) machine=arm64 ;;
	*) machine=unknown ;;
	esac
	work=$(mktemp -d)
	trap 'rm -rf "$work"' EXIT
	[ "$system" = darwin ] || need curl:curl git:git bwrap:bubblewrap socat:socat ps:procps

	# In a checkout of Aixlarity somebody wants to see that one.
	if [ -n "${AIXLARITY_FROM:-}" ] || [ ! -f crates/aixlarity-cli/Cargo.toml ]; then
		from_release || from_source
	else
		from_source
	fi
	put_program
	start=
	start_tw=
	[ "$system" = linux ] || mac_app

	version=$("$bin/aixlarity" --version)
	say "$version is installed." "已安裝 ${version}。"
	[ "$system" = darwin ] || linux_cages
	case $bin in "$HOME"/*) name="~/${bin#"$HOME"/}/aixlarity" ;; *) name=$bin/aixlarity ;; esac
	! on_path || name=aixlarity
	say "${start:-To begin,} type in the folder of a project: $name ui" "${start_tw:-請}在專案資料夾中執行 $name ui"
}

main "$@"
