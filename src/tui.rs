//! The Pawabase terminal UI: a Studio-like dashboard in the terminal.

use crate::{api::Client, brand, json, session};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Row, Table, Wrap},
    Frame, Terminal,
};
use serde_json::Value;
use std::{
    io::{self, stdout},
    time::{Duration, Instant},
};

const VIEWS: &[View] = &[
    View::Overview,
    View::Tables,
    View::Sql,
    View::Logs,
    View::Functions,
    View::Users,
    View::Keys,
    View::Jobs,
    View::Files,
    View::Policies,
    View::Webhooks,
    View::Realtime,
    View::Mail,
    View::Settings,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Overview,
    Tables,
    Sql,
    Logs,
    Functions,
    Users,
    Keys,
    Jobs,
    Files,
    Policies,
    Webhooks,
    Realtime,
    Mail,
    Settings,
}

impl View {
    fn title(self) -> &'static str {
        match self {
            View::Overview => "Overview",
            View::Tables => "Tables",
            View::Sql => "SQL",
            View::Logs => "Logs",
            View::Functions => "Functions",
            View::Users => "Users",
            View::Keys => "Keys",
            View::Jobs => "Jobs",
            View::Files => "Files",
            View::Policies => "Policies",
            View::Webhooks => "Webhooks",
            View::Realtime => "Realtime",
            View::Mail => "Mail",
            View::Settings => "Settings",
        }
    }
}

struct App {
    client: Client,
    view: View,
    selected: usize,
    rows: Vec<Value>,
    detail: String,
    sql: String,
    sql_out: String,
    status: String,
    error: Option<String>,
    filter: String,
    filtering: bool,
    last_refresh: Instant,
}

impl App {
    fn new(client: Client) -> Self {
        Self {
            client,
            view: View::Overview,
            selected: 0,
            rows: Vec::new(),
            detail: String::new(),
            sql: "select 1 as n".into(),
            sql_out: String::new(),
            status: "ready".into(),
            error: None,
            filter: String::new(),
            filtering: false,
            last_refresh: Instant::now(),
        }
    }

