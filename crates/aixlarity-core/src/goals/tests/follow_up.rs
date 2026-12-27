//! Exercise the full owner command and journal path. A passing scripted
//! executor cannot clear a personal concern on the owner's behalf.
use super::*;
use journal::Event;
use spec::Edit;
use view::{CorrectionProof, FollowUp, FollowUpState, InstructionCheck, Verdict};

struct Case {
    sample: Sample,
    goals: Goals,
    store: Store,
    note: u64,
    commit: String,
    _history: LocalHistory,
}

fn say(text: &str) -> Command {
    Command::Say {
        tickets: vec![],
        text: text.into(),
    }
}

fn edit(edit: Edit) -> Command {
    Command::Edit {
        edit: Box::new(edit),
    }
}

fn request(from: FollowUp, ticket: TicketSpec) -> Command {
    Command::FollowUp {
        from,
        ticket: Box::new(ticket),
    }
}

impl Case {
    async fn new() -> Self {
        let (sample, goals) = goals().await;
        let history = LocalHistory(local_data_dir(&sample.project.root));
        let store = goals.create(&goal("write hello.txt first")).await.unwrap();
        goals
            .tell(&store, &say("Check the result against the brief"))
            .await
            .unwrap();
        goals
            .tell(
                &store,
                &Command::Mode {
                    mode: Mode::Running,
                },
            )
            .await
            .unwrap();
        assert_eq!(work(&goals, &store).await, Outcome::Done);
        let before = goals.board(&store).unwrap();
        let case = Self {
            sample,
            goals,
            store,
            note: before.guidance[0].id,
            commit: before.head,
            _history: history,
        };
        assert_eq!(case.assess(0, Verdict::NeedsChanges, None).unwrap(), 1);
        case
    }

    fn assess(
        &self,
        previous: u64,
        verdict: Verdict,
        proof: Option<(&str, &str)>,
    ) -> io::Result<u64> {
        self.store
            .check_instruction(&InstructionCheck {
                ticket: "a".into(),
                note: self.note,
                commit: self.commit.clone(),
                previous,
                verdict,
                follow_up: proof.map(|(id, commit)| CorrectionProof {
                    id: id.into(),
                    commit: commit.into(),
                }),
            })
            .map(|a| a.revision)
    }

    fn board(&self) -> Board {
        self.goals.board(&self.store).unwrap()
    }

    fn draft(&self) -> (FollowUp, TicketSpec) {
        let board = self.board();
        let report = self.store.deliveries(&board, Some(self.note));
        let original = report.work("a").unwrap();
        let fix = original.follow_up.as_ref().unwrap();
        assert!(matches!(fix.state, FollowUpState::Available));
        assert!(fix.commit.is_none());
        let from = FollowUp {
            ticket: "a".into(),
            note: self.note,
            commit: self.commit.clone(),
            previous: original.assessment.unwrap().revision,
        };
        let ticket = serde_json::from_value(json!({
            "id":fix.id, "title":"Check the greeting", "instructions":"write hello.txt revised",
            "depends_on":["a"], "mandate": {"write":["hello.txt"]},
            "checks":[{"name":"verify", "run":"grep revised hello.txt"}]
        }))
        .unwrap();
        (from, ticket)
    }

    async fn tell(&self, command: &Command) -> io::Result<bool> {
        self.goals.tell(&self.store, command).await
    }

    async fn run(&self) -> Outcome {
        work(&self.goals, &self.store).await
    }

    async fn finish(self) {
        assert!(!self.sample.project.root.join("hello.txt").exists());
        assert_eq!(self.store.last_seen(), Some(0));
        self.goals.remove(&self.store).await.unwrap();
    }
}

#[tokio::test]
async fn owner_counters_follow_the_link_without_changing_the_journal() {
    let c = Case::new().await;
    let counts = || {
        let before = c.board();
        let groups = c.store.instruction_corrections(&before).unwrap();
        assert_eq!(before.sequence, c.board().sequence);
        let whole: view::Corrections = groups.values().sum();
        assert_eq!(
            whole.total(),
            c.store
                .instruction_issues(&before)
                .unwrap()
                .values()
                .sum::<usize>()
        );
        [whole.no_ticket, whole.held, whole.pending, whole.ready]
    };
    assert_eq!(counts(), [1, 0, 0, 0]);
    let (source, ticket) = c.draft();
    let id = ticket.id.clone();
    c.tell(&request(source, ticket)).await.unwrap();
    assert_eq!(counts(), [0, 1, 0, 0]);
    c.tell(&Command::Hold {
        tickets: vec![id.clone()],
        on: false,
    })
    .await
    .unwrap();
    assert_eq!(counts(), [0, 0, 1, 0]);
    assert_eq!(c.run().await, Outcome::Done);
    assert_eq!(counts(), [0, 0, 0, 1]);
    let integrated = c.board();
    c.assess(1, Verdict::Resolved, Some((&id, &integrated.head)))
        .unwrap();
    assert_eq!(counts(), [0; 4]);
    assert_eq!(c.board().sequence, integrated.sequence);
    c.finish().await;
}

