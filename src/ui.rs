use crate::{View, metrics::Snapshot};
use ratatui::{
    Frame,
    layout::{Constraint::*, Layout, Margin, Rect},
    style::{Color, Stylize},
    text::Line,
    widgets::{Block, Sparkline},
};

const BG: Color = Color::Rgb(12, 16, 22);
const PANEL: Color = Color::Rgb(23, 30, 40);
const DIM: Color = Color::Rgb(148, 164, 183);
const INK: Color = Color::Rgb(232, 239, 248);
const AQUA: Color = Color::Rgb(91, 215, 228);
const MINT: Color = Color::Rgb(119, 231, 175);
const GOLD: Color = Color::Rgb(255, 193, 104);
const LILAC: Color = Color::Rgb(188, 168, 255);
const RED: Color = Color::Rgb(255, 116, 119);
const TRACK: Color = Color::Rgb(51, 63, 80);

fn line<'a>(f: &mut Frame, area: Rect, y: u16, content: impl Into<Line<'a>>) {
    if y < area.height {
        f.render_widget(content.into(), Rect::new(area.x, area.y + y, area.width, 1));
    }
}
fn right<'a>(f: &mut Frame, area: Rect, y: u16, content: impl Into<Line<'a>>) {
    line(f, area, y, content.into().right_aligned());
}

fn card(f: &mut Frame, r: Rect, title: &str, color: Color) -> Rect {
    panel(f, r, title, color, 5)
}

fn panel(f: &mut Frame, r: Rect, title: &str, color: Color, min_rows: u16) -> Rect {
    f.render_widget(Block::new().bg(PANEL), r);
    let inside = r.inner(Margin::new(
        if r.width >= 32 { 2 } else { 1 },
        u16::from(r.height >= min_rows + 2),
    ));
    line(
        f,
        inside,
        0,
        Line::from(vec!["▌ ".fg(color), title.fg(INK).bold()]),
    );
    inside
}

fn bytes(n: u64) -> String {
    let mut amount = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if amount < 1024.0 {
            return if amount >= 100. || unit == "B" {
                format!("{amount:.0} {unit}")
            } else {
                format!("{amount:.1} {unit}")
            };
        }
        amount /= 1024.;
    }
    format!("{amount:.1} EiB")
}

fn temp(val: Option<f32>) -> String {
    val.map_or("—".into(), |t| format!("{t:.0}°C"))
}

fn meter(f: &mut Frame, rect: Rect, y: u16, pct: f64, color: Color) {
    let n = (pct.clamp(0., 100.) * rect.width as f64 / 100.).round() as usize;
    line(
        f,
        rect,
        y,
        Line::from(vec![
            "━".repeat(n).fg(color),
            "━".repeat(rect.width as usize - n).fg(TRACK),
        ]),
    );
}

fn graph(f: &mut Frame, r: Rect, view: &View, index: usize, color: Color) {
    // Pad on the left so a fresh sample always appears at the right edge.
    let width = usize::from(r.width);
    let recent = view.history.iter().rev().take(width).map(|v| v[index]);
    let mut values: Vec<_> = recent.chain(std::iter::repeat(0)).take(width).collect();
    values.reverse();
    f.render_widget(Sparkline::default().data(values).style(color), r);
}

pub fn draw(f: &mut Frame, d: &Snapshot, v: &mut View) {
    let a = f.area();
    f.render_widget(Block::new().bg(BG).fg(INK), a);
    if a.width < 76 || a.height < 23 {
        line(
            f,
            a,
            a.height / 2,
            Line::from("mnqtop  ·  needs 76 × 23  ·  q quit")
                .centered()
                .fg(GOLD),
        );
        return;
    }
    let pad = if a.width >= 100 { 2 } else { 1 };
    let outer = a.inner(Margin::new(pad, 0));
    let tall = a.height >= 28;
    let cards = if tall { 7 } else { 5 };
    let [title, stats, traffic, lower, hints] = Layout::vertical([
        Length(if tall { 2 } else { 1 }),
        Length(cards),
        Length(cards),
        Min(7),
        Length(1),
    ])
    .spacing(1)
    .areas(outer);
    let status = if v.paused {
        "Ⅱ PAUSED".fg(GOLD)
    } else {
        "● LIVE".fg(MINT)
    };
    let up = d.uptime / 60;
    line(
        f,
        title,
        title.height - 1,
        Line::from(vec![
            " mnqtop ".fg(BG).bg(GOLD).bold(),
            format!("  {:.22}  ", d.host).fg(INK).bold(),
            format!("up {}d {:02}h {:02}m", up / 1440, (up / 60) % 24, up % 60).fg(DIM),
        ]),
    );
    right(
        f,
        title,
        title.height - 1,
        Line::from(vec![status.bold(), format!("   {} ", d.clock).fg(INK)]),
    );
    resources(f, stats, d, v);
    io_cards(f, traffic, d, v);
    processes(f, lower, d, v);
    shortcuts(f, hints, v.paused);
}

