//! The stats screen: tabs of numbers (each with its formula), line charts,
//! bar charts and a starting-hand heat map, all computed from `stats::HandStat`.

use crate::stats::{self, HandStat, POSITIONS};
use crate::ui::{BAD, DIM, GOLD, GREEN, TEXT};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::buffer::Buffer;
use std::time::Instant;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, LineGauge, Borders, Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Sparkline, Table, Tabs, Wrap};

const TABS: [&str; 3] = ["Summary", "Charts", "Starting hands"];

/// The lines the chart can draw: key, name, colour, what it shows.
const SERIES: [(char, &str, Color, &str); 6] = [
    ('t', "Total", Color::Rgb(235, 235, 230), "everything you've won or lost, as a running total (up = winning)"),
    ('s', "Showdown", Color::Rgb(100, 165, 235), "running total from hands that went to a showdown"),
    ('n', "No showdown", Color::Rgb(235, 120, 120), "running total from hands that ended before showdown: folds and bluffs"),
    ('w', "Win rate", Color::Rgb(235, 200, 90), "big blinds won per 100 hands, over a sliding window of recent hands"),
    ('v', "VPIP", Color::Rgb(120, 200, 220), "how often you played a hand, over a sliding window of recent hands"),
    ('p', "PFR", Color::Rgb(90, 190, 120), "how often you raised before the flop, over a sliding window of recent hands"),
];
pub const DEFAULT_LINES: [bool; 6] = [true, false, false, false, false, false];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Humans,
    Bots,
}

pub struct StatsScreen {
    pub hands: Vec<HandStat>,
    pub tab: usize,
    pub scroll: u16,
    pub filter: Filter,
    /// Show the long list with each formula instead of the cards.
    pub formulas: bool,
    /// Which chart lines are switched on, in `SERIES` order.
    pub lines: [bool; 6],
    /// When the current view started drawing in: drives the reveal animations.
    pub tab_at: Instant,
}

impl StatsScreen {
    pub fn load() -> Self {
        Self { hands: stats::load(), ..Self::blank() }
    }

    pub fn blank() -> Self {
        Self { hands: Vec::new(), tab: 0, scroll: 0, filter: Filter::All, formulas: false, lines: DEFAULT_LINES, tab_at: Instant::now() }
    }

    /// 0..1 progress of the draw-in animation (eased out), `ms` long.
    fn prog(&self, ms: f64) -> f64 {
        let t = self.linear(ms);
        1.0 - (1.0 - t).powi(3)
    }

    /// 0..1 straight-line progress, for replays that should move at a steady pace.
    fn linear(&self, ms: f64) -> f64 {
        (self.tab_at.elapsed().as_secs_f64() * 1000.0 / ms).clamp(0.0, 1.0)
    }

    fn selected(&self) -> Vec<&HandStat> {
        self.hands
            .iter()
            .filter(|h| match self.filter {
                Filter::All => true,
                Filter::Humans => h.bots == 0,
                Filter::Bots => h.bots > 0,
            })
            .collect()
    }

    /// Returns true when the player asked to leave the screen.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        let tabs = TABS.len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => return true,
            KeyCode::Right | KeyCode::Tab => self.set_tab((self.tab + 1) % tabs),
            KeyCode::Left | KeyCode::BackTab => self.set_tab((self.tab + tabs - 1) % tabs),
            KeyCode::Char(c @ '1'..='3') => self.set_tab(c as usize - '1' as usize),
            KeyCode::Down | KeyCode::Char('j') => self.scroll = self.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::Home => self.scroll = 0,
            KeyCode::Char(c) if self.tab == 1 && SERIES.iter().any(|x| x.0 == c.to_ascii_lowercase()) => {
                let i = SERIES.iter().position(|x| x.0 == c.to_ascii_lowercase()).unwrap_or(0);
                self.lines[i] = !self.lines[i];
                self.tab_at = Instant::now();
            }
            KeyCode::Char('f') | KeyCode::Char('F') if self.tab == 0 => {
                self.formulas = !self.formulas;
                self.scroll = 0;
                self.tab_at = Instant::now();
            }
            KeyCode::Char('b') | KeyCode::Char('B') => {
                self.filter = match self.filter {
                    Filter::All => Filter::Humans,
                    Filter::Humans => Filter::Bots,
                    Filter::Bots => Filter::All,
                };
                self.scroll = 0;
                self.tab_at = Instant::now();
            }
            _ => {}
        }
        false
    }

    fn set_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.scroll = 0;
        self.tab_at = Instant::now();
    }
}

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn signed(v: f64) -> Color {
    if v >= 0.0 { GREEN } else { BAD }
}

const EDGE: Color = Color::Rgb(70, 95, 82);
const TRACK: Color = Color::Rgb(48, 54, 51);
const BAND: Color = Color::Rgb(95, 165, 190);

fn panel(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(EDGE))
        .title(Span::styled(format!(" {title} "), Style::default().fg(GOLD).add_modifier(Modifier::BOLD)))
}

fn key(k: &str, what: &str) -> Vec<Span<'static>> {
    vec![
        Span::styled(format!(" {k} "), Style::default().fg(Color::Black).bg(DIM).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {what}   "), dim()),
    ]
}

/// How long the "replay your hands" animation takes.
const REPLAY_MS: f64 = 3200.0;

/// How many hands of `n` the replay has reached at linear progress `t` (always at least one).
fn replayed(n: usize, t: f64) -> usize {
    ((t * n as f64).ceil() as usize).clamp(1, n.max(1))
}

