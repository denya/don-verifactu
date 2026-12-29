//! `verifactu connect`: puts `verifactu mcp` into the configuration of an assistant on this computer. Without `--write` it
//! only says what it would do. With it, the file as it was is kept beside it, and everything else in it stays.
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::fail::{Class, Fail};
use crate::system;

const NAME: &str = "verifactu";
/// Seconds that Codex gives a call: a person has to have time to answer the program's window, which waits ten minutes.
const TOOL_TIMEOUT: i64 = 660;
/// What a window and a Secret Service need on Linux. Codex passes a server only some variables of its own.
const DESKTOP: [&str; 5] = ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Client {
    ClaudeCode,
    ClaudeDesktop,
    Codex,
    ChatGpt,
}

fn invalid(message: impl Into<String>) -> Fail {
    Fail::new(Class::InvalidInput, "connect", message)
}

fn client(name: &str) -> Result<Client, Fail> {
    match name {
        "claude-code" => Ok(Client::ClaudeCode),
        "claude-desktop" => Ok(Client::ClaudeDesktop),
        "codex" => Ok(Client::Codex),
        "chatgpt" => Ok(Client::ChatGpt),
        _ => Err(invalid("«claude-code», «claude-desktop», «codex» o «chatgpt»")),
    }
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The configuration file of each client, as its documentation places it.
fn place(client: Client) -> Result<PathBuf, Fail> {
    let user = system::user_home().ok_or_else(|| invalid("no se sabe cuál es su carpeta: use «--file»"))?;
    Ok(match client {
        Client::ClaudeCode => variable("CLAUDE_CONFIG_DIR").unwrap_or(user).join(".claude.json"),
        Client::ClaudeDesktop => {
            let base = if cfg!(target_os = "macos") {
                user.join("Library/Application Support")
            } else if cfg!(windows) {
                variable("APPDATA").unwrap_or_else(|| user.join("AppData/Roaming"))
            } else {
                variable("XDG_CONFIG_HOME").unwrap_or_else(|| user.join(".config"))
            };
            base.join("Claude").join("claude_desktop_config.json")
        }
        Client::Codex | Client::ChatGpt => variable("CODEX_HOME").unwrap_or_else(|| user.join(".codex")).join("config.toml"),
    })
}

/// The members of a JSON object in their order, each value as it is written.
struct Members(Vec<(String, Box<RawValue>)>);

impl<'de> serde::Deserialize<'de> for Members {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> Visitor<'de> for Visit {
            type Value = Members;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("un objeto JSON")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Members, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Visit)
    }
}

impl Members {
    fn read(text: &str, what: &str) -> Result<Self, Fail> {
        // Only the place: the text of the file, which may hold other programs' keys, never goes into an answer.
        serde_json::from_str(text).map_err(|e| {
            invalid(format!("{what} no es un objeto JSON (línea {}, columna {}): no se ha cambiado nada", e.line(), e.column()))
        })
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.get())
    }

    fn set(&mut self, key: &str, text: String) -> Result<(), Fail> {
        let raw = RawValue::from_string(text)?;
        match self.0.iter_mut().rev().find(|(k, _)| k == key) {
            Some((_, old)) => *old = raw,
            None => self.0.push((key.to_owned(), raw)),
        }
        Ok(())
    }

    fn remove(&mut self, key: &str) {
        self.0.retain(|(k, _)| k != key);
    }

    /// Two spaces a level, as the programs that own these files write them.
    fn write(&self, indent: &str) -> String {
        let mut text = String::from("{");
        for (n, (key, raw)) in self.0.iter().enumerate() {
            let comma = if n == 0 { "" } else { "," };
            write!(text, "{comma}\n{indent}  {}: {}", Value::from(key.as_str()), raw.get()).unwrap_or_default();
        }
        if !self.0.is_empty() {
            write!(text, "\n{indent}").unwrap_or_default();
        }
        text.push('}');
        text
    }
}

/// What a change to a file comes to.
struct Change {
    text: String,
    /// The entry of this name that the file held.
    before: Option<String>,
}

