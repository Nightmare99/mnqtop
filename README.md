# mnqtop

A one-screen Linux dashboard for an SSH session. Watch CPU, memory, temperatures, network traffic, storage, processes, and systemd services together. It runs as your normal user and stops when you quit.

![mnqtop dashboard showing CPU and network history, resource usage, processes and services](assets/preview.png)

*Preview with sample data. Sensor support depends on the host.*

## Install on the Linux machine

With a current stable Rust toolchain:

```sh
cargo install --locked --path .
mnqtop
```

For a remote machine, run `ssh -t user@host '~/.cargo/bin/mnqtop'` after installing there. Use a UTF-8 terminal of at least 76 columns by 23 rows. At 110 × 32 or larger you can see more processes and history.

| Key | Action |
| --- | --- |
| Space | Freeze the display or resume sampling |
| S | Switch process sorting between CPU and resident memory |
| ↑ / ↓ or K / J | Scroll the process list |
| Home | Return to the first process |
| Q, Esc or Ctrl+C | Quit |

## Choose services

By default the service panel shows `sshd` and `docker`. To replace the list, put up to eight system service names, one per line, in `~/.config/mnqtop/services`. The `.service` suffix is optional. Blank lines and lines starting with `#` are ignored. If set, `XDG_CONFIG_HOME` replaces `~/.config`.

```text
sshd
nginx
postgresql
redis
```

Restart mnqtop after editing. A failed unit appears in red. A scheduled job may be inactive between runs. The panel reports systemd's current state, so check the job’s journal to verify its last successful run.

## Reading the dashboard

- CPU, memory, network rates and processes update about once a second. The charts scale to their recent peaks. CPU load averages cover 1, 5 and 15 minutes. A process using two full cores can show 200% CPU.
- Network rates use the default IPv4 interface. The first rate needs two samples. The arrows show receive and transmit throughput, including local traffic.
- Storage shows filesystem usage for `/` and `/home`. They can share a filesystem. Storage, services and GPU readings refresh every five seconds.
- Temperatures come from Linux hardware monitors. GPU identification uses sysfs and, when available, `lspci`. NVIDIA utilization, temperature and VRAM use `nvidia-smi`. A dash means the driver or sensor didn't provide a reading.

No daemon, listening socket, or root access is required. The dashboard displays process names and keeps its history in memory.