fn replay_note(s: &StatsScreen, n: usize) -> String {
    let replays = !s.formulas && (s.tab == 0 || s.tab == 2);
    let t = s.linear(REPLAY_MS);
    if replays && t < 1.0 && n > 1 { format!("   ▶ replaying hand {} of {n}", replayed(n, t)) } else { String::new() }
}

pub fn draw(f: &mut Frame, area: Rect, s: &StatsScreen) {
    let chunks = Layout::vertical([Constraint::Length(2), Constraint::Min(3), Constraint::Length(1)]).split(area);
    let hands = s.selected();

    // Header: title and sample size on the left, tabs as pills on the right.
    let filter = match s.filter {
        Filter::All => "all games",
        Filter::Humans => "no bots",
        Filter::Bots => "vs bots",
    };
    let [title, tab_row] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(chunks[0]);
    f.render_widget(
        Line::from(vec![
            Span::styled(format!(" {} YOUR STATS ", ["♠", "♥", "♦", "♣"][(s.tab_at.elapsed().as_millis() / 450 % 4) as usize]), Style::default().fg(Color::Black).bg(GOLD).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {} hands", hands.len()), Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  ·  {filter}"), dim()),
            Span::styled(replay_note(s, hands.len()), Style::default().fg(GOLD)),
        ]),
        title,
    );
    let titles: Vec<Line> = TABS.iter().enumerate().map(|(i, name)| Line::from(format!("{} {name}", i + 1))).collect();
    f.render_widget(
        Tabs::new(titles)
            .select(s.tab)
            .style(dim())
            .highlight_style(Style::default().fg(Color::Black).bg(TEXT).add_modifier(Modifier::BOLD))
            .padding(" ", " ")
            .divider(" "),
        Rect { y: tab_row.y, ..tab_row },
    );

    let body = chunks[1];
    if hands.is_empty() {
        let msg = if s.hands.is_empty() { "No hands recorded yet. Play a few and they'll show up here." } else { "No hands match this filter. Press [b] to change it." };
        f.render_widget(Paragraph::new(Span::styled(msg, dim())).alignment(Alignment::Center), Rect::new(body.x, body.y + body.height / 2, body.width, 1));
    } else {
        match s.tab {
            0 if s.formulas => draw_overview(f, body, s, &hands),
            0 => draw_summary(f, body, &hands, s.linear(REPLAY_MS)),
            1 => draw_charts(f, body, s, &hands),
            _ => draw_grid(f, body, &hands, s.linear(REPLAY_MS)),
        }
    }

    let mut hint = key("b", "games");
    if s.tab == 0 {
        hint.extend(key("f", if s.formulas { "hide formulas" } else { "formulas" }));
    }
    hint.extend(key("←→", "tab"));
    hint.extend(key("↑↓", "scroll"));
    hint.extend(key("q", "back"));
    f.render_widget(Paragraph::new(Line::from(hint)), chunks[2]);
}

/// Word-wrap `text` to `width`, indenting the first line with `first` and the rest with `rest`.
fn wrap(text: &str, width: usize, first: &str, rest: &str) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut cur = first.to_string();
    let mut fresh = true;
    for word in text.split(' ') {
        if !fresh && cur.chars().count() + 1 + word.chars().count() > width.saturating_sub(1) {
            out.push(Line::from(Span::styled(std::mem::replace(&mut cur, rest.to_string()), dim())));
            fresh = true;
        }
        if !fresh {
            cur.push(' ');
        }
        cur.push_str(word);
        fresh = false;
    }
    out.push(Line::from(Span::styled(cur, dim())));
    out
}

fn scrolled(f: &mut Frame, area: Rect, lines: Vec<Line<'static>>, scroll: u16) {
    let max = (lines.len() as u16).saturating_sub(area.height);
    let scroll = scroll.min(max);
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)).wrap(Wrap { trim: false }), area);
    if max > 0 {
        let mut state = ScrollbarState::new(max as usize).position(scroll as usize);
        f.render_stateful_widget(Scrollbar::new(ScrollbarOrientation::VerticalRight).style(dim()), area, &mut state);
    }
}

// ---------------------------------------------------------------- overview

/// One horizontal meter: label, bar (with the usual range shaded), value.
fn meter(f: &mut Frame, area: Rect, label: &str, v: Option<f64>, max: f64, band: (f64, f64), text: String, colour: Color) {
    let [l, bar, val] = Layout::horizontal([Constraint::Length(15), Constraint::Min(4), Constraint::Length(7)]).areas(area);
    f.render_widget(Paragraph::new(Span::styled(format!(" {label}"), Style::default().fg(TEXT))), l);
    let w = bar.width as usize;
    let spans: Vec<Span> = (0..w)
        .map(|i| {
            let at = (i as f64 + 0.5) / w as f64 * max;
            if v.is_some_and(|v| at <= v) {
                Span::styled("█", Style::default().fg(colour))
            } else if at >= band.0 && at <= band.1 {
                Span::styled("▓", Style::default().fg(BAND))
            } else {
                Span::styled("░", Style::default().fg(TRACK))
            }
        })
        .collect();
    f.render_widget(Line::from(spans), bar);
    f.render_widget(Paragraph::new(Span::styled(text, Style::default().fg(colour).add_modifier(Modifier::BOLD))).alignment(Alignment::Right), val);
}

fn pct_text(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "—".into())
}

