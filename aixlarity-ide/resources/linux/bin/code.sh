#!/usr/bin/env sh
#
# Copyright (c) Microsoft Corporation. All rights reserved.
# Licensed under the MIT License. See License.txt in the project root for license information.

# when run in remote terminal, use the remote cli
if [ -n "$VSCODE_IPC_HOOK_CLI" ]; then
	REMOTE_CLI="$(which -a '@@APPNAME@@' | grep /remote-cli/)"
	if [ -n "$REMOTE_CLI" ]; then
		"$REMOTE_CLI" "$@"
		exit $?
	fi
fi

# Before Electron starts there is no translation service. Use the same
# language order as the installer, including an explicit English override.
case ${AIXLARITY_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}} in
	[zZ][hH]|[zZ][hH][-_.@]*) chinese=1 ;;
	*) chinese=0 ;;
esac

# Check for a Linux editor inside WSL.
if grep -qi Microsoft /proc/version && [ -z "$DONT_PROMPT_WSL_INSTALL" ]; then
	if [ "$chinese" = 1 ]; then
		printf '%s\n' '你正準備在 WSL 中啟動 Linux 版的 @@PRODNAME@@ 編輯器。若要使用 Windows 版，請在 Windows 中啟動。' >&2
		printf '仍要啟動 Linux 版嗎？輸入 y 繼續，按 Enter 取消。 [y/N] ' >&2
	else
		printf '%s\n' 'You are starting the Linux edition of the @@PRODNAME@@ editor in WSL. To use the Windows edition, start it from Windows.' >&2
		printf 'Start the Linux edition anyway? [y/N] ' >&2
	fi
	read -r YN
	YN=$(printf '%s' "$YN" | tr '[:upper:]' '[:lower:]')
	case "$YN" in
		y | yes )
		;;
		* )
			exit 1
		;;
	esac
	if [ "$chinese" = 1 ]; then
		printf '%s\n' '若不想再看到這個提示，請在啟動 @@PRODNAME@@ 前設定環境變數 DONT_PROMPT_WSL_INSTALL=1。' >&2
	else
		printf '%s\n' 'To skip this prompt, set DONT_PROMPT_WSL_INSTALL=1 before starting @@PRODNAME@@.' >&2
	fi
fi

# If root, ensure that --user-data-dir or --file-write is specified
if [ "$(id -u)" = "0" ]; then
	CAN_LAUNCH_AS_ROOT=
	for i in "$@"
	do
		case "$i" in
			--user-data-dir | --user-data-dir=* | --file-write | tunnel | serve-web )
				CAN_LAUNCH_AS_ROOT=1
			;;
		esac
	done
	if [ -z "$CAN_LAUNCH_AS_ROOT" ]; then
		if [ "$chinese" = 1 ]; then
			printf '%s\n' '以 root 身分啟動會讓編輯器取得系統管理權限。這次未啟動 @@PRODNAME@@，請改用一般使用者帳號。' >&2
		else
			printf '%s\n' 'Running the editor as root grants it administrator privileges. @@PRODNAME@@ did not start. Use a regular user account.' >&2
		fi
		exit 1
	fi
fi

if [ ! -L "$0" ]; then
	# if path is not a symlink, find relatively
	VSCODE_PATH="$(dirname "$0")/.."
else
	if command -v readlink >/dev/null; then
		# if readlink exists, follow the symlink and find relatively
		VSCODE_PATH="$(dirname "$(readlink -f "$0")")/.."
	else
		# else use the standard install location
		VSCODE_PATH="/usr/share/@@APPNAME@@"
	fi
fi

ELECTRON="$VSCODE_PATH/@@APPNAME@@"
CLI="$VSCODE_PATH/resources/app/out/cli.js"
ELECTRON_RUN_AS_NODE=1 "$ELECTRON" "$CLI" "$@"
exit $?
