//! From the goal to GitHub, or wherever the project's `origin` is, as a branch.
//!
//! The other way out besides `accept`. It is for whoever has no editor on this
//! machine, such as somebody who works in a browser. Nothing in the user's project
//! changes, neither a file nor a branch: the commit is made in the goal's own
//! repository and sent from there.

use std::io;

use super::accept::Desk;
use super::board::Board;
use super::journal::{Event, Published};
use super::repo::{failed, Merge, Project};
use super::store::Store;
use crate::github::{self, GitHub};

/// More titles than this are no longer a description.
const LISTED: usize = 100;

/// Send the integrated result. Whoever looks at it on the other side decides what
/// becomes of it: this opens no pull request and merges nothing.
pub async fn publish(
    store: &Store,
    project: &Project,
    github: &GitHub,
    partial: bool,
) -> io::Result<Published> {
    let mut desk = Desk::open(store).await?;
    let board = &desk.board;
    if !board.is_done() && !partial {
        return Err(failed(
            "not every ticket is integrated yet; push with --partial to send what is there",
        ));
    }
    let origin = project.origin().await.ok_or_else(|| {
        failed("this project has no remote named 'origin', so there is nowhere to send it")
    })?;
    // On top of the commit that the goal began with, or of what was sent before. So
    // the branch only ever grows, and never overwrites what somebody added to it.
    let parent = match &board.published {
        Some(before) => before.commit.clone(),
        None => desk.hub.parent(&board.base).await?.ok_or_else(|| {
            failed(
                "your project had no commit yet when this goal began, so nothing can build on it",
            )
        })?,
    };
    // What the user had not committed is theirs to send, not ours.
    let merge = desk.hub.merge(&board.base, &parent, &board.head).await?;
    let tree = match merge {
        Merge::Clean { tree } => tree,
        Merge::Conflict { files } => {
            return Err(failed(format!(
                "the result builds on changes in your project that you had not committed, in:\n\
                 {}\nPut it into your project instead, and commit both together.",
                files.join("\n")
            )))
        }
    };
    if desk.hub.changes(&parent, &tree).await?.is_empty() {
        return Err(failed("there is nothing new to send"));
    }
    let author = project.author().await?;
    let commit = desk
        .hub
        .commit_as(&tree, &parent, &message(board), &author)
        .await?;
    let branch = format!("aixlarity/{}", board.goal);
    let lent = github.lend().await;
    let sent = project.push(&desk.hub, &origin, &commit, &branch, &lent);
    sent.await?;
    let page = github::repository_of(&origin)
        .map(|repository| format!("https://github.com/{repository}/compare/{branch}?expand=1"));
    let published = Published {
        branch,
        commit,
        page,
        head: board.head.clone(),
    };
    desk.record(Event::Published {
        published: published.clone(),
    })?;
    Ok(published)
}

/// GitHub proposes it as the text of the pull request.
fn message(board: &Board) -> String {
    let mut text = format!("{}\n\n", board.spec.title);
    let titles = board.tickets.iter().enumerate();
    let titles: Vec<&str> = titles
        .filter(|(_, ticket)| ticket.is_integrated())
        .map(|(index, _)| board.ticket_spec(index).title.as_str())
        .collect();
    for title in titles.iter().take(LISTED) {
        text.push_str(&format!("- {title}\n"));
    }
    if titles.len() > LISTED {
        text.push_str(&format!("- and {} more\n", titles.len() - LISTED));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::accept::tests::finished;
    use crate::goals::repo::tests::{user_git, Sample};
    use std::fs;

    /// `gh` that nobody has signed in to: the user's own git settings have to do.
    fn nobody() -> GitHub {
        GitHub::default()
    }

    fn with_origin(sample: &Sample) -> std::path::PathBuf {
        let origin = sample.root.join("origin.git");
        let root = &sample.project.root;
        let address = origin.to_string_lossy().into_owned();
        user_git(root, &["init", "--quiet", "--bare", &address]);
        user_git(root, &["remote", "add", "origin", &address]);
        user_git(root, &["config", "user.name", "Ann"]);
        user_git(root, &["config", "user.email", "ann@example.invalid"]);
        origin
    }

    #[tokio::test]
    async fn sends_a_branch_and_touches_nothing_in_the_project() {
        let (sample, store) = finished("write new/file.txt hi\nappend src/b.txt more").await;
        let root = &sample.project.root;
        let error = publish(&store, &sample.project, &nobody(), false).await;
        assert!(error.unwrap_err().to_string().contains("'origin'"));

        let origin = with_origin(&sample);
        let before = [
            user_git(root, &["status", "--porcelain"]),
            user_git(root, &["for-each-ref"]),
        ];
        let sent = publish(&store, &sample.project, &nobody(), false).await;
        let sent = sent.unwrap();
        assert_eq!(sent.page, None, "this origin is not GitHub");
        let after = [
            user_git(root, &["status", "--porcelain"]),
            user_git(root, &["for-each-ref"]),
        ];
        assert_eq!(before, after);

        let show = |what: &str| user_git(&origin, &["show", "--no-patch", what, &sent.branch]);
        assert!(show("--format=%B").starts_with("Goal\n\n- A"));
        assert_eq!(show("--format=%an <%ae>"), "Ann <ann@example.invalid>");
        let files = ["diff", "--name-only", &format!("{0}^..{0}", sent.branch)];
        // The user's uncommitted changes to other files are not in it.
        assert_eq!(user_git(&origin, &files), "new/file.txt\nsrc/b.txt");

        let again = publish(&store, &sample.project, &nobody(), false).await;
        assert!(again.unwrap_err().to_string().contains("nothing new"));
        let board = Board::replay(&store.read().unwrap()).unwrap();
        assert_eq!(board.published, Some(sent));
    }

    #[tokio::test]
    async fn does_not_mix_in_what_the_user_has_not_committed() {
        // In this file, the sample has "TWO" where the last commit has "two".
        let (sample, store) = finished("append src/a.txt four").await;
        let origin = with_origin(&sample);
        let sent = publish(&store, &sample.project, &nobody(), false).await;
        let file = format!("{}:src/a.txt", sent.unwrap().branch);
        assert_eq!(user_git(&origin, &["show", &file]), "one\ntwo\nthree\nfour");

        let (sample, store) = finished("write src/a.txt all new").await;
        let origin = with_origin(&sample);
        let error = publish(&store, &sample.project, &nobody(), false).await;
        let error = error.unwrap_err().to_string();
        assert!(
            error.contains("not committed") && error.contains("src/a.txt"),
            "{error}"
        );
        assert_eq!(user_git(&origin, &["for-each-ref"]), "");
        let text = fs::read_to_string(sample.project.root.join("src/a.txt")).unwrap();
        assert_eq!(text, "one\nTWO\nthree\n");
    }
}
