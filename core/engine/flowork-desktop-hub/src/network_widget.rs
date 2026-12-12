use crate::desktop_scene::{draw_centered_text, draw_readable_text, draw_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{polygon_path, Point, QuadLayout};
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Instant;

const PANEL_WIDTH: f64 = 293.0;
const PANEL_HEIGHT: f64 = 156.0;
const MIN_WIDTH: f64 = 220.0;
const MAX_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 100.0;
const MAX_HEIGHT: f64 = 500.0;
const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: 1724.0,
            y: 704.0,
        },
        Point {
            x: 2017.0,
            y: 704.0,
        },
        Point {
            x: 2017.0,
            y: 860.0,
        },
        Point {
            x: 1724.0,
            y: 860.0,
        },
    ],
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct NetworkSnapshot {
    interface: String,
    received_bytes: u64,
    transmitted_bytes: u64,
}

pub(crate) struct NetworkWidget {
    layout: QuadLayout,
    previous_sample: Option<(NetworkSnapshot, Instant)>,
    interface: Option<String>,
    download_bytes_per_second: f64,
    upload_bytes_per_second: f64,
    connected: bool,
    last_error: Option<String>,
}

impl NetworkWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let config_path = config_path()?;
        let layout = match fs::read(&config_path) {
            Ok(contents) => serde_json::from_slice::<QuadLayout>(&contents).map_err(|error| {
                format!(
                    "could not parse network widget settings {}: {error}",
                    config_path.display()
                )
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT,
            Err(error) => {
                return Err(format!(
                    "could not read network widget settings {}: {error}",
                    config_path.display()
                ))
            }
        };
        validate_layout(layout)?;
        Ok(Self::with_layout(layout))
    }

    pub(crate) fn fallback() -> Self {
        Self::with_layout(DEFAULT_LAYOUT)
    }

    fn with_layout(layout: QuadLayout) -> Self {
        Self {
            layout,
            previous_sample: None,
            interface: None,
            download_bytes_per_second: 0.0,
            upload_bytes_per_second: 0.0,
            connected: false,
            last_error: None,
        }
    }

    pub(crate) fn screen_bounds(&self, screen_w: i32, screen_h: i32) -> (f64, f64, f64, f64) {
        let transform = viewport_transform(screen_w, screen_h);
        self.layout.corners.iter().fold(
            (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ),
            |(left, top, right, bottom), corner| {
                let x = transform.offset_x + corner.x * transform.scale;
                let y = transform.offset_y + corner.y * transform.scale;
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            },
        )
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_save(cr);
        polygon_path(cr, self.layout.corners);
        cairo_clip(cr);
        cairo_transform(cr, &self.layout.content_transform());

        draw_readable_text(
            cr,
            "NETWORK TRAFFIC",
            14.0,
            24.0,
            13.0,
            (0.5, 0.96, 1.0, 1.0),
            true,
        );

        if self.connected {
            let interface = self.interface.as_deref().unwrap_or("unknown");
            draw_text(
                cr,
                &format!("ONLINE · {}", truncate_interface(interface)),
                14.0,
                42.0,
                8.0,
                (0.48, 1.0, 0.67, 1.0),
                true,
            );
            draw_text(cr, "DOWNLOAD", 15.0, 76.0, 9.0, (0.55, 0.9, 1.0, 1.0), true);
            draw_readable_text(
                cr,
                &format_rate(self.download_bytes_per_second),
                145.0,
                76.0,
                12.0,
                (0.55, 0.9, 1.0, 1.0),
                true,
            );
            draw_text(cr, "UPLOAD", 15.0, 108.0, 9.0, (1.0, 0.59, 0.79, 1.0), true);
            draw_readable_text(
                cr,
                &format_rate(self.upload_bytes_per_second),
                145.0,
                108.0,
                12.0,
                (1.0, 0.59, 0.79, 1.0),
                true,
            );
            draw_centered_text(
                cr,
                &format!(
                    "RX {}  ·  TX {}",
                    format_bytes(
                        self.previous_sample
                            .as_ref()
                            .map_or(0, |sample| { sample.0.received_bytes })
                    ),
                    format_bytes(
                        self.previous_sample
                            .as_ref()
                            .map_or(0, |sample| { sample.0.transmitted_bytes })
                    )
                ),
                PANEL_WIDTH * 0.5,
                143.0,
                8.0,
                (0.84, 0.93, 1.0, 0.9),
                false,
            );
        } else {
            draw_text(
                cr,
                "NETWORK UNAVAILABLE",
                14.0,
                77.0,
                10.0,
                (1.0, 0.62, 0.58, 1.0),
                true,
            );
        }

        cairo_restore(cr);

        cairo_restore(cr);
    }

    pub(crate) fn refresh(&mut self) -> (bool, Option<String>) {
        let snapshot = match read_network_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                let changed = self.connected;
                let report_error =
                    (self.last_error.as_ref() != Some(&error)).then(|| error.clone());
                self.last_error = Some(error);
                self.connected = false;
                return (changed || report_error.is_some(), report_error);
            }
        };
        let Some(snapshot) = snapshot else {
            let changed = self.connected;
            self.connected = false;
            self.interface = None;
            self.previous_sample = None;
            self.download_bytes_per_second = 0.0;
            self.upload_bytes_per_second = 0.0;
            self.last_error = None;
            return (changed, None);
        };

        let now = Instant::now();
        let previous_rates = (self.download_bytes_per_second, self.upload_bytes_per_second);
        if let Some((previous, sampled_at)) = self.previous_sample.as_ref() {
            let elapsed = now.duration_since(*sampled_at).as_secs_f64().max(0.001);
            if previous.interface == snapshot.interface {
                self.download_bytes_per_second = snapshot
                    .received_bytes
                    .saturating_sub(previous.received_bytes)
                    as f64
                    / elapsed;
                self.upload_bytes_per_second = snapshot
                    .transmitted_bytes
                    .saturating_sub(previous.transmitted_bytes)
                    as f64
                    / elapsed;
            } else {
                self.download_bytes_per_second = 0.0;
                self.upload_bytes_per_second = 0.0;
            }
        } else {
            self.download_bytes_per_second = 0.0;
            self.upload_bytes_per_second = 0.0;
        }

        let changed = !self.connected
            || self.interface.as_deref() != Some(snapshot.interface.as_str())
            || previous_rates != (self.download_bytes_per_second, self.upload_bytes_per_second);
        self.interface = Some(snapshot.interface.clone());
        self.previous_sample = Some((snapshot, now));
        self.connected = true;
        self.last_error = None;
        (changed, None)
    }
}