/// Adds `entry` under `mcpServers`, or with `None` takes ours out.
fn edit_json(old: &str, entry: Option<&Value>) -> Result<Change, Fail> {
    let mut top = if old.trim().is_empty() { Members(Vec::new()) } else { Members::read(old, "el fichero")? };
    let mut servers = match top.get("mcpServers") {
        Some(text) => Members::read(text, "«mcpServers»")?,
        None => Members(Vec::new()),
    };
    let before = servers.get(NAME).map(str::to_owned);
    match entry {
        Some(entry) => servers.set(NAME, serde_json::to_string_pretty(entry)?.replace('\n', "\n    "))?,
        None if before.is_none() => return Ok(Change { text: old.to_owned(), before }),
        None => servers.remove(NAME),
    }
    if servers.0.is_empty() {
        top.remove("mcpServers");
    } else {
        top.set("mcpServers", servers.write("  "))?;
    }
    let mut text = top.write("");
    if old.is_empty() || old.ends_with('\n') {
        text.push('\n');
    }
    Ok(Change { text, before })
}

/// The `[mcp_servers.verifactu]` table of Codex and of the `ChatGPT` app, added or taken out. Comments and the rest stay.
fn edit_toml(old: &str, entry: Option<Table>) -> Result<Change, Fail> {
    // The parser quotes the line it stumbles on, which may hold a key of another server: only its number is passed on.
    let broken = |e: toml_edit::TomlError| {
        let line = e.span().and_then(|at| old.get(..at.start)).map_or(1, |before| before.split('\n').count());
        invalid(format!("el fichero no es TOML válido (línea {line}): no se ha cambiado nada"))
    };
    let mut doc: DocumentMut = old.parse().map_err(broken)?;
    let before = doc.get("mcp_servers").and_then(|servers| servers.get(NAME)).map(ToString::to_string);
    if entry.is_none() && before.is_none() {
        return Ok(Change { text: old.to_owned(), before });
    }
    if doc.get("mcp_servers").is_none() {
        let mut servers = Table::new();
        servers.set_implicit(true);
        doc.insert("mcp_servers", Item::Table(servers));
    }
    let servers = doc.get_mut("mcp_servers").and_then(Item::as_table_like_mut);
    let servers = servers.ok_or_else(|| invalid("«mcp_servers» no es una tabla: no se ha cambiado nada"))?;
    match entry {
        Some(entry) => {
            servers.insert(NAME, Item::Table(entry));
        }
        None => {
            servers.remove(NAME);
        }
    }
    Ok(Change { text: doc.to_string(), before })
}

/// The variables of this program that the server needs to be the same installation as the commands typed here.
fn home_variable() -> Option<(&'static str, String)> {
    let home = variable("VERIFACTU_HOME")?;
    let home = std::path::absolute(&home).unwrap_or(home);
    Some(("VERIFACTU_HOME", home.to_string_lossy().into_owned()))
}

fn json_entry(client: Client, program: &str) -> Value {
    let mut entry = json!({ "command": program, "args": ["mcp"] });
    let env: Map<String, Value> = home_variable().into_iter().map(|(k, v)| (k.to_owned(), v.into())).collect();
    if let Some(entry) = entry.as_object_mut() {
        if client == Client::ClaudeCode {
            entry.insert("type".to_owned(), json!("stdio"));
        }
        if !env.is_empty() {
            entry.insert("env".to_owned(), Value::Object(env));
        }
    }
    entry
}

fn toml_entry(program: &str) -> Table {
    let mut entry = Table::new();
    entry.insert("command", value(program));
    entry.insert("args", value(Array::from_iter(["mcp"])));
    entry.insert("tool_timeout_sec", value(TOOL_TIMEOUT));
    let mut forwarded: Vec<&str> = if cfg!(any(target_os = "macos", windows)) { Vec::new() } else { DESKTOP.to_vec() };
    if std::env::var_os("VERIFACTU_PASSWORD_COMMAND").is_some() {
        forwarded.push("VERIFACTU_PASSWORD_COMMAND");
    }
    if !forwarded.is_empty() {
        entry.insert("env_vars", value(Array::from_iter(forwarded)));
    }
    if let Some((key, home)) = home_variable() {
        let mut env = Table::new();
        env.insert(key, value(home));
        entry.insert("env", Item::Table(env));
    }
    entry
}

/// The entry as it will read in the file.
fn shown(client: Client, program: &str) -> Result<String, Fail> {
    Ok(match client {
        Client::ClaudeCode | Client::ClaudeDesktop => {
            let entry = serde_json::to_string_pretty(&json_entry(client, program))?;
            format!("\"mcpServers\": {{\n  \"{NAME}\": {}\n}}", entry.replace('\n', "\n  "))
        }
        Client::Codex | Client::ChatGpt => edit_toml("", Some(toml_entry(program)))?.text,
    })
}