/// A name for how you play, from how loose and how aggressive you are.
fn style_tag(s: &stats::Summary) -> (&'static str, &'static str) {
    let (Some(v), Some(p)) = (s.vpip, s.pfr) else { return ("Getting to know you", "") };
    if s.n < 30 {
        return ("Too few hands to label", "");
    }
    let aggressive = p >= 0.6 * v;
    match (v < 22.0, v >= 30.0, aggressive) {
        (true, _, true) => ("Tight-aggressive", "few hands, played hard: the classic winning style"),
        (true, _, false) => ("Tight-passive", "careful, but you call more than you raise"),
        (_, true, true) => ("Loose-aggressive", "lots of hands, lots of pressure"),
        (_, true, false) => ("Loose-passive", "you see many flops and call a lot"),
        (_, _, true) => ("Solid regular", "a balanced mix of hands and raises"),
        (_, _, false) => ("Steady caller", "a balanced range, but light on raises"),
    }
}

fn verdict(s: &stats::Summary) -> &'static str {
    match s.p_winner {
        _ if s.n < 100 => "too early to tell",
        p if p >= 0.95 => "very likely a winner",
        p if p >= 0.75 => "probably a winner",
        p if p <= 0.05 => "very likely a loser",
        p if p <= 0.25 => "probably a loser",
        _ => "could go either way",
    }
}

fn stat_cell(f: &mut Frame, area: Rect, value: String, label: &str, colour: Color) {
    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(value, Style::default().fg(colour).add_modifier(Modifier::BOLD))),
            Line::from(Span::styled(label.to_string(), dim())),
        ])
        .alignment(Alignment::Center),
        area,
    );
}

fn draw_summary(f: &mut Frame, area: Rect, all: &[&HandStat], t: f64) {
    // Replay: every figure below is computed from only the hands played so far.
    let k = replayed(all.len(), t);
    let hands = &all[..k];
    let s = stats::summarize(hands);
    let done = k == all.len();
    let tall = area.height >= 20;
    let mid = area.height >= 15;
    let rows = Layout::vertical([
        Constraint::Length(6),
        Constraint::Length(if mid { 9 } else { 0 }),
        Constraint::Length(if tall { 4 } else { 0 }),
        Constraint::Min(0),
    ])
    .split(area);

    // Hero tiles.
    let cols = Layout::horizontal([Constraint::Ratio(1, 3); 3]).split(rows[0]);
    let net_c = signed(s.net_bb);
    let big = |t: String, c: Color| Line::from(Span::styled(t, Style::default().fg(c).add_modifier(Modifier::BOLD)));
    let sessions = s.sessions.len();

    let block = panel("NET RESULT");
    let inner = block.inner(cols[0]);
    f.render_widget(block, cols[0]);
    let [a, b, c] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(big(format!("{:+.1} bb", s.net_bb), net_c)).alignment(Alignment::Center), a);
    f.render_widget(Paragraph::new(Span::styled(format!("{} hands · {sessions} session{}", s.n, if sessions == 1 { "" } else { "s" }), dim())).alignment(Alignment::Center), b);
    let total = stats::cumulative(all).0;
    if c.height > 0 && c.width >= 8 && total.len() > 1 {
        let w = c.width as usize - 4;
        let lo = total.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let shown = (w as f64 * k as f64 / all.len() as f64).ceil() as usize;
        let data: Vec<u64> = (0..w).map(|k| if k < shown { ((total[k * (total.len() - 1) / w.saturating_sub(1).max(1)].1 - lo) * 100.0) as u64 } else { 0 }).collect();
        f.render_widget(Sparkline::default().data(&data).style(Style::default().fg(net_c)), Rect { x: c.x + 2, width: c.width - 4, ..c });
    }

    let block = panel("WIN RATE");
    let inner = block.inner(cols[1]);
    f.render_widget(block, cols[1]);
    let [a, b, c] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(big(format!("{:+.1} bb/100", s.bb100), signed(s.bb100))).alignment(Alignment::Center), a);
    f.render_widget(Paragraph::new(Span::styled(format!("give or take {:.0}", s.ci), dim())).alignment(Alignment::Center), b);
    f.render_widget(
        Paragraph::new(Span::styled(format!("you win {:.0}% of hands", s.win_pct), Style::default().fg(TEXT))).alignment(Alignment::Center),
        c,
    );

    let block = panel("ARE YOU A WINNER?");
    let inner = block.inner(cols[2]);
    f.render_widget(block, cols[2]);
    let [a, b, c] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    let pc = if s.p_winner >= 0.5 { GREEN } else { BAD };
    f.render_widget(Paragraph::new(big(format!("{:.0}%", 100.0 * s.p_winner), if s.n < 100 { GOLD } else { pc })).alignment(Alignment::Center), a);
    f.render_widget(Paragraph::new(Span::styled(verdict(&s), dim())).alignment(Alignment::Center), b);
    if c.height > 0 {
        f.render_widget(
            LineGauge::default()
                .ratio(s.p_winner.clamp(0.0, 1.0))
                .label("")
                .filled_symbol("━")
                .unfilled_symbol("━")
                .filled_style(Style::default().fg(pc))
                .unfilled_style(Style::default().fg(TRACK)),
            Rect { x: c.x + 2, width: c.width.saturating_sub(4), ..c },
        );
    }

    if !mid {
        return;
    }
    // How you play (left) and where your hands end (right).
    let [left, right] = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(rows[1]);
    let (tag, why) = style_tag(&s);
    let block = panel("HOW YOU PLAY");
    let inner = block.inner(left);
    f.render_widget(block, left);
    let [head, m0, m1, m2, m3, m4, legend] = Layout::vertical([Constraint::Length(1); 7]).areas(inner);
    f.render_widget(
        Line::from(vec![Span::styled(format!(" {tag}"), Style::default().fg(GOLD).add_modifier(Modifier::BOLD)), Span::styled(if why.is_empty() || left.width < 60 { String::new() } else { format!("  {why}") }, dim())]),
        head,
    );
    meter(f, m0, "Hands played", s.vpip, 60.0, (15.0, 28.0), pct_text(s.vpip), Color::Rgb(120, 200, 220));
    meter(f, m1, "Raises", s.pfr, 40.0, (12.0, 20.0), pct_text(s.pfr), GREEN);
    meter(f, m2, "3-bets", s.bet3, 20.0, (5.0, 10.0), pct_text(s.bet3), Color::Rgb(180, 140, 230));
    meter(f, m3, "Aggression", s.af.map(|v| v), 6.0, (2.0, 3.0), s.af.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()), Color::Rgb(235, 140, 90));
    meter(f, m4, "C-bets", s.cbet, 100.0, (50.0, 70.0), pct_text(s.cbet), GOLD);
    f.render_widget(Line::from(vec![Span::raw(" "), Span::styled("▓", Style::default().fg(BAND)), Span::styled(" bright patch = where most winning players sit", dim())]), legend);

    let showdown = s.wtsd.zip(s.saw_flop).map(|(w, fl)| w * fl / 100.0);
    let block = panel("WHERE YOUR HANDS END");
    let inner = block.inner(right);
    f.render_widget(block, right);
    let r = Layout::vertical([Constraint::Length(1); 7]).split(inner);
    let none = (-1.0, -1.0);
    meter(f, r[0], "You win", Some(s.win_pct), 100.0, none, pct_text(Some(s.win_pct)), GREEN);
    meter(f, r[1], "See the flop", s.saw_flop, 100.0, none, pct_text(s.saw_flop), Color::Rgb(120, 200, 220));
    meter(f, r[2], "See the turn", s.saw_turn, 100.0, none, pct_text(s.saw_turn), Color::Rgb(120, 200, 220));
    meter(f, r[3], "See the river", s.saw_river, 100.0, none, pct_text(s.saw_river), Color::Rgb(120, 200, 220));
    meter(f, r[4], "Showdown", showdown, 100.0, none, pct_text(showdown), GOLD);
    f.render_widget(Line::from(vec![Span::styled(" Win at showdown ", dim()), Span::styled(pct_text(s.wsd), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))]), r[6]);

    if !tall {
        return;
    }
    // Highlights strip.
    let block = panel("HIGHLIGHTS");
    let inner = block.inner(rows[2]);
    f.render_widget(block, rows[2]);
    let cells = Layout::horizontal([Constraint::Ratio(1, 5); 5]).split(inner);
    stat_cell(f, cells[0], format!("{:+.1} bb", s.biggest_win), "best hand", GREEN);
    stat_cell(f, cells[1], format!("{:.1} bb", s.biggest_loss), "worst hand", BAD);
    stat_cell(f, cells[2], format!("{:.0} bb", s.biggest_pot), "biggest pot", GOLD);
    stat_cell(f, cells[3], format!("{}W / {}L", s.win_streak, s.lose_streak), "streaks", TEXT);
    stat_cell(f, cells[4], format!("{:.1} bb", s.drawdown), "worst slump", BAD);
    if rows[3].height > 0 && done {
        f.render_widget(Paragraph::new(Span::styled(" A few hundred hands say very little. Trust the give-or-take range, not the headline number.", dim())), rows[3]);
    }
}

