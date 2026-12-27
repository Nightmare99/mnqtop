use std::{fs, path::Path, process::Command, time::Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

fn service_list() -> Vec<(String, String)> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let settings = fs::read_to_string(config.join("mnqtop/services"))
        .unwrap_or_else(|_| "sshd\ndocker\n".into());
    settings
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(8)
        .map(|unit| {
            (
                format!("{}.service", unit.trim_end_matches(".service")),
                "unknown".into(),
            )
        })
        .collect()
}

#[derive(Default)]
pub struct Task {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub rss: u64,
}

#[derive(Default)]
pub struct Gpu {
    pub name: String,
    pub driver: String,
    pub busy: Option<u64>,
    pub temp: Option<f32>,
    pub vram: Option<(u64, u64)>,
}

#[derive(Default)]
pub struct Snapshot {
    pub host: String,
    pub clock: String,
    pub uptime: u64,
    pub load: String,
    pub threads: usize,
    pub cpu: f32,
    pub memory: (u64, u64),
    pub disks: Vec<(&'static str, u64, u64)>,
    pub temperatures: [Option<f32>; 2],
    pub gpu: Gpu,
    pub interface: String,
    pub rates: Option<[u64; 2]>,
    pub tasks: Vec<Task>,
    pub services: Vec<(String, String)>,
}

pub struct Monitor {
    sys: System,
    last_net: Option<(Instant, [u64; 2])>,
    last_slow: Option<Instant>,
    pub data: Snapshot,
}

impl Monitor {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            sys: System::new()?,
            last_net: None,
            last_slow: None,
            data: Snapshot {
                host: System::host_name().unwrap_or_else(|_| "localhost".into()),
                gpu: detect_gpu(),
                services: service_list(),
                ..Snapshot::default()
            },
        })
    }

    pub fn sample(&mut self) {
        let now = Instant::now();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks(),
        );
        let d = &mut self.data;
        d.clock = chrono::Local::now().format("%H:%M:%S").to_string();
        d.uptime = System::uptime().unwrap_or_default();
        d.load = System::load_average()
            .map(|l| format!("{:.2}  {:.2}  {:.2}", l.one, l.five, l.fifteen))
            .unwrap_or_default();
        d.threads = self.sys.cpus().len();
        d.cpu = self.sys.global_cpu_usage();
        d.memory = (self.sys.used_memory(), self.sys.total_memory());
        d.tasks = self
            .sys
            .processes()
            .iter()
            .map(|(pid, p)| Task {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: p.cpu_usage(),
                rss: p.memory(),
            })
            .collect();

        let interface = default_interface();
        if d.interface != interface {
            d.interface = interface;
            self.last_net = None;
        }
        let current = counters(&d.interface).map(|bytes| (now, bytes));
        d.rates = self
            .last_net
            .zip(current)
            .and_then(|((t, old), (_, new))| rates(old, new, now.duration_since(t).as_secs_f64()));
        self.last_net = current;

        d.temperatures = [
            temperature(&["k10temp", "coretemp"]),
            temperature(&["nvme"]),
        ];
        if self
            .last_slow
            .is_none_or(|t| now.duration_since(t).as_secs() >= 5)
        {
            self.last_slow = Some(now);
            d.disks = ["/", "/home"]
                .into_iter()
                .filter_map(|path| {
                    let stat = rustix::fs::statvfs(path).ok()?;
                    let unit = stat.f_frsize as u64;
                    let used = (stat.f_blocks - stat.f_bfree) as u64 * unit;
                    let available = stat.f_bavail as u64 * unit;
                    Some((path, used, used + available))
                })
                .collect();
            services(&mut d.services);
            d.gpu.refresh();
        }
    }
}

fn default_interface() -> String {
    fs::read_to_string("/proc/net/route")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let parts: Vec<_> = line.split_whitespace().collect();
            if parts.get(1)? != &"00000000" {
                return None;
            }
            Some((parts.get(6)?.parse::<u32>().ok()?, parts[0].to_owned()))
        })
        .min()
        .map(|(_, name)| name)
        .unwrap_or_default()
}

