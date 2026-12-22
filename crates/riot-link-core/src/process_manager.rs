use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::config::{AppPaths, Config};
use crate::error::{Result, RiotLinkError};

pub struct ProcessManager;

impl ProcessManager {
    /// Read the active Riot Client PID from Riot's official `lockfile`.
    /// Format: `<ProcessName>:<PID>:<Port>:<Password>:<Protocol>`
    pub fn get_riot_client_lockfile_pid(paths: &AppPaths) -> Option<u32> {
        let lockfile = paths.riot_client_lockfile();
        let content = fs::read_to_string(lockfile).ok()?;
        let parts: Vec<&str> = content.trim().split(':').collect();
        if parts.len() >= 2 {
            parts[1].parse::<u32>().ok()
        } else {
            None
        }
    }

    /// Passive check: returns `true` if Riot Client's official lockfile exists
    /// and points to an active Riot Client launcher process.
    pub fn is_riot_running(paths: &AppPaths) -> bool {
        let lockfile = paths.riot_client_lockfile();
        if !lockfile.is_file() {
            return false;
        }

        let Some(pid_u32) = Self::get_riot_client_lockfile_pid(paths) else {
            return false;
        };

        let mut sys = System::new();
        let pid = Pid::from_u32(pid_u32);
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing(),
        );

        if let Some(proc_info) = sys.process(pid) {
            let name = proc_info.name().to_string_lossy().to_lowercase();
            let is_riot = Config::RIOT_CLIENT_PROCESSES
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&name));
            if is_riot {
                return true;
            }
        }

        // Stale or recycled PID lockfile — clean up safely
        let _ = fs::remove_file(lockfile);
        false
    }

    /// Check if any protected Riot game (League of Legends, VALORANT) is currently running.
    pub fn get_running_games() -> Vec<String> {
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );

        let mut found = Vec::new();
        for proc_info in sys.processes().values() {
            let pname = proc_info.name().to_string_lossy();
            for (exe_name, display_name) in Config::GAME_PROCESS_NAMES {
                if pname.eq_ignore_ascii_case(exe_name) {
                    let disp = (*display_name).to_string();
                    if !found.contains(&disp) {
                        found.push(disp);
                    }
                }
            }
        }
        found
    }

    /// Close ONLY Riot Client launcher processes (`RiotClientServices.exe`, `RiotClientUx.exe`, etc.).
    /// NEVER terminates live game processes.
    pub fn close_riot_client_launcher(paths: &AppPaths, timeout: Duration) -> bool {
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );

        let mut target_pids = Vec::new();
        if let Some(lock_pid) = Self::get_riot_client_lockfile_pid(paths) {
            target_pids.push(Pid::from_u32(lock_pid));
        }

        for (pid, proc_info) in sys.processes() {
            let pname = proc_info.name().to_string_lossy();
            if Config::RIOT_CLIENT_PROCESSES
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&pname))
                && !target_pids.contains(pid)
            {
                target_pids.push(*pid);
            }
        }

        for pid in &target_pids {
            if let Some(proc_info) = sys.process(*pid) {
                proc_info.kill();
            }
        }

        let start = Instant::now();
        while start.elapsed() < timeout {
            thread::sleep(Duration::from_millis(150));
            sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&target_pids),
                true,
                ProcessRefreshKind::nothing(),
            );
            let any_alive = target_pids.iter().any(|pid| sys.process(*pid).is_some());
            if !any_alive {
                break;
            }
        }

        let _ = fs::remove_file(paths.riot_client_lockfile());
        !Self::is_riot_running(paths)
    }

    /// Launch the official Riot Client cleanly as a detached process.
    pub fn launch(executable_path: &Path) -> Result<()> {
        if !executable_path.is_file() {
            return Err(RiotLinkError::RiotClientNotFound(format!(
                " at {}",
                executable_path.display()
            )));
        }

        let mut cmd = Command::new(executable_path);
        if let Some(parent) = executable_path.parent() {
            cmd.current_dir(parent);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        }

        cmd.spawn()?;
        Ok(())
    }
}
