//! The program's own windows: a yes, a password, a file. An assistant that runs this program gets none of what is typed
//! there. macOS and Windows use their own dialogs; Linux uses zenity or kdialog when there is a screen.
//!
//! Every function answers `Ok(None)` when this system has no way to show a window.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::fail::{Class, Fail};

/// Set for what runs behind `verifactu mcp`: the terminal there belongs to the assistant, not to the person.
pub(crate) const WINDOWS_ONLY: &str = "VERIFACTU_WINDOWS_ONLY";

static ONLY_WINDOWS: AtomicBool = AtomicBool::new(false);

pub(crate) fn only_windows() {
    ONLY_WINDOWS.store(true, Ordering::Relaxed);
}

/// Whether the person can be asked in the terminal when there is no window.
pub(crate) fn may_use_terminal() -> bool {
    !ONLY_WINDOWS.load(Ordering::Relaxed) && std::env::var_os(WINDOWS_ONLY).is_none()
}

pub(crate) fn no_window(detail: &str) -> Fail {
    let message = format!(
        "no se puede abrir una ventana en este equipo ({detail}): ejecute este comando en un terminal de su propio ordenador, \
         fuera del entorno aislado del asistente"
    );
    Fail::new(Class::Setup, "no_window", message)
}

#[cfg(any(target_os = "macos", windows))]
fn cancelled() -> Fail {
    Fail::new(Class::Certificate, "cancelled", "la persona ha cerrado la ventana; no se ha cambiado nada")
}