fn draw_overview(f: &mut Frame, area: Rect, s: &StatsScreen, hands: &[&HandStat]) {
    let sum = stats::summarize(hands);
    let mut lines: Vec<Line> = Vec::new();
    for (title, rows) in stats::rows(&sum) {
        lines.push(Line::from(Span::styled(format!(" {title}"), Style::default().fg(GOLD).add_modifier(Modifier::BOLD))));
        for r in rows {
            let colour = if r.name == "Total won or lost" || r.name == "Win rate" {
                if r.value.starts_with('-') { BAD } else { GREEN }
            } else {
                TEXT
            };
            let head = vec![
                Span::styled(format!("   {:<34}", r.name), Style::default().fg(TEXT)),
                Span::styled(format!("{:>24}", r.value), Style::default().fg(colour).add_modifier(Modifier::BOLD)),
            ];
            lines.push(Line::from(head));
            let note = if r.typical.is_empty() { r.formula.to_string() } else { format!("{}   ·   typical: {}", r.formula, r.typical) };
            lines.extend(wrap(&note, area.width as usize, "     = ", "       "));
        }
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        " A few hundred hands say very little: poker results swing wildly. Trust the ± range, not the headline number.",
        dim(),
    )));
    scrolled(f, area, lines, s.scroll);
}

// ---------------------------------------------------------------- graphs

const LOWER: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// Blend `c` toward the dark background; k = 1 keeps the colour, 0 is the background.
fn fade(c: Color, k: f64) -> Color {
    match c {
        Color::Rgb(r, g, b) => {
            let m = |v: u8| (14.0 + (v as f64 - 14.0) * k) as u8;
            Color::Rgb(m(r), m(g), m(b))
        }
        other => other,
    }
}

/// The series value at hand number `x` (data is sorted by x).
fn value_at(d: &[(f64, f64)], x: f64) -> f64 {
    let (Some(first), Some(last)) = (d.first(), d.last()) else { return 0.0 };
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    let i = d.partition_point(|q| q.0 <= x);
    let (a, b) = (d[i - 1], d[i]);
    if b.0 - a.0 < 1e-9 { b.1 } else { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) }
}

/// Average value across the span [x0, x1], so a busy chart is smooth rather than spiky.
fn smooth_at(d: &[(f64, f64)], x0: f64, x1: f64) -> f64 {
    (0..5).map(|k| value_at(d, x0 + (x1 - x0) * k as f64 / 4.0)).sum::<f64>() / 5.0
}

