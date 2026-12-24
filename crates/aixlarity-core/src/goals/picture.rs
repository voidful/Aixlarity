//! Where every ticket goes in the picture: when it begins and ends, and in which
//! lane of its part of the project.
//!
//! Everything here is counted in milliseconds and lanes, never in pixels. The page
//! only multiplies. So a wider window, a zoom or another second cost nothing here,
//! and a thousand tickets cost next to nothing there: it is told about the few
//! that are different since the last look.
//!
//! The milliseconds are *worked* ones, without nights and other breaks. A goal
//! that was paused over the weekend is still one picture.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::board::{Moment, Stage};
use super::forecast::Forecast;
use super::timeline::{Row, Suggested};

/// What is only expected is placed on a grid with this many steps from one end of
/// the picture to the other. Every finished ticket shifts all estimates a little,
/// and what moves by less than two pixels is not worth telling.
const STEPS: u64 = 500;

/// One ticket.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Clip {
    /// When it began, or should begin. Whoever draws it keeps one that has not
    /// begun out of the past.
    pub from: u64,
    /// When it was integrated, or should be. One that is late ends now.
    pub until: u64,
    pub lane: usize,
    /// Nobody knows when: the user keeps it back, or something it waits for, or
    /// the money will not reach this far.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub beyond: bool,
    /// Something it waits for is on hold.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stuck: bool,
    /// Where a try failed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<u64>,
}

/// What is around the tickets.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Frame {
    /// How much time there is from one end to the other.
    pub range: u64,
    pub breaks: Vec<Break>,
    pub bands: Vec<Band>,
    /// `[time, how many are integrated by then]`.
    pub past: Vec<(u64, usize)>,
    /// The same for what is expected.
    pub ahead: Vec<(u64, usize)>,
}

/// Time that was cut out, because nobody worked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Break {
    pub at: u64,
    pub skipped: u64,
}

/// A part of the project, see [`super::timeline::areas`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Band {
    pub name: String,
    pub lanes: usize,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub now: u64,
    /// Somebody is at work, so `now` moves on with the clock.
    pub runs: bool,
    pub frame: Frame,
    /// By the position of the ticket. `None` for one that was removed.
    pub clips: Vec<Option<Clip>>,
}

/// What must not jump from one picture to the next. Belongs to one goal, and
/// outlives the page: after a reload everything is where it was.
#[derive(Debug, Default)]
pub struct Memory {
    /// The part of the project each ticket belongs to.
    pub areas: Vec<String>,
    /// Ticket -> its lane, and whether it had begun when it got it.
    lanes: HashMap<usize, (usize, bool)>,
    /// Area -> the most lanes it ever had. With fewer, all others would move up.
    most: BTreeMap<String, usize>,
    range: u64,
}

/// A ticket as a stretch of time that needs a lane.
#[derive(Clone, Copy, Debug)]
struct Span {
    ticket: usize,
    area: usize,
    begun: bool,
    from: u64,
    to: u64,
}

