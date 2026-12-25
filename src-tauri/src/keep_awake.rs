//! Stops the computer from sleeping on its own while agents work, or while the phone may need it. The screen can still
//! turn off, except on COSMIC, whose only request for this covers the screen too. Nothing outlives Lume: the system
//! drops every request when the process ends.
use std::time::{Duration, Instant};

use crate::{domain::Preferences, state::AppState};

/// "working": while an agent of this computer works. "remote": also the whole time phone access is on.
pub const MODES: [&str; 3] = ["off", "working", "remote"];

const CHECK_EVERY: Duration = Duration::from_secs(10);
/// Work often goes on a moment later (a queued prompt, the next step of a workflow).
const GRACE: Duration = Duration::from_secs(120);

fn wanted(preferences: &Preferences, worked_recently: bool, on_battery: impl FnOnce() -> bool) -> bool {
    let needed = match preferences.keep_awake.as_str() {
        "working" => worked_recently,
        "remote" => {
            worked_recently || preferences.mobile_relay_enabled || preferences.mobile_gateway_enabled
        }
        _ => false,
    };
    needed && (preferences.keep_awake_on_battery || !on_battery())
}

pub fn start(state: AppState) {
    let spawned = std::thread::Builder::new()
        .name("lume-keep-awake".into())
        .spawn(move || {
            let mut held = None;
            let mut last_work: Option<Instant> = None;
            let mut reported = false;
            loop {
                if state.local_agent_working() {
                    last_work = Some(Instant::now());
                }
                let recently = last_work.is_some_and(|at| at.elapsed() < GRACE);
                if let Ok(preferences) = state.preferences() {
                    if !wanted(&preferences, recently, system::on_battery) {
                        held = None;
                    } else if held.is_none() {
                        match system::Awake::hold() {
                            Ok(awake) => {
                                held = Some(awake);
                                reported = false;
                            }
                            Err(error) if !reported => {
                                eprintln!("Lume could not keep the computer awake: {error}");
                                reported = true;
                            }
                            Err(_) => {}
                        }
                    }
                }
                std::thread::sleep(CHECK_EVERY);
            }
        });
    if let Err(error) = spawned {
        eprintln!("Could not start the keep awake thread: {error}");
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::path::Path;

    use gtk::gio::{self, prelude::*};
    use gtk::glib::{Variant, VariantTy};

    const WHO: &str = "Lume";
    const WHY: &str = "Agents are working";
    const TIMEOUT_MS: i32 = 5_000;

    /// A desktop's own service that holds automatic sleep back; `end` takes the number that `start` answered.
    struct Service {
        name: &'static str,
        path: &'static str,
        interface: &'static str,
        start: &'static str,
        end: &'static str,
    }

    const COSMIC: Service = Service {
        name: "org.freedesktop.ScreenSaver",
        path: "/org/freedesktop/ScreenSaver",
        interface: "org.freedesktop.ScreenSaver",
        start: "Inhibit",
        end: "UnInhibit",
    };
    const GNOME: Service = Service {
        name: "org.gnome.SessionManager",
        path: "/org/gnome/SessionManager",
        interface: "org.gnome.SessionManager",
        start: "Inhibit",
        end: "Uninhibit",
    };
    const OTHERS: Service = Service {
        name: "org.freedesktop.PowerManagement",
        path: "/org/freedesktop/PowerManagement/Inhibit",
        interface: "org.freedesktop.PowerManagement.Inhibit",
        start: "Inhibit",
        end: "UnInhibit",
    };

    fn service_of(desktop: &str) -> &'static Service {
        let desktop = desktop.to_ascii_uppercase();
        if desktop.contains("COSMIC") {
            &COSMIC
        } else if desktop.contains("GNOME") || desktop.contains("UNITY") {
            &GNOME
        } else {
            &OTHERS
        }
    }

    pub struct Awake {
        /// logind lets go when this closes.
        _login: Option<OwnedFd>,
        desktop: Option<(gio::DBusConnection, &'static Service, u32)>,
    }

    impl Awake {
        pub fn hold() -> Result<Self, String> {
            let login = hold_login();
            let desktop = hold_desktop();
            if let (Err(login), Err(desktop)) = (&login, &desktop) {
                return Err(format!("{desktop}; {login}"));
            }
            Ok(Self {
                _login: login.ok(),
                desktop: desktop.ok(),
            })
        }
    }

    impl Drop for Awake {
        fn drop(&mut self) {
            if let Some((bus, service, cookie)) = self.desktop.take() {
                let _ = call(&bus, service, service.end, &(cookie,).to_variant(), None);
            }
        }
    }

    fn call(
        bus: &gio::DBusConnection,
        service: &Service,
        method: &str,
        parameters: &Variant,
        reply: Option<&VariantTy>,
    ) -> Result<Variant, String> {
        bus.call_sync(
            Some(service.name),
            service.path,
            service.interface,
            method,
            Some(parameters),
            reply,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .map_err(|error| error.to_string())
    }

    fn hold_desktop() -> Result<(gio::DBusConnection, &'static Service, u32), String> {
        let service = service_of(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default());
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map_err(|error| error.to_string())?;
        // GNOME also takes a window and what to hold back: 4 is sleeping, and leaves the screen alone.
        let parameters = if std::ptr::eq(service, &GNOME) {
            (WHO, 0u32, WHY, 4u32).to_variant()
        } else {
            (WHO, WHY).to_variant()
        };
        let reply = call(&bus, service, service.start, &parameters, VariantTy::new("(u)").ok())?;
        let (cookie,) = reply.get::<(u32,)>().ok_or("unexpected answer")?;
        Ok((bus, service, cookie))
    }

    /// Only "idle": holding "sleep" would also refuse a person who asks the computer to suspend.
    fn hold_login() -> Result<OwnedFd, String> {
        let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
            .map_err(|error| error.to_string())?;
        let (_, files) = bus
            .call_with_unix_fd_list_sync(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "Inhibit",
                Some(&("idle", WHO, WHY, "block").to_variant()),
                VariantTy::new("(h)").ok(),
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::UnixFDList::NONE,
                gio::Cancellable::NONE,
            )
            .map_err(|error| error.to_string())?;
        let file = files.get(0).map_err(|error| error.to_string())?;
        // SAFETY: `get` hands over a duplicate that belongs to the caller.
        Ok(unsafe { OwnedFd::from_raw_fd(file) })
    }

    pub fn on_battery() -> bool {
        on_battery_in(Path::new("/sys/class/power_supply"))
    }

    /// True when a battery of the computer itself is draining and no charger is connected.
    fn on_battery_in(directory: &Path) -> bool {
        let Ok(supplies) = std::fs::read_dir(directory) else {
            return false;
        };
        let mut draining = false;
        for supply in supplies.flatten() {
            let read = |name: &str| {
                std::fs::read_to_string(supply.path().join(name))
                    .map(|value| value.trim().to_string())
                    .unwrap_or_default()
            };
            // The battery of a mouse or a headset.
            if read("scope") == "Device" {
                continue;
            }
            if read("type") == "Battery" {
                draining |= read("status") == "Discharging";
            } else if read("online") == "1" {
                return false;
            }
        }
        draining
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn each_desktop_is_asked_through_its_own_service() {
            assert_eq!(service_of("COSMIC").name, COSMIC.name);
            assert_eq!(service_of("pop:GNOME").name, GNOME.name);
            assert_eq!(service_of("KDE").name, OTHERS.name);
            assert_eq!(service_of("").name, OTHERS.name);
        }

        #[test]
        fn only_the_computers_own_battery_counts() {
            let root = std::env::temp_dir().join(format!("lume-power-{}", std::process::id()));
            let supply = |name: &str, files: &[(&str, &str)]| {
                std::fs::create_dir_all(root.join(name)).unwrap();
                for (file, value) in files {
                    std::fs::write(root.join(name).join(file), format!("{value}\n")).unwrap();
                }
            };
            assert!(!on_battery_in(&root), "a desktop computer has no supplies");
            supply("mouse", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging")]);
            assert!(!on_battery_in(&root));
            supply("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
            supply("AC", &[("type", "Mains"), ("online", "0")]);
            assert!(on_battery_in(&root));
            supply("AC", &[("online", "1")]);
            assert!(!on_battery_in(&root));
            std::fs::remove_dir_all(root).unwrap();
        }

        /// Asks the real desktop and lets go; run by hand: cargo test --lib keep_awake -- --ignored --nocapture
        #[test]
        #[ignore]
        fn the_desktop_accepts_the_request() {
            let awake = Awake::hold().unwrap();
            println!("desktop: {}, logind: {}", awake.desktop.is_some(), awake._login.is_some());
            let list = || {
                let output = std::process::Command::new("systemd-inhibit").args(["--list", "--no-pager"]).output();
                String::from_utf8_lossy(&output.unwrap().stdout).contains(WHY)
            };
            assert!(awake.desktop.is_some() && list());
            drop(awake);
            assert!(!list());
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::process::{Child, Command, Stdio};

    pub struct Awake(Child);

    impl Awake {
        /// `-i` holds back only idle sleep, and `-w` ends it with Lume.
        pub fn hold() -> Result<Self, String> {
            Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(Self)
                .map_err(|error| error.to_string())
        }
    }

    impl Drop for Awake {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn on_battery() -> bool {
        Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("'Battery Power'"))
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::System::Power::{
        GetSystemPowerStatus, SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
        SYSTEM_POWER_STATUS,
    };

    /// Belongs to the thread that asked, so it has to stay on it.
    pub struct Awake(std::marker::PhantomData<*const ()>);

    impl Awake {
        pub fn hold() -> Result<Self, String> {
            // SAFETY: takes flags only.
            if unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) } == 0 {
                return Err("Windows refused the request".into());
            }
            Ok(Self(std::marker::PhantomData))
        }
    }

    impl Drop for Awake {
        fn drop(&mut self) {
            // SAFETY: takes flags only.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
    }

    pub fn on_battery() -> bool {
        // SAFETY: a plain struct that the call fills in.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        unsafe { GetSystemPowerStatus(&mut status) != 0 && status.ACLineStatus == 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_stays_awake_only_when_asked_to() {
        let mut preferences = Preferences::default();
        assert!(!wanted(&preferences, true, || false), "off until the person turns it on");
        preferences.mobile_relay_enabled = true;
        preferences.keep_awake = "working".into();
        assert!(wanted(&preferences, true, || false));
        assert!(!wanted(&preferences, false, || false), "phone access alone is not enough");
        assert!(!wanted(&preferences, true, || true), "the battery is spared");
        preferences.keep_awake_on_battery = true;
        assert!(wanted(&preferences, true, || true));
        preferences.keep_awake = "remote".into();
        assert!(wanted(&preferences, false, || false));
        preferences.mobile_relay_enabled = false;
        assert!(!wanted(&preferences, false, || false));
    }
}
