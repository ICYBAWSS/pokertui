//! UI-facing application state and input handling. Rendering lives in `ui`.

use crate::game::{Card, HandResult, Legal, Move, Phase, TableView};
use crate::net::{NetCommand, UiEvent};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Host,
    Client,
    Spectator,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Host => "hosting",
            Mode::Client => "playing",
            Mode::Spectator => "spectating",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Action,
    Chat,
    Error,
}

#[derive(Clone)]
pub struct LogLine {
    pub text: String,
    pub kind: LogKind,
}

/// The raise-amount overlay.
#[derive(Clone, Debug, Default)]
pub struct RaisePicker {
    pub amount: u64,
    /// Digits typed so far (None = using presets / arrows).
    pub typed: Option<String>,
}

/// Where a flying chip starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Seat(usize),
    Pot,
}

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub from: Spot,
    pub to: Spot,
    pub at: Instant,
    pub delay_ms: u64,
    pub color: ratatui::style::Color,
}

/// Timestamps that drive the table animations; see `ui`.
#[derive(Clone, Debug, Default)]
pub struct Anim {
    pub deal_at: Option<Instant>,
    pub board_from: usize,
    pub board_at: Option<Instant>,
    pub pot_from: u64,
    pub pot_at: Option<Instant>,
    /// Chips in the air: bets flying to the pot, and the pot flying to the winners.
    pub flights: Vec<Flight>,
    /// What each winner collected, and when the payout started (their racks catch up as chips land).
    pub payout: Vec<(usize, u64)>,
    pub payout_at: Option<Instant>,
    pub deadline: u64,
    pub deadline_total: u64,
    pub result_at: Option<Instant>,
}

/// The whole two-round deal.
pub const DEAL_MS: u64 = 1_400;
/// One board card turning over, and the gap before the next one starts: longer than the turn
/// itself, so the cards of a flop (or an all-in run-out) come up one at a time.
pub const FLIP_MS: u64 = 400;
pub const FLIP_STAGGER_MS: u64 = 550;
pub const POT_MS: u64 = 500;
/// How long the win fireworks last.
pub const FIREWORKS_MS: u64 = 2_400;

/// How long `n` board cards take to turn over, one after another.
pub fn flip_span(n: usize) -> Duration {
    if n == 0 {
        return Duration::ZERO;
    }
    Duration::from_millis((n as u64 - 1) * FLIP_STAGGER_MS + FLIP_MS)
}
/// One chip's trip, and the stagger between chips.
pub const FLIGHT_MS: u64 = 650;
pub const FLIGHT_STAGGER_MS: u64 = 90;
pub const PAYOUT_MS: u64 = FLIGHT_MS + 6 * FLIGHT_STAGGER_MS;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct App {
    pub mode: Mode,
    pub code: String,
    pub broker: String,
    pub view: Option<TableView>,
    pub my_seat: Option<usize>,
    pub my_cards: Vec<Card>,
    pub my_cards_hand: u32,
    /// After a hand: true = I chose to show, false = muck, None = not decided yet.
    pub show_choice: Option<bool>,
    /// Save each finished hand to the stats log (off in tests).
    pub record_stats: bool,
    stats_recorded: Option<u32>,
    pub log: Vec<LogLine>,
    pub input: String,
    pub chat_mode: bool,
    pub connected: bool,
    pub notice: Option<(String, Instant)>,
    /// I won a pot: fireworks play once the board is fully turned (see `result_reveal_at`).
    pub celebrate: bool,
    /// Ask "fold?" before folding (menu setting). All-in always asks.
    pub confirm_fold: bool,
    /// The room code the UI should put on the clipboard (the main loop does the copying).
    pub copy_request: Option<String>,
    /// When the next hand deals itself, once a hand is over.
    pub next_hand_at: Option<Instant>,
    /// A log line (the result) that waits for the last board card to turn up.
    held_log: Option<(String, Instant)>,
    pub quit: bool,
    pub help: bool,
    pub show_art: bool,
    pub last_message: String,
    pub result_seen: Option<u32>,
    pub net: UnboundedSender<NetCommand>,
    pub started: Instant,
    pub tick: u64,
    /// Go back to the menu (table closed or player left).
    pub leave: bool,
    /// Why the table closed, shown on the menu.
    pub closed: Option<String>,
    pub confirm_leave: bool,
    /// A fold or all-in waiting for a yes.
    pub confirm_move: Option<Move>,
    pub raise: Option<RaisePicker>,
    pub anim: Anim,
    /// Ring the terminal bell: your turn just started.
    pub bell: bool,
    /// Host kick/ban picker: `Some(ban)` while waiting for a seat number.
    pub kick_mode: Option<bool>,
    /// Players waiting for you (the host) to let them in.
    pub waiting: Vec<String>,
    /// Which waiting player y / n act on (Tab moves it).
    pub waiting_sel: usize,
    /// Last name seen in each seat, so a result can still name a player who has since left.
    pub seat_names: std::collections::HashMap<usize, String>,
    /// The "pick a level" prompt after `+` is open.
    pub bot_pick: bool,
    tourney_recorded: bool,
}