/// What to do after the change for the assistant to see it.
fn next(client: Client) -> &'static str {
    match client {
        Client::ClaudeCode => "abra una sesión nueva de Claude Code; «claude mcp list» tiene que mostrar «verifactu»",
        Client::ClaudeDesktop => "cierre Claude Desktop del todo y vuelva a abrirlo",
        Client::Codex => "abra una sesión nueva de Codex; «codex mcp list» tiene que mostrar «verifactu»",
        Client::ChatGpt => {
            "cierre la aplicación de ChatGPT y vuelva a abrirla; comparte este fichero con Codex (Settings > MCP servers). \
             ChatGPT en el navegador no puede usar un programa de este equipo"
        }
    }
}

fn warnings(client: Client, program: &Path) -> Vec<String> {
    let mut said = Vec::new();
    if cfg!(debug_assertions) {
        said.push("esta es una compilación de desarrollo: conecte la de «cargo install» o la publicada".to_owned());
    }
    if program.components().any(|c| c.as_os_str() == "target") {
        said.push("el programa está en una carpeta de compilación: si se borra, la conexión deja de funcionar".to_owned());
    }
    if client == Client::ChatGpt && std::env::var_os("CODEX_HOME").is_some() {
        said.push("«CODEX_HOME» está definida aquí; puede que la aplicación no la vea y lea ~/.codex/config.toml".to_owned());
    }
    // The packaged app of Windows keeps its own copy of AppData.
    if cfg!(windows) && client == Client::ClaudeDesktop {
        let packages = variable("LOCALAPPDATA").map(|dir| dir.join("Packages"));
        let found = packages
            .and_then(|dir| fs::read_dir(dir).ok())
            .and_then(|entries| entries.filter_map(Result::ok).find(|e| e.file_name().to_string_lossy().starts_with("Claude_")));
        if let Some(found) = found {
            said.push(format!(
                "hay una instalación de Claude como paquete en {}: si Claude no ve «verifactu», repita con «--file» y el \
                 claude_desktop_config.json de dentro de esa carpeta (LocalCache\\Roaming\\Claude)",
                found.path().display()
            ));
        }
    }
    said
}

