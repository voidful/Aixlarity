//! What agents are told. Short, concrete, and the same rules every time.
//!
//! Each message says what happened, what the files look like now, and what to
//! do next. The rules in here are for the agent's convenience; everything that
//! matters is enforced elsewhere.

use super::board::{About, Board, Note};
use super::mail::Letter;
use super::pictures::MARK;
use super::remarks;
use super::repo::shorten;
use super::services::PROGRAM;

/// Some users paste a whole specification. The ticket and the files say the rest.
const LONGEST_WISH: usize = 6000;

/// Everything an agent needs that has never heard of the ticket.
pub fn start(board: &Board, index: usize, hint: Option<&str>) -> String {
    let ticket = board.ticket_spec(index);
    let company = match is_alone(board) {
        true => "You work on a project on your own.",
        false => "You are one of several agents working on the same project at the same time.",
    };
    let mut text = format!(
        "{company} \
         You have your own copy of the files; nobody sees your changes until they are integrated.\n\
         \n\
         Overall goal: {goal}\n\
         \n\
         {wish}{contents}\n",
        goal = board.spec.title,
        wish = wish(board, index),
        contents = contents(board, index),
    );

    let done: Vec<String> = ticket
        .after()
        .filter_map(|name| board.position(name))
        .filter(|&other| board.tickets[other].is_integrated())
        .map(|other| {
            let summary = shorten(board.tickets[other].summary.trim(), 300);
            format!("- {}: {summary}", board.ticket_spec(other).title)
        })
        .collect();
    if !done.is_empty() {
        text.push_str(&format!(
            "\n# Already in your files, done by others\n\n{}\n",
            done.join("\n")
        ));
    }
    let known: Vec<String> = remarks::for_ticket(board, index)
        .iter()
        .map(|known| known.describe())
        .collect();
    if !known.is_empty() {
        text.push_str(&format!(
            "\n# What other agents found out\n\nNobody has checked this, so look at the files \
             named there before you build on it.\n\n{}\n",
            known.join("\n")
        ));
    }
    if let Some(hint) = hint.filter(|s| crate::oversight::context::scan(s).is_ok()) {
        text.push_str(&format!("\n# From an earlier try\n\n{hint}\n"));
    }
    let told = board.told(index);
    if !told.is_empty() {
        text.push('\n');
        text.push_str(&from_user(&told));
    }
    text.push_str(
        "\nThe user may write to you while you work. Such a message comes next to the result of a \
         tool call and starts with \"Message from the user\".\n",
    );
    text
}

/// What the user said, for a ticket that a planner has made of it.
fn wish(board: &Board, index: usize) -> String {
    let Some(wish) = &board.tickets[index].wish else {
        return String::new();
    };
    // The planner gives a picture to those who need it. The others would pay for
    // looking at it.
    let wish: Vec<&str> = wish
        .lines()
        .filter(|line| !line.starts_with(MARK))
        .collect();
    format!(
        "# What the user asked for\n\
         \n\
         {words}\n\
         \n\
         {part}If these words, or a description in the project that they or your ticket name, say \
         how your part has to behave, read that before you begin and keep to it in every detail. \
         Your ticket may have left something out.\n\
         \n",
        words = quoted(&shorten(wish.join("\n").trim(), LONGEST_WISH)),
        part = match is_alone(board) {
            true => "",
            false => {
                "Other agents do the rest of it. Yours is the ticket below, within its limits, and \
                 nothing else.\n"
            }
        },
    )
}

/// Whether the whole goal is one ticket. Nobody should look out for others then.
fn is_alone(board: &Board) -> bool {
    board.tickets.len() == 1
}

