-- Only the normalized fixed choices and a one-way withdrawal proof. The
-- sequential number is for the private reviewer. Never reuse it on deletion.
CREATE TABLE responses (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  answer TEXT NOT NULL CHECK (length(answer) <= 1024 AND json_valid(answer)),
  code TEXT NOT NULL UNIQUE CHECK (length(code) = 32 AND json_extract(answer, '$.id') = code),
  proof TEXT NOT NULL UNIQUE CHECK (length(proof) = 64),
  expires INTEGER NOT NULL DEFAULT (unixepoch() + 90 * 86400)
);
CREATE INDEX responses_expiry ON responses(expires);

-- Reviewers lose access at expiry even if the next cleanup has not run yet.
CREATE VIEW current_responses AS
  SELECT seq, answer FROM responses WHERE expires > unixepoch();

-- One aggregate counter, no identifiers. Keep a burst of submissions from
-- exhausting the shared free account's writes. Withdrawals remain available.
CREATE TABLE daily (
  day INTEGER PRIMARY KEY,
  total INTEGER NOT NULL
);
CREATE TRIGGER within_allowance BEFORE INSERT ON responses
WHEN (SELECT total FROM daily WHERE day = unixepoch()/86400) >= 1500
BEGIN
  SELECT RAISE(IGNORE);
END;
CREATE TRIGGER count_submissions AFTER INSERT ON responses
BEGIN
  INSERT INTO daily(day,total) VALUES (unixepoch()/86400, 1)
  ON CONFLICT(day) DO UPDATE SET total = total + 1;
END;