fn resources(f: &mut Frame, stats: Rect, d: &Snapshot, v: &View) {
    let [processor, mem, gpu] = Layout::horizontal([Fill(1); 3]).spacing(1).areas(stats);
    let cpu = card(f, processor, "CPU", AQUA);
    right(f, cpu, 0, format!("{} threads", d.threads).fg(DIM));

    let y = if cpu.height > 5 { 2 } else { 1 };
    line(f, cpu, y, format!("{:.1}%", d.cpu).fg(AQUA).bold());
    right(f, cpu, y, temp(d.temperatures[0]).fg(INK));
    graph(
        f,
        Rect::new(cpu.x, cpu.y + y + 1, cpu.width, cpu.height - y - 2),
        v,
        0,
        AQUA,
    );
    line(f, cpu, cpu.height - 1, format!("load {}", d.load).fg(DIM));

    let ram = card(f, mem, "MEMORY", LILAC);
    let (used, total) = d.memory;
    let percent = 100. * used as f64 / total.max(1) as f64;
    right(f, ram, 0, bytes(total).fg(DIM));
    line(f, ram, y, format!("{percent:.1}%").fg(LILAC).bold());
    right(f, ram, y, bytes(used).fg(INK));
    meter(f, ram, y + 1, percent, LILAC);
    line(
        f,
        ram,
        ram.height - 1,
        format!("{} available", bytes(total.saturating_sub(used))).fg(DIM),
    );

    let g = card(f, gpu, "GPU", GOLD);
    right(f, g, 0, d.gpu.driver.as_str().fg(DIM));
    line(
        f,
        g,
        y,
        if d.gpu.name.is_empty() {
            "No GPU detected"
        } else {
            &d.gpu.name
        }
        .fg(GOLD)
        .bold(),
    );
    let busy = d.gpu.busy.map_or("—".into(), |p| format!("{p}%"));
    line(f, g, y + 1, format!("Util {busy}").fg(DIM));
    right(f, g, y + 1, format!("Temp {}", temp(d.gpu.temp)).fg(DIM));
    let detail = match d.gpu.vram {
        Some((u, t)) => format!("VRAM {:.1}/{:.1} GiB", u as f64 / 1024., t as f64 / 1024.),
        None if d.gpu.busy.is_none() && d.gpu.temp.is_none() => "Sensors unavailable".into(),
        None => "VRAM unavailable".into(),
    };
    line(f, g, g.height - 1, detail.fg(DIM));
}

fn io_cards(f: &mut Frame, traffic: Rect, d: &Snapshot, v: &View) {
    let y = 1;
    let [network, storage] = Layout::horizontal([Fill(1), Fill(1)])
        .spacing(1)
        .areas(traffic);
    let net = card(f, network, "NETWORK", MINT);
    right(f, net, 0, d.interface.as_str().fg(DIM));
    let columns = Layout::horizontal([Fill(1), Fill(1)]).spacing(2).split(net);
    for (i, (name, color)) in [("↓ RX", MINT), ("↑ TX", GOLD)].into_iter().enumerate() {
        let rate = d.rates.map_or("—".into(), |r| format!("{}/s", bytes(r[i])));
        line(f, columns[i], y, format!("{name} {rate}").fg(color).bold());
        graph(
            f,
            Rect::new(
                columns[i].x,
                net.y + y + 1,
                columns[i].width,
                net.height - y - 1,
            ),
            v,
            i + 1,
            color,
        );
    }

    let disk = card(f, storage, "STORAGE", GOLD);
    right(
        f,
        disk,
        0,
        format!("NVMe  {}", temp(d.temperatures[1])).fg(DIM),
    );
    for (idx, (name, used, total)) in d.disks.iter().enumerate() {
        let row = 1 + idx as u16 * 2;
        let p = 100. * *used as f64 / (*total).max(1) as f64;
        line(f, disk, row, format!("{name}   {p:.0}%").fg(INK));
        right(
            f,
            disk,
            row,
            format!("{} / {}", bytes(*used), bytes(*total)).fg(DIM),
        );
        meter(f, disk, row + 1, p, if p > 90. { RED } else { GOLD });
    }
}