fn put(buf: &mut Buffer, x: u16, y: u16, sym: &str, style: Style) {
    if let Some(c) = buf.cell_mut((x, y)) {
        c.set_symbol(sym).set_style(style);
    }
}

fn label(buf: &mut Buffer, x: u16, y: u16, text: &str) {
    buf.set_string(x, y, text, dim());
}

/// Chart frame shared by both chart styles: axis labels, light grid lines. Returns the plot rectangle.
fn frame_plot(buf: &mut Buffer, inner: Rect, n: f64, ylabels: &[(f64, String)], lo: f64, hi: f64) -> Option<Rect> {
    const GUTTER: u16 = 8;
    if inner.width < GUTTER + 12 || inner.height < 5 {
        return None;
    }
    let plot = Rect { x: inner.x + GUTTER, y: inner.y, width: inner.width - GUTTER - 2, height: inner.height - 1 };
    let row_of = |v: f64| -> u16 {
        let t = ((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
        plot.y + plot.height - 1 - ((t * (plot.height as f64 * 8.0 - 1.0)) as u16 / 8).min(plot.height - 1)
    };
    // faint grid lines: a dot every fourth column
    for q in 1..4 {
        let y = plot.y + plot.height * q / 4;
        for x in (plot.x..plot.x + plot.width).step_by(4) {
            put(buf, x, y, "·", Style::default().fg(TRACK));
        }
    }
    for (v, text) in ylabels {
        let y = row_of(*v);
        let t = format!("{text:>w$} ", w = GUTTER as usize - 1);
        buf.set_string(inner.x, y, t, dim());
    }
    // x axis: baseline plus labels
    let axis_y = plot.y + plot.height;
    for x in plot.x..plot.x + plot.width {
        put(buf, x, axis_y, "─", Style::default().fg(TRACK));
    }
    let mid = format!("{:.0}", n / 2.0);
    let end = format!("{:.0} hands", n);
    label(buf, plot.x, inner.y + inner.height - 1, "0");
    label(buf, plot.x + plot.width / 2 - mid.len() as u16 / 2, inner.y + inner.height - 1, &mid);
    label(buf, plot.x + plot.width - end.len() as u16, inner.y + inner.height - 1, &end);
    Some(plot)
}

/// One series as a filled area growing out of the zero line, drawn in eighth-blocks.
/// `p` (0..1) reveals it left to right behind a bright scan line; `phase` blinks the end dot.
fn draw_area(buf: &mut Buffer, inner: Rect, d: &[(f64, f64)], n: f64, idx: usize, colour: Color, p: f64, phase: usize) {
    let (mut lo, mut hi) = d.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.1), b.max(q.1)));
    if lo > hi {
        return;
    }
    if idx <= 3 {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    } else {
        lo = 0.0;
    }
    let pad = ((hi - lo) * 0.08).max(1.0);
    hi += pad;
    if idx <= 3 && lo < 0.0 {
        lo -= pad;
    }
    let base = 0.0f64.clamp(lo, hi);
    let fmt = |v: f64| if idx <= 3 { if v.abs() < 0.5 { "0".to_string() } else { format!("{v:+.0}") } } else { format!("{v:.0}%") };
    let mut ylabels = vec![(hi - pad * 0.5, fmt(hi - pad)), (lo + (hi - lo) * 0.02, fmt(lo.max(if idx <= 3 { lo + pad } else { lo })))];
    if lo < base && base < hi {
        ylabels.push((base, "0".to_string()));
    }
    let Some(plot) = frame_plot(buf, inner, n, &ylabels, lo, hi) else { return };
    let total = plot.height as f64 * 8.0;
    let unit = |v: f64| ((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0) * (total - 0.01);
    let base_u = unit(base);
    let shown = (p * plot.width as f64).ceil() as u16;
    let x_of = |c: u16| n * c as f64 / (plot.width.max(2) - 1) as f64;
    let mut last_row = None;
    for c in 0..plot.width.min(shown) {
        let v = smooth_at(d, x_of(c.saturating_sub(1)), x_of((c + 1).min(plot.width - 1)));
        let vu = unit(v);
        let (a, b) = (vu.min(base_u), vu.max(base_u));
        let up = v >= base;
        let bright = if idx <= 3 { if up { GREEN } else { BAD } } else { colour };
        let body = fade(bright, 0.42);
        for r in 0..plot.height {
            let cell_lo = (plot.height - 1 - r) as f64 * 8.0;
            let (fa, fb) = ((a - cell_lo).clamp(0.0, 8.0), (b - cell_lo).clamp(0.0, 8.0));
            let y = plot.y + r;
            let holds_edge = vu >= cell_lo && vu < cell_lo + 8.0;
            if holds_edge {
                last_row = Some((c, y));
            }
            let col = if holds_edge { bright } else { body };
            if fb - fa < 0.5 {
                continue;
            }
            let (sym, style) = if fa < 0.5 && fb > 7.5 {
                ("█", Style::default().fg(col))
            } else if fa < 0.5 {
                (LOWER[(fb.round() as usize).clamp(1, 8) - 1], Style::default().fg(col))
            } else if fb > 7.5 {
                // filled from the top down: a lower block, colours swapped
                (LOWER[(fa.round() as usize).clamp(1, 8) - 1], Style::default().fg(Color::Rgb(14, 18, 18)).bg(col))
            } else if (fa + fb) / 2.0 < 4.0 {
                ("▄", Style::default().fg(col))
            } else {
                ("▀", Style::default().fg(col))
            };
            put(buf, plot.x + c, y, sym, style);
        }
    }
    // one unbroken zero line wherever the fill leaves its row empty
    if base > lo && base < hi {
        let row = plot.y + plot.height - 1 - (base_u / 8.0) as u16;
        for c in 0..plot.width.min(shown) {
            if buf.cell((plot.x + c, row)).is_some_and(|x| x.symbol() == " " || x.symbol() == "·") {
                put(buf, plot.x + c, row, "─", Style::default().fg(Color::Rgb(110, 120, 115)));
            }
        }
    }
    if p < 1.0 {
        let c = shown.min(plot.width - 1);
        for r in 0..plot.height {
            put(buf, plot.x + c, plot.y + r, "▏", Style::default().fg(TEXT));
        }
    } else if let Some((c, y)) = last_row.filter(|_| plot.width > 0) {
        put(buf, plot.x + c, y, if phase == 0 { "●" } else { "○" }, Style::default().fg(TEXT).add_modifier(Modifier::BOLD));
    }
}

