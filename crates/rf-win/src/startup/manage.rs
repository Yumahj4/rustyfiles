//! The entries the user may turn on or off from Settings.
//!
//! Task Manager and Settings keep the choice in `Explorer\\StartupApproved`. For entries that live in the machine-wide `Run` key
//! or the common Startup folder, Windows overlays a per-user value from HKCU; writing there changes this user's choice without
//! asking for administrator rights or changing other accounts.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_BINARY, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::PCWSTR;

use super::model::{Approval, Source, StartupEntry};
use crate::wide::wide;

const APPROVED_BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Whether this entry has a Task Manager-style per-user on/off switch.
pub fn can_change(entry: &StartupEntry) -> bool {
    matches!(
        entry.source,
        Source::RunMachine | Source::RunMachine32 | Source::RunUser | Source::StartupFolderUser | Source::StartupFolderCommon
    ) && entry.approval != Approval::Unknown
}

/// Writes the current user's StartupApproved choice. No startup command or shortcut is changed.
///
/// Machine-wide entries also use this user's HKCU override, matching how Task Manager keeps a per-user choice. Entries with an
/// unknown approval format are refused rather than overwritten.
pub fn set_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
    if !can_change(entry) {
        return Err("this startup entry cannot be changed here".into());
    }
    if entry.name.is_empty() || entry.name.contains('\0') {
        return Err("the startup entry has no valid name".into());
    }
    let Some(subkey) = entry.source.approval_subkey() else {
        return Err("this startup source has no approval key".into());
    };

    let key_path = wide(&format!(r"{APPROVED_BASE}\{subkey}"));
    let value_name = wide(&entry.name);
    let mut key = HKEY::default();
    // SAFETY: `key_path` is NUL-terminated and lives through the call; this only creates/opens a per-user StartupApproved key.
    let created = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_path.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if created != ERROR_SUCCESS {
        return Err(format!("opening the startup approval key failed ({})", created.0));
    }

    let bytes = super::approved::encode(enabled, now_filetime());
    // SAFETY: the name and 12-byte binary value live through the call; `key` was opened for KEY_SET_VALUE and is closed below.
    let stored = unsafe { RegSetValueExW(key, PCWSTR(value_name.as_ptr()), None, REG_BINARY, Some(&bytes)) };
    // SAFETY: `key` was returned by RegCreateKeyExW above.
    unsafe { let _ = RegCloseKey(key); }
    if stored == ERROR_SUCCESS { Ok(()) } else { Err(format!("saving the startup choice failed ({})", stored.0)) }
}

fn now_filetime() -> u64 {
    // SAFETY: reading the system clock has no pointers or side effects.
    let time = unsafe { GetSystemTimeAsFileTime() };
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::model::{Presence, Running, ShortcutState};

    fn entry(source: Source, approval: Approval) -> StartupEntry {
        StartupEntry {
            source,
            ordinal: 1,
            name: "app".into(),
            command: "app.exe".into(),
            expanded: "app.exe".into(),
            program: "app.exe".into(),
            args: String::new(),
            working_dir: String::new(),
            show: None,
            file_path: None,
            runonce: None,
            shortcut: ShortcutState::NotShortcut,
            run_as_admin: false,
            approval,
            presence: Presence::Found,
            running: Running::NotChecked,
        }
    }

    #[test]
    fn only_task_manager_style_entries_with_known_states_can_be_changed() {
        for source in [Source::RunMachine, Source::RunMachine32, Source::RunUser, Source::StartupFolderUser, Source::StartupFolderCommon] {
            assert!(can_change(&entry(source, Approval::NoRecord)), "{source:?}");
            assert!(can_change(&entry(source, Approval::Disabled { since: None })), "{source:?}");
            assert!(!can_change(&entry(source, Approval::Unknown)), "{source:?}");
        }
        for source in [
            Source::PolicyRunMachine,
            Source::PolicyRunMachine32,
            Source::PolicyRunUser,
            Source::RunOnceMachine,
            Source::RunOnceMachine32,
            Source::RunOnceUser,
        ] {
            assert!(!can_change(&entry(source, Approval::NotApplicable)), "{source:?}");
        }
    }
}