fn validate_layout(layout: QuadLayout) -> Result<(), String> {
    layout.validate()?;
    if !(MIN_WIDTH..=MAX_WIDTH).contains(&layout.width)
        || !(MIN_HEIGHT..=MAX_HEIGHT).contains(&layout.height)
    {
        return Err("network widget layout is outside the supported size".to_owned());
    }
    Ok(())
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine network widget settings directory".to_owned())?;
    Ok(config_home.join("flowork").join("network-widget.json"))
}

fn read_network_snapshot() -> Result<Option<NetworkSnapshot>, String> {
    let routes = fs::read_to_string("/proc/net/route")
        .map_err(|error| format!("could not read /proc/net/route: {error}"))?;
    let counters = fs::read_to_string("/proc/net/dev")
        .map_err(|error| format!("could not read /proc/net/dev: {error}"))?;
    let counters = parse_network_counters(&counters)?;
    let default_interface = parse_default_route_interface(&routes);
    Ok(default_interface
        .and_then(|interface| {
            counters
                .iter()
                .find(|snapshot| snapshot.interface == interface)
                .cloned()
        })
        .or_else(|| {
            counters.into_iter().max_by_key(|snapshot| {
                snapshot
                    .received_bytes
                    .saturating_add(snapshot.transmitted_bytes)
            })
        }))
}

fn parse_default_route_interface(contents: &str) -> Option<String> {
    contents.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace();
        let interface = fields.next()?;
        let destination = fields.next()?;
        let _gateway = fields.next()?;
        let flags = u16::from_str_radix(fields.next()?, 16).ok()?;
        (destination == "00000000" && flags & 1 != 0 && interface != "lo")
            .then(|| interface.to_owned())
    })
}

fn parse_network_counters(contents: &str) -> Result<Vec<NetworkSnapshot>, String> {
    contents
        .lines()
        .skip(2)
        .filter_map(|line| line.split_once(':'))
        .filter_map(|(interface, counters)| {
            let interface = interface.trim();
            (interface != "lo").then_some((interface, counters))
        })
        .map(|(interface, counters)| {
            let counters: Vec<_> = counters.split_whitespace().collect();
            if counters.len() < 9 {
                return Err(format!("incomplete network counters for {interface}"));
            }
            let received_bytes = counters[0]
                .parse()
                .map_err(|error| format!("invalid receive counter for {interface}: {error}"))?;
            let transmitted_bytes = counters[8]
                .parse()
                .map_err(|error| format!("invalid transmit counter for {interface}: {error}"))?;
            Ok(NetworkSnapshot {
                interface: interface.to_owned(),
                received_bytes,
                transmitted_bytes,
            })
        })
        .collect()
}

fn format_rate(bytes_per_second: f64) -> String {
    let units = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut value = bytes_per_second.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

fn format_bytes(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

fn truncate_interface(interface: &str) -> &str {
    let mut end = interface.len().min(14);
    while !interface.is_char_boundary(end) {
        end -= 1;
    }
    &interface[..end]
}

#[cfg(test)]
mod tests {
    use super::{format_rate, parse_default_route_interface, parse_network_counters};

    #[test]
    fn reads_counters_for_non_loopback_interfaces() {
        let contents = "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\n    lo: 12 1 0 0 0 0 0 0 24 2 0 0 0 0 0 0\n enp2s0: 12345 10 0 0 0 0 0 0 67890 20 0 0 0 0 0 0\n";
        let counters = parse_network_counters(contents).expect("valid counters");
        assert_eq!(counters.len(), 1);
        assert_eq!(counters[0].interface, "enp2s0");
        assert_eq!(counters[0].received_bytes, 12345);
        assert_eq!(counters[0].transmitted_bytes, 67890);
    }

    #[test]
    fn selects_only_a_valid_default_route() {
        let routes = "Iface Destination Gateway Flags RefCnt Use Metric Mask\neth0 00000000 0101A8C0 0003 0 0 100 00000000\nwlan0 00000000 0101A8C0 0001 0 0 200 00000000\n";
        assert_eq!(
            parse_default_route_interface(routes).as_deref(),
            Some("eth0")
        );
    }

    #[test]
    fn formats_rates_with_unit_changes() {
        assert_eq!(format_rate(512.0), "512 B/s");
        assert_eq!(format_rate(1536.0), "1.5 KB/s");
    }
}