/// Several series as thin lines (one block per column, joined by short verticals).
fn draw_lines(buf: &mut Buffer, inner: Rect, series: &[Vec<(f64, f64)>], colours: &[Color], n: f64, p: f64) {
    let ylabels = vec![(100.0, "100%".to_string()), (50.0, "50%".to_string()), (0.0, "0%".to_string())];
    let Some(plot) = frame_plot(buf, inner, n, &ylabels, 0.0, 100.0) else { return };
    let total = plot.height as f64 * 8.0;
    let shown = (p * plot.width as f64).ceil() as u16;
    let x_of = |c: u16| n * c as f64 / (plot.width.max(2) - 1) as f64;
    for (d, colour) in series.iter().zip(colours) {
        let mut prev: Option<u16> = None;
        for c in 0..plot.width.min(shown) {
            let v = smooth_at(d, x_of(c.saturating_sub(1)), x_of((c + 1).min(plot.width - 1)));
            let u = (v / 100.0).clamp(0.0, 1.0) * (total - 0.01);
            let row = plot.height - 1 - (u / 8.0) as u16;
            let half = u % 8.0 >= 4.0;
            let style = Style::default().fg(*colour).add_modifier(Modifier::BOLD);
            if let Some(pr) = prev {
                for r in pr.min(row) + 1..pr.max(row) {
                    put(buf, plot.x + c, plot.y + r, "│", style);
                }
            }
            put(buf, plot.x + c, plot.y + row, if half { "▀" } else { "▄" }, style);
            prev = Some(row);
        }
    }
    if p < 1.0 {
        let c = shown.min(plot.width - 1);
        for r in 0..plot.height {
            put(buf, plot.x + c, plot.y + r, "▏", Style::default().fg(TEXT));
        }
    }
}

/// (hand number, value) for one chart line.
fn series_data(i: usize, hands: &[&HandStat], window: usize) -> Vec<(f64, f64)> {
    match i {
        0 => stats::cumulative(hands).0,
        1 => stats::cumulative(hands).1,
        2 => stats::cumulative(hands).2,
        3 => stats::rolling(hands, window, |h| 100.0 * h.net_bb()),
        4 => stats::rolling(hands, window, |h| if h.vpip { 100.0 } else { 0.0 }),
        _ => stats::rolling(hands, window, |h| if h.pfr { 100.0 } else { 0.0 }),
    }
}

