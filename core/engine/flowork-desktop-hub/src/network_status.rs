use std::fs;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct NetworkMetrics {
    pub receive_bytes_per_second: Option<f64>,
    pub transmit_bytes_per_second: Option<f64>,
    pub connected: Option<bool>,
}

pub fn start_local_sampler() -> Receiver<NetworkMetrics> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("flowork-network-status".into())
        .spawn(move || {
            let mut previous_counters = read_network_counters();
            let mut previous_at = Instant::now();
            loop {
                let sampled_at = Instant::now();
                let counters = read_network_counters();
                let rates = rate_pair(
                    counters,
                    previous_counters,
                    sampled_at.duration_since(previous_at).as_secs_f64(),
                );
                previous_counters = counters;
                previous_at = sampled_at;

                let metrics = NetworkMetrics {
                    receive_bytes_per_second: rates.map(|rates| rates.0),
                    transmit_bytes_per_second: rates.map(|rates| rates.1),
                    connected: network_connected(),
                };
                if sender.send(metrics).is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(2));
            }
        })
        .expect("Failed to start the Flowork network status sampler");
    receiver
}

fn read_network_counters() -> Option<(u64, u64)> {
    parse_network_counters(&fs::read_to_string("/proc/net/dev").ok()?)
}

fn parse_network_counters(contents: &str) -> Option<(u64, u64)> {
    let mut received = 0_u64;
    let mut transmitted = 0_u64;
    let mut found = false;
    for line in contents.lines() {
        let Some((interface, stats)) = line.split_once(':') else {
            continue;
        };
        if interface.trim() == "lo" {
            continue;
        }
        let values = stats
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if let (Some(rx), Some(tx)) = (values.first(), values.get(8)) {
            received = received.saturating_add(*rx);
            transmitted = transmitted.saturating_add(*tx);
            found = true;
        }
    }
    found.then_some((received, transmitted))
}

fn rate_pair(
    current: Option<(u64, u64)>,
    previous: Option<(u64, u64)>,
    elapsed_seconds: f64,
) -> Option<(f64, f64)> {
    let (current_rx, current_tx) = current?;
    let (previous_rx, previous_tx) = previous?;
    if !elapsed_seconds.is_finite() || elapsed_seconds <= 0.0 {
        return None;
    }
    Some((
        current_rx.saturating_sub(previous_rx) as f64 / elapsed_seconds,
        current_tx.saturating_sub(previous_tx) as f64 / elapsed_seconds,
    ))
}

fn network_connected() -> Option<bool> {
    let interfaces = fs::read_dir("/sys/class/net").ok()?;
    let mut found = false;
    for interface in interfaces.flatten() {
        if interface.file_name() == "lo" {
            continue;
        }
        found = true;
        let Ok(state) = fs::read_to_string(interface.path().join("operstate")) else {
            continue;
        };
        if state.trim() == "up" {
            return Some(true);
        }
    }
    found.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::{parse_network_counters, rate_pair};

    #[test]
    fn network_counters_ignore_loopback() {
        let contents = "Inter-| Receive | Transmit\n face |bytes\n lo: 99 0 0 0 0 0 0 0 101 0 0 0 0 0 0 0\neth0: 200 0 0 0 0 0 0 0 300 0 0 0 0 0 0 0\n";
        assert_eq!(parse_network_counters(contents), Some((200, 300)));
    }

    #[test]
    fn rates_handle_counter_resets_and_invalid_elapsed_time() {
        assert_eq!(
            rate_pair(Some((30, 50)), Some((10, 20)), 2.0),
            Some((10.0, 15.0))
        );
        assert_eq!(
            rate_pair(Some((5, 5)), Some((10, 10)), 2.0),
            Some((0.0, 0.0))
        );
        assert_eq!(rate_pair(Some((30, 50)), Some((10, 20)), 0.0), None);
    }
}
