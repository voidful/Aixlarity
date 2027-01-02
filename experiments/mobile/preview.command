#!/bin/sh
# Source and staged copies live two directories below the project root.
# No wrangler login, public listener or live purchase is involved.
set -eu
root=$(CDPATH='' cd -P "$(dirname "$0")/../.." && pwd)
cd "$root/cloud"
if [ ! -d node_modules/miniflare ]; then
    echo "請在 cloud 資料夾執行 npm ci，安裝本機測試工具。" >&2
    exit 1
fi
# Finder starts Terminal without necessarily loading nvm. Use only an
# installation belonging to this user or a standard installation path.
node=$(command -v node || true)
for candidate in "$node" "$HOME"/.nvm/versions/node/v*/bin/node /opt/homebrew/bin/node /usr/local/bin/node; do
    if [ -x "$candidate" ] && "$candidate" -e 'process.exit(Number(process.versions.node.split(".")[0]) >= 22 ? 0 : 1)'; then
        node=$candidate
        break
    fi
    node=
done
if [ -z "$node" ]; then
    echo "請先安裝 Node.js 22 或更新版本。" >&2
    exit 1
fi
binary="$root/target/local-preview/Aixlarity Local.app/Contents/Helpers/aixlarity"
if [ ! -x "$binary" ]; then binary="$root/target/debug/aixlarity"; fi
if [ ! -x "$binary" ]; then
    echo "請先在專案根目錄執行 cargo build -p aixlarity。" >&2
    exit 1
fi
export AIXLARITY_TEST_BINARY="$binary"
echo "這是本機試用版，測試帳號有一小時的 Pro 權限。請勿使用正式帳號或復原碼。"
echo "請保持這個視窗開啟。按 Control+C 即可結束並清除測試資料庫。"
exec "$node" tests/mobile.mjs --simulator 61979 --pro-fixture "$@"
