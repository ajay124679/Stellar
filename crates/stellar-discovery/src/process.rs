//! Process enumeration behind a small trait so discovery logic can be tested
//! without a real Steam install.

use std::path::{Path, PathBuf};

/// A minimal, OS-neutral view of a running process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    /// Process name as reported by the OS (may be truncated on Linux).
    pub name: String,
    /// Command line. May be a single collapsed string on Linux for Chromium helpers.
    pub cmd: Vec<String>,
    /// Executable path, when the OS lets us read it.
    pub exe: Option<PathBuf>,
}

impl ProcessInfo {
    /// Lower-cased executable stem used for name matching: prefers the exe
    /// path, then argv[0], then the reported name. `.exe` is stripped.
    pub fn stem(&self) -> String {
        let from_path = |p: &Path| {
            p.file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
        };
        let raw = self
            .exe
            .as_deref()
            .and_then(from_path)
            .or_else(|| {
                // argv[0] up to the first space-separated flag
                let first = self.cmd.first()?;
                let head = first.split(" -").next().unwrap_or(first);
                from_path(Path::new(head.trim()))
            })
            .unwrap_or_else(|| self.name.clone());
        let lower = raw.to_ascii_lowercase();
        lower
            .strip_suffix(".exe")
            .map(str::to_owned)
            .unwrap_or(lower)
    }
}

/// Anything that can list processes.
pub trait ProcessSource: Send + Sync {
    fn processes(&self) -> Vec<ProcessInfo>;

    /// The processes that might be one of `names` (lower-case stems). May
    /// return others as well; only a source that can tell cheaply narrows
    /// the list.
    fn candidates(&self, names: &[String]) -> Vec<ProcessInfo> {
        let _ = names;
        self.processes()
    }
}

/// Could a process the OS calls `name` be `wanted`? Generous, because the
/// OS may cut names short or name a process after its thread: the first few
/// letters are enough.
fn might_be(name: &str, wanted: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let head: String = wanted
        .trim_end_matches('*')
        .to_ascii_lowercase()
        .chars()
        .take(5)
        .collect();
    name.is_empty() || name.contains(&head)
}

/// Real process table via `sysinfo`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcesses;

impl SystemProcesses {
    fn read(names: Option<&[String]>) -> Vec<ProcessInfo> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

        let full = ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_exe(UpdateKind::Always);
        let mut sys = System::new();
        let mut keep: Option<Vec<Pid>> = None;
        match names {
            None => {
                sys.refresh_processes_specifics(ProcessesToUpdate::All, true, full);
            }
            // Names first: opening every process to read its command line is
            // the slow part, and this runs every second while Steam is closed.
            Some(names) => {
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing().without_tasks(),
                );
                let pids: Vec<Pid> = sys
                    .processes()
                    .iter()
                    .filter(|(_, p)| {
                        let name = p.name().to_string_lossy();
                        names.iter().any(|w| might_be(&name, w))
                    })
                    .map(|(pid, _)| *pid)
                    .collect();
                if pids.is_empty() {
                    return Vec::new();
                }
                sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, full);
                keep = Some(pids);
            }
        }
        sys.processes()
            .iter()
            .filter(|(pid, _)| keep.as_ref().is_none_or(|k| k.contains(pid)))
            .map(|(_, p)| p)
            .map(|p| ProcessInfo {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cmd: p
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect(),
                exe: p.exe().map(Path::to_path_buf),
            })
            .collect()
    }
}

impl ProcessSource for SystemProcesses {
    fn processes(&self) -> Vec<ProcessInfo> {
        Self::read(None)
    }

    fn candidates(&self, names: &[String]) -> Vec<ProcessInfo> {
        Self::read(Some(names))
    }
}

/// A fixed list of processes; used by tests and by `--simulate` diagnostics.
#[derive(Debug, Default, Clone)]
pub struct StaticProcesses(pub Vec<ProcessInfo>);

impl ProcessSource for StaticProcesses {
    fn processes(&self) -> Vec<ProcessInfo> {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, cmd: &[&str], exe: Option<&str>) -> ProcessInfo {
        ProcessInfo {
            pid: 1,
            name: name.into(),
            cmd: cmd.iter().map(|s| (*s).to_owned()).collect(),
            exe: exe.map(PathBuf::from),
        }
    }

    #[test]
    fn stem_prefers_exe_and_strips_suffix() {
        let proc_ = p(
            "steamwebhelper.",
            &[],
            Some(r"C:/Steam/bin/cef/steamwebhelper.exe"),
        );
        assert_eq!(proc_.stem(), "steamwebhelper");
    }

    #[test]
    fn stem_from_collapsed_argv() {
        let proc_ = p(
            "steamwebhelp",
            &["/opt/steam/ubuntu12_64/steamwebhelper -lang=en --type=gpu"],
            None,
        );
        assert_eq!(proc_.stem(), "steamwebhelper");
    }

    #[test]
    fn stem_falls_back_to_name() {
        assert_eq!(p("Steam", &[], None).stem(), "steam");
    }

    #[test]
    fn narrowed_list_keeps_the_details_of_what_it_finds() {
        let me = std::process::id();
        let all = SystemProcesses.processes();
        let mine = all.iter().find(|p| p.pid == me).unwrap();
        let found = SystemProcesses.candidates(&[mine.name.to_ascii_lowercase()]);
        assert_eq!(found.iter().find(|p| p.pid == me), Some(mine));
        assert!(
            SystemProcesses
                .candidates(&["no-such-program".into()])
                .is_empty()
        );
    }

    #[test]
    fn short_and_cut_off_names_still_count() {
        assert!(might_be("steam.exe", "steam"));
        assert!(might_be("steamwebhelp", "steamwebhelper"));
        assert!(might_be("Steam Helper (GPU)", "steam helper*"));
        assert!(might_be("", "steam"));
        assert!(!might_be("explorer.exe", "steam"));
    }

    #[test]
    fn system_source_lists_self() {
        let me = std::process::id();
        assert!(SystemProcesses.processes().iter().any(|p| p.pid == me));
    }
}