/// The ticket itself.
fn contents(board: &Board, index: usize) -> String {
    let ticket = board.ticket_spec(index);
    let mandate = &ticket.mandate;
    let network = match mandate.network.is_empty() {
        true => "none".to_string(),
        false => mandate.network.join(", "),
    };
    let mut text = format!(
        "# Your ticket: {title}\n\
         \n\
         {instructions}\n\
         \n\
         # Limits\n\
         \n\
         - Change only: {scope}\n\
         - Changes to agent instructions, hooks, CI settings and other protected files are undone.\n\
         - Do not commit, push, publish or deploy. The files you leave behind are collected.\n\
         - Temporary files belong in $TMPDIR. Leave them there: deleting a folder with `rm -r` \
         stops you until the user has approved it.\n\
         - Network for commands: {network}\n\
         - Time: {minutes} minutes\n",
        title = ticket.title,
        instructions = ticket.instructions.trim(),
        scope = board.scope(index).describe(),
        minutes = board.spec.ticket_timeout_ms(ticket).div_ceil(60_000),
    );
    if ticket.opens_ports() {
        text.push_str(
            "- The checks may open ports on this computer, so let the tests talk to a real \
             server, at a port that the system chooses. Do not pretend the connection.",
        );
        // See `Turn::own_ports`.
        text.push_str(match board.spec.executor_of(ticket) {
            "claude" => {
                " Your own commands may not open any: such a test is refused when you run it, and \
                 works in the checks.\n"
            }
            _ => " Your own commands may open them too.\n",
        });
    }
    if let Some(folders) = installed(board) {
        text.push_str(&format!(
            "- Already installed: {folders}. The checks use fresh copies, so nothing that you \
             install or change there counts.\n"
        ));
    }
    if !board.spec.protected.is_empty() {
        text.push_str(&format!(
            "- Protected in this project: {}\n",
            board.spec.protected.join(", ")
        ));
    }
    text.push_str(&surroundings(board));
    text.push_str(&services(board));
    let rules = rules_for(board, index);
    if !rules.is_empty() {
        text.push_str(&follow_rules(&rules));
    }
    let builds_on = promises(board, index);
    if !builds_on.is_empty() {
        text.push_str(&format!(
            "\n# Being made right now by other agents\n\
             \n\
             Your ticket builds on this, and it is not in your files yet. Do not wait for it, do \
             not write it yourself, and do not put anything in its place. Write your part as if \
             it were there, exactly as promised:\n\
             \n\
             {}\n",
            builds_on.join("\n\n")
        ));
    }
    if let Some(promise) = &ticket.promise {
        text.push_str(&format!(
            "\n# What others rely on\n\
             \n\
             Other agents write code against this right now, without seeing yours. Keep to it word \
             for word:\n\
             \n\
             {}\n\
             \n\
             If it cannot be kept, do what is right, and end your summary with a line that begins \
             with `Promise:` and says all of what holds instead. They will be told.\n",
            quoted(promise)
        ));
    }
    text.push_str(&format!(
        "\n# How your work is judged\n\
         \n\
         When you stop, the system runs these commands itself on a clean copy with your \
         changes{added}:\n\
         \n\
         {checks}\n\
         \n\
         Run them yourself first if you can. Finish with a short summary of what you changed. If \
         the ticket cannot be done within these limits, change nothing and say why.",
        added = match builds_on.is_empty() {
            true => "",
            false => " and what they build on",
        },
        checks = checks(board, index)
    ));
    if !is_alone(board) {
        text.push_str(
            "\n\nIf you found out something the hard way that the project does not say and that \
             would help agents with other tickets, add a line for each, three at most:\n\
             \n\
             Found [file that shows it]: what is so\n\
             Tried [file]: what does not work, and why\n\
             \n\
             Most tickets have none.",
        );
    }
    text
}

/// What the ticket relies on and does not have.
fn promises(board: &Board, index: usize) -> Vec<String> {
    let missing = board.ticket_spec(index).relies_on.iter();
    missing
        .filter_map(|name| board.position(name))
        .filter(|&other| !board.tickets[other].is_integrated())
        .map(|other| {
            let other = board.ticket_spec(other);
            let promise = other.promise.as_deref().unwrap_or_default();
            format!("{}:\n{}", other.title, quoted(promise))
        })
        .collect()
}

/// For those who began on a promise that does not hold any more.
pub fn promise_changed(board: &Board, index: usize) -> String {
    let ticket = board.ticket_spec(index);
    format!(
        "\"{}\", which your ticket builds on, turns out different from what you were told. This is \
         how it will be:\n\n{}\n\nWhere you went by the old version, change your work.",
        ticket.title,
        quoted(ticket.promise.as_deref().unwrap_or_default())
    )
}

/// The pretend planner looks for these words.
pub const ONLY_HERE: &str = "only this is here: ";