/// `now`: the present, or when something happened last if nobody works on it.
pub fn picture(
    rows: &[Row],
    forecast: &Forecast,
    idle: &[(u64, u64)],
    now: u64,
    running: bool,
    memory: &mut Memory,
) -> Picture {
    let time = Worked::new(rows, now, idle);
    let mut clips = clips(rows, forecast, &time);
    let spans = |clips: &[Option<Clip>]| -> Vec<(usize, u64, u64)> {
        let shown = clips.iter().enumerate();
        let shown = shown.filter_map(|(ticket, clip)| Some((ticket, clip.as_ref()?)));
        shown
            .map(|(ticket, clip)| {
                let (from, to) = now_shown(&rows[ticket], clip, time.end);
                (ticket, from, to)
            })
            .collect()
    };
    let needed = spans(&clips).iter().map(|(.., to)| *to).max();
    memory.range = keep_range(memory.range, needed.unwrap_or(0).max(time.end));
    let grid = (memory.range / STEPS).max(1);
    for (row, clip) in rows.iter().zip(&mut clips) {
        let Some(clip) = clip else { continue };
        if row.began.is_none() {
            clip.from = clip.from / grid * grid;
        }
        if row.stage != Stage::Integrated {
            clip.until = clip.until / grid * grid;
        }
    }

    // Names are compared once and numbers after that.
    let mut names: Vec<&str> = rows.iter().map(|row| row.area.as_str()).collect();
    names.sort_unstable_by_key(|name| (rank(name), *name));
    names.dedup();
    let spans: Vec<Span> = spans(&clips)
        .into_iter()
        .map(|(ticket, from, to)| {
            let row = &rows[ticket];
            let name = row.area.as_str();
            Span {
                ticket,
                area: names
                    .binary_search_by_key(&(rank(name), name), |name| (rank(name), *name))
                    .unwrap_or_default(),
                begun: row.began.is_some(),
                from,
                to,
            }
        })
        .collect();
    let lanes = memory.lanes(&names, spans.clone());
    let mut bands: Vec<Band> = names
        .iter()
        .zip(lanes)
        .map(|(name, lanes)| Band {
            name: name.to_string(),
            lanes,
            done: 0,
            total: 0,
        })
        .collect();
    let (mut past, mut ahead) = (Vec::new(), Vec::new());
    for span in &spans {
        let Some(clip) = &mut clips[span.ticket] else {
            continue;
        };
        clip.lane = memory.lanes[&span.ticket].0;
        let band = &mut bands[span.area];
        band.total += 1;
        if rows[span.ticket].stage == Stage::Integrated {
            band.done += 1;
            past.push(clip.until);
        } else if !clip.beyond {
            ahead.push(clip.until);
        }
    }
    bands.retain(|band| band.total > 0);
    let past = steps(past, 0, grid);
    let ahead = steps(ahead, past.last().map_or(0, |last| last.1), grid);
    Picture {
        now: time.end,
        runs: running && rows.iter().any(|row| is_busy(row.stage)),
        frame: Frame {
            range: memory.range,
            breaks: time.breaks,
            bands,
            past,
            ahead,
        },
        clips,
    }
}

fn is_busy(stage: Stage) -> bool {
    matches!(stage, Stage::Working | Stage::Claimed | Stage::Verified)
}

/// Whether a ticket is on the list, or would be if the user says yes.
fn is_wanted(row: &Row) -> bool {
    row.stage != Stage::Dropped || row.suggested == Some(Suggested::Add)
}

/// From when to when a clip goes at this moment. The page does the same, because it
/// draws more often than it hears from here.
fn now_shown(row: &Row, clip: &Clip, now: u64) -> (u64, u64) {
    if row.stage == Stage::Integrated {
        return (clip.from, clip.until);
    }
    if row.began.is_some() {
        return (clip.from, clip.until.max(now));
    }
    let from = clip.from.max(now);
    // Late is late, but not over before it has begun.
    let least = from + clip.until.saturating_sub(clip.from) / 2;
    (from, clip.until.max(least))
}

fn clips(rows: &[Row], forecast: &Forecast, time: &Worked) -> Vec<Option<Clip>> {
    let base = time.at(forecast.at);
    let mut plan: Vec<Option<(u64, u64)>> = vec![None; rows.len()];
    for &(ticket, from, to) in &forecast.plan {
        plan[ticket] = Some((base + from, base + to));
    }
    let pace = &forecast.pace;
    let after_all = base + forecast.finish;
    let unknown = (
        after_all,
        after_all + pace.work_ms + pace.check_ms + pace.merge_ms,
    );
    let stuck = behind_held(rows);
    let clip = |(ticket, row): (usize, &Row)| {
        if !is_wanted(row) {
            return None;
        }
        let done = row.stage == Stage::Integrated;
        let (from, until) = plan[ticket].unwrap_or(unknown);
        Some(Clip {
            from: row.began.map_or(from, |began| time.at(began)),
            until: if done { time.at(row.since) } else { until },
            lane: 0,
            beyond: !done && plan[ticket].is_none(),
            stuck: !row.held && stuck[ticket],
            cuts: row
                .past
                .iter()
                .filter(|moment| moment.cause.is_some())
                .map(|moment| time.at(moment.at))
                .collect(),
        })
    };
    rows.iter().enumerate().map(clip).collect()
}

