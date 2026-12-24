//! Goals live for weeks, and programs get updated in between. What an older version
//! wrote down has to make sense to every later one.
//!
//! `tests/data/goal-0.1.3.jsonl` is the journal of a real goal: version 0.1.3 worked on
//! its own demo until it was killed. Never change that file to make a test pass; add the
//! journal of a later version next to it when the format has grown.

use aixlarity_core::goals::board::{Board, Phase};
use aixlarity_core::goals::journal::Journal;
use aixlarity_core::goals::view;

#[test]
fn a_goal_of_version_0_1_3_still_opens() {
    let kept = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/goal-0.1.3.jsonl");
    let records = Journal::read(kept.as_ref()).unwrap();
    assert_eq!(records.len(), 98);
    let board = Board::replay(&records).unwrap();
    assert_eq!(board.tickets.len(), 30);
    let integrated = |ticket: &&_| matches!(ticket, Phase::Integrated { .. });
    let phases = board.tickets.iter().map(|ticket| &ticket.phase);
    assert_eq!(phases.filter(integrated).count(), 17);

    let goal = view::goal(&board, false, records.last().unwrap().at);
    assert_eq!((goal.counts.integrated, goal.counts.total), (17, 30));
    assert!(!goal.needs.is_empty(), "it had asked the user something");
}