/// What is different about an agent's directory from the whole project.
pub fn surroundings(board: &Board) -> String {
    let named = |list: &[String]| -> Vec<String> {
        list.iter()
            .map(|path| format!("`{}`", path.trim_matches('/')))
            .collect()
    };
    let mut text = String::new();
    if !board.spec.checkout.is_empty() {
        text.push_str(&format!(
            "- Of a larger project, {ONLY_HERE}{}, and the files at the top. Do not look for the \
             rest, and make no other folders at the top; if the work cannot be done without \
             them, say so.\n",
            named(&board.spec.checkout).join(", ")
        ));
    }
    if !board.submodules.is_empty() {
        text.push_str(&format!(
            "- Submodules, which are repositories of their own: {}. Read and build them, but \
             change nothing there: it would be refused.\n",
            named(&board.submodules).join(", ")
        ));
    }
    text
}

/// What runs next to the checks.
pub fn services(board: &Board) -> String {
    let Some(services) = &board.spec.services else {
        return String::new();
    };
    let own = match services.agents_too {
        true => format!(
            "To have them while you try something: `{PROGRAM} <command>`. If that does not work \
             in your sandbox, leave it to the checks."
        ),
        false => "You cannot start them yourself; the checks tell you what is wrong.".to_string(),
    };
    format!(
        "- Every check has these services, started anew and empty: {}. It finds them through {}. \
         {own}\n",
        services.names().join(", "),
        services.variables().join(", "),
    )
}

/// Each vendor's agent reads a file with a name of its own by itself. `AGENTS.md` is
/// the one that a team writes for all of them, so everybody is pointed to it.
pub fn follow_rules(files: &[&str]) -> String {
    let files: Vec<String> = files.iter().map(|path| format!("`{path}`")).collect();
    format!(
        "\n# Rules of this project\n\nRead {} before you begin, and keep to it. Where two of \
         them disagree, the one closer to the file counts. This ticket goes first.\n",
        files.join(", ")
    )
}

/// Those that speak about files which the ticket may change.
fn rules_for(board: &Board, index: usize) -> Vec<&str> {
    let scope = board.scope(index);
    let rules = board.rules.iter().map(String::as_str);
    rules
        .filter(|path| {
            let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
            folder.is_empty() || scope.reaches(folder)
        })
        .collect()
}

/// The folders everybody has a copy of although git ignores them.
pub fn installed(board: &Board) -> Option<String> {
    const NAMED: usize = 8;
    let folders = board.spec.bring.as_deref().unwrap_or_default();
    let named = folders.iter().take(NAMED).map(|name| format!("`{name}`"));
    let more = folders.len().checked_sub(NAMED).filter(|more| *more > 0);
    let named: Vec<String> = named
        .chain(more.map(|more| format!("{more} more of the same kind")))
        .collect();
    (!named.is_empty()).then(|| named.join(", "))
}

fn checks(board: &Board, index: usize) -> String {
    let checks = &board.ticket_spec(index).checks;
    let lines: Vec<String> = checks
        .iter()
        .map(|check| format!("- {}: `{}`", check.name, check.run))
        .collect();
    lines.join("\n")
}

/// For an agent that knows how the ticket was before. `task`: more than the
/// commands that judge it is different.
pub fn changed(board: &Board, index: usize, task: bool) -> String {
    if task {
        return format!(
            "The user changed your ticket. This is how it reads now; it replaces what you were \
             told before.\n\n{}",
            contents(board, index)
        );
    }
    format!(
        "The user changed how your work is judged. These commands count now:\n\n{}",
        checks(board, index)
    )
}

/// `message`, and whatever the user said that this agent does not know yet.
pub fn go_on(board: &Board, index: usize, message: &str) -> String {
    let unread = board.unread(index);
    let (news, words): (Vec<&Note>, Vec<&Note>) =
        (unread.into_iter()).partition(|note| note.about == About::News);
    let texts =
        |notes: &[&Note]| -> Vec<String> { notes.iter().map(|note| note.text.clone()).collect() };
    let checked = if crate::oversight::context::scan(message).is_ok() {
        message
    } else {
        "An earlier message was withheld."
    };
    let mut parts = vec![checked.to_string()];
    if !news.is_empty() {
        parts.push(format!("# News\n\n{}", texts(&news).join("\n\n")));
    }
    if !words.is_empty() {
        let words = texts(&words);
        parts.push(from_user(
            &words.iter().map(String::as_str).collect::<Vec<_>>(),
        ));
    }
    parts.join("\n\n")
}

/// Quoted, so that a heading in it does not look like one of ours.
fn from_user(texts: &[&str]) -> String {
    let texts: Vec<String> = texts.iter().map(|text| quoted(text)).collect();
    format!(
        "# From the user\n\nWhere this differs from anything above, it counts.\n\n{}\n",
        texts.join("\n\n")
    )
}

