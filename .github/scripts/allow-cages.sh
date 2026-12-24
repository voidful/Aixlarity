#!/bin/sh
# Agents and checks run in a cage made by bubblewrap, and Ubuntu lets no program make
# one before somebody allows it. This is what the documentation of Claude Code tells
# its users to do: https://code.claude.com/docs/en/sandbox-troubleshooting
set -eu
sudo apt-get update -qq
sudo apt-get install -y -qq bubblewrap socat
sudo tee /etc/apparmor.d/bwrap >/dev/null <<'EOF'
abi <abi/4.0>,
include <tunables/global>

profile bwrap /usr/bin/bwrap flags=(unconfined) {
  userns,
  include if exists <local/bwrap>
}
EOF
sudo systemctl reload apparmor
bwrap --unshare-all --ro-bind / / --dev /dev --proc /proc true