/// Tickets on hold and all that wait for them, directly or not.
fn behind_held(rows: &[Row]) -> Vec<bool> {
    let mut found = vec![false; rows.len()];
    let mut next: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].held).collect();
    if next.is_empty() {
        return found;
    }
    let mut waiting: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    for (index, row) in rows.iter().enumerate() {
        let is_open = !matches!(row.stage, Stage::Integrated | Stage::Dropped);
        let links = row.depends_on.iter().chain(&row.relies_on);
        for &other in links.filter(|_| is_open) {
            waiting[other].push(index);
        }
    }
    while let Some(index) = next.pop() {
        if !std::mem::replace(&mut found[index], true) {
            next.extend(&waiting[index]);
        }
    }
    found
}

/// Top level first, then folders by name, then tickets that may go anywhere.
fn rank(area: &str) -> u8 {
    match area {
        "" => 0,
        "**" => 2,
        _ => 1,
    }
}

impl Memory {
    /// Give every span a lane in its area, and return how many lanes each area has.
    /// One that has begun keeps its lane for good, and one that is only planned
    /// keeps it if it can: what moves by itself cannot be found again.
    fn lanes(&mut self, areas: &[&str], mut spans: Vec<Span>) -> Vec<usize> {
        spans.sort_unstable_by_key(|span| (!span.begun, span.from, span.ticket));
        let mut taken: Vec<Vec<u64>> = vec![Vec::new(); areas.len()];
        let mut lanes = HashMap::with_capacity(spans.len());
        for span in &spans {
            let taken = &mut taken[span.area];
            let is_free = |lane: usize| taken.get(lane).is_none_or(|&end| end <= span.from + 1);
            let known = self.lanes.get(&span.ticket);
            let lane = known
                .filter(|(lane, had_begun)| *had_begun || is_free(*lane))
                .map_or_else(
                    || (0..).find(|&lane| is_free(lane)).unwrap_or(taken.len()),
                    |(lane, _)| *lane,
                );
            if taken.len() <= lane {
                taken.resize(lane + 1, 0);
            }
            taken[lane] = taken[lane].max(span.to);
            lanes.insert(span.ticket, (lane, span.begun));
        }
        self.lanes = lanes;
        // An area without tickets leaves no empty lanes behind.
        let known = std::mem::take(&mut self.most);
        areas
            .iter()
            .zip(taken)
            .map(|(area, taken)| {
                let before = known.get(*area).copied().unwrap_or(0);
                let most = if taken.is_empty() {
                    0
                } else {
                    before.max(taken.len())
                };
                if most > 0 {
                    self.most.insert(area.to_string(), most);
                }
                most
            })
            .collect()
    }

    /// Nobody has got used to the places in a draft yet, so a new plan starts anew.
    pub fn start_anew(&mut self, areas: Vec<String>) {
        *self = Self {
            areas,
            ..Self::default()
        };
    }
}

/// The scale changes only when it has to: a picture that is drawn to another scale
/// with every estimate cannot be read.
fn keep_range(range: u64, needed: u64) -> u64 {
    let fits = needed * 100 <= range * 98 && needed * 100 >= range * 80;
    if fits && range > 0 {
        range
    } else {
        (needed * 100 / 92).max(1)
    }
}

/// `first` were there before. Steps that nobody could tell apart become one.
fn steps(mut times: Vec<u64>, first: usize, grid: u64) -> Vec<(u64, usize)> {
    times.sort_unstable();
    let mut steps: Vec<(u64, usize)> = Vec::new();
    for (i, at) in times.into_iter().enumerate() {
        let count = first + i + 1;
        match steps.last_mut() {
            Some(last) if at < last.0 + grid => last.1 = count,
            _ => steps.push((at, count)),
        }
    }
    steps
}

/// Real time -> worked time.
struct Worked {
    /// Stretches in which somebody worked, in order.
    pieces: Vec<Piece>,
    breaks: Vec<Break>,
    end: u64,
}

struct Piece {
    from: u64,
    to: u64,
    /// `from` in worked time.
    at: u64,
}

