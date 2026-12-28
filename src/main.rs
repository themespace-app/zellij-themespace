//! ThemeSpace in Zellij: a floating pane of the themes. If the ThemeSpace hub has Zellij, a pick is
//! for every app in its group. If not, it's for Zellij, and nothing else is needed.
mod alone;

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
    all: Value,
    found: alone::Found,
    /// What runs, or ran last.
    step: Step,
    /// What went wrong, or that it's still asking.
    said: String,
    mode: usize,
    find: String,
    at: usize,
}

#[derive(Default)]
enum Step {
    #[default]
    Look,
    /// Asks the hub to put this one on.
    Ask(Value),
    Save,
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
    fn run(&mut self, step: Step, script: &str, args: &[&str]) {
        self.step = step;
        run_command(
            &[&["sh", "-c", script, "themespace"], args].concat(),
            BTreeMap::new(),
        );
    }

    fn pick(&mut self, theme: Value) {
        if let Some(id) = theme["id"].as_str().map(str::to_owned) {
            let state = self.found.state.clone();
            self.run(
                Step::Ask(theme),
                include_str!("pick.sh"),
                &[&state, &id, MODES[self.mode]],
            );
        } else {
            self.wear(&theme);
        }
    }

    fn wear(&mut self, theme: &Value) {
        let version = get_zellij_version();
        let mut numbers = version
            .split('.')
            .map_while(|part| part.parse::<u32>().ok());
        let version = (
            numbers.next().unwrap_or_default(),
            numbers.next().unwrap_or_default(),
        );
        match self.found.wear(theme, MODES[self.mode], version >= (0, 45)) {
            Ok(files) => {
                let files: Vec<_> = files.iter().map(String::as_str).collect();
                self.run(Step::Save, include_str!("save.sh"), &files);
            }
            Err(wrong) => self.fail(wrong),
        }
    }

    fn fail(&mut self, wrong: String) {
        self.said = wrong;
        self.all = Value::Null;
    }

    fn done(&mut self, code: Option<i32>, out: &[u8], wrong: &[u8]) {
        let step = std::mem::take(&mut self.step);
        if let (Step::Ask(theme), Some(3)) = (&step, code) {
            return self.wear(theme);
        }
        if code != Some(0) {
            return self.fail(String::from_utf8_lossy(wrong).trim().to_owned());
        }
        if !matches!(step, Step::Look) {
            return close_self();
        }
        let out = String::from_utf8_lossy(out);
        let parts: Vec<_> = out.split('\u{1e}').collect();
        self.found = alone::Found::new(&parts);
        let hubs = parts.get(5).and_then(|all| serde_json::from_str(all).ok());
        self.all = self.found.list(hubs, &read_config().theme_names);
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
            let is_for = MODES[self.mode] == "both" || self.half(theme).is_some();
            name.to_lowercase().contains(&find) && is_for
        };
        let all = self.all["themes"].as_array().into_iter().flatten();
        all.filter(named).collect()
    }

    fn key(&mut self, key: &KeyWithModifier) -> bool {
        let last = self.shown().len().saturating_sub(1);
        match key.bare_key {
            BareKey::Esc => close_self(),
            BareKey::Enter => {
                if let Some(theme) = self.shown().get(self.at).copied().cloned() {
                    self.pick(theme);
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
    fn load(&mut self, _: BTreeMap<String, String>) {
        self.said = "Press y to let ThemeSpace change your theme.".to_owned();
        subscribe(&[
            EventType::Key,
            EventType::RunCommandResult,
            EventType::PermissionRequestResult,
        ]);
        // The second is only for the pane's name, and the third for the names of Zellij's themes.
        request_permission(&[
            PermissionType::RunCommands,
            PermissionType::ChangeApplicationState,
            PermissionType::Reconfigure,
        ]);
    }

    fn update(&mut self, event: Event) -> bool {
        match event {
            Event::PermissionRequestResult(PermissionStatus::Granted) => {
                rename_plugin_pane(get_plugin_ids().plugin_id, "ThemeSpace");
                self.said = "Looking for themes…".to_owned();
                let settings = read_config().config_file_path.unwrap_or_default();
                self.run(Step::Look, include_str!("look.sh"), &[&settings]);
            }
            Event::PermissionRequestResult(PermissionStatus::Denied) => close_self(),
            Event::RunCommandResult(code, out, wrong, _) => self.done(code, &out, &wrong),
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
        // It wears the one that's chosen, or the first that says its colors.
        let look = shown.get(self.at).and_then(|theme| self.half(theme));
        let themes = self.all["themes"].as_array().into_iter().flatten();
        let first = || {
            themes
                .flat_map(|theme| [&theme["dark"], &theme["light"]])
                .find(|half| half.is_object())
        };
        let c = look.or_else(first).unwrap_or(&Value::Null);
        let base = paint(&c["background"], 48) + &paint(&c["foreground"], 38);
        let (quiet, accent) = (paint(&c["muted"], 38), paint(&c["accent"], 38));
        let ink = paint(&c["foreground"], 38);
        let mut lines = vec![
            format!("  {accent}› {ink}{}{accent}▏", self.find),
            String::new(),
        ];
        let room = rows.saturating_sub(5).max(1);
        let from = self.at.saturating_sub(room / 2);
        let from = from.min(shown.len().saturating_sub(room));
        for (i, theme) in shown.iter().enumerate().skip(from).take(room) {
            let swatches: String = match self.half(theme) {
                Some(colors) => SWATCHES
                    .map(|name| paint(&colors[name], 38) + "██")
                    .concat(),
                None => "  ".repeat(SWATCHES.len()),
            };
            let on = theme["on"] == true;
            let name = theme["name"].as_str().unwrap_or_default();
            let name: String = name.chars().take(cols.saturating_sub(22)).collect();
            let note = theme["note"].as_str().unwrap_or_default();
            let back = if i == self.at {
                paint(&c["hover"], 48)
            } else {
                String::new()
            };
            let mark = if on { "●" } else { " " };
            lines.push(format!(
                "{back}  {swatches}  {accent}{mark} {ink}{name}  {quiet}{note}"
            ));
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
        let lines: Vec<_> = lines
            .iter()
            .map(|line| format!("{base}{line}\u{1b}[K"))
            .collect();
        print!("{}\u{1b}[0m", lines.join("\n\r"));
    }
}