/// Keeps the file as it is under a new name, then replaces it whole. A link stays a link: what it points to is written.
fn replace(file: &Path, old: Option<&str>, new: &str) -> Result<Option<PathBuf>, Fail> {
    let file = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    let beside = |suffix: String| {
        let mut name = file.clone().into_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    let mode = fs::metadata(&file).map(|m| m.permissions()).ok();
    let backup = old.map(|_| beside(format!(".before-verifactu-{seconds}-{}", std::process::id())));
    if let Some(backup) = &backup {
        fs::copy(&file, backup)?;
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let next = beside(format!(".verifactu-{}", std::process::id()));
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    // These files may hold tokens: a new one is the person's own.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut written = options.open(&next)?;
    written.write_all(new.as_bytes())?;
    if let Some(mode) = mode {
        written.set_permissions(mode)?;
    }
    written.sync_all()?;
    drop(written);
    // Its owner may have written it meanwhile: then nothing is replaced.
    if fs::read_to_string(&file).ok().as_deref() != old {
        fs::remove_file(&next)?;
        return Err(Fail::new(Class::Conflict, "connect", "el fichero ha cambiado mientras tanto: repita el comando"));
    }
    fs::rename(next, &file)?;
    Ok(backup)
}

pub(crate) fn run(args: &[&str]) -> Result<Value, Fail> {
    let usage = || invalid("verifactu connect <claude-code|claude-desktop|codex|chatgpt> [--write] [--remove] [--file <f>]");
    let (name, mut rest) = args.split_first().ok_or_else(usage)?;
    let client = client(name)?;
    let (mut write, mut remove, mut file) = (false, false, None);
    while let Some((flag, after)) = rest.split_first() {
        rest = after;
        match *flag {
            "--write" => write = true,
            "--remove" => remove = true,
            "--file" => {
                let (path, after) = rest.split_first().ok_or_else(usage)?;
                (file, rest) = (Some(PathBuf::from(path)), after);
            }
            _ => return Err(usage()),
        }
    }
    let file = match file {
        Some(file) => file,
        None => place(client)?,
    };
    let program = std::env::current_exe()?;
    let path = program.to_str().ok_or_else(|| invalid("la ruta del programa no es texto"))?;
    let old = match fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let text = old.as_deref().unwrap_or_default();
    let change = match client {
        Client::ClaudeCode | Client::ClaudeDesktop => edit_json(text, (!remove).then(|| json_entry(client, path)).as_ref())?,
        Client::Codex | Client::ChatGpt => edit_toml(text, (!remove).then(|| toml_entry(path)))?,
    };
    let changed = change.text != text;
    let backup = if write && changed { replace(&file, old.as_deref(), &change.text)? } else { None };
    Ok(json!({
        "client": name, "file": file, "action": if remove { "remove" } else { "add" },
        "written": write && changed, "changed": changed, "backup": backup,
        "add": if remove { None } else { Some(shown(client, path)?) },
        "replaces": change.before,
        "next": if !changed { "nada que cambiar" } else if write { next(client) } else { "repita con «--write» para hacerlo" },
        "warnings": warnings(client, &program),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEIRS: &str = "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n    \"other\": {\"command\": \"x\",   \"args\": []}\n  },\n  \"big\": 12345678901234567890,\n  \"ñ\": [1.50, {\"b\":1,\"a\":2}]\n}\n";

    #[test]
    fn a_json_file_keeps_everything_else() {
        let entry = json!({ "command": "/bin/verifactu", "args": ["mcp"] });
        let added = edit_json(THEIRS, Some(&entry)).unwrap();
        for kept in
            ["\"theme\": \"dark\"", "{\"command\": \"x\",   \"args\": []}", "12345678901234567890", "[1.50, {\"b\":1,\"a\":2}]"]
        {
            assert!(added.text.contains(kept), "{kept}");
        }
        let parsed: Value = serde_json::from_str(&added.text).unwrap();
        assert_eq!(parsed.pointer("/mcpServers/verifactu/command"), Some(&json!("/bin/verifactu")));
        assert!(added.before.is_none());
        // Twice is once, and taking it out gives back the file as it was.
        assert_eq!(edit_json(&added.text, Some(&entry)).unwrap().text, added.text);
        assert_eq!(edit_json(&added.text, None).unwrap().text, THEIRS);
        assert_eq!(edit_json(THEIRS, None).unwrap().text, THEIRS);
    }

    #[test]
    fn a_json_file_that_is_not_understood_is_left_alone() {
        for text in ["{", "[1]", "{\"mcpServers\": 3}", "// comment\n{}"] {
            assert!(edit_json(text, Some(&json!({}))).is_err(), "{text}");
        }
        assert!(edit_json("", Some(&json!({}))).unwrap().text.ends_with("}\n"));
    }

    #[test]
    fn a_toml_file_keeps_everything_else() {
        let theirs = "# mine\nmodel = \"x\"   # kept\n\n[mcp_servers.other]\ncommand = \"y\"\n\n[profiles.a]\nz = 1\n";
        let added = edit_toml(theirs, Some(toml_entry("C:\\Program Files\\verifactu.exe"))).unwrap();
        assert!(added.text.starts_with("# mine\nmodel = \"x\"   # kept\n"));
        assert!(added.text.contains("[mcp_servers.verifactu]") && added.text.contains("tool_timeout_sec = 660"));
        let parsed: DocumentMut = added.text.parse().unwrap();
        assert_eq!(parsed["mcp_servers"][NAME]["command"].as_str(), Some("C:\\Program Files\\verifactu.exe"));
        assert_eq!(edit_toml(&added.text, None).unwrap().text, theirs);
        assert_eq!(edit_toml(theirs, None).unwrap().text, theirs);
    }

    #[test]
    fn other_forms_of_the_same_table_are_understood() {
        for theirs in ["mcp_servers = { other = { command = \"y\" } }\n", "[mcp_servers]\nverifactu = { command = \"old\" }\n"] {
            let added = edit_toml(theirs, Some(toml_entry("/v"))).unwrap();
            let parsed: DocumentMut = added.text.parse().unwrap();
            assert_eq!(parsed["mcp_servers"][NAME]["command"].as_str(), Some("/v"), "{}", added.text);
        }
        assert!(edit_toml("mcp_servers = 1\n", Some(toml_entry("/v"))).is_err());
        assert!(edit_toml("a = [", Some(toml_entry("/v"))).is_err());
    }

    #[test]
    fn a_broken_file_is_not_quoted_back() {
        let secret = "sk-not-a-real-key";
        let toml = edit_toml(&format!("a = 1\nkey = \"{secret}\" oops\n"), None).err().unwrap();
        assert!(toml.message.contains("línea 2") && !toml.message.contains(secret), "{}", toml.message);
        let json = Members::read(&format!("\"{secret}\""), "el fichero").err().unwrap();
        assert!(!json.message.contains(secret), "{}", json.message);
    }
}