/// For an agent in the middle of its work. It says what it is, not what to do:
/// Claude is wary of text that turns up between tool calls and gives orders.
pub fn aside(letters: &[Letter]) -> String {
    let (news, words): (Vec<&Letter>, Vec<&Letter>) =
        letters.iter().partition(|letter| letter.news);
    let mut parts = Vec::new();
    if !words.is_empty() {
        let words: Vec<String> = words.iter().map(|word| quoted(&word.text)).collect();
        parts.push(format!(
            "Message from the user, written while you were working on this ticket:\n\n{}",
            words.join("\n\n")
        ));
    }
    for letter in news {
        parts.push(format!(
            "News from the system that runs the tickets:\n\n{}",
            letter.text
        ));
    }
    parts.join("\n\n")
}

pub fn taken_back(text: &str) -> String {
    format!(
        "I take this back. It does not count any more, so undo what you did only because of \
         it:\n\n{}",
        quoted(text)
    )
}

/// For agents that forget a call once it was left waiting. The yes covers this command
/// and nothing else, so they have to repeat it exactly.
pub fn decided(command: &str, allowed: bool, note: Option<&str>) -> String {
    let verdict = match allowed {
        true => "The user allows this command. It runs if you repeat it exactly, once:",
        false => "The user does not allow this command. Find another way:",
    };
    let mut text = format!("{verdict}\n\n```\n{command}\n```");
    if let Some(note) = note.filter(|note| !note.trim().is_empty()) {
        text.push_str(&format!("\n\nThe user says:\n\n{}", quoted(note)));
    }
    text.push_str("\n\nThen go on with your ticket.");
    text
}

/// For agents whose protocol has no room for the reason of a refusal.
pub fn refused(reasons: &[String]) -> String {
    let reasons: Vec<String> = reasons.iter().map(|why| format!("- {why}")).collect();
    format!(
        "The system that runs the tickets refused this, and why:\n\n{}\n\nIf the ticket is not \
         done, go on in another way. If it cannot be done like this, say so.",
        reasons.join("\n")
    )
}

pub fn quoted(text: &str) -> String {
    let lines: Vec<String> = text
        .trim()
        .lines()
        .map(|line| format!("> {line}").trim_end().to_string())
        .collect();
    lines.join("\n")
}

pub fn reopened() -> String {
    "You had finished, but the user has something to add. Your files are as you left them. Do what \
     it asks for and finish again; if nothing needs to change, just finish."
        .to_string()
}

pub fn out_of_scope(files: &[String], scope: &str) -> String {
    format!(
        "Your changes were not accepted. These files are outside your ticket and have been put \
         back:\n\n{}\n\nYou may only change: {scope}\n\nIf your work still holds without them, \
         finish again. If it needs them, find another way; if there is none, say so and stop.",
        list(files)
    )
}

pub fn unreadable(detail: &str) -> String {
    format!(
        "Your changes could not be collected:\n\n{detail}\n\nLeave plain files only: no \
         repositories inside the project and no unusual file names. Then finish again."
    )
}

pub fn no_changes(restored: &[String]) -> String {
    let mut text =
        String::from("You finished without changing any file you are allowed to change.");
    if !restored.is_empty() {
        text.push_str(&format!(
            " These changes do not count because the files are protected:\n\n{}\n\n",
            list(restored)
        ));
    }
    text.push_str(
        " If the ticket still needs work, do it now. If it cannot be done, explain why in one or \
         two sentences; the user will read it.",
    );
    text
}

pub fn checks_failed(output: &str, restored: &[String]) -> String {
    let mut text = format!(
        "The system ran the checks on a clean copy with your changes, and they failed:\n\n\
         {output}\n\n"
    );
    if !restored.is_empty() {
        text.push_str(&format!(
            "These files are protected. The originals were used, and they are back in your \
             directory:\n\n{}\n\n",
            list(restored)
        ));
    }
    text.push_str("Your files are as you left them. Fix the cause and finish again.");
    text
}

/// Added when a check does not notice what the agent did.
pub const CHECKS_SEE_NOTHING: &str = "\n\nEvery check that failed says the same without your \
    change. So either your change is not where the check looks, or the check cannot work here. \
    Find out which before you change anything. You cannot change the check itself: if it is wrong, \
    leave your files as they are and say what is wrong with it. The user will read it.";