#[tokio::test]
async fn only_the_exact_current_assessment_can_create_a_correction() {
    let c = Case::new().await;
    let before = c.board();
    let (source, ticket) = c.draft();
    let initial = request(source.clone(), ticket.clone());
    let forged = edit(Edit {
        add: vec![ticket.clone()],
        follow_up_of: Some("a".into()),
        ..Edit::default()
    });
    assert!(c.tell(&forged).await.is_err());
    for wrong in [
        FollowUp {
            note: c.note + 1,
            ..source.clone()
        },
        FollowUp {
            commit: before.base.clone(),
            ..source.clone()
        },
        FollowUp {
            previous: 2,
            ..source.clone()
        },
        FollowUp {
            ticket: "other".into(),
            ..source.clone()
        },
    ] {
        assert!(c.tell(&request(wrong, ticket.clone())).await.is_err());
    }
    for wrong in [
        TicketSpec {
            id: "elsewhere".into(),
            ..ticket.clone()
        },
        TicketSpec {
            depends_on: vec![],
            ..ticket.clone()
        },
        TicketSpec {
            checks: vec![],
            ..ticket.clone()
        },
    ] {
        assert!(c.tell(&request(source.clone(), wrong)).await.is_err());
    }
    assert_eq!(c.board().sequence, before.sequence);
    // The other window clears the concern after a successful enqueue.
    let queued = c.store.enqueue(&initial).unwrap();
    c.assess(1, Verdict::Clear, None).unwrap();
    c.tell(&say("An unrelated direction")).await.unwrap();
    assert!(c
        .store
        .read()
        .unwrap()
        .iter()
        .any(|r| matches!(&r.event, Event::Refused {command,..} if command == &queued)));
    assert_eq!(c.board().tickets.len(), 1);
    c.assess(2, Verdict::NeedsChanges, None).unwrap();
    assert!(c.tell(&initial).await.is_err());
    assert_ne!(ticket.id, c.draft().1.id);
    c.finish().await;
}

#[tokio::test]
async fn the_first_record_and_an_undo_both_preserve_the_hold_and_dependency() {
    let c = Case::new().await;
    let (source, ticket) = c.draft();
    let id = ticket.id.clone();
    let current = request(source, ticket.clone());
    assert!(!c.tell(&current).await.unwrap());
    assert!(c.tell(&current).await.is_err());
    let records = c.store.read().unwrap();
    let added = records
        .iter()
        .position(|r| {
            matches!(&r.event,
        Event::Edited { edit, .. } if edit.follow_up_of.as_deref() == Some("a"))
        })
        .unwrap();
    let replay = Board::replay(&records[..=added]).unwrap();
    assert_eq!(replay.tickets.len(), 2);
    let index = replay.position(&id).unwrap();
    assert!(replay.tickets[index].held);
    assert_eq!(replay.ticket_spec(index).depends_on, ["a"]);
    assert_eq!(replay.tickets[index].follow_up_of, Some(0));
    assert!(replay.ticket_spec(index).mandate.network.is_empty());
    assert!(!serde_json::to_string(&records[added])
        .unwrap()
        .contains("needs_changes"));
    let detached = TicketSpec {
        depends_on: vec![],
        ..ticket.clone()
    };
    assert!(c
        .tell(&edit(Edit {
            change: vec![detached],
            ..Edit::default()
        }))
        .await
        .is_err());
    c.tell(&edit(Edit {
        remove: vec![id.clone()],
        ..Edit::default()
    }))
    .await
    .unwrap();
    c.tell(&edit(Edit {
        add: vec![ticket],
        ..Edit::default()
    }))
    .await
    .unwrap();
    assert_eq!(c.run().await, Outcome::Waiting(scheduler::Stuck::NeedsYou));
    let still = c.board();
    assert_eq!(still.tickets[index].follow_up_of, Some(0));
    assert!(still.tickets[index].held);
    assert_eq!(still.tickets[index].attempt, 0);
    assert_eq!(still.head, c.commit);
    c.finish().await;
}

