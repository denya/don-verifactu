//! `verifactu connect`: puts `verifactu mcp` into the configuration of an assistant on this computer. Without `--write` it
//! only says what it would do. With it, the file as it was is kept beside it, and everything else in it stays.
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::fail::{Class, Fail};
use crate::system;

const NAME: &str = "verifactu";
/// What the person is to know before the connection is made.
const ACCESS: &str = "Por MCP el asistente podrá listar y leer todas las facturas, también las de producción, con los \
    nombres y NIF de los clientes y sus importes, y todo eso llega al proveedor del asistente. Dígaselo a la persona antes \
    de «--write».";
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

impl<'de> Deserialize<'de> for Members {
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

/// An entry of this name, as the file holds it.
enum Held {
    Json(String),
    Toml(Box<Item>),
}

/// What may be said of an entry that is already there: never one of its values, which may be secrets.
#[derive(Serialize)]
struct Seen {
    /// The file name of its command.
    command: String,
    /// The names of its variables.
    variables: Vec<String>,
    /// Whether it is one that this program writes.
    #[serde(skip)]
    ours: bool,
    #[serde(skip)]
    home: Option<String>,
}

fn json_parts(old: &str) -> Result<(Members, Members), Fail> {
    let top = if old.trim().is_empty() { Members(Vec::new()) } else { Members::read(old, "el fichero")? };
    let servers = match top.get("mcpServers") {
        Some(text) => Members::read(text, "«mcpServers»")?,
        None => Members(Vec::new()),
    };
    Ok((top, servers))
}

fn toml_document(old: &str) -> Result<DocumentMut, Fail> {
    // The parser quotes the line it stumbles on, which may hold a key of another server: only its number is passed on.
    old.parse().map_err(|e: toml_edit::TomlError| {
        let line = e.span().and_then(|at| old.get(..at.start)).map_or(1, |before| before.split('\n').count());
        invalid(format!("el fichero no es TOML válido (línea {line}): no se ha cambiado nada"))
    })
}

/// The entry of this name that the file holds.
fn held(client: Client, old: &str) -> Result<Option<Held>, Fail> {
    Ok(match client {
        Client::ClaudeCode | Client::ClaudeDesktop => json_parts(old)?.1.get(NAME).map(|text| Held::Json(text.to_owned())),
        Client::Codex | Client::ChatGpt => {
            let doc = toml_document(old)?;
            doc.get("mcp_servers").and_then(|servers| servers.get(NAME)).map(|item| Held::Toml(Box::new(item.clone())))
        }
    })
}

/// The file with `entry` under this name, or with `None` without any.
fn edit(client: Client, old: &str, entry: Option<Held>) -> Result<String, Fail> {
    match (client, entry) {
        (Client::ClaudeCode | Client::ClaudeDesktop, None) => edit_json(old, None),
        (Client::ClaudeCode | Client::ClaudeDesktop, Some(Held::Json(entry))) => edit_json(old, Some(entry)),
        (Client::Codex | Client::ChatGpt, None) => edit_toml(old, None),
        (Client::Codex | Client::ChatGpt, Some(Held::Toml(entry))) => edit_toml(old, Some(*entry)),
        _ => Err(invalid("lo guardado no es de este programa: no se ha cambiado nada")),
    }
}

/// Puts `entry` under `mcpServers`, or with `None` takes ours out.
fn edit_json(old: &str, entry: Option<String>) -> Result<String, Fail> {
    let (mut top, mut servers) = json_parts(old)?;
    match entry {
        Some(entry) => servers.set(NAME, entry)?,
        None if servers.get(NAME).is_none() => return Ok(old.to_owned()),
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
    Ok(text)
}

/// The `[mcp_servers.verifactu]` table of Codex and of the `ChatGPT` app, put in or taken out. Comments and the rest stay.
fn edit_toml(old: &str, entry: Option<Item>) -> Result<String, Fail> {
    let mut doc = toml_document(old)?;
    if entry.is_none() && doc.get("mcp_servers").and_then(|servers| servers.get(NAME)).is_none() {
        return Ok(old.to_owned());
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
            servers.insert(NAME, entry);
        }
        None => {
            servers.remove(NAME);
        }
    }
    Ok(doc.to_string())
}

/// A TOML value as JSON, to read both kinds of entry alike.
fn plain(item: &Item) -> Value {
    if let Some(table) = item.as_table_like() {
        Value::Object(table.iter().map(|(k, v)| (k.to_owned(), plain(v))).collect())
    } else if let Some(array) = item.as_array() {
        Value::Array(array.iter().map(|v| plain(&Item::Value(v.clone()))).collect())
    } else if let Some(text) = item.as_str() {
        text.into()
    } else if let Some(number) = item.as_integer() {
        number.into()
    } else {
        item.as_bool().map_or(Value::Null, Value::Bool)
    }
}

fn seen(entry: &Held, program: &str) -> Seen {
    let entry = match entry {
        Held::Json(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        Held::Toml(item) => plain(item),
    };
    let command = entry.get("command").and_then(Value::as_str).unwrap_or_default();
    // A command written with its options in one string could carry a key: then only its first word counts.
    let bare = if command.contains(" -") || command.contains('=') {
        command.split_whitespace().next().filter(|word| !word.contains('=')).unwrap_or("?")
    } else {
        command
    };
    let file = bare.rsplit(['/', '\\']).next().unwrap_or_default();
    let env = entry.get("env").and_then(Value::as_object);
    let listed = entry.get("env_vars").and_then(Value::as_array).into_iter().flatten();
    let listed: Vec<&str> = listed.filter_map(|v| v.as_str().or_else(|| v.get("name").and_then(Value::as_str))).collect();
    let mut variables: Vec<String> = env.into_iter().flat_map(Map::keys).cloned().collect();
    variables.extend(listed.iter().map(|&name| name.to_owned()));
    variables.sort();
    variables.dedup();
    let known = ["command", "args", "type", "env", "env_vars", "tool_timeout_sec"];
    let ours = (command == program || matches!(file, "verifactu" | "verifactu.exe"))
        && entry.get("args") == Some(&json!(["mcp"]))
        && entry.as_object().is_some_and(|e| e.keys().all(|key| known.contains(&key.as_str())))
        && entry.get("type").is_none_or(|kind| kind == "stdio")
        && entry.get("tool_timeout_sec").is_none_or(|timeout| timeout == TOOL_TIMEOUT)
        && env.is_none_or(|env| env.keys().all(|key| key == "VERIFACTU_HOME"))
        && listed.iter().all(|name| DESKTOP.contains(name) || *name == "VERIFACTU_PASSWORD_COMMAND");
    let home = entry.pointer("/env/VERIFACTU_HOME").and_then(Value::as_str).map(str::to_owned);
    Seen { command: file.to_owned(), variables, ours, home }
}

/// What `--replace` put aside, so that `--remove` can give it back. It holds what the file held: the person's alone to read.
#[derive(Deserialize, Serialize)]
struct Saved {
    /// The whole file as it was before the first replacement.
    original: String,
    /// The whole file as this program left it, while nobody else has changed it since.
    written: Option<String>,
}

/// A file beside `file`, a link followed: what it points to is the one that is written.
fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.canonicalize().unwrap_or_else(|_| file.to_owned()).into_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn put_aside(aside: &Path, saved: &Saved) -> Result<(), Fail> {
    let next = beside(aside, &format!(".{}", std::process::id()));
    write_new(&next, &serde_json::to_string(saved)?)?;
    fs::rename(next, aside)?;
    Ok(())
}

fn saved_at(aside: &Path) -> Result<Option<Saved>, Fail> {
    match fs::read_to_string(aside) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|_| invalid(format!("{} no se entiende: no se ha cambiado nada", aside.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// An entry that is not ours, or that serves another installation, is left alone unless the person says to replace it.
fn taken(file: &Path, seen: &Seen, remove: bool) -> Fail {
    let what = if remove {
        "no la quite este programa"
    } else {
        "si la persona quiere sustituirla, repita con «--replace»; «--remove» la devolverá como estaba"
    };
    let variables = if seen.variables.is_empty() { "ninguna".to_owned() } else { seen.variables.join(", ") };
    let message = format!(
        "en {} ya hay una entrada «{NAME}» que no es la de esta instalación (orden «{}»; variables: {variables}): no se ha \
         cambiado nada; {what}",
        file.display(),
        seen.command
    );
    Fail::new(Class::Conflict, "connect_taken", message)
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

/// Our entry, ready to be put into the file of this client.
fn ours(client: Client, program: &str) -> Result<Held, Fail> {
    Ok(match client {
        Client::ClaudeCode | Client::ClaudeDesktop => {
            Held::Json(serde_json::to_string_pretty(&json_entry(client, program))?.replace('\n', "\n    "))
        }
        Client::Codex | Client::ChatGpt => Held::Toml(Box::new(Item::Table(toml_entry(program)))),
    })
}

/// The entry as it will read in the file.
fn shown(client: Client, program: &str) -> Result<String, Fail> {
    Ok(match client {
        Client::ClaudeCode | Client::ClaudeDesktop => {
            let entry = serde_json::to_string_pretty(&json_entry(client, program))?;
            format!("\"mcpServers\": {{\n  \"{NAME}\": {}\n}}", entry.replace('\n', "\n  "))
        }
        Client::Codex | Client::ChatGpt => edit_toml("", Some(Item::Table(toml_entry(program))))?,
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

/// A file that was not there, written through to the disk.
fn write_new(file: &Path, text: &str) -> Result<fs::File, Fail> {
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    // These files may hold tokens: a new one is the person's own.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut written = options.open(file)?;
    written.write_all(text.as_bytes())?;
    written.sync_all()?;
    Ok(written)
}

/// Keeps the file as it is under a new name, then replaces it whole. A link stays a link: what it points to is written.
fn replace(file: &Path, old: Option<&str>, new: &str) -> Result<Option<PathBuf>, Fail> {
    let file = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    let mode = fs::metadata(&file).map(|m| m.permissions()).ok();
    let backup = old.map(|_| beside(&file, &format!(".before-verifactu-{seconds}-{}", std::process::id())));
    if let Some(backup) = &backup {
        fs::copy(&file, backup)?;
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let next = beside(&file, &format!(".verifactu-{}", std::process::id()));
    let written = write_new(&next, new)?;
    if let Some(mode) = mode {
        written.set_permissions(mode)?;
        written.sync_all()?;
    }
    drop(written);
    // Its owner may have written it meanwhile: then nothing is replaced.
    if fs::read_to_string(&file).ok().as_deref() != old {
        fs::remove_file(&next)?;
        return Err(Fail::new(Class::Conflict, "connect", "el fichero ha cambiado mientras tanto: repita el comando"));
    }
    fs::rename(next, &file)?;
    Ok(backup)
}

struct Asked {
    client: Client,
    write: bool,
    remove: bool,
    replace: bool,
    file: Option<PathBuf>,
}

fn asked(args: &[&str]) -> Result<Asked, Fail> {
    let usage =
        || invalid("verifactu connect <claude-code|claude-desktop|codex|chatgpt> [--write] [--remove] [--replace] [--file <f>]");
    let (name, mut rest) = args.split_first().ok_or_else(usage)?;
    let mut asked = Asked { client: client(name)?, write: false, remove: false, replace: false, file: None };
    while let Some((flag, after)) = rest.split_first() {
        rest = after;
        match *flag {
            "--write" => asked.write = true,
            "--remove" => asked.remove = true,
            "--replace" => asked.replace = true,
            "--file" => {
                let (path, after) = rest.split_first().ok_or_else(usage)?;
                (asked.file, rest) = (Some(PathBuf::from(path)), after);
            }
            _ => return Err(usage()),
        }
    }
    Ok(asked)
}

pub(crate) fn run(args: &[&str]) -> Result<Value, Fail> {
    let Asked { client, write, remove, replace: replacing, file } = asked(args)?;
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
    let before = held(client, text)?.map(|entry| seen(&entry, path));
    let same = before.as_ref().is_some_and(|b| b.ours && b.home == home_variable().map(|(_, home)| home));
    // Taking out asks only that the entry be one of ours; putting in, that it be of this installation.
    let free = before.as_ref().is_none_or(|b| if remove { b.ours } else { same || replacing });
    if let Some(before) = before.as_ref().filter(|_| !free) {
        return Err(taken(&file, before, remove));
    }
    let aside = beside(&file, ".verifactu-replaced");
    let saved = saved_at(&aside)?;
    // What comes back with `--remove`: only while our entry is there to give way to it.
    let back = saved.as_ref().filter(|_| remove && before.is_some());
    let new = match back {
        Some(saved) if saved.written.as_deref() == Some(text) => saved.original.clone(),
        Some(saved) => edit(client, text, held(client, &saved.original)?)?,
        None => edit(client, text, if remove { None } else { Some(ours(client, path)?) })?,
    };
    let (restores, changed) = (back.is_some(), new != text);
    let mut backup = None;
    if write && changed {
        if !remove && before.is_some() {
            let untouched = |s: &Saved| (s.written.as_deref() == Some(text)).then(|| new.clone());
            match &saved {
                // Ours once more: what was put aside first stays.
                Some(s) if before.as_ref().is_some_and(|b| b.ours) => {
                    put_aside(&aside, &Saved { original: s.original.clone(), written: untouched(s) })?;
                }
                // Anything else that gives way is put aside before it does.
                _ if !same => put_aside(&aside, &Saved { original: text.to_owned(), written: Some(new.clone()) })?,
                _ => {}
            }
        }
        backup = replace(&file, old.as_deref(), &new)?;
        // Given back, or left over from an entry that is gone.
        if (remove || before.is_none()) && saved_at(&aside)?.is_some() {
            fs::remove_file(&aside)?;
        }
    }
    Ok(json!({
        "client": args.first(), "file": file, "action": if remove { "remove" } else { "add" },
        "written": write && changed, "changed": changed, "backup": backup,
        "add": if remove { None } else { Some(shown(client, path)?) },
        "replaces": before.filter(|_| !remove && changed),
        "restores": restores,
        "access": (!remove).then_some(ACCESS),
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
        let entry = r#"{"command": "/bin/verifactu", "args": ["mcp"]}"#.to_owned();
        let added = edit_json(THEIRS, Some(entry.clone())).unwrap();
        for kept in
            ["\"theme\": \"dark\"", "{\"command\": \"x\",   \"args\": []}", "12345678901234567890", "[1.50, {\"b\":1,\"a\":2}]"]
        {
            assert!(added.contains(kept), "{kept}");
        }
        let parsed: Value = serde_json::from_str(&added).unwrap();
        assert_eq!(parsed.pointer("/mcpServers/verifactu/command"), Some(&json!("/bin/verifactu")));
        // Twice is once, and taking it out gives back the file as it was.
        assert_eq!(edit_json(&added, Some(entry)).unwrap(), added);
        assert_eq!(edit_json(&added, None).unwrap(), THEIRS);
        assert_eq!(edit_json(THEIRS, None).unwrap(), THEIRS);
    }

    #[test]
    fn a_json_file_that_is_not_understood_is_left_alone() {
        for text in ["{", "[1]", "{\"mcpServers\": 3}", "// comment\n{}"] {
            assert!(edit_json(text, Some("{}".to_owned())).is_err(), "{text}");
        }
        assert!(edit_json("", Some("{}".to_owned())).unwrap().ends_with("}\n"));
    }

    #[test]
    fn a_toml_file_keeps_everything_else() {
        let theirs = "# mine\nmodel = \"x\"   # kept\n\n[mcp_servers.other]\ncommand = \"y\"\n\n[profiles.a]\nz = 1\n";
        let added = edit_toml(theirs, Some(Item::Table(toml_entry("C:\\Program Files\\verifactu.exe")))).unwrap();
        assert!(added.starts_with("# mine\nmodel = \"x\"   # kept\n"));
        assert!(added.contains("[mcp_servers.verifactu]") && added.contains("tool_timeout_sec = 660"));
        let parsed: DocumentMut = added.parse().unwrap();
        assert_eq!(parsed["mcp_servers"][NAME]["command"].as_str(), Some("C:\\Program Files\\verifactu.exe"));
        assert_eq!(edit_toml(&added, None).unwrap(), theirs);
        assert_eq!(edit_toml(theirs, None).unwrap(), theirs);
    }

    #[test]
    fn other_forms_of_the_same_table_are_understood() {
        for theirs in ["mcp_servers = { other = { command = \"y\" } }\n", "[mcp_servers]\nverifactu = { command = \"old\" }\n"] {
            let added = edit_toml(theirs, Some(Item::Table(toml_entry("/v")))).unwrap();
            let parsed: DocumentMut = added.parse().unwrap();
            assert_eq!(parsed["mcp_servers"][NAME]["command"].as_str(), Some("/v"), "{added}");
        }
        assert!(edit_toml("mcp_servers = 1\n", Some(Item::Table(toml_entry("/v")))).is_err());
        assert!(edit_toml("a = [", Some(Item::Table(toml_entry("/v")))).is_err());
    }

    #[test]
    fn only_what_this_program_writes_counts_as_its_own() {
        let judged = |text: &str| seen(&Held::Json(text.to_owned()), "/opt/renamed");
        assert!(judged(r#"{"command": "C:\\bin\\verifactu.exe", "args": ["mcp"], "env": {}}"#).ours);
        assert!(judged(r#"{"command": "/opt/renamed", "args": ["mcp"], "type": "stdio"}"#).ours);
        for text in [
            r#"{"command": "/usr/bin/other", "args": ["mcp"]}"#,
            r#"{"command": "verifactu", "args": ["serve"]}"#,
            r#"{"command": "verifactu", "args": ["mcp"], "env": {"A": "b"}}"#,
            r#"{"command": "verifactu", "args": ["mcp"], "cwd": "/"}"#,
            r#"{"url": "https://example.org/mcp"}"#,
        ] {
            assert!(!judged(text).ours, "{text}");
        }
        for text in [r#"{"command": "server --key=sk-x/abc"}"#, r#"{"command": "KEY=sk-x/abc server"}"#] {
            assert!(!judged(text).command.contains("abc"), "{text}");
        }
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
