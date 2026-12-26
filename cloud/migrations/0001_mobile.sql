-- The relay knows an alias and counters for one goal per bridge. There
-- is deliberately no generic RPC endpoint and no place for a repo path.
CREATE TABLE accounts(
  id TEXT PRIMARY KEY, email TEXT UNIQUE, recovery_hash TEXT UNIQUE, created INTEGER NOT NULL,
  CHECK ((email IS NULL) <> (recovery_hash IS NULL))
);
CREATE TABLE sessions(
  token_hash TEXT PRIMARY KEY, owner TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  expires INTEGER NOT NULL
);
CREATE INDEX sessions_owner ON sessions(owner);
CREATE TABLE otp(email TEXT PRIMARY KEY, digest TEXT NOT NULL, expires INTEGER NOT NULL, attempts INTEGER NOT NULL);
CREATE TABLE attempts(key TEXT PRIMARY KEY, hits INTEGER NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE pairs(
  owner TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, code_hash TEXT UNIQUE NOT NULL,
  expires INTEGER NOT NULL
);
CREATE TABLE devices(
  id TEXT PRIMARY KEY, owner TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  token_hash TEXT UNIQUE NOT NULL, label TEXT NOT NULL, allow_resume INTEGER NOT NULL,
  linked INTEGER NOT NULL, last_seen INTEGER, seq INTEGER, snapshot TEXT,
  command_id TEXT, action TEXT CHECK(action IN ('pause','resume','drain')),
  expected INTEGER, deadline INTEGER,
  result TEXT CHECK(result IN ('pending','applied','stale','denied','failed','expired'))
);
CREATE INDEX devices_owner ON devices(owner);
-- One store lineage has one owner. Save the encrypted reference for
-- periodic rechecks, not a JWT, signing key or complete order history.
CREATE TABLE subscriptions(
  purchase_key TEXT PRIMARY KEY, owner TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  store TEXT NOT NULL CHECK(store IN ('apple','google')), product TEXT NOT NULL,
  sealed TEXT NOT NULL, expires INTEGER NOT NULL, active INTEGER NOT NULL, state TEXT NOT NULL,
  checked INTEGER NOT NULL, next_check INTEGER NOT NULL, superseded INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX subscriptions_owner ON subscriptions(owner);
CREATE INDEX subscriptions_due ON subscriptions(next_check);
