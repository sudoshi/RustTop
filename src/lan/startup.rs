//! Install per-account login settings only on an explicit user action.
//! A login hook still checks the enabled flag, so Stop always survives reboot.
use super::*;
#[cfg(unix)]
use std::{fs, io::Write, path::PathBuf};
use std::{path::Path, sync::atomic::AtomicBool};

pub fn serve(profile: Profile, gpu_allowed: bool) -> Result<()> {
    if profile.read()?.tray {
        return tray::serve(profile, gpu_allowed);
    }
    agent::serve(&profile, &AtomicBool::new(false), gpu_allowed)
}

pub fn login(profile: &Profile, enable: bool) -> Result<()> {
    if !profile.default_location() {
        return Err("Use the default configuration for sign-in startup".into());
    }
    let _control = profile.lease("control")?.ok_or("Agent settings are busy")?;
    let state = profile.read()?;
    if enable && (!state.enabled || !state.background) {
        return Err("Start background sharing before enabling sign-in".into());
    }
    let exe = std::env::current_exe().map_err(io)?;
    install(&exe, enable)?;
    profile
        .change(|s| {
            s.login = enable;
            Ok(())
        })
        .inspect_err(|_| {
            let _ = install(&exe, state.login);
        })
}

#[cfg(unix)]
fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "Missing home directory".into())
}

#[cfg(unix)]
fn manage(path: &Path, body: &str, marker: &str, enable: bool) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m)
            if m.is_file()
                && m.len() < 16384
                && fs::read_to_string(path).map_err(io)?.contains(marker) => {}
        Ok(_) => return Err("Another file occupies the RustTop login path".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !enable {
                return Ok(());
            }
        }
        Err(e) => return Err(io(e)),
    }
    if !enable {
        return fs::remove_file(path).map_err(io);
    }
    let parent = path.parent().ok_or("Invalid sign-in path")?;
    fs::create_dir_all(parent).map_err(io)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
    file.write_all(body.as_bytes()).map_err(io)?;
    file.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn install(exe: &Path, enable: bool) -> Result<()> {
    let path = home()?.join("Library/LaunchAgents/io.github.sudoshi.RustTop.Agent.plist");
    let exe = exe
        .to_str()
        .ok_or("App path is not valid text")?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if exe.contains("/AppTranslocation/") || exe.starts_with("/Volumes/") {
        return Err("Move RustTop into Applications first".into());
    }
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>io.github.sudoshi.RustTop.Agent</string>
<key>ProgramArguments</key><array><string>{exe}</string><string>agent</string><string>login</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Background</string>
</dict></plist>
"#
    );
    manage(
        &path,
        &body,
        "<string>io.github.sudoshi.RustTop.Agent</string>",
        enable,
    )
}
#[cfg(target_os = "linux")]
fn install(exe: &Path, enable: bool) -> Result<()> {
    let parent = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(home()?.join(".config"));
    let path = parent.join("systemd/user/rusttop-agent.service");
    let exe = exe
        .to_str()
        .filter(|p| !p.chars().any(char::is_control))
        .ok_or("Invalid application path")?
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    let marker = "# RustTop user agent";
    let unit=format!("{marker}\n[Unit]\nDescription=RustTop read-only LAN monitor\n[Service]\nExecStart=\"{exe}\" agent login\nNoNewPrivileges=yes\nRestart=on-failure\nRestartSec=10\n[Install]\nWantedBy=default.target\n");
    let ctl = |action: &str| -> Result<()> {
        let mut cmd = std::process::Command::new("systemctl");
        cmd.args(["--user", action]);
        if action != "daemon-reload" {
            cmd.arg("rusttop-agent.service");
        }
        if !cmd.output().map_err(io)?.status.success() {
            return Err(format!("Could not {action} the systemd user service"));
        }
        Ok(())
    };
    if enable {
        let previous = if path.is_file() && fs::metadata(&path).map_err(io)?.len() < 16384 {
            Some(fs::read_to_string(&path).map_err(io)?)
        } else {
            None
        };
        manage(&path, &unit, marker, true)?;
        ctl("daemon-reload")
            .and_then(|_| ctl("enable"))
            .inspect_err(|_| {
                if let Some(old) = previous {
                    let _ = manage(&path, &old, marker, true);
                } else {
                    let _ = manage(&path, &unit, marker, false);
                }
                let _ = ctl("daemon-reload");
            })
    } else {
        if path.exists() {
            ctl("disable")?;
        }
        manage(&path, &unit, marker, false)
    }
}
#[cfg(windows)]
fn install(exe: &Path, enable: bool) -> Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let (run, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(io)?;
    let name = "RustTop LAN";
    if enable {
        run.set_value(name, &format!("\"{}\" agent login", exe.display()))
            .map_err(io)
    } else {
        match run.delete_value(name) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        }
    }
}
