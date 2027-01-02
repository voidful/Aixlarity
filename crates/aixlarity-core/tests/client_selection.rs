//! Cross-check the phone's first local pass against the desktop's actual
//! submission. Fix the tool capacities so both clients receive identical input.
use aixlarity_core::goals::{
    allocation::Window,
    launch::Offer,
    readiness::{asks_for_plan, client_wish, history},
    spec::Funding,
};
use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Case {
    text: String,
    cpu: usize,
    #[serde(rename = "diskMiB")]
    disk_mib: Option<u64>,
    claude: Option<f64>,
    codex: Option<f64>,
    #[serde(default)]
    local: bool,
    lead: Option<String>,
    workers: Option<usize>,
    usd: Option<f64>,
    #[serde(default)]
    review: bool,
}

fn candidate(id: &'static str, slots: usize, left: Option<f64>) -> Offer {
    Offer {
        id,
        compatible: id != "openai",
        local: id == "ollama",
        text_only: matches!(id, "ollama" | "openai"),
        most_workers: slots,
        window: left.map(|percent_left| Window {
            percent_left,
            until: 2_000_000,
        }),
        models: vec![],
        destination: None,
        key_from: None,
        has_key: false,
        version: None,
        problem: None,
    }
}

#[test]
fn phone_starts_with_the_same_one_planner_and_limits_as_the_workspace() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("data/client-selection.json")).unwrap();
    let baseline = history(vec![], 1000);
    for row in cases {
        let mut offers = vec![
            candidate("claude", 4, row.claude),
            candidate("codex", 8, row.codex),
            // A fully funded API must remain ineligible, even when named in the request.
            candidate("openai", 12, Some(100.)),
        ];
        if row.local {
            offers.push(candidate("ollama", 4, None));
        }
        let got = client_wish(
            row.text.clone(),
            &offers,
            &baseline,
            1000,
            row.cpu,
            row.disk_mib.map(|m| m << 20),
        );
        let Some(lead) = row.lead.as_deref() else {
            assert!(got.is_none(), "{row:?}");
            continue;
        };
        let wish = got.unwrap_or_else(|| panic!("no planner for {row:?}"));
        assert_eq!(wish.executor, lead, "{row:?}");
        assert_eq!(wish.funding, Some(Funding::Client), "{row:?}");
        assert!(wish.team.is_empty() && wish.reviewer.is_none(), "{row:?}");
        assert_eq!(wish.quotas.len(), 1, "{row:?}");
        assert_eq!(wish.workers, row.workers, "{row:?}");
        assert_eq!(wish.budget_usd, row.usd, "{row:?}");
        assert_eq!(Some(wish.quotas[lead].workers), wish.workers, "{row:?}");
        assert_eq!(Some(wish.quotas[lead].usd), wish.budget_usd, "{row:?}");
        assert_eq!(asks_for_plan(&row.text), row.review, "{row:?}");
    }
}
