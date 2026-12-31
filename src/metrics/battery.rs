#[derive(Debug, Clone)]
pub struct BatteryInfo {
    pub name: String,
    pub status: String,
    pub capacity_percent: Option<f32>,
    pub health_percent: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct BatteryMetrics {
    pub batteries: Vec<BatteryInfo>,
}

impl BatteryMetrics {
    pub fn new() -> Self {
        let mut metrics = Self {
            batteries: Vec::new(),
        };
        metrics.update();
        metrics
    }

    pub fn update(&mut self) {
        self.batteries = read_batteries();
    }
}

#[cfg(target_os = "linux")]
fn read_batteries() -> Vec<BatteryInfo> {
    read_batteries_in(std::path::Path::new("/sys/class/power_supply"))
}

#[cfg(target_os = "macos")]
fn read_batteries() -> Vec<BatteryInfo> {
    let Ok(out) = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "batt"])
        .output()
    else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    parse_pmset(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .collect()
}

#[cfg(any(target_os = "macos", test))]
fn parse_pmset(text: &str) -> Option<BatteryInfo> {
    let line = text.lines().find(|line| line.contains("InternalBattery"))?;
    let (head, tail) = line.split_once('%')?;
    let pct = head.split_whitespace().next_back()?.parse::<u8>().ok()?;
    if pct > 100 || line.contains("present: false") {
        return None;
    }
    let state = tail
        .split(';')
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    Some(BatteryInfo {
        name: "Internal battery".into(),
        capacity_percent: Some(pct as f32),
        health_percent: None,
        status: match state.as_str() {
            "charging" | "finishing charge" => "Charging",
            "discharging" => "Discharging",
            "charged" => "Full",
            "not charging" | "ac attached" => "Not charging",
            _ => "Unknown",
        }
        .into(),
    })
}

#[cfg(target_os = "windows")]
fn read_batteries() -> Vec<BatteryInfo> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: the API takes one writable SYSTEM_POWER_STATUS for this call.
    if unsafe { GetSystemPowerStatus(&mut power) } == 0 {
        return vec![];
    }
    windows_power(
        power.BatteryFlag,
        power.BatteryLifePercent,
        power.ACLineStatus,
    )
    .into_iter()
    .collect()
}

#[cfg(any(target_os = "windows", test))]
fn windows_power(flags: u8, pct: u8, ac: u8) -> Option<BatteryInfo> {
    if flags == 255 || flags & 128 != 0 || pct > 100 {
        return None;
    }
    let status = if flags & 8 != 0 {
        "Charging"
    } else if ac == 0 {
        "Discharging"
    } else if ac == 1 && pct == 100 {
        "Full"
    } else if ac == 1 {
        "Not charging"
    } else {
        "Unknown"
    };
    Some(BatteryInfo {
        name: "System battery".into(),
        capacity_percent: Some(pct as f32),
        health_percent: None,
        status: status.into(),
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_batteries() -> Vec<BatteryInfo> {
    vec![]
}

#[cfg(test)]
mod portable_tests {
    use super::*;
    #[test]
    fn absent_or_unknown_batteries_stay_unavailable() {
        assert!(parse_pmset("Now drawing from 'AC Power'").is_none());
        assert!(parse_pmset("-InternalBattery-0  101%; charging;").is_none());
        let battery=parse_pmset("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)  59%; discharging; 4:22 remaining present: true").unwrap();
        assert_eq!(
            (battery.capacity_percent, battery.status.as_str()),
            (Some(59.), "Discharging")
        );
        assert_eq!(
            parse_pmset("-InternalBattery-0  80%; not charging;")
                .unwrap()
                .status,
            "Not charging"
        );
        for flags in [128, 255] {
            assert!(windows_power(flags, 87, 1).is_none());
        }
        assert!(windows_power(1, 255, 0).is_none());
        assert_eq!(windows_power(8, 65, 1).unwrap().status, "Charging");
        assert_eq!(windows_power(1, 80, 0).unwrap().status, "Discharging");
    }
}

#[cfg(target_os = "linux")]
fn read_batteries_in(root: &std::path::Path) -> Vec<BatteryInfo> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };

    let mut batteries = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let power_type = read_trimmed(path.join("type"));
        if power_type.as_deref() != Some("Battery")
            || read_trimmed(path.join("scope")).as_deref() == Some("Device")
            || read_trimmed(path.join("present")).as_deref() == Some("0")
        {
            continue;
        }

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "Battery".to_string());
        let capacity_percent = read_number(path.join("capacity"))
            .filter(|v| *v <= 100)
            .map(|value| value as f32);
        let status = read_trimmed(path.join("status")).unwrap_or_else(|| "Unknown".to_string());
        let health_percent = battery_health_percent(&path);

        batteries.push(BatteryInfo {
            name,
            status,
            capacity_percent,
            health_percent,
        });
    }

    batteries
}

#[cfg(target_os = "linux")]
fn battery_health_percent(path: &std::path::Path) -> Option<f32> {
    let full =
        read_number(path.join("energy_full")).or_else(|| read_number(path.join("charge_full")))?;
    let design = read_number(path.join("energy_full_design"))
        .or_else(|| read_number(path.join("charge_full_design")))?;

    if design == 0 {
        None
    } else {
        Some((full as f32 / design as f32) * 100.0)
    }
}

#[cfg(target_os = "linux")]
fn read_number(path: std::path::PathBuf) -> Option<u64> {
    read_trimmed(path)?.parse().ok()
}

#[cfg(target_os = "linux")]
fn read_trimmed(path: std::path::PathBuf) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use std::fs;

    use super::read_batteries_in;

    #[test]
    fn reads_linux_power_supply_battery_fixture() {
        let dir = std::env::temp_dir().join(format!(
            "rust_top_battery_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        let bat = dir.join("BAT0");
        fs::create_dir_all(&bat).expect("fixture directory");
        fs::write(bat.join("type"), "Battery\n").expect("type");
        fs::write(bat.join("capacity"), "87\n").expect("capacity");
        fs::write(bat.join("status"), "Charging\n").expect("status");
        fs::write(bat.join("energy_full"), "8700\n").expect("full");
        fs::write(bat.join("energy_full_design"), "10000\n").expect("design");

        let batteries = read_batteries_in(&dir);

        assert_eq!(batteries.len(), 1);
        assert_eq!(batteries[0].name, "BAT0");
        assert_eq!(batteries[0].status, "Charging");
        assert_eq!(batteries[0].capacity_percent, Some(87.0));
        assert_eq!(batteries[0].health_percent, Some(87.0));

        let _ = fs::remove_dir_all(dir);
    }
}