impl App {
    pub fn new(
        mode: Mode,
        code: String,
        broker: String,
        net: UnboundedSender<NetCommand>,
        show_art: bool,
    ) -> Self {
        Self {
            mode,
            code,
            broker,
            view: None,
            my_seat: None,
            my_cards: Vec::new(),
            my_cards_hand: 0,
            show_choice: None,
            record_stats: false,
            stats_recorded: None,
            log: Vec::new(),
            input: String::new(),
            chat_mode: false,
            connected: false,
            notice: None,
            celebrate: false,
            confirm_fold: false,
            copy_request: None,
            next_hand_at: None,
            held_log: None,
            quit: false,
            help: false,
            show_art,
            last_message: String::new(),
            result_seen: None,
            net,
            started: Instant::now(),
            tick: 0,
            leave: false,
            closed: None,
            confirm_leave: false,
            confirm_move: None,
            raise: None,
            anim: Anim::default(),
            bell: false,
            kick_mode: None,
            waiting: Vec::new(),
            waiting_sel: 0,
            seat_names: std::collections::HashMap::new(),
            bot_pick: false,
            tourney_recorded: false,
        }
    }

    pub fn push_log(&mut self, kind: LogKind, text: impl Into<String>) {
        let text = text.into();
        if text.trim().is_empty() {
            return;
        }
        self.log.push(LogLine { text, kind });
        if self.log.len() > 400 {
            self.log.remove(0);
        }
    }