impl Worked {
    /// `idle`: from when to when no program was running. Tickets stay open then,
    /// but nobody works on them.
    fn new(rows: &[Row], now: u64, idle: &[(u64, u64)]) -> Self {
        let mut spans: Vec<(u64, u64)> = Vec::new();
        for row in rows {
            let next = row.past.iter().skip(1).map(|moment: &Moment| moment.at);
            for (moment, until) in row.past.iter().zip(next.chain([now])) {
                if is_busy(moment.stage) {
                    spans.push((moment.at, until));
                }
            }
        }
        spans.sort_unstable();
        let mut busy: Vec<(u64, u64)> = Vec::new();
        for (from, to) in spans {
            match busy.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => busy.push((from, to)),
            }
        }
        let busy = without(&busy, idle);

        let total: u64 = busy.iter().map(|(from, to)| to - from).sum();
        // What is left of a break is about a hundredth of the picture. In doublings,
        // because everything after a break moves when this changes.
        let mut kept = 500;
        while kept * 2 <= total * 12 / 1000 {
            kept *= 2;
        }
        let mut pieces: Vec<Piece> = Vec::with_capacity(busy.len());
        let mut breaks = Vec::new();
        let mut end = 0;
        for (from, to) in busy {
            let gap = pieces.last().map_or(0, |last| from - last.to);
            if gap > 4 * kept {
                breaks.push(Break {
                    at: end + kept / 2,
                    skipped: gap,
                });
                end += kept;
            } else {
                end += gap;
            }
            pieces.push(Piece { from, to, at: end });
            end += to - from;
        }
        Self {
            pieces,
            breaks,
            end,
        }
    }

    fn at(&self, time: u64) -> u64 {
        let next = self.pieces.partition_point(|piece| piece.from <= time);
        let Some(piece) = next.checked_sub(1).map(|before| &self.pieces[before]) else {
            return 0;
        };
        let limit = self.pieces.get(next).map_or(self.end, |next| next.at);
        (piece.at + time - piece.from).min(limit)
    }
}