/// The first look at work that was written against a promise.
pub fn checks_failed_with(others: &[&str], output: &str) -> String {
    let others: Vec<String> = others.iter().map(|title| format!("- {title}")).collect();
    format!(
        "What your ticket builds on is integrated now:\n\n{}\n\nYour directory has the newest \
         code with your change applied. The system ran the checks on that, and they failed:\n\n\
         {output}\n\nFix the cause and finish again. Do not undo what others did.",
        others.join("\n")
    )
}

pub fn broken_together(output: &str) -> String {
    format!(
        "Your change works on its own, but other agents' work was integrated in the meantime and \
         the two do not work together. Your directory now has the newest code with your change \
         applied. The checks report:\n\n{output}\n\nMake your change fit the new code. Do not undo \
         what others did."
    )
}

pub fn conflict(files: &[String], diff: &str) -> String {
    format!(
        "Another agent did this ticket, but its change no longer fits: someone else changed the \
         same places first, in\n\n{}\n\nYour files have the newest code, without that change. Do \
         the ticket again on top of it, keeping what others did. For reference, this was the \
         earlier change:\n\n```diff\n{diff}\n```",
        list(files)
    )
}

pub fn gave_out(what: &str, leftovers: &str) -> String {
    let mut text = format!("An earlier agent worked on this ticket but {what}.");
    if leftovers.trim().is_empty() {
        text.push_str(" It left no changes.");
    } else {
        text.push_str(&format!(
            " Your files do not have its unfinished changes. Use them if they help:\n\n\
             ```diff\n{leftovers}\n```"
        ));
    }
    text
}

pub fn more_money() -> String {
    "You were cut off because you had used up the money that was set aside for you. There is more \
     now, so go on with the ticket. Your files are as you left them, but a command that was \
     running may not have finished."
        .to_string()
}

pub fn interrupted() -> String {
    "You were interrupted. Your files are as you left them, but a command that was running may \
     not have finished. Go on with the ticket."
        .to_string()
}

fn list(files: &[String]) -> String {
    const SHOWN: usize = 30;
    let mut lines: Vec<String> = files
        .iter()
        .take(SHOWN)
        .map(|file| format!("- {file}"))
        .collect();
    if files.len() > SHOWN {
        lines.push(format!("- and {} more", files.len() - SHOWN));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::board;

    #[test]
    fn only_who_has_company_is_told_about_it() {
        let alone = start(&board(&[("a", &[], "a.txt")]), 0, None);
        assert!(alone.starts_with("You work on a project on your own."));
        assert!(!alone.contains("other agents") && !alone.contains("Found ["));

        let company = start(&board(&[("a", &[], "a.txt"), ("b", &[], "b.txt")]), 0, None);
        assert!(company.starts_with("You are one of several agents"));
        assert!(company.contains("Found ["));
    }

    #[test]
    fn who_does_a_part_of_a_wish_sees_all_of_it() {
        let mut goal = board(&[("a", &[], "a.txt"), ("b", &[], "b.txt")]);
        assert!(!start(&goal, 0, None).contains("What the user asked for"));
        goal.tickets[0].wish = Some(format!("Exactly as docs/x.md says\n\n{MARK}/tmp/a.png]"));
        let text = start(&goal, 0, None);
        assert!(text.contains("# What the user asked for\n\n> Exactly as docs/x.md says\n"));
        assert!(text.contains("Other agents do the rest of it."), "{text}");
        assert!(!text.contains("a.png"), "its ticket says so if it needs it");
        assert!(!start(&goal, 1, None).contains("docs/x.md"));
    }

    #[test]
    fn everybody_hears_of_the_rules_for_their_files() {
        let mut goal = board(&[("a", &[], "web/a.ts"), ("b", &[], "api/b.rs")]);
        goal.rules = ["AGENTS.md", "web/AGENTS.md", "docs/AGENTS.md"]
            .map(String::from)
            .to_vec();
        let (web, api) = (start(&goal, 0, None), start(&goal, 1, None));
        assert!(web.contains("Read `AGENTS.md`, `web/AGENTS.md` before you begin"));
        assert!(api.contains("Read `AGENTS.md` before you begin"));

        assert!(!web.contains("submodule") && !web.contains(ONLY_HERE));
        goal.submodules = vec!["vendor/x".into()];
        goal.spec.checkout = vec!["web".into()];
        let text = start(&goal, 0, None);
        assert!(text.contains("only this is here: `web`, and the files at the top"));
        assert!(text.contains("repositories of their own: `vendor/x`"));
    }
}
