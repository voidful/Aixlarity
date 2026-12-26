# Aixlarity mobile relay

[手機操作與建置](../mobile/README.md) · [訂閱模式與成本](BUSINESS.md) · [Live preview](https://mobile.aixlarity.com/)

A Cloudflare Worker and D1 database connect a [Flutter client](../mobile) to the Rust [foreground bridge](../crates/aixlarity-cli/src/mobile.rs) on macOS or Linux. The regular desktop UI remains local. This is a separate, opt-in relay with no general-purpose command endpoint. Use CLI 0.7.0 or later. For self-hosted installations update the Worker first. Older Workers reject the new counters.

## Local check

Use Node 22.22 or newer with npm, Python 3, Git and the Rust toolchain. After dependency installation the test suite uses in-memory SQLite, synthetic accounts and store responses. No AI keys or store credentials are needed.

```sh
cargo build --locked -p aixlarity
cd cloud
npm ci
npm run check
npm test
npm run migrate
npm run dev -- --ip 127.0.0.1 --port 8787
```

From another shell at the repository root, run the end-to-end test. It trusts only the temporary project it creates, uses a fake executor, checks the mobile status for private test data and removes the test account.

```sh
python3 cloud/tests/bridge_smoke.py target/debug/aixlarity http://127.0.0.1:8787
```

With the same local Worker running, exercise the real Flutter session and HTTP client against it. This test uses a simulated desktop and an in-memory credential store.

```sh
cd mobile
flutter pub get
flutter test integration/relay_test.dart
flutter test integration/desktop_test.dart
```

The second test starts a real local CLI, pairs with it through the Flutter session, verifies the counts and pause receipt against the running goal and unlinks. It creates an isolated home and Git project and uses a fake executor. By default it runs `../target/debug/aixlarity`. To check a release, set `AIXLARITY_TEST_BINARY` to the absolute path of the packaged CLI.

## What crosses the boundary

- A 32-byte random recovery credential is displayed once. Anyone with it can sign in again or delete the account. Save it in a password manager. There is no recovery service for lost codes. The phone stores its 30-day bearer token securely. D1 stores hashes of high-entropy credentials. Optional six-digit email codes are HMAC protected, short-lived and attempt-limited.
- A phone issues a single-use, 10-character code valid for five minutes. Type it at the desktop prompt. The relay receives the device alias and resume preference when linking. No progress is uploaded until the desktop user confirms the full account ID. Every link covers one goal. The token stays in the foreground process. Unpair from the app if the process cannot disconnect cleanly.
- The relay can read the latest status, counts by stage and scheduling reason, spending, budget, optional alias, and latest command and result. Transport uses HTTPS. There is no end-to-end encryption. No terminal, tool calls, project name, goal text, file path, permission decisions or source files travel through this protocol. Avoid confidential aliases.
- About every 10 seconds the desktop reports status. The phone polls only in the foreground. A 35-second freshness window blocks offline control. Each action carries a sequence and a short deadline. A pending command cannot be overwritten. The desktop rechecks trust, version and local state, and deduplicates retries. Acknowledgement requires an observed mode change. The engine inbox is asynchronous. A timeout or unlink cannot cancel a command already delivered to the engine. Confirm urgent stops locally.
- Free accounts may link one goal and request pause. Verified subscribers may link up to five and request drain. Resume also requires local `--allow-resume`, an eligible manual pause, prior execution, remaining budget and desktop safety checks. Review and approval remain local. Expiry disables new paid actions and extra pairing. Existing links remain available for observation and pause until disconnected.
- Sessions, codes and rate buckets expire. Scheduled cleanup removes unused links after five minutes and disconnected records after a day. Deleting an account removes sessions, links and entitlement records together. The relay cannot cancel store renewal or halt an independent desktop session.

## Operating a separate deployment

1. From this directory, use your Cloudflare login and create a new database with `npx wrangler d1 create YOUR_DATABASE --no-update-config`. Copy `wrangler.jsonc` to the ignored `wrangler.local.jsonc`. Set your unique Worker name, D1 name and ID, and a new custom domain route under your control. Keep the binding named DB. Do not point a development Worker at an existing production database.
2. Apply migrations with `npx wrangler d1 migrations apply DB --remote --config wrangler.local.jsonc`. Deploy with `npx wrangler deploy --config wrangler.local.jsonc`. Check `/health`, `/v1/config`, `/privacy`, `/terms` and `/delete`. Use `--server` on the CLI and `--dart-define=AIXLARITY_API=https://your-relay.example` when building the client. Use only an origin you trust.
3. Keep recovery enabled for existing accounts. Email requires a verified sender, a Workers Email Sending binding named EMAIL, EMAIL_FROM and a secret OTP_SECRET with at least 32 random characters. It is disabled by default. Email identities and recovery identities are separate. Review [sending limits](https://developers.cloudflare.com/email-service/platform/pricing/) first. Do not commit credentials or enable request-body logging.
4. Keep ENABLE_BILLING false for the preview. The opt-in path requires both stores, the products documented in the client, APPLE_ISSUER_ID, APPLE_KEY_ID, APPLE_PRIVATE_KEY, GOOGLE_SERVICE_ACCOUNT_EMAIL, GOOGLE_PRIVATE_KEY and RECEIPT_KEY. Supply secrets with Wrangler secret bindings. Keys are PKCS#8 PEM. RECEIPT_KEY is 32 random bytes encoded as unpadded base64url. Preserve it to recheck subscriptions. Changing it without migrating existing ciphertext invalidates those checks.
5. Verification fetches store state server-side, checks ownership and persists encrypted references. A successful check is usable for at most 12 hours or until expiry. The 15-minute preview schedule checks at most five due subscriptions per tick, 120 per six hours before retries. Before scaling, shorten the renewal interval between batches or add a queue with monitoring. Check actual limits and current store policies. See the [launch checklist](BUSINESS.md) for live-store work still outstanding.