fn draw_charts(f: &mut Frame, area: Rect, s: &StatsScreen, hands: &[&HandStat]) {
    if hands.len() < 3 {
        f.render_widget(Paragraph::new(Span::styled("Play a few more hands to draw charts.", dim())).alignment(Alignment::Center), area);
        return;
    }
    let seat_h = 10; // box + six seats
    let tall = area.height >= 22;
    let parts = if tall {
        Layout::vertical([Constraint::Length(2), Constraint::Min(7), Constraint::Length(2), Constraint::Length(seat_h)]).split(area)
    } else {
        Layout::vertical([Constraint::Length(2), Constraint::Min(7), Constraint::Length(2), Constraint::Length(0)]).split(area)
    };

    // Line picker: press the key (or click it) to switch a line on or off.
    let mut picker = vec![Span::raw(" ")];
    for (i, (key, name, colour, _)) in SERIES.iter().enumerate() {
        if i > 0 {
            picker.push(Span::raw("   "));
        }
        let on = s.lines[i];
        picker.push(Span::styled(format!(" {key} "), Style::default().fg(Color::Black).bg(if on { *colour } else { DIM }).add_modifier(Modifier::BOLD)));
        picker.push(Span::styled(format!(" {name}"), Style::default().fg(if on { *colour } else { DIM })));
    }
    f.render_widget(Paragraph::new(Line::from(picker)).wrap(Wrap { trim: false }), parts[0]);

    let n = hands.len() as f64;
    let window = (hands.len() / 5).clamp(10, 200).min(hands.len());
    let on: Vec<usize> = (0..SERIES.len()).filter(|i| s.lines[*i]).collect();
    let block = panel("YOUR STATS OVER TIME");
    if on.is_empty() {
        f.render_widget(Paragraph::new(Span::styled("Pick at least one line above.", dim())).alignment(Alignment::Center).block(block), parts[1]);
    } else {
        // One line is drawn as a filled area with real values. Several lines are each
        // stretched to their own range so they can share a chart; the legend has the real numbers.
        let raw: Vec<Vec<(f64, f64)>> = on.iter().map(|i| series_data(*i, hands, window)).collect();
        let single = on.len() == 1;
        let range = |d: &Vec<(f64, f64)>| d.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let ylabel = if single { if on[0] <= 2 { "big blinds" } else if on[0] == 3 { "bb per 100 hands" } else { "% of hands" } } else { "each line scaled to its own range" };
        let block = block.title(Line::from(Span::styled(format!(" {ylabel} "), dim())).right_aligned());
        let inner = block.inner(parts[1]);
        f.render_widget(block, parts[1]);
        let p = s.prog(1300.0);
        let phase = (s.tab_at.elapsed().as_millis() / 500 % 2) as usize;
        if single {
            let k = on[0];
            draw_area(f.buffer_mut(), inner, &raw[0], n, k, SERIES[k].2, p, phase);
        } else {
            let scaled: Vec<Vec<(f64, f64)>> = raw
                .iter()
                .map(|d| {
                    let (lo, hi) = range(d);
                    d.iter().map(|q| (q.0, if hi - lo < 1e-9 { 50.0 } else { (q.1 - lo) / (hi - lo) * 100.0 })).collect()
                })
                .collect();
            draw_lines(f.buffer_mut(), inner, &scaled, &on.iter().map(|i| SERIES[*i].2).collect::<Vec<_>>(), n, p);
        }

        // Legend: one plain sentence and the latest value for one line, real ranges for several.
        let legend: Vec<Span> = if single {
            let d = &raw[0];
            let last = d.last().map(|q| q.1).unwrap_or(0.0);
            let u = if on[0] >= 4 { "%" } else { "" };
            vec![
                Span::styled(format!(" {}", SERIES[on[0]].3), dim()),
                Span::styled(format!("   now {last:+.1}{u}"), Style::default().fg(SERIES[on[0]].2).add_modifier(Modifier::BOLD)),
            ]
        } else {
            let mut sp = vec![Span::raw(" ")];
            for (k, d) in raw.iter().enumerate() {
                let (lo, hi) = range(d);
                let last = d.last().map(|q| q.1).unwrap_or(0.0);
                let u = if on[k] >= 4 { "%" } else { "" };
                sp.push(Span::styled("■ ", Style::default().fg(SERIES[on[k]].2)));
                sp.push(Span::styled(format!("{} {lo:.0}{u} to {hi:.0}{u}, now {last:.0}{u}    ", SERIES[on[k]].1), dim()));
            }
            sp
        };
        f.render_widget(Paragraph::new(Line::from(legend)).wrap(Wrap { trim: false }), parts[2]);
    }

    let bottom = tall.then_some(parts[3]);
    if let Some(area) = bottom {
        let block = panel("WIN RATE BY SEAT (bb/100)");
        let inner = block.inner(area);
        f.render_widget(block, area);
        let pos = stats::by_position(hands);
        let max = pos.iter().map(|p| p.1.abs()).fold(1.0, f64::max);
        let [hint, bars_area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
        f.render_widget(Paragraph::new(Span::styled(" Seats near the button act last and usually win most.", dim())), hint);
        let rows = Layout::vertical(vec![Constraint::Length(1); pos.len()]).split(bars_area);
        for (i, (n, v)) in pos.iter().enumerate() {
            let [label, value, gauge] =
                Layout::horizontal([Constraint::Length(26), Constraint::Length(7), Constraint::Min(4)]).areas(rows[i]);
            f.render_widget(Paragraph::new(Span::styled(format!(" {:<12}{:>4} hands", POSITIONS[i], n), Style::default().fg(TEXT))), label);
            f.render_widget(Paragraph::new(Span::styled(format!("{v:+.0}"), Style::default().fg(signed(*v)).add_modifier(Modifier::BOLD))).alignment(Alignment::Right), value);
            f.render_widget(
                LineGauge::default()
                    .ratio((v.abs() / max).clamp(0.0, 1.0))
                    .label("")
                    .filled_symbol("█")
                    .unfilled_symbol("░")
                    .filled_style(Style::default().fg(signed(*v)))
                    .unfilled_style(Style::default().fg(Color::Rgb(45, 45, 45))),
                Rect { x: gauge.x + 1, width: gauge.width.saturating_sub(2), ..gauge },
            );
        }
    }
}

// ---------------------------------------------------------------- starting hands

fn draw_grid(f: &mut Frame, area: Rect, all: &[&HandStat], t: f64) {
    // Replay: the heat map is rebuilt from the hands played so far, on the final colour scale,
    // so you watch the cells fill in and swing between won and lost.
    let k = replayed(all.len(), t);
    let hands = &all[..k];
    let g = stats::grid(hands);
    let avg = |c: (usize, f64)| if c.0 == 0 { 0.0 } else { c.1 / c.0 as f64 };
    let full = stats::grid(all);
    let scale = full.iter().flatten().map(|c| avg(*c).abs()).fold(1.0, f64::max);
    let wide = area.width >= 96;
    let [grid_area, side] = if wide {
        Layout::horizontal([Constraint::Length(13 * 5 + 2), Constraint::Min(30)]).areas(Rect { height: area.height.min(16), ..area })
    } else {
        Layout::vertical([Constraint::Length(13 + 3), Constraint::Min(0)]).areas(area)
    };

    let block = panel("EVERY STARTING HAND");
    let inner = block.inner(grid_area);
    f.render_widget(block, grid_area);
    let [legend, table_area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    f.render_widget(
        Line::from(vec![
            Span::styled(" ■", Style::default().fg(Color::Rgb(30, 150, 70))),
            Span::styled(" won  ", dim()),
            Span::styled("■", Style::default().fg(Color::Rgb(170, 45, 45))),
            Span::styled(" lost  ", dim()),
            Span::styled("■", Style::default().fg(Color::Rgb(40, 40, 40))),
            Span::styled(" not held   s = suited, o = offsuit", dim()),
        ]),
        legend,
    );
    let rows: Vec<Row> = (0..13)
        .map(|r| {
            Row::new((0..13).map(|c| {
                let cell = g[r][c];
                let style = if cell.0 == 0 {
                    Style::default().fg(Color::Rgb(100, 100, 100)).bg(Color::Rgb(30, 30, 30))
                } else {
                    let t = (avg(cell) / scale).clamp(-1.0, 1.0);
                    let (base, hue) = (30.0, if t >= 0.0 { (30.0, 150.0, 70.0) } else { (170.0, 45.0, 45.0) });
                    let k = t.abs().max(0.12);
                    let mix = |h: f64| (base + (h - base) * k) as u8;
                    Style::default().fg(Color::White).bg(Color::Rgb(mix(hue.0), mix(hue.1), mix(hue.2)))
                };
                Cell::from(Line::from(stats::grid_label(r, c)).alignment(Alignment::Center)).style(style)
            }))
        })
        .collect();
    f.render_widget(Table::new(rows, [Constraint::Length(5); 13]).column_spacing(0), table_area);

    // Best and worst starting hands by total result.
    let mut played: Vec<(String, usize, f64)> = (0..13)
        .flat_map(|r| (0..13).map(move |c| (r, c)))
        .filter(|&(r, c)| g[r][c].0 >= 3)
        .map(|(r, c)| (stats::grid_label(r, c), g[r][c].0, g[r][c].1))
        .collect();
    played.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    let show = |f: &mut Frame, area: Rect, title: &str, rows: Vec<&(String, usize, f64)>| {
        let mut lines: Vec<Line> = Vec::new();
        for (label, n, total) in rows {
            lines.push(Line::from(vec![
                Span::styled(format!(" {label:<5}"), Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{n:>3} hands  "), dim()),
                Span::styled(format!("{total:+.1} bb"), Style::default().fg(signed(*total)).add_modifier(Modifier::BOLD)),
                Span::styled(format!("  ({:+.1}/hand)", total / *n as f64), dim()),
            ]));
        }
        f.render_widget(Paragraph::new(lines).block(panel(title)), area);
    };
    if !wide && side.height < 10 {
        // no room for the rankings on a small screen
    } else if played.is_empty() {
        f.render_widget(Paragraph::new(Span::styled(" Hold the same starting hand three times and it will be ranked here.", dim())).wrap(Wrap { trim: false }), side);
    } else {
        let [top, bottom] = Layout::vertical([Constraint::Length(5), Constraint::Length(5)]).areas(side);
        show(f, top, "BEST STARTING HANDS", played.iter().take(3).collect());
        show(f, bottom, "WORST STARTING HANDS", played.iter().rev().take(3).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn demo(n: usize) -> Vec<HandStat> {
        (0..n)
            .map(|i| HandStat {
                room: "r".into(),
                hand_no: i as u32,
                ts_ms: i as u64 * 60_000,
                bb: 20,
                players: 4,
                pos: (i % 6) as u8,
                hole: [(i % 52) as u8, ((i * 7 + 3) % 52) as u8],
                net: if i % 3 == 0 { 120 } else { -40 },
                invested: 40,
                pot: 100 + i as u64,
                vpip: i % 2 == 0,
                pfr: i % 4 == 0,
                reached: (i % 4) as u8,
                showdown: i % 5 == 0,
                cat: (i % 5 == 0).then_some((i % 9) as u8),
                aggr: 1,
                calls: 1,
                ..Default::default()
            })
            .collect()
    }

    /// Every tab draws at a normal and a cramped size without panicking, and the
    /// overview shows a formula.
    #[test]
    fn every_tab_draws() {
        for (w, h) in [(120, 40), (80, 24), (60, 18)] {
            for hands in [demo(0), demo(2), demo(300)] {
                let mut s = StatsScreen { hands, ..StatsScreen::blank() };
                for tab in 0..TABS.len() {
                    for formulas in [false, true] {
                        s.tab = tab;
                        s.formulas = formulas;
                        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
                        term.draw(|f| draw(f, f.area(), &s)).unwrap();
                    }
                }
            }
        }
        let s = StatsScreen { hands: demo(50), formulas: true, ..StatsScreen::blank() };
        let mut term = Terminal::new(TestBackend::new(140, 60)).unwrap();
        term.draw(|f| draw(f, f.area(), &s)).unwrap();
        let text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("VPIP") && text.contains("÷ all hands"), "overview lacks stats or formulas");
    }

    #[test]
    fn keys_switch_tabs_and_filter() {
        let mut s = StatsScreen { hands: demo(5), scroll: 3, ..StatsScreen::blank() };
        let key = |c| KeyEvent::new(c, ratatui::crossterm::event::KeyModifiers::NONE);
        assert!(!s.handle_key(key(KeyCode::Char('3'))));
        assert_eq!((s.tab, s.scroll), (2, 0));
        s.handle_key(key(KeyCode::Char('b')));
        assert_eq!(s.filter, Filter::Humans);
        s.handle_key(key(KeyCode::Char('2')));
        s.handle_key(key(KeyCode::Char('w')));
        s.handle_key(key(KeyCode::Char('T')));
        assert_eq!(s.lines, [false, false, false, true, false, false], "w switches win rate on, t switches total off");
        s.handle_key(key(KeyCode::Char('f')));
        assert!(!s.formulas, "f only toggles formulas on the summary tab");
        s.handle_key(key(KeyCode::Char('1')));
        s.handle_key(key(KeyCode::Char('w')));
        assert!(s.lines[3], "line keys only act on the charts tab");
        assert!(s.handle_key(key(KeyCode::Esc)));
    }
}
