mod metrics;
mod ui;

use metrics::Monitor;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
struct View {
    paused: bool,
    by_memory: bool,
    scroll: usize,
    history: VecDeque<[u64; 3]>,
}

impl View {
    fn update(&mut self, monitor: &mut Monitor) {
        monitor.sample();
        let d = &monitor.data;
        let [rx, tx] = d.rates.unwrap_or_default();
        if self.history.len() == 120 {
            self.history.pop_front();
        }
        self.history
            .push_back([(d.cpu * 100.).round() as u64, rx, tx]);
    }

    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> bool {
        use KeyCode::*;
        match code {
            Char('q' | 'Q') | Esc => return true,
            Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            Char(' ') => self.paused = !self.paused,
            Char('s' | 'S') => {
                self.by_memory = !self.by_memory;
                self.scroll = 0;
            }
            Up | Char('k') => self.scroll = self.scroll.saturating_sub(1),
            Down | Char('j') => self.scroll = self.scroll.saturating_add(1),
            Home => self.scroll = 0,
            _ => (),
        }
        false
    }
}

fn run(mut monitor: Monitor, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
    let mut view = View::default();
    let mut next = Instant::now();
    loop {
        if Instant::now() >= next && !view.paused {
            next = Instant::now() + INTERVAL;
            view.update(&mut monitor);
        }
        if view.by_memory {
            monitor
                .data
                .tasks
                .sort_unstable_by_key(|t| (std::cmp::Reverse(t.rss), t.pid));
        } else {
            monitor
                .data
                .tasks
                .sort_unstable_by(|a, b| b.cpu.total_cmp(&a.cpu).then(a.pid.cmp(&b.pid)));
        }
        terminal.draw(|f| ui::draw(f, &monitor.data, &mut view))?;
        let wait = if view.paused {
            Duration::from_secs(3600)
        } else {
            next.saturating_duration_since(Instant::now())
        };
        if event::poll(wait)?
            && let Event::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
        {
            let paused = view.paused;
            if view.key(k.code, k.modifiers) {
                break;
            }
            if paused && !view.paused {
                next = Instant::now();
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            println!(
                "mnqtop   Linux performance dashboard\n\nUsage: mnqtop\n\nSpace  Pause or resume\nS      Sort by CPU or memory\n↑ / ↓  Scroll processes\nHome   Jump to top\nQ      Quit\n\nService list: ~/.config/mnqtop/services"
            );
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("mnqtop {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(_) => return Err("Unknown option. Try mnqtop --help".into()),
        None => (),
    }
    if !cfg!(target_os = "linux") {
        return Err("mnqtop needs Linux. Run it on the host you want to monitor.".into());
    }
    let monitor = Monitor::new()?;
    let mut terminal = ratatui::try_init()?;
    let result = run(monitor, &mut terminal);
    ratatui::restore();
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_allows_sorting_and_scrolling() {
        let mut v = View::default();
        let mut press = |key| v.key(key, KeyModifiers::NONE);
        assert!(!press(KeyCode::Char(' ')));
        assert!(!press(KeyCode::Down));
        assert!(!press(KeyCode::Char('s')));
        assert!(press(KeyCode::Char('q')));
        assert!(v.paused && v.by_memory);
        assert_eq!(v.scroll, 0);
    }
}