/// What a test says instead of the person. A release build does not have this.
fn pretend(name: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

/// Asks a question whose yes is named `yes`; anything else, closing the window included, is a no.
pub(crate) fn confirm(question: &str, yes: &str) -> Result<Option<bool>, Fail> {
    if cfg!(test) {
        return Ok(None);
    }
    native::confirm(question, yes)
}

/// A password, typed hidden.
pub(crate) fn password(prompt: &str) -> Result<Option<String>, Fail> {
    if cfg!(test) {
        return Ok(None);
    }
    if let Some(said) = pretend("VERIFACTU_TEST_PASSWORD") {
        return Ok(Some(said));
    }
    native::password(prompt)
}

/// The system's file picker.
pub(crate) fn pick_file(prompt: &str) -> Result<Option<PathBuf>, Fail> {
    if cfg!(test) {
        return Ok(None);
    }
    if let Some(said) = pretend("VERIFACTU_TEST_FILE") {
        return Ok(Some(said.into()));
    }
    native::pick_file(prompt)
}

#[cfg(target_os = "macos")]
mod native {
    use std::path::PathBuf;
    use std::process::Command;

    use super::{Fail, cancelled, no_window};

    /// The texts travel as arguments, never as part of the script. `None`: the person pressed «Cancelar».
    fn run(body: &[&str], args: &[&str]) -> Result<Option<String>, Fail> {
        let script = ["on run argv", "activate"].iter().chain(body).chain(&["end run"]).flat_map(|line| ["-e", line]);
        let out = Command::new("/usr/bin/osascript").args(script).args(args).output()?;
        if out.status.success() {
            let said = String::from_utf8_lossy(&out.stdout);
            return Ok(Some(said.strip_suffix('\n').unwrap_or(&said).to_owned()));
        }
        let error = String::from_utf8_lossy(&out.stderr);
        if error.contains("(-128)") { Ok(None) } else { Err(no_window(error.trim())) }
    }

    pub(super) fn confirm(question: &str, yes: &str) -> Result<Option<bool>, Fail> {
        let body = [
            "set answer to display dialog (item 1 of argv) with title \"VERI*FACTU\" buttons {\"Cancelar\", item 2 of argv} \
             default button \"Cancelar\" cancel button \"Cancelar\" with icon caution giving up after 600",
            "if not gave up of answer then return button returned of answer",
        ];
        Ok(Some(run(&body, &[question, yes])?.is_some_and(|said| said == yes)))
    }

    pub(super) fn password(prompt: &str) -> Result<Option<String>, Fail> {
        let body = [
            "set answer to display dialog (item 1 of argv) with title \"VERI*FACTU\" default answer \"\" with hidden answer \
             giving up after 600",
            "if not gave up of answer then return \"=\" & text returned of answer",
        ];
        let said = run(&body, &[prompt])?.and_then(|said| said.strip_prefix('=').map(str::to_owned));
        said.map(Some).ok_or_else(cancelled)
    }

    pub(super) fn pick_file(prompt: &str) -> Result<Option<PathBuf>, Fail> {
        // No filter by kind: every file can be chosen, and a wrong one says so.
        let body = ["return POSIX path of (choose file with prompt (item 1 of argv))"];
        run(&body, &[prompt])?.map(|path| Some(path.into())).ok_or_else(cancelled)
    }
}

/// Windows Forms through `PowerShell`, which is part of Windows. Each script is one line without double quotes, and the text to
/// show travels in the environment, never as part of the script.
#[cfg(windows)]
mod native {
    use std::os::windows::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use super::{Fail, cancelled, no_window};
    use crate::system::from_hex;

    const FORMS: &str = "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Windows.Forms; \
                         $o = New-Object System.Windows.Forms.Form; $o.TopMost = $true; ";
    const CONFIRM: &str = "$r = [System.Windows.Forms.MessageBox]::Show($o, $env:VERIFACTU_TEXT, 'VERI*FACTU', 'YesNo', \
                           'Warning', 'Button2'); if ($r -eq 'Yes') { 'yes' } else { 'no' }";
    const PICK: &str = "$d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = $env:VERIFACTU_TEXT; \
                        $d.Filter = 'Certificado (*.p12;*.pfx)|*.p12;*.pfx|Todos|*.*'; if ($d.ShowDialog($o) -eq 'OK') { \
                        '=' + [BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($d.FileName)).Replace('-', '') }";
    const PASSWORD: &str = "$o.Text = 'VERI*FACTU'; $o.Width = 520; $o.Height = 230; $o.StartPosition = 'CenterScreen'; \
                            $l = New-Object System.Windows.Forms.Label; $l.Text = $env:VERIFACTU_TEXT; \
                            $l.SetBounds(12, 12, 480, 90); $t = New-Object System.Windows.Forms.TextBox; \
                            $t.UseSystemPasswordChar = $true; $t.SetBounds(12, 110, 480, 24); \
                            $b = New-Object System.Windows.Forms.Button; $b.Text = 'OK'; $b.DialogResult = 'OK'; \
                            $b.SetBounds(412, 145, 80, 28); $o.AcceptButton = $b; $o.Controls.AddRange(@($l, $t, $b)); \
                            $o.Add_Shown({ $o.Activate(); $t.Focus() }); if ($o.ShowDialog() -eq 'OK') { \
                            '=' + [BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($t.Text)).Replace('-', '') }";

    fn run(body: &str, text: &str) -> Result<String, Fail> {
        let shell = std::env::var_os("SystemRoot").map_or_else(
            || "powershell.exe".into(),
            |root| Path::new(&root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
        );
        let out = Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &format!("{FORMS}{body}")])
            .env("VERIFACTU_TEXT", text)
            .stdin(Stdio::null())
            // CREATE_NO_WINDOW: no console flashes behind the dialog.
            .creation_flags(0x0800_0000)
            .output()?;
        if !out.status.success() {
            return Err(no_window(String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn typed(said: &str) -> Result<String, Fail> {
        said.strip_prefix('=').and_then(from_hex).ok_or_else(cancelled)
    }

    pub(super) fn confirm(question: &str, yes: &str) -> Result<Option<bool>, Fail> {
        let question = format!("{question}\n\n«Sí» = {yes}");
        Ok(Some(run(CONFIRM, &question)? == "yes"))
    }

    pub(super) fn password(prompt: &str) -> Result<Option<String>, Fail> {
        typed(&run(PASSWORD, prompt)?).map(Some)
    }

    pub(super) fn pick_file(prompt: &str) -> Result<Option<PathBuf>, Fail> {
        typed(&run(PICK, prompt)?).map(|path| Some(path.into()))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use super::{Class, Fail, no_window};
    use crate::system::find;

    enum Tool {
        Zenity(PathBuf),
        Kdialog(PathBuf),
    }

    fn tool() -> Option<Tool> {
        let screen = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
        if !screen {
            return None;
        }
        find("zenity").map(Tool::Zenity).or_else(|| find("kdialog").map(Tool::Kdialog))
    }

    /// Exit 0 is an answer; 1 is «Cancelar», and 5 is zenity's time limit. Anything else means that no window was shown.
    fn run(program: &PathBuf, args: &[&str]) -> Result<Option<String>, Fail> {
        let out = Command::new(program).args(args).stdin(Stdio::null()).output()?;
        match out.status.code() {
            Some(0) => {
                let said = String::from_utf8_lossy(&out.stdout);
                Ok(Some(said.strip_suffix('\n').unwrap_or(&said).to_owned()))
            }
            Some(1 | 5) => Ok(None),
            _ => Err(no_window(String::from_utf8_lossy(&out.stderr).trim())),
        }
    }

    /// kdialog reads its text as rich text when it looks like it: a name must not be able to change what is shown.
    fn plain(text: &str) -> String {
        let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        format!("<qt>{}</qt>", escaped.replace('\n', "<br>"))
    }

    fn cancelled() -> Fail {
        Fail::new(Class::Certificate, "cancelled", "la persona ha cerrado la ventana; no se ha cambiado nada")
    }

    pub(super) fn confirm(question: &str, yes: &str) -> Result<Option<bool>, Fail> {
        let said = match tool() {
            None => return Ok(None),
            Some(Tool::Zenity(zenity)) => {
                let (ok, text) = (format!("--ok-label={yes}"), format!("--text={question}"));
                let args = ["--question", "--no-markup", "--default-cancel", "--title=VERI*FACTU", "--cancel-label=Cancelar"];
                let args: Vec<&str> = args.into_iter().chain(["--timeout=600", &ok, &text]).collect();
                run(&zenity, &args)?.is_some()
            }
            // A list with «Cancelar» already chosen: Enter alone says no.
            Some(Tool::Kdialog(kdialog)) => {
                let text = plain(question);
                let args = ["--title", "VERI*FACTU", "--radiolist", &text, "no", "Cancelar", "on", "yes", yes, "off"];
                run(&kdialog, &args)?.is_some_and(|said| said == "yes")
            }
        };
        Ok(Some(said))
    }

    pub(super) fn password(prompt: &str) -> Result<Option<String>, Fail> {
        let said = match tool() {
            None => return Ok(None),
            Some(Tool::Zenity(zenity)) => {
                let text = format!("--text={prompt}");
                run(&zenity, &["--entry", "--hide-text", "--title=VERI*FACTU", "--timeout=600", &text])?
            }
            Some(Tool::Kdialog(kdialog)) => run(&kdialog, &["--title", "VERI*FACTU", "--password", &plain(prompt)])?,
        };
        said.map(Some).ok_or_else(cancelled)
    }

    pub(super) fn pick_file(prompt: &str) -> Result<Option<PathBuf>, Fail> {
        let said = match tool() {
            None => return Ok(None),
            Some(Tool::Zenity(zenity)) => {
                let title = format!("--title={prompt}");
                let filters = ["--file-filter=Certificado (.p12, .pfx) | *.p12 *.pfx *.P12 *.PFX", "--file-filter=Todos | *"];
                run(&zenity, &["--file-selection", &title, filters[0], filters[1]])?
            }
            Some(Tool::Kdialog(kdialog)) => run(&kdialog, &["--title", prompt, "--getopenfilename", "."])?,
        };
        said.map(|path| Some(path.into())).ok_or_else(cancelled)
    }
}
