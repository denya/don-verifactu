//! What differs between macOS, Linux and Windows about folders, files and running a command.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The home folder of the person.
pub(crate) fn user_home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where an installation lives when `VERIFACTU_HOME` does not say. On Windows it is not under `AppData`: a program installed
/// as a package (a Store app) sees its own copy of that folder, and two copies would be two chains.
pub(crate) fn default_home(user: &Path) -> PathBuf {
    let place = if cfg!(target_os = "macos") {
        "Library/Application Support/verifactu"
    } else if cfg!(windows) {
        ".verifactu"
    } else {
        ".local/share/verifactu"
    };
    user.join(place)
}

/// Makes the name of a new file in this folder survive a power cut. Windows gives no way to flush a folder.
pub(crate) fn sync_dir(dir: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    fs::File::open(dir)?.sync_all()
}

/// A file name for an invoice number. «/» cannot be part of a file name anywhere; `~` is never part of a number. Windows also
/// keeps a few names for its devices.
pub(crate) fn file_name(number: &str) -> String {
    let name = number.replace('/', "~");
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit() && b != b'0'))
    };
    if cfg!(windows) && (["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")) {
        format!("~{name}")
    } else {
        name
    }
}

/// Runs the command that the person wrote, with the shell of this system.
pub(crate) fn shell(command: &str) -> std::io::Result<Output> {
    #[cfg(windows)]
    let mut shell = {
        use std::os::windows::process::CommandExt as _;
        let mut shell = Command::new("cmd.exe");
        // One piece: a space before the closing quote would end up in what «echo» prints.
        shell.raw_arg(format!("/D /S /C \"{command}\""));
        shell
    };
    #[cfg(not(windows))]
    let mut shell = {
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", command]);
        shell
    };
    shell.stderr(Stdio::null()).output()
}

/// A program of this name in the folders of `PATH`.
#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn find(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(program)).find(|file| file.is_file())
}

/// Bytes written as hexadecimal digits: how a secret or a path travels through a tool that only takes text.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().flat_map(|b| [b >> 4, b & 15]).filter_map(|n| char::from_digit(n.into(), 16)).collect()
}

/// Text from its hexadecimal digits, as the macOS Keychain item and the Windows windows give it.
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) fn from_hex(text: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = text
        .trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| std::str::from_utf8(pair).ok().filter(|p| p.len() == 2).and_then(|p| u8::from_str_radix(p, 16).ok()))
        .collect();
    String::from_utf8(bytes?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hexadecimal_goes_there_and_back() {
        assert_eq!(from_hex(&to_hex("contraseña «1»".as_bytes())).as_deref(), Some("contraseña «1»"));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn a_number_makes_a_file_name() {
        assert_eq!(file_name("A/2026/1"), "A~2026~1");
        assert_eq!(file_name("F2026-0001"), "F2026-0001");
        assert_eq!(file_name("COM1"), if cfg!(windows) { "~COM1" } else { "COM1" });
    }

    #[test]
    fn a_password_command_gives_exactly_what_it_prints() {
        let out = shell("echo clave 1").unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim_end_matches(['\r', '\n']), "clave 1");
    }
}
