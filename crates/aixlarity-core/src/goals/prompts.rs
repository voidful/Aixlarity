//! What agents are told. Short, concrete, and the same rules every time.
//!
//! Each message says what happened, what the files look like now, and what to
//! do next. The rules in here are for the agent's convenience; everything that
//! matters is enforced elsewhere.

use super::board::{About, Board, Note};
use super::mail::Letter;
use super::remarks;
use super::repo::shorten;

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
         {contents}\n",
        goal = board.spec.title,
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
    if let Some(hint) = hint {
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

/// The ticket itself.
/// Whether the whole goal is one ticket. Nobody should look out for others then.
fn is_alone(board: &Board) -> bool {
    board.tickets.len() == 1
}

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
    let mut parts = vec![message.to_string()];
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

fn quoted(text: &str) -> String {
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
}