    fn refresh(&mut self) {
        self.error = None;
        let result = match self.view {
            View::Overview => self.client.get("/control/v1/overview"),
            View::Tables => self.client.get("/rest/v1/manage/tables"),
            View::Sql => {
                self.status = "type a query, enter to run".into();
                return;
            }
            View::Logs => self.client.get("/control/v1/logs?limit=40"),
            View::Functions => self.client.get("/functions/v1/manage/functions"),
            View::Users => self.client.get("/auth/v1/manage/users"),
            View::Keys => self.client.get("/control/v1/keys"),
            View::Jobs => self.client.get("/functions/v1/manage/runs?per_page=30"),
            View::Files => self.client.get("/storage/v1/manage/buckets"),
            View::Policies => self.client.get("/rest/v1/manage/policies"),
            View::Webhooks => self.client.get("/webhooks/v1/manage/incoming"),
            View::Realtime => self.client.get("/realtime/v1/manage/channels"),
            View::Mail => self.client.get("/mail/v1/manage/mail/insights"),
            View::Settings => self.client.get("/control/v1/settings"),
        };
        match result {
            Ok(body) => {
                if matches!(
                    self.view,
                    View::Overview | View::Mail | View::Settings | View::Sql
                ) {
                    self.detail = json::pretty(&body);
                    self.rows.clear();
                } else {
                    self.rows = json::list(&body);
                    self.detail = self
                        .rows
                        .get(self.selected)
                        .map(json::pretty)
                        .unwrap_or_default();
                }
                self.status = format!(
                    "{}  ·  {}",
                    self.view.title().to_lowercase(),
                    self.client.base
                );
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        self.last_refresh = Instant::now();
    }

    fn run_sql(&mut self) {
        match self.client.post(
            "/rest/v1/manage/sql",
            &serde_json::json!({"sql": self.sql, "write": false}),
        ) {
            Ok(body) => {
                self.sql_out = json::pretty(&body);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn visible(&self) -> Vec<&Value> {
        if self.filter.is_empty() {
            return self.rows.iter().collect();
        }
        let needle = self.filter.to_lowercase();
        self.rows
            .iter()
            .filter(|row| row.to_string().to_lowercase().contains(&needle))
            .collect()
    }
}

pub fn run(profile: &str) -> Result<(), String> {
    let client = session::client(profile)?;
    enable_raw_mode().map_err(|e| e.to_string())?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen).map_err(|e| e.to_string())?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;
    let mut app = App::new(client);
    app.refresh();
    let result = event_loop(&mut terminal, &mut app);
    disable_raw_mode().ok();
    execute!(terminal.backend_mut(), LeaveAlternateScreen).ok();
    terminal.show_cursor().ok();
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<(), String> {
    loop {
        terminal
            .draw(|frame| draw(frame, app))
            .map_err(|e| e.to_string())?;
        if event::poll(Duration::from_millis(250)).map_err(|e| e.to_string())? {
            if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if app.filtering {
                    match key.code {
                        KeyCode::Esc => {
                            app.filtering = false;
                            app.filter.clear();
                        }
                        KeyCode::Enter => app.filtering = false,
                        KeyCode::Backspace => {
                            app.filter.pop();
                        }
                        KeyCode::Char(c) => app.filter.push(c),
                        _ => {}
                    }
                    continue;
                }
                if app.view == View::Sql {
                    match key.code {
                        KeyCode::Esc => app.view = View::Overview,
                        KeyCode::Enter => app.run_sql(),
                        KeyCode::Backspace => {
                            app.sql.pop();
                        }
                        KeyCode::Char(c) => app.sql.push(c),
                        KeyCode::Tab => next_view(app, 1),
                        _ => {}
                    }
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('r') => app.refresh(),
                    KeyCode::Char('/') => app.filtering = true,
                    KeyCode::Char('?') => {
                        app.detail = help_text();
                    }
                    KeyCode::Down | KeyCode::Char('j') => move_sel(app, 1),
                    KeyCode::Up | KeyCode::Char('k') => move_sel(app, -1),
                    KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => next_view(app, 1),
                    KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => next_view(app, -1),
                    KeyCode::Char(c) if c.is_ascii_digit() => {
                        let n = c.to_digit(10).unwrap_or(1) as usize;
                        if n >= 1 && n <= VIEWS.len() {
                            app.view = VIEWS[n - 1];
                            app.selected = 0;
                            app.refresh();
                        }
                    }
                    _ => {}
                }
            }
        } else if app.last_refresh.elapsed() > Duration::from_secs(8)
            && matches!(app.view, View::Overview | View::Logs | View::Jobs)
        {
            app.refresh();
        }
    }
}

fn next_view(app: &mut App, delta: i32) {
    let i = VIEWS.iter().position(|v| *v == app.view).unwrap_or(0) as i32;
    let next = (i + delta).rem_euclid(VIEWS.len() as i32) as usize;
    app.view = VIEWS[next];
    app.selected = 0;
    app.refresh();
}

fn move_sel(app: &mut App, delta: i32) {
    let len = app.visible().len();
    if len == 0 {
        return;
    }
    let next = app.selected as i32 + delta;
    app.selected = next.clamp(0, len as i32 - 1) as usize;
    if let Some(row) = app.visible().get(app.selected) {
        app.detail = json::pretty(row);
    }
}

fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(rgb(brand::CANVAS))),
        area,
    );
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);
    draw_header(frame, chunks[0], app);
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(18), Constraint::Min(20)])
        .split(chunks[1]);
    draw_nav(frame, body[0], app);
    draw_main(frame, body[1], app);
    draw_footer(frame, chunks[2], app);
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let live = if app.error.is_some() { "down" } else { "live" };
    let live_color = if app.error.is_some() {
        rgb(brand::DANGER)
    } else {
        rgb(brand::OK)
    };
    let line = Line::from(vec![
        Span::styled(
            " ◆  PAWABASE ",
            Style::default()
                .fg(rgb(brand::BRAND))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  terminal  ", Style::default().fg(rgb(brand::FAINT))),
        Span::styled(format!(" {live} "), Style::default().fg(live_color)),
        Span::styled(
            format!("  {}", app.client.base),
            Style::default().fg(rgb(brand::MUTED)),
        ),
        Span::styled(
            format!("   {}", env!("CARGO_PKG_VERSION")),
            Style::default().fg(rgb(brand::FAINT)),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(line).block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(rgb(brand::LINE))),
        ),
        area,
    );
}

