//! Generate the four snapshots shown on /try/#allocation. A scripted planner
//! proposes the same five independent file scopes every time. No executable,
//! workspace, account or network access is needed by the example.
//!
//! cargo run --quiet --example quota_lesson > experiments/try/quotas.json
use aixlarity_core::goals::{
    allocation::compare,
    board::Board,
    journal::{Event, PlanOutcome, Record},
    scheduler::explain,
    spec::{Edit, GoalSpec, Quotas},
};
use serde_json::{json, Value};

fn limits(claude: u8, codex: u8) -> Quotas {
    serde_json::from_value(json!({
        "claude": { "usd": claude, "workers": 3 },
        "codex": { "usd": codex, "workers": 2 }
    }))
    .unwrap()
}

fn checkout() -> Board {
    let tickets: Vec<_> = ["prices", "receipt", "coupon", "guide", "total"]
        .map(|id| {
            let dependencies = if id == "total" {
                vec!["prices", "receipt", "coupon"]
            } else {
                vec![]
            };
            json!({
                "id": id, "title": id, "instructions": format!("Update {id}"),
                "depends_on": dependencies, "mandate": {"write":[id]},
                "checks": [{"name":"content","run":format!("test -s {id}")}]
            })
        })
        .into_iter()
        .collect();
    let mut spec = GoalSpec::parse(
        &json!({
            "title":"Checkout", "executor":"claude", "team":["codex"],
            "limits":{"workers":3, "budget_usd":8, "ticket_budget_usd":2, "quotas":limits(6,2)},
            "tickets":tickets
        })
        .to_string(),
    )
    .unwrap();
    // Adopt through the same event as the desktop. A manually imported list
    // would pin every author and could never demonstrate automatic routing.
    let add = std::mem::take(&mut spec.tickets);
    let mut receipt = add[1].clone();
    receipt.executor = Some("codex".into());
    let events = [
        Event::Created {
            goal: "checkout".into(),
            workspace: "example".into(),
            spec: Box::new(spec),
            base: "example".into(),
            untracked: vec![],
            left_out: vec![],
            submodules: vec![],
            rules: vec![],
        },
        Event::Requested {
            command: "request".into(),
            text: "Update checkout".into(),
            about: vec![],
        },
        Event::PlanStarted {
            session: "script".into(),
            deadline: 10_000,
            reserved_usd: 1.0,
        },
        Event::PlanEnded {
            session_usd: 0.0,
            estimated: false,
            outcome: PlanOutcome::Ready {
                edit: Edit {
                    add,
                    ..Edit::default()
                },
                note: String::new(),
            },
        },
        Event::Edited {
            command: "pin".into(),
            edit: Box::new(Edit {
                change: vec![receipt],
                ..Edit::default()
            }),
        },
    ];
    let records: Vec<_> = events
        .into_iter()
        .enumerate()
        .map(|(i, event)| Record {
            seq: i as u64 + 1,
            at: (i as u64 + 1) * 1000,
            event,
        })
        .collect();
    Board::replay(&records).unwrap()
}

fn lesson() -> Value {
    let board = checkout();
    let now = 6000;
    let batches = [(6, 2), (6, 0), (0, 2), (2, 6)].map(|(claude, codex)| {
        let quotas = limits(claude, codex);
        let result = compare(board.clone(), quotas.clone(), now).unwrap();
        let mut proposed = board.clone();
        proposed.spec.limits.quotas = quotas;
        let decisions = explain(&proposed, result.after.room.agents, now);
        let rows: Vec<_> = decisions
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                let row = row.unwrap();
                json!({"id":board.ticket_spec(i).id, "why":row.reason, "executor":row.executor})
            })
            .collect();
        json!({
            "limits":[claude,codex], "starts":result.after.starts,
            "reserve":result.after.reserve_usd, "rows":rows,
        })
    });
    json!({"version":env!("CARGO_PKG_VERSION"), "batches":batches})
}

fn main() {
    println!("{}", serde_json::to_string_pretty(&lesson()).unwrap());
}

#[test]
fn practice_is_the_output_of_this_scheduler() {
    let recorded: Value =
        serde_json::from_str(include_str!("../../../experiments/try/quotas.json")).unwrap();
    assert_eq!(recorded, lesson());
}
