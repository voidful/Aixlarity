#!/bin/sh
# Starts Aixlarity as the menu of a desktop does, and takes a picture of its window:
#
#   xvfb-run .github/scripts/on-a-desktop.sh <picture>
set -eu
openbox &
manager=$!
command=$(sed -n 's/^Exec=//p' /usr/share/applications/aixlarity.desktop)
cd "$HOME"
$command >said 2>&1 &
trap 'kill $manager 2>/dev/null || true; pkill -x aixlarity || true' EXIT
for try in $(seq 30); do
	# Its name is the title of the page, so the page is there, too.
	if xwininfo -root -tree | grep '"Aixlarity'; then
		sleep 3
		import -window root "$1"
		echo "Its window is open."
		exit 0
	fi
	sleep 1
done
cat said >&2
import -window root "$1"
echo "There is no window." >&2
exit 1