fn processes(f: &mut Frame, lower: Rect, d: &Snapshot, v: &mut View) {
    let [procs, units] = Layout::horizontal([Fill(2), Fill(1)])
        .spacing(1)
        .areas(lower);
    // Keep both headings aligned when the terminal is too short for padding.
    let min_rows = (d.services.len() as u16 + 1).max(5);
    let table = panel(f, procs, "PROCESSES", AQUA, min_rows);
    let rows = usize::from(table.height.saturating_sub(2));
    v.scroll = v.scroll.min(d.tasks.len().saturating_sub(rows));
    let end = (v.scroll + rows).min(d.tasks.len());
    right(
        f,
        table,
        0,
        format!("{}–{end} / {}", (v.scroll + 1).min(end), d.tasks.len()).fg(DIM),
    );
    let [pid, name, cpu, rss] =
        Layout::horizontal([Length(7), Min(9), Length(10), Length(11)]).areas(table);
    line(f, pid, 1, "PID".fg(DIM));
    line(f, name, 1, "NAME".fg(DIM));
    right(
        f,
        cpu,
        1,
        if v.by_memory {
            "CPU %".fg(DIM)
        } else {
            "CPU % ↓".fg(AQUA)
        },
    );
    right(
        f,
        rss,
        1,
        if v.by_memory {
            "RSS ↓".fg(LILAC)
        } else {
            "RSS".fg(DIM)
        },
    );
    for (i, task) in d.tasks[v.scroll..end].iter().enumerate() {
        let row = i as u16 + 2;
        line(f, pid, row, task.pid.to_string().fg(DIM));
        line(f, name, row, task.name.as_str().fg(INK));
        right(
            f,
            cpu,
            row,
            format!("{:.1}", task.cpu).fg(if v.by_memory { INK } else { AQUA }),
        );
        right(
            f,
            rss,
            row,
            bytes(task.rss).fg(if v.by_memory { LILAC } else { INK }),
        );
    }
    // Prefer a compact card to clipping a failed unit in an 80x24 terminal.
    let services = panel(f, units, "SERVICES", MINT, min_rows);
    let failures = d.services.iter().filter(|(_, s)| s == "failed").count();
    if failures > 0 {
        right(f, services, 0, format!("{failures} failed").fg(RED).bold())
    }
    let mut ordered: Vec<_> = d.services.iter().collect();
    if d.services.len() >= usize::from(services.height) {
        ordered.sort_by_key(|(_, state)| state != "failed");
    }
    for (i, (unit, state)) in ordered.into_iter().enumerate() {
        let status = match state.as_str() {
            "active" => MINT,
            "failed" => RED,
            "inactive" => DIM,
            _ => GOLD,
        };
        let y = i as u16 + 1 + u16::from(services.height as usize > d.services.len() + 1);
        let label = unit.trim_end_matches(".service");
        let col = Rect {
            width: services.width.saturating_sub(state.len() as u16 + 1),
            ..services
        };
        line(f, col, y, Line::from(vec!["● ".fg(status), label.fg(INK)]));
        right(f, services, y, state.as_str().fg(status));
    }
}

fn shortcuts(f: &mut Frame, hints: Rect, paused: bool) {
    line(
        f,
        hints,
        0,
        Line::from(vec![
            "space".fg(GOLD).bold(),
            if paused { " resume   " } else { " pause   " }.fg(DIM),
            "s".fg(GOLD).bold(),
            " sort   ".fg(DIM),
            "↑↓".fg(GOLD).bold(),
            " scroll   ".fg(DIM),
            "q".fg(GOLD).bold(),
            " quit".fg(DIM),
        ]),
    );
    right(f, hints, 0, "1s samples".fg(DIM));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::Task;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn common_terminal_sizes_keep_service_failures_visible() {
        let mut data = Snapshot {
            services: (0..7)
                .map(|n| (format!("unit-{n}"), "active".into()))
                .collect(),
            ..Default::default()
        };
        data.services
            .push(("archive.service".into(), "failed".into()));
        data.tasks = (1..12)
            .map(|pid| Task {
                pid,
                name: "worker".into(),
                ..Default::default()
            })
            .collect();
        let mut view = View {
            scroll: 999,
            ..Default::default()
        };
        for (w, h) in [(76, 23), (80, 24), (100, 28), (116, 34), (148, 42)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            terminal
                .draw(|frame| draw(frame, &data, &mut view))
                .unwrap();
            let cells = terminal.backend().buffer();
            let screen: String = cells.content.iter().map(|c| c.symbol()).collect();
            for marker in [
                "CPU", "MEMORY", "GPU", "NETWORK", "STORAGE", "archive", "1 failed", "quit",
            ] {
                assert!(screen.contains(marker), "{w}x{h} missing {marker}");
            }
            assert!(view.scroll < data.tasks.len());
        }
    }
}