    pub fn set_notice(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + Duration::from_secs(4)));
    }

    pub fn apply_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Connected { broker } => {
                self.connected = true;
                self.broker = broker;
            }
            UiEvent::Disconnected(reason) => {
                self.connected = false;
                self.push_log(LogKind::Error, format!("relay: {reason}"));
                self.set_notice("reconnecting…");
            }
            UiEvent::Joined { seat } => {
                self.my_seat = Some(seat);
            }
            UiEvent::View(view) => self.apply_view(view),
            UiEvent::MyCards { hand, cards } => {
                self.my_cards_hand = hand;
                self.my_cards = cards;
            }
            UiEvent::HandResult(result) => self.apply_result(result),
            UiEvent::Chat { from, text } => {
                self.push_log(LogKind::Chat, format!("{from}: {text}"));
            }
            UiEvent::Info(text) => self.push_log(LogKind::Info, text),
            UiEvent::Promoted => self.mode = Mode::Host,
            UiEvent::Waiting(names) => {
                if let Some(first) = names.iter().find(|n| !self.waiting.contains(n)) {
                    self.set_notice(format!("{first} wants to join: Enter accept · n decline"));
                    self.bell = true;
                }
                self.waiting = names;
                self.waiting_sel = self.waiting_sel.min(self.waiting.len().saturating_sub(1));
            }
            UiEvent::Error(text) => {
                self.push_log(LogKind::Error, text.clone());
                self.set_notice(text);
            }
            UiEvent::Closed(reason) => {
                self.push_log(LogKind::Info, reason.clone());
                // The first reason is the real one; later ones are shutdown noise.
                self.closed.get_or_insert(reason);
                self.leave = true;
            }
        }
    }

    fn apply_view(&mut self, view: TableView) {
        let was_my_turn = self.my_legal().is_some();
        for s in view.seats.iter().filter(|s| !s.name.is_empty()) {
            self.seat_names.insert(s.seat, s.name.clone());
        }
        // A result that arrives with board cards still to turn (an all-in run-out) is logged
        // only once the last card is up.
        let hold = self.result_hold(&view);
        if !view.message.is_empty() && view.message != self.last_message {
            self.last_message = view.message.clone();
            self.flush_held_log();
            if hold.is_zero() {
                self.push_log(LogKind::Action, view.message.clone());
            } else {
                self.held_log = Some((view.message.clone(), Instant::now() + hold));
            }
        }
        if view.phase == Phase::HandOver {
            let fresh = self.view.as_ref().is_none_or(|o| o.phase != Phase::HandOver || o.hand_no != view.hand_no);
            if fresh {
                let secs = if view.seats.iter().any(|s| s.all_in) {
                    crate::net::AUTO_DEAL_ALLIN_SECS
                } else {
                    crate::net::AUTO_DEAL_SECS
                };
                self.next_hand_at = Some(Instant::now() + Duration::from_secs(secs));
            }
        } else {
            self.next_hand_at = None;
        }
        if self.record_stats
            && self.mode != Mode::Spectator
            && let (Some(me), Some(result)) = (self.my_seat, &view.last_result)
            && self.stats_recorded != Some(result.hand_no)
        {
            self.stats_recorded = Some(result.hand_no);
            if let Some(h) = crate::stats::analyze(&view, me) {
                crate::stats::append(&h);
            }
        }
        if let Some(t) = &view.tourney
            && t.over
            && !self.tourney_recorded
        {
            self.tourney_recorded = true;
            let standings = t
                .places
                .iter()
                .map(|(_, name, place)| format!("{place}. {name}"))
                .collect::<Vec<_>>()
                .join("  ");
            self.push_log(LogKind::Info, format!("tournament over: {standings}"));
            self.set_notice("tournament over");
        }
        if let Some(result) = &view.last_result
            && self.result_seen != Some(result.hand_no)
        {
            let result = result.clone();
            self.apply_result(result);
        }
        // Keep your cards on show through the result; drop them once a
        // different hand is being played (its deal replaces them).
        if view.phase == Phase::Lobby || (view.phase == Phase::Betting && view.hand_no != self.my_cards_hand) {
            self.my_cards.clear();
        }
        if view.phase != Phase::HandOver {
            self.show_choice = None;
        }
        self.note_animations(&view);
        self.view = Some(view);
        if !was_my_turn && self.my_legal().is_some() {
            self.bell = true;
        }
    }

    /// How long the board still has to turn over before this finished hand's result may show.
    fn result_hold(&self, new: &TableView) -> Duration {
        let Some(old) = self.view.as_ref().filter(|o| o.hand_no == new.hand_no) else {
            return Duration::ZERO;
        };
        if new.phase != Phase::HandOver {
            return Duration::ZERO;
        }
        flip_span(new.board.len().saturating_sub(old.board.len()))
    }

    fn flush_held_log(&mut self) {
        if let Some((text, _)) = self.held_log.take() {
            self.push_log(LogKind::Action, text);
        }
    }

    /// When the board's last card finishes turning (None: nothing is turning).
    pub fn board_settled_at(&self) -> Option<Instant> {
        let view = self.view.as_ref()?;
        let at = self.anim.board_at?;
        let n = view.board.len().saturating_sub(self.anim.board_from);
        (n > 0).then(|| at + flip_span(n))
    }

    /// Every board card is face up.
    pub fn board_settled(&self) -> bool {
        self.board_settled_at().is_none_or(|t| Instant::now() >= t)
    }

    /// How many board cards count as turned: all of them once the last is up, otherwise only
    /// those that were already there. (Used so "you have two pair" doesn't spoil the next card.)
    pub fn board_up(&self) -> usize {
        let Some(view) = &self.view else { return 0 };
        if self.board_settled() { view.board.len() } else { self.anim.board_from.min(view.board.len()) }
    }

    /// When the winner, totals and fireworks of the last hand may appear.
    pub fn result_reveal_at(&self) -> Option<Instant> {
        let at = self.anim.result_at?;
        Some(self.board_settled_at().map_or(at, |s| s.max(at)))
    }

    /// Whole seconds until the next hand deals itself, if it will.
    pub fn next_hand_in(&self) -> Option<u64> {
        let view = self.view.as_ref()?;
        let at = self.next_hand_at?;
        let players = view.seats.iter().filter(|s| !s.name.is_empty() && s.stack > 0 && !s.sitting_out).count();
        if view.phase != Phase::HandOver || players < 2 || view.tourney.as_ref().is_some_and(|t| t.over) {
            return None;
        }
        Some(at.saturating_duration_since(Instant::now()).as_millis().div_ceil(1000) as u64)
    }

    /// Compare the incoming view with the current one and start animations.
    fn note_animations(&mut self, new: &TableView) {
        let now = Instant::now();
        let shown_pot = self.pot_shown();
        let a = &mut self.anim;
        let Some(old) = &self.view else {
            // First view (e.g. joining mid-hand): show it as is.
            a.board_from = new.board.len();
            a.pot_from = new.pot;
            return;
        };
        let new_hand = old.hand_no != new.hand_no;
        if new.phase == Phase::Betting && (new_hand || old.phase != Phase::Betting) {
            a.deal_at = Some(now);
            a.board_from = 0;
            a.board_at = None;
        }
        // The winner is announced and chips paid out only after the last new card has turned.
        let mut hold = Duration::ZERO;
        if !new_hand && new.board.len() > old.board.len() {
            a.board_from = old.board.len();
            a.board_at = Some(now);
            hold = flip_span(new.board.len() - old.board.len());
        } else if new.board.len() < a.board_from {
            a.board_from = new.board.len();
        }
        if new.pot != old.pot {
            a.pot_from = if new_hand { 0 } else { shown_pot };
            a.pot_at = Some(now);
        }
        // Every bet (and blind) sends chips from the player to the pot.
        for n in &new.seats {
            let before = if new_hand { 0 } else { old.seats.get(n.seat).map_or(0, |s| s.bet) };
            if n.bet > before {
                for (k, color) in crate::ui::chips::flight_colors(n.bet - before, (new.small_blind, new.big_blind), 4).into_iter().enumerate() {
                    a.flights.push(Flight { from: Spot::Seat(n.seat), to: Spot::Pot, at: now, delay_ms: k as u64 * FLIGHT_STAGGER_MS, color });
                }
            }
        }
        if new.phase == Phase::HandOver
            && old.phase != Phase::HandOver
            && let Some(result) = &new.last_result
        {
            a.payout = result.collected();
            // A start in the future keeps the winners' totals back until then.
            a.payout_at = Some(now + hold);
            for (seat, amount) in &a.payout {
                for (k, color) in crate::ui::chips::flight_colors(*amount, (new.small_blind, new.big_blind), 6).into_iter().enumerate() {
                    let delay_ms = hold.as_millis() as u64 + k as u64 * FLIGHT_STAGGER_MS;
                    a.flights.push(Flight { from: Spot::Pot, to: Spot::Seat(*seat), at: now, delay_ms, color });
                }
            }
        }
        if new.deadline_ms != a.deadline {
            a.deadline = new.deadline_ms;
            a.deadline_total = new.deadline_ms.saturating_sub(now_ms());
        }
    }

    /// Pot as currently displayed (counts up after a change).
    pub fn pot_shown(&self) -> u64 {
        let Some(view) = &self.view else { return 0 };
        match self.anim.pot_at {
            Some(at) => {
                let t = crate::anim::ease_out(crate::anim::progress(at, Duration::from_millis(POT_MS)));
                crate::anim::lerp_u64(self.anim.pot_from, view.pot, t)
            }
            None => view.pot,
        }
    }

    /// Fraction of the turn clock left, if a clock is running.
    pub fn timer_fraction(&self) -> Option<f32> {
        let left = self.deadline_left()?;
        if self.anim.deadline_total == 0 {
            return None;
        }
        Some((left as f32 / self.anim.deadline_total as f32).clamp(0.0, 1.0))
    }

    /// Raise presets: (label, raise-to) clamped to what's legal.
    pub fn raise_presets(&self) -> Option<[(&'static str, u64); 4]> {
        let legal = self.my_legal()?;
        let view = self.view.as_ref()?;
        if !legal.can_raise {
            return None;
        }
        let on_table: u64 = view.seats.iter().map(|s| s.bet).sum();
        let pot_after_call = view.pot + on_table + legal.to_call;
        let clamp = |v: u64| v.clamp(legal.min_raise_to, legal.max_raise_to.max(legal.min_raise_to));
        Some([
            ("Min", legal.min_raise_to),
            ("½ Pot", clamp(view.current_bet + pot_after_call / 2)),
            ("Pot", clamp(view.current_bet + pot_after_call)),
            ("Max", legal.max_raise_to.max(legal.min_raise_to)),
        ])
    }

    fn apply_result(&mut self, result: HandResult) {
        if self.result_seen == Some(result.hand_no) {
            return;
        }
        self.result_seen = Some(result.hand_no);
        let i_won = self
            .my_seat
            .is_some_and(|me| result.pots.iter().any(|p| !p.returned && p.winners.contains(&me)));
        self.celebrate = i_won;
        self.anim.result_at = Some(Instant::now());
    }

    pub fn seat_name(&self, seat: usize) -> String {
        self.view
            .as_ref()
            .and_then(|v| v.seats.iter().find(|s| s.seat == seat))
            .map(|s| s.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| self.seat_names.get(&seat).cloned())
            .unwrap_or_else(|| format!("seat {}", seat + 1))
    }

    pub fn my_legal(&self) -> Option<Legal> {
        let view = self.view.as_ref()?;
        let me = self.my_seat?;
        if view.actor != Some(me) {
            return None;
        }
        view.actor_legal.clone()
    }

    pub fn my_turn(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|v| v.actor.is_some() && v.actor == self.my_seat)
    }

    pub fn deadline_left(&self) -> Option<u64> {
        let view = self.view.as_ref()?;
        if view.deadline_ms == 0 {
            return None;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Some(view.deadline_ms.saturating_sub(now))
    }

    /// Drain network events. Returns true if anything changed.
    pub fn pump(&mut self, rx: &mut std::sync::mpsc::Receiver<UiEvent>) -> bool {
        let mut changed = false;
        while let Ok(event) = rx.try_recv() {
            self.apply_event(event);
            changed = true;
        }
        changed
    }

    pub fn on_tick(&mut self) {
        self.tick += 1;
        if let Some((_, until)) = &self.notice
            && Instant::now() > *until
        {
            self.notice = None;
        }
        if self.celebrate
            && self
                .result_reveal_at()
                .is_some_and(|at| Instant::now() > at + Duration::from_millis(FIREWORKS_MS))
        {
            self.celebrate = false;
        }
        if self.held_log.as_ref().is_some_and(|(_, at)| Instant::now() >= *at) {
            self.flush_held_log();
        }
        self.anim.flights.retain(|f| (f.at.elapsed().as_millis() as u64) < f.delay_ms + FLIGHT_MS);
    }

    /// Submit a command line from plain mode.
    pub fn submit_line(&mut self, text: &str) {
        self.input = text.to_string();
        self.submit();
    }

    fn submit(&mut self) {
        let text = self.input.trim().to_string();
        self.input.clear();
        if text.is_empty() {
            return;
        }
        if self.chat_mode {
            self.chat_mode = false;
            if !text.is_empty() {
                let _ = self.net.send(NetCommand::Chat(text));
            }
            return;
        }
        if let Some(rest) = text.strip_prefix('/') {
            let _ = self.net.send(NetCommand::Chat(rest.to_string()));
            return;
        }
        let mut parts = text.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("").to_lowercase();
        let arg = parts.next().unwrap_or("").trim();
        match cmd.as_str() {
            "f" | "fold" => self.ask(Move::Fold),
            "x" | "check" => {
                let _ = self.net.send(NetCommand::Action(Move::Check));
            }
            "c" | "call" => {
                let _ = self.net.send(NetCommand::Action(Move::Call));
            }
            "a" | "allin" | "all-in" => self.ask(Move::AllIn),
            "b" | "bet" | "r" | "raise" => match arg.parse::<u64>() {
                Ok(to) => {
                    let _ = self.net.send(NetCommand::Action(Move::Raise { to }));
                }
                Err(_) => self.set_notice("usage: r <amount>  e.g. `r 300`"),
            },
            "s" | "start" => {
                let _ = self.net.send(NetCommand::Start);
            }
            "q" | "quit" => self.quit = true,
            "h" | "help" | "?" => self.help = true,
            ":h" => self.help = true,
            ":q" => self.quit = true,
            other => self.set_notice(format!("unknown command `{other}` · try :help")),
        }
    }

    fn send(&mut self, mv: Move) {
        if self.my_turn() {
            let _ = self.net.send(NetCommand::Action(mv));
        } else if self.mode == Mode::Spectator {
            self.set_notice("you're watching");
        } else {
            self.set_notice("not your turn");
        }
    }

    /// All-in can't be undone: ask first. Folding asks only if the "Confirm fold" setting is on.
    fn ask(&mut self, mv: Move) {
        let needs_yes = mv != Move::Fold || self.confirm_fold;
        if self.my_turn() && needs_yes {
            self.confirm_move = Some(mv);
        } else {
            self.send(mv);
        }
    }

    fn open_raise(&mut self) {
        match self.raise_presets() {
            Some(p) => self.raise = Some(RaisePicker { amount: p[0].1, typed: None }),
            None if self.my_turn() => self.set_notice("can't raise"),
            None => self.set_notice("not your turn"),
        }
    }

    /// After a hand I was still in (or won uncontested): offer show / muck.
    pub fn can_show(&self) -> bool {
        let (Some(view), Some(me)) = (&self.view, self.my_seat) else { return false };
        if view.phase != Phase::HandOver || self.mode == Mode::Spectator || self.my_cards.len() != 2 {
            return false;
        }
        let Some(result) = &view.last_result else { return false };
        let in_it = result.reveals.iter().any(|r| r.seat == me) || result.pots.iter().any(|p| !p.returned && p.winners.contains(&me));
        in_it && view.seats.get(me).is_some_and(|s| !s.folded)
    }

    fn choose_show(&mut self, show: bool) {
        self.show_choice = Some(show);
        let _ = self.net.send(NetCommand::Show(show));
        self.set_notice(if show { "showing your cards" } else { "mucked" });
    }

    /// Still in the lobby, where the room code is the thing to share.
    fn in_lobby(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.phase == Phase::Lobby)
    }

    fn can_deal(&self) -> bool {
        self.mode == Mode::Host && self.view.as_ref().is_some_and(|v| v.phase != Phase::Betting)
    }

    /// Returns true if the key changed anything.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return true;
        }
        if self.help {
            self.help = false;
            return true;
        }
        if self.bot_pick {
            self.bot_pick = false;
            use crate::bot::Skill;
            let skill = match key.code {
                KeyCode::Char('e' | 'E' | '1') => Some(Skill::Easy),
                KeyCode::Char('m' | 'M' | '2') => Some(Skill::Medium),
                KeyCode::Char('h' | 'H' | '3') => Some(Skill::Hard),
                KeyCode::Char('g' | 'G' | '4') => Some(Skill::Gto),
                _ => None,
            };
            if let Some(skill) = skill {
                let _ = self.net.send(NetCommand::AddBot(skill));
                self.set_notice(format!("added a {} bot", skill.label()));
            }
            return true;
        }
        if let Some(mv) = self.confirm_move.take() {
            if matches!(key.code, KeyCode::Char('y' | 'Y') | KeyCode::Enter) {
                self.send(mv);
            }
            return true;
        }
        if self.confirm_leave {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => self.leave = true,
                _ => self.confirm_leave = false,
            }
            return true;
        }
        if self.raise.is_some() {
            self.key_raise(key);
            return true;
        }
        if self.chat_mode {
            match key.code {
                KeyCode::Esc => {
                    self.chat_mode = false;
                    self.input.clear();
                }
                KeyCode::Enter => {
                    let text = self.input.trim().to_string();
                    self.input.clear();
                    self.chat_mode = false;
                    if !text.is_empty() {
                        let _ = self.net.send(NetCommand::Chat(text));
                    }
                }
                KeyCode::Backspace => {
                    self.input.pop();
                }
                KeyCode::Char(c) if self.input.chars().count() < 200 => self.input.push(c),
                _ => {}
            }
            return true;
        }
        if let Some(ban) = self.kick_mode {
            self.kick_mode = None;
            if let KeyCode::Char(c @ '1'..='9') = key.code {
                let _ = self.net.send(NetCommand::Kick { seat: c as usize - '1' as usize, ban });
            } else {
                self.set_notice("cancelled");
            }
            return true;
        }
        match key.code {
            KeyCode::Tab if self.mode == Mode::Host && self.waiting.len() > 1 => {
                self.waiting_sel = (self.waiting_sel + 1) % self.waiting.len();
            }
            // Enter accepts the highlighted player, like y.
            KeyCode::Char(c @ ('y' | 'n')) if self.mode == Mode::Host && !self.waiting.is_empty() => {
                let name = self.waiting[self.waiting_sel.min(self.waiting.len() - 1)].clone();
                let _ = self.net.send(NetCommand::ApproveNamed { name, accept: c == 'y' });
            }
            KeyCode::Enter if self.mode == Mode::Host && !self.waiting.is_empty() => {
                let name = self.waiting[self.waiting_sel.min(self.waiting.len() - 1)].clone();
                let _ = self.net.send(NetCommand::ApproveNamed { name, accept: true });
            }
            KeyCode::Char(c @ ('Y' | 'N')) if self.mode == Mode::Host && !self.waiting.is_empty() => {
                let _ = self.net.send(NetCommand::ApproveAll(c == 'Y'));
            }
            KeyCode::Char('+' | '=') if self.mode == Mode::Host => {
                if self.view.as_ref().is_some_and(|v| v.phase == Phase::Betting) {
                    self.set_notice("bots can sit down between hands: press + when this one ends");
                } else {
                    self.bot_pick = true;
                }
            }
            KeyCode::Char(c @ ('k' | 'K')) if self.mode == Mode::Host => {
                // The picker overlay lists every seat with its number.
                self.kick_mode = Some(c == 'K');
            }
            KeyCode::Char('i') | KeyCode::Char('I') if self.mode != Mode::Spectator => {
                let _ = self.net.send(NetCommand::Ready(true));
                self.set_notice("sitting back in");
            }
            KeyCode::Char('s') if self.can_show() && self.show_choice.is_none() => self.choose_show(true),
            KeyCode::Char('m') if self.can_show() && self.show_choice.is_none() => self.choose_show(false),
            KeyCode::Esc | KeyCode::Char('q') => self.confirm_leave = true,
            KeyCode::Char('f') => self.ask(Move::Fold),
            KeyCode::Char('c') if self.in_lobby() => self.copy_request = Some(self.code.clone()),
            KeyCode::Char('c') => {
                let mv = match self.my_legal() {
                    Some(l) if l.can_check => Move::Check,
                    _ => Move::Call,
                };
                self.send(mv);
            }
            KeyCode::Char('x') => self.send(Move::Check),
            KeyCode::Char('r') | KeyCode::Char('b') => self.open_raise(),
            // Typing a number starts a bet straight away.
            KeyCode::Char('0'..='9') if self.raise_presets().is_some() => {
                self.open_raise();
                self.key_raise(key);
            }
            KeyCode::Char('a') => self.ask(Move::AllIn),
            KeyCode::Char('t') | KeyCode::Char('/') => self.chat_mode = true,
            KeyCode::Char('?') | KeyCode::Char('h') => self.help = true,
            KeyCode::Enter | KeyCode::Char('s') | KeyCode::Char('d') if self.can_deal() => {
                let _ = self.net.send(NetCommand::Start);
            }
            KeyCode::Enter | KeyCode::Char('s') | KeyCode::Char('d') if self.mode == Mode::Host => {
                self.set_notice("hand in progress");
            }
            _ => return false,
        }
        true
    }

    fn key_raise(&mut self, key: KeyEvent) {
        let Some(presets) = self.raise_presets() else {
            // Turn moved on while the picker was open.
            self.raise = None;
            return;
        };
        let (min, max) = (presets[0].1, presets[3].1);
        let bb = self.view.as_ref().map(|v| v.big_blind).unwrap_or(1).max(1);
        let Some(picker) = self.raise.as_mut() else { return };
        match key.code {
            KeyCode::Esc => self.raise = None,
            KeyCode::Enter => {
                let to = picker.amount.clamp(min, max);
                self.raise = None;
                self.send(Move::Raise { to });
            }
            KeyCode::Char(c @ ('m' | 'h' | 'p' | 'a' | 'M' | 'H' | 'P' | 'A')) => {
                let idx = "mhpa".find(c.to_ascii_lowercase()).unwrap_or(0);
                picker.typed = None;
                picker.amount = presets[idx].1;
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let buf = picker.typed.get_or_insert_with(String::new);
                if buf.len() < 12 {
                    buf.push(c);
                }
                picker.amount = buf.parse().unwrap_or(0);
            }
            KeyCode::Backspace => {
                if let Some(buf) = picker.typed.as_mut() {
                    buf.pop();
                    picker.amount = buf.parse().unwrap_or(0);
                    if buf.is_empty() {
                        picker.typed = None;
                        picker.amount = min;
                    }
                }
            }
            KeyCode::Left | KeyCode::Down => {
                picker.typed = None;
                picker.amount = picker.amount.saturating_sub(bb).clamp(min, max);
            }
            KeyCode::Right | KeyCode::Up => {
                picker.typed = None;
                picker.amount = picker.amount.saturating_add(bb).clamp(min, max);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Table, TableParams};
    use tokio::sync::mpsc::UnboundedReceiver;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn table(players: &[&str]) -> Table {
        let mut t = Table::new(TableParams { max_seats: 6, small_blind: 25, big_blind: 50, buyin: 5_000, turn_ms: 0, tourney: None });
        for name in players {
            let seat = t.join(name, &format!("pk-{name}"), "enc", 5_000).unwrap();
            t.set_ready(seat, true);
        }
        t
    }

    fn new_app(mode: Mode) -> (App, UnboundedReceiver<NetCommand>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (App::new(mode, "48213".into(), "wss://x".into(), tx, true), rx)
    }

    /// A client sitting in the seat that is first to act in a fresh 3-handed hand.
    fn app_on_turn(confirm_fold: bool) -> (App, UnboundedReceiver<NetCommand>) {
        let mut t = table(&["alice", "bob", "carol"]);
        let (mut app, rx) = new_app(Mode::Client);
        app.confirm_fold = confirm_fold;
        app.apply_event(UiEvent::View(t.view("r")));
        t.start_hand_seeded(1, [3; 32]).unwrap();
        let view = t.view("r");
        let me = view.actor.unwrap();
        app.apply_event(UiEvent::Joined { seat: me });
        app.apply_event(UiEvent::View(view));
        assert!(app.my_turn());
        (app, rx)
    }

    #[test]
    fn fold_is_one_key_by_default_and_all_in_still_asks() {
        let (mut app, mut rx) = app_on_turn(false);
        app.handle_key(key(KeyCode::Char('a')));
        assert_eq!(app.confirm_move, Some(Move::AllIn), "all-in asks");
        assert!(rx.try_recv().is_err());
        app.handle_key(key(KeyCode::Char('n')));
        assert!(app.confirm_move.is_none());

        app.handle_key(key(KeyCode::Char('f')));
        assert!(app.confirm_move.is_none(), "fold does not ask");
        assert!(matches!(rx.try_recv(), Ok(NetCommand::Action(Move::Fold))));
    }

    #[test]
    fn confirm_fold_setting_brings_the_prompt_back_and_enter_confirms() {
        let (mut app, mut rx) = app_on_turn(true);
        app.handle_key(key(KeyCode::Char('f')));
        assert_eq!(app.confirm_move, Some(Move::Fold));
        assert!(rx.try_recv().is_err(), "nothing sent before the yes");
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(rx.try_recv(), Ok(NetCommand::Action(Move::Fold))));
        // Enter confirms an all-in prompt too.
        app.handle_key(key(KeyCode::Char('a')));
        app.handle_key(key(KeyCode::Enter));
        assert!(matches!(rx.try_recv(), Ok(NetCommand::Action(Move::AllIn))));
    }

    #[test]
    fn enter_accepts_the_waiting_player_and_enter_confirms_leaving() {
        let (mut app, mut rx) = new_app(Mode::Host);
        app.apply_event(UiEvent::Waiting(vec!["dave".into(), "erin".into()]));
        app.handle_key(key(KeyCode::Tab));
        app.handle_key(key(KeyCode::Enter));
        match rx.try_recv() {
            Ok(NetCommand::ApproveNamed { name, accept }) => assert_eq!((name.as_str(), accept), ("erin", true)),
            other => panic!("expected an approval, got {other:?}"),
        }
        app.handle_key(key(KeyCode::Esc));
        assert!(app.confirm_leave);
        app.handle_key(key(KeyCode::Enter));
        assert!(app.leave);
    }

    #[test]
    fn c_copies_the_room_code_in_the_lobby_only() {
        let t = table(&["alice", "bob"]);
        let (mut app, mut rx) = new_app(Mode::Host);
        app.apply_event(UiEvent::View(t.view("r")));
        app.handle_key(key(KeyCode::Char('c')));
        assert_eq!(app.copy_request.take().as_deref(), Some("48213"));
        assert!(rx.try_recv().is_err(), "copying sends nothing to the table");

        let (mut app, mut rx) = app_on_turn(false);
        app.handle_key(key(KeyCode::Char('c')));
        assert!(app.copy_request.is_none(), "mid-hand c still means call");
        assert!(matches!(rx.try_recv(), Ok(NetCommand::Action(Move::Call))));
    }

    /// Two players all-in before the flop: the board runs out in one view.
    fn runout() -> (App, Table) {
        let mut t = table(&["alice", "bob"]);
        let (mut app, _rx) = new_app(Mode::Client);
        app.apply_event(UiEvent::Joined { seat: 0 });
        app.apply_event(UiEvent::View(t.view("r")));
        t.start_hand_seeded(1, [9; 32]).unwrap();
        app.apply_event(UiEvent::View(t.view("r")));
        let a = t.actor.unwrap();
        t.apply(a, Move::AllIn, 2).unwrap();
        app.apply_event(UiEvent::View(t.view("r")));
        let b = t.actor.unwrap();
        t.apply(b, Move::Call, 3).unwrap();
        assert_eq!(t.view("r").phase, Phase::HandOver);
        app.apply_event(UiEvent::View(t.view("r")));
        (app, t)
    }

    #[test]
    fn the_result_waits_for_the_last_board_card() {
        let (mut app, t) = runout();
        let view = t.view("r");
        assert_eq!(view.board.len(), 5);
        let message = view.message.clone();
        assert!(!message.is_empty());

        // Right after the run-out arrives: nothing is face up and nothing is announced.
        assert!(!app.board_settled());
        assert_eq!(app.board_up(), 0, "the hand name can't spoil the board");
        assert!(!app.log.iter().any(|l| l.text == message), "result is not logged yet");
        assert!(app.anim.payout_at.is_some_and(|at| at > Instant::now()), "payout starts later");
        assert!(app.result_reveal_at().is_some_and(|at| at > Instant::now()), "fireworks start later");

        // Once the cards have turned, it all arrives.
        let long_ago = Instant::now() - Duration::from_secs(30);
        app.anim.board_at = Some(long_ago);
        app.held_log.as_mut().unwrap().1 = long_ago;
        app.on_tick();
        assert!(app.board_settled());
        assert_eq!(app.board_up(), 5);
        assert!(app.log.iter().any(|l| l.text == message), "result is logged once the board is up");
    }

    #[test]
    fn a_run_out_turns_cards_one_at_a_time() {
        assert!(FLIP_STAGGER_MS >= FLIP_MS, "the next card starts after the last one finished");
        assert_eq!(flip_span(0), Duration::ZERO);
        assert_eq!(flip_span(1), Duration::from_millis(FLIP_MS));
        assert_eq!(flip_span(5), Duration::from_millis(4 * FLIP_STAGGER_MS + FLIP_MS));
    }

    #[test]
    fn the_next_hand_deals_itself_later_after_an_all_in() {
        let (app, _) = runout();
        let at = app.next_hand_at.expect("a finished hand schedules the next deal");
        assert!(at > Instant::now() + Duration::from_secs(crate::net::AUTO_DEAL_SECS), "all-in waits longer than a normal hand");
        assert!(at <= Instant::now() + Duration::from_secs(crate::net::AUTO_DEAL_ALLIN_SECS));

        // A hand that ends in a fold gets the shorter wait, and the countdown is shown.
        let mut t = table(&["alice", "bob", "carol"]);
        let (mut app, _rx) = new_app(Mode::Host);
        app.apply_event(UiEvent::View(t.view("r")));
        assert!(app.next_hand_at.is_none(), "the first hand waits for Enter");
        t.start_hand_seeded(1, [3; 32]).unwrap();
        app.apply_event(UiEvent::View(t.view("r")));
        for _ in 0..2 {
            let a = t.actor.unwrap();
            t.apply(a, Move::Fold, 2).unwrap();
        }
        app.apply_event(UiEvent::View(t.view("r")));
        assert_eq!(app.view.as_ref().unwrap().phase, Phase::HandOver);
        let at = app.next_hand_at.unwrap();
        assert!(at <= Instant::now() + Duration::from_secs(crate::net::AUTO_DEAL_SECS));
        assert_eq!(app.next_hand_in(), Some(crate::net::AUTO_DEAL_SECS));
    }
}