fn draw_nav(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = VIEWS
        .iter()
        .enumerate()
        .map(|(i, view)| {
            let label = format!(" {:>2}  {}", i + 1, view.title());
            let style = if *view == app.view {
                Style::default()
                    .fg(rgb(brand::CANVAS))
                    .bg(rgb(brand::BRAND))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(rgb(brand::MUTED))
            };
            ListItem::new(label).style(style)
        })
        .collect();
    frame.render_widget(
        List::new(items).block(
            Block::default()
                .borders(Borders::RIGHT)
                .border_style(Style::default().fg(rgb(brand::LINE)))
                .title(Span::styled(
                    " views ",
                    Style::default().fg(rgb(brand::FAINT)),
                )),
        ),
        area,
    );
}

fn draw_main(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(error) = &app.error {
        frame.render_widget(
            Paragraph::new(error.as_str())
                .style(Style::default().fg(rgb(brand::DANGER)))
                .wrap(Wrap { trim: true })
                .block(panel(app.view.title())),
            area,
        );
        return;
    }
    if app.view == View::Sql {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(4)])
            .split(area);
        frame.render_widget(
            Paragraph::new(app.sql.as_str())
                .style(Style::default().fg(rgb(brand::FG)))
                .block(panel("query")),
            chunks[0],
        );
        frame.render_widget(
            Paragraph::new(app.sql_out.as_str())
                .style(Style::default().fg(rgb(brand::MUTED)))
                .wrap(Wrap { trim: false })
                .block(panel("result")),
            chunks[1],
        );
        return;
    }
    if matches!(app.view, View::Overview | View::Mail | View::Settings) {
        frame.render_widget(
            Paragraph::new(app.detail.as_str())
                .style(Style::default().fg(rgb(brand::FG)))
                .wrap(Wrap { trim: false })
                .block(panel(app.view.title())),
            area,
        );
        return;
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);
    let headers = headers_for(app.view);
    let visible = app.visible();
    let rows = visible.iter().enumerate().map(|(i, row)| {
        let cells = headers
            .iter()
            .map(|h| json::cell(row, h))
            .collect::<Vec<_>>();
        let style = if i == app.selected {
            Style::default()
                .fg(rgb(brand::CANVAS))
                .bg(rgb(brand::BRAND))
        } else {
            Style::default().fg(rgb(brand::FG))
        };
        Row::new(cells).style(style)
    });
    let widths = headers
        .iter()
        .map(|_| Constraint::Percentage((100 / headers.len().max(1)) as u16))
        .collect::<Vec<_>>();
    frame.render_widget(
        Table::new(rows, widths)
            .header(
                Row::new(headers.iter().map(|h| h.to_string()).collect::<Vec<_>>())
                    .style(Style::default().fg(rgb(brand::FAINT))),
            )
            .block(panel(app.view.title())),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(app.detail.as_str())
            .style(Style::default().fg(rgb(brand::MUTED)))
            .wrap(Wrap { trim: false })
            .block(panel("detail")),
        chunks[1],
    );
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let text = if app.filtering {
        format!(" filter  {}_", app.filter)
    } else if app.view == View::Sql {
        " enter run   tab next   esc back".into()
    } else {
        " q quit   r refresh   / filter   j/k move   tab views   ? help".into()
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(text, Style::default().fg(rgb(brand::FAINT))),
            Span::styled(
                format!("    {}", app.status),
                Style::default().fg(rgb(brand::MUTED)),
            ),
        ])),
        area,
    );
}

fn panel(title: &str) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(rgb(brand::LINE)))
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(rgb(brand::BRAND)),
        ))
        .style(Style::default().bg(rgb(brand::PANEL)))
}

fn headers_for(view: View) -> &'static [&'static str] {
    match view {
        View::Tables => &["name", "rows", "exposed"],
        View::Logs => &["at", "status", "method", "path"],
        View::Functions => &["name", "access", "updated_at"],
        View::Users => &["email", "id", "created_at"],
        View::Keys => &["name", "kind", "shown"],
        View::Jobs => &["id", "kind", "target", "state"],
        View::Files => &["name", "public", "files"],
        View::Policies => &["name", "description"],
        View::Webhooks => &["name", "kind", "function"],
        View::Realtime => &["pattern", "subscribe", "publish"],
        _ => &["name"],
    }
}

fn help_text() -> String {
    "\
q / esc     quit
r           refresh
/           filter the list
j k ↑ ↓     move
tab ← →     change view
1-9         jump to a view
enter       run SQL
?           this help
"
    .into()
}

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}
