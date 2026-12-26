//! Evolve a local copy of each service's balance and occupied seats. The
//! scheduler supplies all ranking, minimum spends and reservation amounts.
//! Only the time and price of a future turn have to be estimated.
use super::{Board, Pace, Phase, Purse};
use crate::goals::allocation::Allocation;
use crate::goals::scheduler::{rests, Seats, Shares};

struct Ticket<'a> {
    executor: &'a str,
    provider: Option<usize>,
    review: bool,
    left: f64,
    reserved: f64,
}

pub(super) struct Limits<'a> {
    board: &'a Board,
    accounts: Vec<Allocation>,
    tickets: Vec<Ticket<'a>>,
    seats: Seats<'a>,
    typical: Option<f64>,
    pub turn_ms: u64,
    price: f64,
}

impl<'a> Limits<'a> {
    pub fn new(board: &'a Board, now: u64, pace: Pace) -> Self {
        let accounts = board.allocations(now);
        let tickets = board
            .tickets
            .iter()
            .enumerate()
            .map(|(i, ticket)| Ticket {
                executor: board.next_executor(i),
                provider: accounts
                    .iter()
                    .position(|a| a.executor == board.next_executor(i)),
                review: matches!(ticket.phase, Phase::Review { .. }),
                left: board.ticket_money_left(i),
                reserved: ticket.reserved_usd,
            })
            .collect();
        // History covers the whole ticket. Split the estimate between the
        // author and reviewer instead of charging the full amount twice.
        // Without history each still takes one hypothetical step.
        let parts = if board.spec.reviewer.is_some() && pace.basis > 0 {
            2
        } else {
            1
        };
        Self {
            board,
            accounts,
            tickets,
            seats: Seats::of(board),
            typical: board.typical_usd(),
            turn_ms: pace.work_ms.div_ceil(parts),
            price: pace.usd / parts as f64,
        }
    }

    pub fn batch(&mut self, at: u64) -> Shares {
        for a in &mut self.accounts {
            a.window = a.window.filter(|w| at < w.until);
        }
        Shares::new(&self.accounts, self.typical)
    }

    pub fn left(&self, index: usize) -> f64 {
        self.tickets[index].left
    }

    pub fn reviewing(&self, index: usize) -> bool {
        self.tickets[index].review
    }

    pub fn queue_review(&mut self, index: usize) -> bool {
        let ticket = &mut self.tickets[index];
        if ticket.review {
            return false;
        }
        let author = ticket
            .provider
            .map_or(ticket.executor, |i| self.accounts[i].executor.as_str());
        let Some(peer) = self.board.spec.review_executor(author) else {
            return false;
        };
        ticket.review = true;
        ticket.executor = peer;
        ticket.provider = self.accounts.iter().position(|a| a.executor == peer);
        true
    }

    /// Only call once the global budget and file scope already fit. A later
    /// cooldown is useful only when this ticket could otherwise begin.
    pub fn assign(&mut self, batch: &mut Shares, index: usize, at: u64) -> Result<(), Option<u64>> {
        let ticket = &mut self.tickets[index];
        let available = |name: &str| !rests(self.board, name, at);
        let Some(previous) = ticket.provider else {
            let name = ticket.executor;
            if *self.seats.left(name) == 0 {
                return Err(None);
            }
            if !available(name) {
                return Err(self.board.resting.get(name).map(|r| r.0));
            }
            self.seats.take(name);
            return Ok(());
        };
        let executor = &self.accounts[previous].executor;
        let team =
            (!ticket.review && self.board.flexible(index)).then_some(self.board.spec.team.len());
        let i = batch
            .choose(&self.accounts, executor, team, ticket.left, available)
            .map_err(|why| why.until)?;
        ticket.provider = Some(i);
        batch.add(i, ticket.left);
        Ok(())
    }

    pub fn reserve(&mut self, batch: &Shares, index: usize, goal: &Purse) -> f64 {
        let ticket = &mut self.tickets[index];
        ticket.reserved = batch.cap(ticket.provider, ticket.left, goal);
        if let Some(i) = ticket.provider {
            let a = &mut self.accounts[i];
            a.active += 1;
            a.reserved_usd += ticket.reserved;
            a.remaining_usd = (a.usd - a.spent_usd - a.reserved_usd).max(0.0);
        }
        ticket.reserved
    }

    pub fn release(&mut self, index: usize) -> f64 {
        let ticket = &mut self.tickets[index];
        let reserved = std::mem::take(&mut ticket.reserved);
        let spent = self.price.min(reserved);
        ticket.left -= spent;
        if let Some(i) = ticket.provider {
            let a = &mut self.accounts[i];
            a.active = a.active.saturating_sub(1);
            a.reserved_usd = (a.reserved_usd - reserved).max(0.0);
            a.spent_usd += spent;
            // Adding unused funds to a clamped zero balance would create
            // phantom money when an owner has just lowered a live limit.
            a.remaining_usd = (a.usd - a.spent_usd - a.reserved_usd).max(0.0);
        } else {
            self.seats.release(ticket.executor);
        }
        reserved - spent
    }
}