fn counters(interface: &str) -> Option<[u64; 2]> {
    let read = |name| {
        fs::read_to_string(format!(
            "/sys/class/net/{interface}/statistics/{name}_bytes"
        ))
        .ok()?
        .trim()
        .parse()
        .ok()
    };
    Some([read("rx")?, read("tx")?])
}

fn rates(old: [u64; 2], new: [u64; 2], seconds: f64) -> Option<[u64; 2]> {
    if seconds <= 0.0 {
        return None;
    }
    let per_second = |i: usize| Some((new[i].checked_sub(old[i])? as f64 / seconds).round() as u64);
    Some([per_second(0)?, per_second(1)?])
}

fn temperature(chips: &[&str]) -> Option<f32> {
    fs::read_dir("/sys/class/hwmon")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let path = entry.path();
            let name = fs::read_to_string(path.join("name")).ok()?;
            if !chips.contains(&name.trim()) {
                return None;
            }
            let raw = fs::read_to_string(path.join("temp1_input")).ok()?;
            Some(raw.trim().parse::<i32>().ok()? as f32 / 1000.)
        })
}

fn output(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .args(["2", cmd])
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn detect_gpu() -> Gpu {
    let mut gpu = Gpu::default();
    if let Some(card) = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .map(|c| c.path())
        .find(|p| {
            p.join("device/vendor").exists()
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("card"))
        })
    {
        let device = card.join("device");
        gpu.driver = link_name(&device.join("driver")).unwrap_or_default();
        if let Some(slot) = link_name(&device)
            && let Some(name) = output("lspci", &["-s", &slot])
        {
            gpu.name = name
                .split_once('[')
                .and_then(|(_, s)| s.split_once(']'))
                .map(|(s, _)| s.trim_start_matches("GeForce "))
                .unwrap_or(&gpu.driver)
                .into();
        }
    }
    gpu
}

fn link_name(path: &Path) -> Option<String> {
    Some(
        fs::canonicalize(path)
            .ok()?
            .file_name()?
            .to_string_lossy()
            .into_owned(),
    )
}

impl Gpu {
    fn refresh(&mut self) {
        self.busy = None;
        self.temp = temperature(&["nouveau", "amdgpu", "nvidia"]);
        self.vram = None;
        if self.driver == "nouveau" {
            return;
        }
        if let Some(line) = output(
            "nvidia-smi",
            &[
                "-i",
                "0",
                "--query-gpu=utilization.gpu,temperature.gpu,memory.used,memory.total",
                "--format=csv,noheader,nounits",
            ],
        ) {
            let mut fields = line.split(',').map(|s| s.trim().parse::<u64>().ok());
            self.busy = fields.next().flatten();
            self.temp = fields.next().flatten().map(|v| v as f32).or(self.temp);
            self.vram = fields.next().flatten().zip(fields.next().flatten());
        }
    }
}

fn services(units: &mut [(String, String)]) {
    if units.is_empty() {
        return;
    }
    let result = Command::new("timeout")
        .args([
            "2",
            "systemctl",
            "show",
            "--no-pager",
            "-p",
            "Id,ActiveState,LoadState",
            "--",
        ])
        .args(units.iter().map(|(unit, _)| unit))
        .output();
    let raw = result
        .map(|r| String::from_utf8_lossy(&r.stdout).into_owned())
        .unwrap_or_default();
    for (unit, state) in units {
        let id = format!("Id={unit}");
        let block = raw
            .split("\n\n")
            .find(|b| b.lines().any(|l| l == id))
            .unwrap_or("");
        *state = if block.lines().any(|l| l == "LoadState=not-found") {
            "missing"
        } else {
            block
                .lines()
                .find_map(|l| l.strip_prefix("ActiveState="))
                .unwrap_or("unknown")
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters_use_elapsed_time_and_ignore_resets() {
        assert_eq!(rates([1, 10], [21, 40], 2.), Some([10, 15]));
        assert_eq!(rates([100, 1], [9, 1], 2.), None);
        assert_eq!(rates([0, 0], [3, 3], 0.), None);
    }
}