fn without(busy: &[(u64, u64)], idle: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut pieces = Vec::with_capacity(busy.len());
    for &(mut from, to) in busy {
        for &(start, end) in idle {
            if end > from && start < to {
                if start > from {
                    pieces.push((from, start));
                }
                from = end.min(to);
            }
        }
        if to > from {
            pieces.push((from, to));
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::forecast::Pace;
    use crate::goals::journal::Cause;

    const MINUTE: u64 = 60_000;

    fn row(area: &str, past: &[(u64, Stage)]) -> Row {
        let past: Vec<Moment> = past
            .iter()
            .map(|&(at, stage)| Moment {
                at,
                stage,
                cause: None,
            })
            .collect();
        Row {
            area: area.to_string(),
            stage: past.last().map_or(Stage::Waiting, |last| last.stage),
            began: past.first().map(|first| first.at),
            since: past.last().map_or(0, |last| last.at),
            past,
            ..Row::default()
        }
    }

    fn working(from: u64) -> Row {
        row("src", &[(from, Stage::Working)])
    }

    fn integrated(from: u64, to: u64) -> Row {
        row("src", &[(from, Stage::Working), (to, Stage::Integrated)])
    }

    fn forecast(at: u64, plan: Vec<(usize, u64, u64)>) -> Forecast {
        Forecast {
            at,
            pace: Pace {
                work_ms: MINUTE,
                basis: 1,
                ..Pace::default()
            },
            finish: plan.iter().map(|(.., to)| *to).max().unwrap_or(0),
            plan,
            unaffordable: 0,
        }
    }

    /// A goal in the middle of its work: `agents` at work, some done, the rest planned.
    fn large(tickets: usize, agents: usize, areas: usize) -> (Vec<Row>, Forecast, u64) {
        let now = 30 * MINUTE;
        let done = tickets / 3;
        let odd = |i: usize| i as u64 * 7919;
        let rows = (0..tickets).map(|i| {
            let area = format!("src/part{}", i % areas);
            let from = (i / agents) as u64 * 3 * MINUTE + odd(i) % MINUTE;
            let past = [
                (from, Stage::Working),
                (from + 2 * MINUTE, Stage::Integrated),
            ];
            if i < done {
                row(&area, &past)
            } else if i < done + agents {
                row(&area, &[(now - odd(i) % (3 * MINUTE), Stage::Working)])
            } else {
                row(&area, &[])
            }
        });
        let plan = (done..tickets).map(|i| {
            let from = (((i - done) / agents) as u64).saturating_sub(1) * 3 * MINUTE;
            (i, from, from + 3 * MINUTE)
        });
        (rows.collect(), forecast(now, plan.collect()), now)
    }

    #[test]
    fn a_night_is_cut_out_and_a_short_pause_is_not() {
        let night = 10 * 60 * MINUTE;
        let rows = [
            integrated(0, 5 * MINUTE),
            integrated(5 * MINUTE + 2000, 10 * MINUTE),
            integrated(10 * MINUTE + night, 15 * MINUTE + night),
        ];
        let time = Worked::new(&rows, 20 * MINUTE + night, &[]);
        assert_eq!(time.breaks.len(), 1);
        assert_eq!(time.breaks[0].skipped, night);
        assert!(time.end < 16 * MINUTE, "{} ms", time.end);
        assert_eq!(time.at(5 * MINUTE + 2000) - time.at(5 * MINUTE), 2000);
        let mut before = 0;
        for at in (0..16 * MINUTE + night).step_by(MINUTE as usize / 2) {
            assert!(time.at(at) >= before, "time never runs backwards");
            before = time.at(at);
        }
    }

    #[test]
    fn nobody_works_while_no_program_is_running() {
        let idle = [(10 * MINUTE, 90 * MINUTE)];
        let time = Worked::new(&[working(0)], 100 * MINUTE, &idle);
        assert!(time.end < 21 * MINUTE);
        assert_eq!(time.breaks.len(), 1);
    }

    #[test]
    fn what_is_late_reaches_the_present() {
        let rows = [working(0), row("src", &[])];
        let plan = vec![(0, 0, MINUTE), (1, MINUTE, 3 * MINUTE)];
        let now = 50 * MINUTE;
        let shown = picture(
            &rows,
            &forecast(MINUTE, plan),
            &[],
            now,
            true,
            &mut Memory::default(),
        );
        assert_eq!((shown.now, shown.runs), (now, true));
        let clip = |ticket: usize| shown.clips[ticket].as_ref().unwrap();
        assert!(clip(0).until < 3 * MINUTE, "the estimate stays what it was");
        assert_eq!(now_shown(&rows[0], clip(0), now), (0, now));
        let (from, to) = now_shown(&rows[1], clip(1), now);
        assert!(from == now && to > now + MINUTE / 2);
        assert!(shown.frame.range > to, "there is room for both");
    }

    #[test]
    fn a_ticket_keeps_its_lane_once_it_has_begun() {
        let mut memory = Memory::default();
        let mut lanes = |spans: [(u64, u64, bool); 3]| {
            let spans = spans.iter().enumerate();
            let spans = spans.map(|(ticket, &(from, to, begun))| Span {
                ticket,
                area: 0,
                begun,
                from,
                to,
            });
            memory.lanes(&["src"], spans.collect());
            [0, 1, 2].map(|ticket| memory.lanes[&ticket].0)
        };
        assert_eq!(
            lanes([(0, 9, true), (1, 9, true), (10, 20, false)]),
            [0, 1, 0]
        );
        // The first one takes longer than expected: what is only planned gives way.
        assert_eq!(
            lanes([(0, 15, true), (1, 9, true), (10, 20, false)]),
            [0, 1, 1]
        );
        // It begins there, and then it stays there, whatever happens around it.
        assert_eq!(
            lanes([(0, 9, true), (1, 9, true), (10, 20, true)]),
            [0, 1, 1]
        );
        assert_eq!(
            lanes([(0, 9, true), (1, 15, true), (10, 20, true)]),
            [0, 1, 1]
        );
    }

    #[test]
    fn a_thousand_tickets_do_not_cover_each_other() {
        let (rows, forecast, now) = large(1000, 100, 9);
        let shown = picture(&rows, &forecast, &[], now, true, &mut Memory::default());
        let lanes: usize = shown.frame.bands.iter().map(|band| band.lanes).sum();
        assert!(
            (100..220).contains(&lanes),
            "{lanes} lanes for a hundred agents"
        );
        assert_eq!(shown.frame.past.last().unwrap().1, 333);
        assert_eq!(shown.frame.ahead.last().unwrap().1, 1000);
        assert!(shown.frame.past.len() + shown.frame.ahead.len() <= 2 * STEPS as usize);

        let mut all: Vec<(&str, usize, u64, u64)> = Vec::new();
        for (row, clip) in rows.iter().zip(&shown.clips) {
            let clip = clip.as_ref().unwrap();
            let (from, to) = now_shown(row, clip, shown.now);
            assert!(to <= shown.frame.range);
            all.push((&row.area, clip.lane, from, to));
        }
        all.sort_unstable();
        for pair in all.windows(2) {
            let same = pair[0].0 == pair[1].0 && pair[0].1 == pair[1].1;
            assert!(!same || pair[0].3 <= pair[1].2 + 1, "{pair:?}");
        }
    }

    #[test]
    fn a_slightly_different_estimate_moves_only_a_few_clips() {
        let (rows, mut forecast, now) = large(1000, 100, 9);
        let mut memory = Memory::default();
        let before = picture(&rows, &forecast, &[], now, true, &mut memory);
        for (_, from, to) in &mut forecast.plan {
            (*from, *to) = (*from * 1001 / 1000, *to * 1001 / 1000);
        }
        let after = picture(&rows, &forecast, &[], now, true, &mut memory);
        assert_eq!(before.frame.range, after.frame.range);
        let pairs = before.clips.iter().zip(&after.clips);
        let moved = pairs.filter(|(before, after)| before != after).count();
        assert!(moved < 300, "{moved} moved");
    }

    #[test]
    fn a_removed_ticket_leaves_nothing_behind() {
        let mut memory = Memory::default();
        let mut rows = vec![working(0), working(0), row("docs", &[])];
        let plan = forecast(0, vec![(0, 0, 9), (1, 0, 9), (2, 9, 20)]);
        let before = picture(&rows, &plan, &[], 1, true, &mut memory);
        assert_eq!(before.frame.bands.len(), 2);
        rows[2].stage = Stage::Dropped;
        let after = picture(&rows, &plan, &[], 1, true, &mut memory);
        assert_eq!(after.clips[2], None);
        assert_eq!(after.frame.bands.len(), 1);
        assert!(!memory.lanes.contains_key(&2) && !memory.most.contains_key("docs"));
    }

    #[test]
    fn shows_who_is_held_up_and_where_it_went_wrong() {
        let mut rows = vec![working(0), row("src", &[]), row("src", &[]), working(0)];
        rows[0].held = true;
        rows[1].depends_on = vec![0];
        rows[2].depends_on = vec![1];
        rows[3].past.push(Moment {
            at: 5,
            stage: Stage::Waiting,
            cause: Some(Cause::TimedOut),
        });
        let plan = forecast(0, vec![(3, 0, 9)]);
        let shown = picture(&rows, &plan, &[], 10, true, &mut Memory::default());
        let clips: Vec<&Clip> = shown.clips.iter().flatten().collect();
        let stuck: Vec<bool> = clips.iter().map(|clip| clip.stuck).collect();
        assert_eq!(stuck, [false, true, true, false]);
        let beyond: Vec<bool> = clips.iter().map(|clip| clip.beyond).collect();
        assert_eq!(beyond, [true, true, true, false]);
        assert_eq!(clips[3].cuts, [5]);
    }

    #[test]
    fn the_scale_changes_only_when_it_has_to() {
        let range = keep_range(0, 920);
        assert_eq!(range, 1000);
        assert_eq!(keep_range(range, 960), range);
        assert_eq!(keep_range(range, 850), range);
        assert!(keep_range(range, 990) > range);
        assert!(keep_range(range, 500) < range);
    }

    #[test]
    fn the_top_level_comes_first_and_everything_else_last() {
        let rows = ["**", "src/b", "", "docs", "src/a"].map(|area| row(area, &[]));
        let plan = forecast(0, (0..5).map(|i| (i, 0, 9)).collect());
        let shown = picture(&rows, &plan, &[], 0, false, &mut Memory::default());
        let names: Vec<&str> = shown
            .frame
            .bands
            .iter()
            .map(|band| band.name.as_str())
            .collect();
        assert_eq!(names, ["", "docs", "src/a", "src/b", "**"]);
    }
}
