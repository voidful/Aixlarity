-- Opt-in, per-link inbox. The desktop never sends a path or an encryption
-- key. An old link has no tag and cannot acquire one after pairing.
ALTER TABLE devices ADD COLUMN goal_tag TEXT;
ALTER TABLE devices ADD COLUMN can_receive INTEGER NOT NULL DEFAULT 0;
ALTER TABLE devices ADD COLUMN goal_nonce TEXT;
ALTER TABLE devices ADD COLUMN goal_box TEXT;
ALTER TABLE devices ADD COLUMN goal_deadline INTEGER;
ALTER TABLE devices ADD COLUMN goal_sequence INTEGER;
ALTER TABLE devices ADD COLUMN goal_result TEXT CHECK(goal_result IN ('pending','applied','denied','stale','failed','expired'));
