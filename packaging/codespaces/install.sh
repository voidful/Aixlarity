#!/bin/sh
# Installs Aixlarity in a GitHub codespace, or on another Debian or Ubuntu machine:
#
#   curl -fsSL https://raw.githubusercontent.com/voidful/Aixlarity/main/packaging/codespaces/install.sh | sh
#
# It adds the program `aixlarity`, Claude Code from Anthropic if there is none, and
# bubblewrap and socat, from which the cages for agents and checks are made. It asks
# for no key and sends nothing anywhere: `aixlarity ui` asks for the key later.
set -eu

repository=https://github.com/voidful/Aixlarity
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

say() { printf '\n%s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }
as_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }
knows_the_screen() { "$1" ui --help >/dev/null 2>&1; }

if [ "$(uname -s)" != Linux ] || ! have apt-get; then
	echo "This is for Debian and Ubuntu. Elsewhere: cargo install --locked --git $repository aixlarity" >&2
	exit 1
fi

# "program:package" for what is not here yet
add() {
	missing=
	for pair in "$@"; do
		have "${pair%%:*}" || missing="$missing ${pair#*:}"
	done
	[ -n "$missing" ] || return 0
	say "Installing$missing"
	as_root apt-get update -qq
	# shellcheck disable=SC2086 # one word for each package
	as_root env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends $missing
}

# The program from the latest release, if there is one that runs here and is new enough.
from_release() {
	case $(uname -m) in
	x86_64) name=aixlarity-cli-linux-x64 ;;
	aarch64 | arm64) name=aixlarity-cli-linux-arm64 ;;
	*) return 1 ;;
	esac
	for file in "$name" SHASUMS256.txt; do
		curl -fsSL -o "$work/$file" "$repository/releases/latest/download/$file" || return 1
	done
	(cd "$work" && grep "[ *]$name\$" SHASUMS256.txt | sha256sum -c --status) || return 1
	chmod +x "$work/$name"
	knows_the_screen "$work/$name" || return 1
	mv "$work/$name" "$work/aixlarity"
}

from_source() {
	add cc:build-essential
	if ! have cargo; then
		say "Installing Rust, which builds the program"
		curl -fsSL https://sh.rustup.rs | sh -s -- -y --quiet --profile minimal
		PATH=${CARGO_HOME:-$HOME/.cargo}/bin:$PATH
	fi
	say "Building the program. That takes some minutes, but only once"
	if [ -f crates/aixlarity-cli/Cargo.toml ]; then
		cargo build --release --locked --bin aixlarity
		cp target/release/aixlarity "$work/"
	else
		cargo install --locked --git "$repository" --root "$work/built" aixlarity
		mv "$work/built/bin/aixlarity" "$work/"
	fi
}

add curl:curl git:git bwrap:bubblewrap socat:socat ps:procps

if ! have claude && [ ! -x "$HOME/.local/bin/claude" ]; then
	say "Installing Claude Code from Anthropic"
	curl -fsSL https://claude.ai/install.sh | bash
fi

# In a checkout of Aixlarity somebody wants to see that one.
if [ -f crates/aixlarity-cli/Cargo.toml ] || ! from_release; then
	from_source
fi
as_root install -m 755 "$work/aixlarity" /usr/local/bin/aixlarity

if bwrap --unshare-all --ro-bind / / --dev /dev --proc /proc true 2>/dev/null; then
	say "$(aixlarity --version) is ready, and agents work in a cage. Start it with: aixlarity ui"
else
	say "$(aixlarity --version) is installed, but this container allows no cages, and real agents need them."
	echo "In a codespace, add this file to your repository. It asks for the rights: $repository/blob/main/packaging/codespaces/devcontainer.json"
fi
