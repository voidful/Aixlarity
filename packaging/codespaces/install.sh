#!/bin/sh
# Installs Aixlarity in a GitHub codespace, or in another container of Debian or Ubuntu:
#
#   curl -fsSL https://raw.githubusercontent.com/voidful/Aixlarity/main/packaging/codespaces/install.sh | sh
#
# It does what packaging/install.sh does, asks nothing, because the machine was made for
# this, and adds Claude Code from Anthropic if there is none. It asks for no key and
# sends nothing anywhere: `aixlarity ui` asks for the key later.
set -eu

main() {
	if ! command -v curl >/dev/null 2>&1; then
		as_root apt-get update -qq
		as_root apt-get install -y -qq curl
	fi
	export AIXLARITY_YES=1 AIXLARITY_BIN=/usr/local/bin
	if [ -f packaging/install.sh ]; then
		sh packaging/install.sh
	else
		installer=$(mktemp)
		curl -fsSL -o "$installer" https://raw.githubusercontent.com/voidful/Aixlarity/main/packaging/install.sh
		sh "$installer"
		rm "$installer"
	fi
	if ! command -v claude >/dev/null 2>&1 && [ ! -x "$HOME/.local/bin/claude" ]; then
		case ${AIXLARITY_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}} in
		[zZ][hH]|[zZ][hH][-_.@]*) printf '\n正在安裝 Anthropic 的 Claude Code\n' ;;
		*) printf '\nInstalling Claude Code from Anthropic\n' ;;
		esac
		curl -fsSL https://claude.ai/install.sh | bash
	fi
}

as_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }

main
