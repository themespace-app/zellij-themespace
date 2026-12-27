//! ThemeSpace in Zellij: a floating pane of the themes. Picking one changes every app in
//! the group. The hub gives it `program`, what to run.
use std::collections::BTreeMap;

use serde_json::Value;
use zellij_tile::prelude::*;

const MODES: [&str; 3] = ["both", "light", "dark"];
const SWATCHES: [&str; 7] = [
    "background",
    "surface",
    "muted",
    "accent",
    "syntaxString",
    "syntaxKeyword",
    "syntaxNumber",
];

#[derive(Default)]
struct ThemeSpace {
    program: String,
    all: Value,
    /// What went wrong, or that it's still asking.
    said: String,
    mode: usize,
    find: String,
    at: usize,
}

register_plugin!(ThemeSpace);

fn paint(color: &Value, layer: u8) -> String {
    let color = color.as_str().unwrap_or("#808080");
    let part = |at: usize| {
        let part = color.get(at..at + 2).unwrap_or("80");
        u8::from_str_radix(part, 16).unwrap_or(128)
    };
    format!("\u{1b}[{layer};2;{};{};{}m", part(1), part(3), part(5))
}

impl ThemeSpace {
    fn run(&self, args: &[&str]) {
        let start = [&*self.program, "pick", "--app", "zellij"];
        run_command(&[&start[..], args].concat(), BTreeMap::new());
    }

    /// The half of a theme to show: the one asked for, or the one it has.
    fn half<'a>(&self, theme: &'a Value) -> Option<&'a Value> {
        let of = |mode: &str| Some(&theme[mode]).filter(|half| half.is_object());
        match MODES[self.mode] {
            "both" => of("dark").or_else(|| of("light")),
            mode => of(mode),
        }
    }

    fn shown(&self) -> Vec<&Value> {
        let find = self.find.to_lowercase();
        let named = |theme: &&Value| {
            let name = theme["name"].as_str().unwrap_or_default();
            name.to_lowercase().contains(&find) && self.half(theme).is_some()
        };
        let all = self.all["themes"].as_array().into_iter().flatten();
        all.filter(named).collect()
    }

    fn key(&mut self, key: &KeyWithModifier) -> bool {
        let last = self.shown().len().saturating_sub(1);
        match key.bare_key {
            BareKey::Esc => close_self(),
            BareKey::Enter => {
                let picked = self.shown().get(self.at).map(|theme| theme["id"].clone());
                if let Some(id) = picked.as_ref().and_then(Value::as_str) {
                    self.run(&[id, "--mode", MODES[self.mode]]);
                }
                // It closes once it's done, as it would end what it runs.
            }
            BareKey::Tab => self.mode = (self.mode + 1) % MODES.len(),
            BareKey::Down => self.at = (self.at + 1).min(last),
            BareKey::Up => self.at = self.at.saturating_sub(1),
            BareKey::PageDown => self.at = (self.at + 10).min(last),
            BareKey::PageUp => self.at = self.at.saturating_sub(10),
            BareKey::Backspace => {
                self.find.pop();
                self.at = 0;
            }
            BareKey::Char(letter) if key.has_no_modifiers() => {
                self.find.push(letter);
                self.at = 0;
            }
            _ => return false,
        }
        true
    }
}

impl ZellijPlugin for ThemeSpace {
    fn load(&mut self, settings: BTreeMap<String, String>) {
        self.program = settings.get("program").cloned().unwrap_or_default();
        self.said = "Press y to let ThemeSpace run its program.".to_owned();
        subscribe(&[
            EventType::Key,
            EventType::RunCommandResult,
            EventType::PermissionRequestResult,
        ]);
        // The second is only for the pane's name.
        request_permission(&[
            PermissionType::RunCommands,
            PermissionType::ChangeApplicationState,
        ]);
    }

    fn update(&mut self, event: Event) -> bool {
        match event {
            Event::PermissionRequestResult(PermissionStatus::Granted) => {
                rename_plugin_pane(get_plugin_ids().plugin_id, "ThemeSpace");
                self.said = "Looking for themes…".to_owned();
                self.run(&["--json"]);
            }
            Event::PermissionRequestResult(PermissionStatus::Denied) => close_self(),
            Event::RunCommandResult(code, out, wrong, _) => {
                if code != Some(0) {
                    self.said = String::from_utf8_lossy(&wrong).trim().to_owned();
                    if self.said.is_empty() {
                        self.said = format!("The hub's program isn't at {} any more.", self.program);
                    }
                    self.all = Value::Null;
                } else if self.all.is_null() {
                    self.all = serde_json::from_slice(&out).unwrap_or_default();
                } else {
                    close_self();
                }
            }
            Event::Key(key) => return self.key(&key),
            _ => return false,
        }
        true
    }

    fn render(&mut self, rows: usize, cols: usize) {
        if self.all.is_null() {
            print!("\n  {}", self.said);
            return;
        }
        let shown = self.shown();
        let first = &self.all["themes"][0];
        let look = shown.get(self.at).and_then(|theme| self.half(theme));
        let c = look.unwrap_or(match first["dark"].is_object() {
            true => &first["dark"],
            false => &first["light"],
        });
        let base = paint(&c["background"], 48) + &paint(&c["foreground"], 38);
        let (quiet, accent) = (paint(&c["muted"], 38), paint(&c["accent"], 38));
        let ink = paint(&c["foreground"], 38);
        let mut lines = vec![format!("  {accent}› {ink}{}{accent}▏", self.find), String::new()];
        let room = rows.saturating_sub(5).max(1);
        let from = self.at.saturating_sub(room / 2);
        let from = from.min(shown.len().saturating_sub(room));
        for (i, theme) in shown.iter().enumerate().skip(from).take(room) {
            let colors = self.half(theme).unwrap_or(c);
            let swatches: String = SWATCHES
                .iter()
                .map(|name| paint(&colors[name], 38) + "██")
                .collect();
            let on = [&self.all["light"], &self.all["dark"]].contains(&&theme["id"]);
            let name = theme["name"].as_str().unwrap_or_default();
            let name: String = name.chars().take(cols.saturating_sub(22)).collect();
            let back = if i == self.at { paint(&c["hover"], 48) } else { String::new() };
            let mark = if on { "●" } else { " " };
            lines.push(format!("{back}  {swatches}  {accent}{mark} {ink}{name}"));
        }
        if shown.is_empty() {
            lines.push("  No theme by that name".to_owned());
        }
        lines.resize(rows.saturating_sub(2).max(lines.len()), String::new());
        let others = self.all["others"].as_array().into_iter().flatten();
        let others: Vec<_> = others.filter_map(Value::as_str).collect();
        lines.push(match others.is_empty() {
            true => String::new(),
            false => format!("  {quiet}Also changes {}", others.join(", ")),
        });
        let mode = match MODES[self.mode] {
            "both" => "light and dark",
            mode => mode,
        };
        let mut help = format!("Enter puts on · Tab: for {mode} · Esc closes");
        if help.chars().count() + 2 > cols {
            help = format!("Enter puts on · Tab: for {mode}");
        }
        let help: String = help.chars().take(cols.saturating_sub(2)).collect();
        lines.push(format!("  {quiet}{help}"));
        let lines: Vec<_> = lines.iter().map(|line| format!("{base}{line}\u{1b}[K")).collect();
        print!("{}\u{1b}[0m", lines.join("\n\r"));
    }
}