#[tokio::test]
async fn inspect_only_the_two_relevant_commits_and_verify_both_before_resolving() {
    let c = Case::new().await;
    let (source, ticket) = c.draft();
    let id = ticket.id.clone();
    c.tell(&request(source, ticket)).await.unwrap();
    // Someone else can integrate between the first check and the repair.
    let unrelated = serde_json::from_value(json!({
        "id":"another","title":"A separate job", "instructions":"write other.txt separate",
        "mandate":{"write":["other.txt"]}, "checks":[{"name":"ok","run":"test -s other.txt"}]
    }))
    .unwrap();
    c.tell(&edit(Edit {
        add: vec![unrelated],
        ..Edit::default()
    }))
    .await
    .unwrap();
    assert_eq!(c.run().await, Outcome::Waiting(scheduler::Stuck::NeedsYou));
    let between = c.board();
    assert_ne!(between.head, c.commit);
    let confirm =
        |ticket: &str, commit: &str| c.assess(1, Verdict::Resolved, Some((ticket, commit)));
    assert!(confirm(&id, &c.commit).is_err());
    c.tell(&Command::Hold {
        tickets: vec![id.clone()],
        on: false,
    })
    .await
    .unwrap();
    assert_eq!(c.run().await, Outcome::Done);
    let after = c.board();
    assert_ne!(after.head, c.commit);
    assert_eq!(after.tickets[after.position(&id).unwrap()].attempt, 1);
    assert_eq!(
        c.store.instruction_issues(&after).unwrap().get(&c.note),
        Some(&1)
    );
    assert!(confirm("a", &after.head).is_err());
    assert!(confirm(&id, &c.commit).is_err());
    assert!(confirm(&id, &between.head).is_err());
    assert!(c.assess(1, Verdict::Resolved, None).is_err());
    assert_eq!(confirm(&id, &after.head).unwrap(), 2);
    assert!(confirm(&id, &after.head).is_err());
    let fresh = c.board();
    assert_eq!(fresh.sequence, after.sequence);
    assert!(c.store.instruction_issues(&fresh).unwrap().is_empty());
    let report = c.store.deliveries(&fresh, Some(c.note));
    let original = report.work("a").unwrap();
    assert_eq!(original.assessment.unwrap().verdict, Verdict::Resolved);
    let fix = original.follow_up.as_ref().unwrap();
    assert_eq!(fix.commit, Some(after.head.as_str()));
    assert_eq!(fix.original.verdict, Verdict::NeedsChanges);
    assert_eq!((fix.checks, fix.passed), (1, 1));
    let (first, corrected) = original
        .patches(&Hub::open(c.store.hub()), usize::MAX)
        .await
        .unwrap();
    assert!(first.contains("+first") && !first.contains("revised"));
    let corrected = corrected.unwrap();
    assert!(corrected.contains("+revised") && !corrected.contains("other.txt"));
    let path = c.store.dir.join(format!("instruction-{}.json", c.note));
    let intact = fs::read(&path).unwrap();
    let mut changed: serde_json::Value = serde_json::from_slice(&intact).unwrap();
    changed["tickets"]["a"]["resolved"]["commit"] = json!(between.head);
    fs::write(&path, changed.to_string()).unwrap();
    assert!(c.store.deliveries(&fresh, Some(c.note)).checks_unavailable);
    assert!(c.store.instruction_issues(&fresh).is_err());
    fs::write(&path, intact).unwrap();
    c.assess(2, Verdict::NeedsChanges, None).unwrap();
    assert_eq!(
        c.store.instruction_issues(&fresh).unwrap().get(&c.note),
        Some(&1)
    );
    assert_ne!(c.draft().1.id, id);
    c.finish().await;
}

#[tokio::test]
async fn an_unrelated_ticket_with_the_same_id_and_dependency_cannot_stand_in_for_a_fix() {
    let c = Case::new().await;
    let (source, ticket) = c.draft();
    c.tell(&edit(Edit {
        add: vec![ticket.clone()],
        ..Edit::default()
    }))
    .await
    .unwrap();
    assert!(c.tell(&request(source, ticket.clone())).await.is_err());
    assert_eq!(c.run().await, Outcome::Done);
    let now = c.board();
    let (source, next) = c.draft();
    assert_ne!(next.id, ticket.id);
    assert!(c
        .assess(1, Verdict::Resolved, Some((&ticket.id, &now.head)))
        .is_err());
    assert_eq!(
        c.store.instruction_issues(&now).unwrap().get(&c.note),
        Some(&1)
    );
    assert!(!c.tell(&request(source, next.clone())).await.unwrap());
    assert!(c.goals.ticket(&c.store, &next.id).unwrap().held);
    c.finish().await;
}
