//! ThemeSpace in Zellij: a floating pane of the themes. If the ThemeSpace hub has Zellij, a pick is
//! for every app in its group. If not, it's for Zellij, and nothing else is needed.
mod alone;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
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

const GONE: &str = "Zellij isn't in the ThemeSpace hub any more.";

#[derive(Default)]
struct ThemeSpace {
    all: Value,
    found: alone::Found,
    is_hubs: bool,
    /// What runs, by the number it was given.
    steps: BTreeMap<String, Step>,
    count: usize,
    /// What went wrong, or that it's still asking.
    said: String,
    mode: usize,
    tab: &'static str,
    /// The collection that's open, by name.
    inside: Option<String>,
    find: String,
    at: usize,
    starred: BTreeSet<String>,
    /// What people published, by what was searched for. Nothing while it's asked.
    online: BTreeMap<String, Option<Result<Vec<Value>, String>>>,
    /// How many timers run, so only the last one asks.
    timers: usize,
    /// The codes or links someone types.
    codes: Option<String>,
    /// What to write once what's being written is, so that the newest is what's kept.
    unsaved: Option<[String; 2]>,
    is_closing: bool,
}

enum Step {
    Look,
    /// Asks the hub to put this one on.
    Ask(Value),
    Save,
    /// Asks what people published with these words.
    Online(String),
    Star(Value),
    /// Gets what the first code names, from ThemeSpace. Then those left, and the themes so far.
    Import(Vec<String>, Vec<Value>),
    /// The hub has them now.
    Imported,
    /// Writes what was starred or imported.
    Keep,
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

/// How wide a letter is, about: those of Chinese, Japanese and Korean, and emoji, take two.
fn width(text: &str) -> usize {
    let of = |c: char| match c {
        '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' => 0,
        '\u{1100}'..='\u{115f}' | '\u{2e80}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' => 2,
        '\u{fe30}'..='\u{fe6f}' | '\u{ff00}'..='\u{ff60}' | '\u{1f300}'.. => 2,
        _ => 1,
    };
    text.chars().map(of).sum()
}

/// As much of a text as there's room for.
fn cut(text: &str, room: usize) -> &str {
    let ends = text.char_indices().map(|(at, c)| at + c.len_utf8());
    let fits = ends.take_while(|end| width(&text[..*end]) <= room);
    &text[..fits.last().unwrap_or_default()]
}

/// The themes a hub found online. It looks too, but anyone can publish one.
fn hubs(out: &str) -> Option<Vec<Value>> {
    let all: Value = serde_json::from_str(out).ok()?;
    let is_plain = |theme: &&Value| theme["id"].as_str().is_some_and(alone::is_id);
    Some(
        all["themes"]
            .as_array()?
            .iter()
            .filter(is_plain)
            .cloned()
            .collect(),
    )
}

impl ThemeSpace {
    fn run(&mut self, step: Step, script: &str, args: &[&str]) {
        self.count += 1;
        let number = self.count.to_string();
        self.steps.insert(number.clone(), step);
        run_command(
            &[&["sh", "-c", script, "themespace"], args].concat(),
            BTreeMap::from([("step".to_owned(), number)]),
        );
    }

    /// Zellij's own keys, such as Ctrl+O, only come here while it's locked. It was open from a mode
    /// that isn't, as the key that opens this does nothing there.
    fn hold_keys(&self, is_held: bool) {
        switch_to_input_mode(if is_held {
            &InputMode::Locked
        } else {
            &InputMode::Normal
        });
    }

    fn close(&mut self) {
        // It would end what it runs, and that may still be writing.
        let writes = |step: &Step| matches!(step, Step::Star(_) | Step::Keep);
        self.is_closing = self.steps.values().any(writes);
        if !self.is_closing {
            self.hold_keys(false);
            close_self();
        }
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
            Ok(files) => self.save(Step::Save, &files),
            Err(wrong) => self.fail(wrong),
        }
    }

    fn save(&mut self, step: Step, files: &[String]) {
        let files: Vec<_> = files.iter().map(String::as_str).collect();
        self.run(step, include_str!("save.sh"), &files);
    }

    /// Writes what was starred or imported.
    fn save_library(&mut self, files: [String; 2]) {
        if self.steps.values().any(|step| matches!(step, Step::Keep)) {
            self.unsaved = Some(files);
        } else {
            self.save(Step::Keep, &files);
        }
    }

    fn fail(&mut self, wrong: String) {
        self.said = wrong;
        self.all = Value::Null;
    }

    fn done(&mut self, step: Step, code: Option<i32>, out: &[u8], wrong: &[u8]) {
        if let (Step::Ask(theme), Some(3)) = (&step, code) {
            return self.wear(theme);
        }
        let out = String::from_utf8_lossy(out);
        let wrong = match code {
            Some(0) => None,
            Some(3) => Some(GONE.to_owned()),
            _ => Some(String::from_utf8_lossy(wrong).trim().to_owned()),
        };
        if matches!(step, Step::Keep)
            && let Some(files) = self.unsaved.take()
        {
            self.save_library(files);
        }
        let unreached = || "Couldn't reach ThemeSpace.".to_owned();
        match (step, wrong) {
            (Step::Look | Step::Ask(_) | Step::Save, Some(wrong)) => self.fail(wrong),
            (Step::Look, None) => self.list(&out),
            (Step::Ask(_) | Step::Save, None) => {
                self.hold_keys(false);
                close_self();
            }
            (Step::Online(words), wrong) => {
                let found = match wrong {
                    Some(wrong) => Err(wrong),
                    None => self.read(&out).ok_or_else(unreached),
                };
                // One that's in the list already is that one, and Official has ThemeSpace's own.
                let found = found.map(|all| {
                    let all = all.into_iter().map(|theme| self.known(theme));
                    all.filter(|theme| theme["official"] != true).collect()
                });
                self.online.insert(words, Some(found));
            }
            (_, Some(wrong)) => self.said = wrong,
            (Step::Star(theme), None) => self.star(theme),
            (Step::Import(codes, mut found), None) => {
                // What a code names is the first, and nothing else counts.
                let Some(all) = self.read(&out) else {
                    self.said = unreached();
                    return;
                };
                let is_it = |theme: &Value| {
                    let id = theme["id"].as_str().unwrap_or_default();
                    theme["official"] == true || id.replace('-', "").to_uppercase() == codes[0]
                };
                let first = all.into_iter().next().map(|theme| self.known(theme));
                let Some(theme) = first.filter(is_it) else {
                    self.said = format!("No theme you can open has the code {}.", codes[0]);
                    return;
                };
                found.push(theme);
                match codes[1..].to_vec() {
                    left if left.is_empty() => self.import(found),
                    left => self.ask_for(left, found),
                }
            }
            (Step::Imported, None) => {
                let found = self.read(&out).unwrap_or_default();
                let found = found.into_iter().map(|theme| self.known(theme)).collect();
                self.import(found);
            }
            (Step::Keep, None) => {}
        }
    }

    /// The themes in an answer, from the hub or from ThemeSpace.
    fn read(&self, out: &str) -> Option<Vec<Value>> {
        if self.is_hubs {
            hubs(out)
        } else {
            alone::online(out)
        }
    }

    fn list(&mut self, out: &str) {
        let parts: Vec<_> = out.split('\u{1e}').collect();
        self.found = alone::Found::new(&parts);
        let hubs: Option<Value> = parts.get(6).and_then(|all| serde_json::from_str(all).ok());
        self.is_hubs = hubs.is_some();
        self.all = self.found.list(hubs, &read_config().theme_names);
        let favorites = self.all["favorites"].as_array().into_iter().flatten();
        let favorites = favorites.filter_map(|id| id.as_str().map(str::to_owned));
        self.starred = favorites.collect();
        self.said = String::new();
        self.arrange();
    }

    /// What's worn is first, then favorites, then the person's own. They stay put while someone
    /// stars a few.
    fn arrange(&mut self) {
        let starred = &self.starred;
        if let Some(themes) = self.all["themes"].as_array_mut() {
            themes.sort_by_key(|theme| match theme {
                theme if theme["on"] == true => 0,
                theme if theme["id"].as_str().is_some_and(|id| starred.contains(id)) => 1,
                theme if theme["mine"] == true => 2,
                _ => 3,
            });
        }
    }

    fn themes(&self) -> impl Iterator<Item = &Value> {
        self.all["themes"].as_array().into_iter().flatten()
    }

    /// The one in the list with its ID, or this one.
    fn known(&self, theme: Value) -> Value {
        let mut themes = self.themes();
        let is_it = |known: &&Value| known["id"].is_string() && known["id"] == theme["id"];
        let known = themes.find(is_it).cloned();
        known.unwrap_or(theme)
    }

    /// Puts a theme in the list, in place of the one with its ID.
    fn put(&mut self, theme: Value) {
        if let Some(themes) = self.all["themes"].as_array_mut() {
            match themes.iter_mut().find(|known| known["id"] == theme["id"]) {
                Some(known) => *known = theme,
                None => {
                    themes.insert(0, theme);
                    self.arrange();
                }
            }
        }
    }

    /// An older hub keeps no favorites and looks for nothing online.
    fn can_keep(&self) -> bool {
        self.all["favorites"].is_array()
    }

    fn tabs(&self) -> Vec<&'static str> {
        let has_official = self.themes().any(|theme| theme["official"].is_boolean());
        let collections = self.all["collections"].as_array();
        let has_collections = collections.is_some_and(|all| !all.is_empty());
        let all = [
            ("All", true),
            ("Favorites", self.can_keep()),
            ("Mine", true),
            ("Official", has_official),
            ("Community", self.can_keep()),
            ("Collections", has_collections),
        ];
        let all = all.into_iter().filter(|(_, is_there)| *is_there);
        all.map(|(name, _)| name).collect()
    }

    fn go(&mut self, steps: usize) {
        let tabs = self.tabs();
        let at = tabs.iter().position(|tab| *tab == self.tab);
        self.open(tabs[(at.unwrap_or_default() + steps) % tabs.len()]);
    }

    fn open(&mut self, tab: &'static str) {
        self.tab = tab;
        self.inside = None;
        self.at = 0;
        self.look_soon();
    }

    /// What's searched for.
    fn words(&self) -> &str {
        self.find.trim()
    }

    /// Asks what people published, once nobody typed or went on for a moment.
    fn look_soon(&mut self) {
        if self.tab == "Community" && !self.online.contains_key(self.words()) {
            self.timers += 1;
            set_timeout(0.3);
        }
    }

    fn look(&mut self) {
        let words = self.words().to_owned();
        if self.tab != "Community" || self.online.contains_key(&words) {
            return;
        }
        self.online.insert(words.clone(), None);
        let step = Step::Online(words.clone());
        if self.is_hubs {
            let args = ["--online", "--json", "--", &words];
            self.run(step, include_str!("ask.sh"), &args);
        } else {
            self.run(step, include_str!("online.sh"), &[&words]);
        }
    }

    fn ask_for(&mut self, codes: Vec<String>, found: Vec<Value>) {
        let code = codes[0].clone();
        let step = Step::Import(codes, found);
        self.run(step, include_str!("online.sh"), &[&code]);
    }

    /// Gets the themes that codes or links name.
    fn import_from(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.said = "Looking on ThemeSpace…".to_owned();
        if self.is_hubs {
            let args = ["--import", "--json", "--", text];
            self.run(Step::Imported, include_str!("ask.sh"), &args);
        } else if let Some(codes) = alone::codes(text) {
            self.ask_for(codes, Vec::new());
        } else {
            self.said = "That isn't a theme's code or link.".to_owned();
        }
    }

    /// Puts these in Mine, and shows them there.
    fn import(&mut self, found: Vec<Value>) {
        let Some(last) = found.last().cloned() else {
            return;
        };
        let mut files = None;
        for mut theme in found {
            if theme["official"] != true {
                theme["mine"] = true.into();
                files = Some(self.found.keep(&theme, self.is_starred(&theme)));
                self.put(theme);
            }
        }
        if let Some(files) = files.filter(|_| !self.is_hubs) {
            self.save_library(files);
        }
        self.arrange();
        self.said = String::new();
        self.find = String::new();
        self.mode = 0;
        // What comes with ThemeSpace isn't in Mine.
        self.open(if last["official"] == true {
            "Official"
        } else {
            "Mine"
        });
        self.stay(&last);
    }

    fn is_starred(&self, theme: &Value) -> bool {
        theme["id"]
            .as_str()
            .is_some_and(|id| self.starred.contains(id))
    }

    fn ask_star(&mut self, theme: Value) {
        // One that was looked for before it was imported doesn't say it's in Mine.
        let theme = self.known(theme);
        if theme["own"].is_string() {
            self.said = "Only ThemeSpace's themes can be favorites".to_owned();
        } else if let Some(id) = theme["id"].as_str().map(str::to_owned) {
            if self.is_hubs {
                let args = ["--star", "--", &id];
                self.run(Step::Star(theme), include_str!("ask.sh"), &args);
            } else {
                let files = self.found.keep(&theme, !self.is_starred(&theme));
                self.save_library(files);
                self.star(theme);
            }
        }
    }

    /// It's a favorite now, or not one any more.
    fn star(&mut self, theme: Value) {
        let id = theme["id"].as_str().unwrap_or_default().to_owned();
        if !self.starred.remove(&id) {
            self.starred.insert(id);
            self.put(theme);
        }
    }

    /// The hub takes its themes out of Mine itself.
    fn can_remove(&self, row: &Value) -> bool {
        self.tab == "Mine" && !self.is_hubs && row["id"].is_string()
    }

    fn remove(&mut self, mut theme: Value) {
        theme["mine"] = false.into();
        let files = self.found.keep(&theme, self.is_starred(&theme));
        self.save_library(files);
        self.put(theme);
    }

    /// The half of a theme to show: the one asked for, or the one it has.
    fn half<'a>(&self, theme: &'a Value) -> Option<&'a Value> {
        let of = |mode: &str| Some(&theme[mode]).filter(|half| half.is_object());
        match MODES[self.mode] {
            "both" => of("dark").or_else(|| of("light")),
            mode => of(mode),
        }
    }

    /// What the tab that's open has: themes, or the collections themselves.
    fn rows(&self) -> Vec<&Value> {
        let all = match (self.tab, &self.inside) {
            ("Community", _) => match self.online.get(self.words()) {
                // One that was starred or imported since is in the list, and says so.
                Some(Some(Ok(all))) => all.iter().collect(),
                _ => Vec::new(),
            },
            ("Collections", None) => return self.collections().collect(),
            ("Collections", Some(name)) => {
                let collection = self.collections().find(|one| one["name"] == **name);
                let ids = collection.and_then(|one| one["themes"].as_array());
                let ids = ids.into_iter().flatten();
                ids.filter_map(|id| self.themes().find(|theme| theme["id"] == *id))
                    .collect()
            }
            (tab, _) => {
                let is_there = |theme: &&Value| match tab {
                    "Favorites" => self.is_starred(theme),
                    "Mine" => theme["mine"] == true,
                    "Official" => theme["official"] == true,
                    _ => true,
                };
                self.themes().filter(is_there).collect::<Vec<_>>()
            }
        };
        let is_for = |theme: &&Value| MODES[self.mode] == "both" || self.half(theme).is_some();
        all.into_iter().filter(is_for).collect()
    }

    fn collections(&self) -> impl Iterator<Item = &Value> {
        self.all["collections"].as_array().into_iter().flatten()
    }

    /// The rows that are searched for. ThemeSpace did that for those from online, also by who made
    /// them.
    fn shown(&self) -> Vec<&Value> {
        let mut rows = self.rows();
        if self.tab != "Community" {
            let find = self.words().to_lowercase();
            rows.retain(|row| {
                let name = row["name"].as_str().unwrap_or_default();
                name.to_lowercase().contains(&find)
            });
        }
        rows
    }

    /// Why there's nothing.
    fn nothing(&self) -> String {
        let is_found = self.words().is_empty();
        if self.tab == "Community" {
            return match self.online.get(self.words()) {
                Some(Some(Err(wrong))) => format!("{wrong} Press Enter to try again"),
                Some(Some(Ok(all))) if !all.is_empty() => {
                    format!("None here are for {} mode", MODES[self.mode])
                }
                Some(Some(Ok(_))) if is_found => "Nobody has published a theme yet".to_owned(),
                Some(Some(Ok(_))) => "Nobody has published a theme by that name".to_owned(),
                _ => "Looking on ThemeSpace…".to_owned(),
            };
        }
        match self.tab {
            _ if !is_found => "Nothing here by that name".to_owned(),
            _ if self.mode != 0 => format!("None here are for {} mode", MODES[self.mode]),
            "Favorites" => "Press Ctrl+F on a theme, and it's here next time".to_owned(),
            "Mine" => "Themes you import or install are here".to_owned(),
            _ => String::new(),
        }
    }

    /// Goes to a row, if it's there.
    fn stay(&mut self, row: &Value) {
        let is_it = |one: &&Value| match &row["id"] {
            Value::Null => one["name"] == row["name"] && one["own"] == row["own"],
            id => one["id"] == *id,
        };
        let at = self.shown().iter().position(is_it);
        self.at = at.unwrap_or_default();
    }

    /// A step back: what's typed, the collection, and then the list itself.
    fn back(&mut self, row: &Value) {
        if self.codes.take().is_some() {
            return;
        }
        let was = self.inside.clone();
        if !self.find.is_empty() {
            self.find = String::new();
            self.look_soon();
            self.stay(row);
        } else if let Some(name) = was {
            self.inside = None;
            self.stay(&json!({ "name": name }));
        } else {
            self.close();
        }
    }

    fn enter(&mut self, row: Value) {
        if let Some(codes) = self.codes.take() {
            return self.import_from(&codes);
        }
        let words = self.words().to_owned();
        if self.tab == "Community" && matches!(self.online.get(&words), Some(Some(Err(_)))) {
            self.online.remove(&words);
            self.look();
        } else if row["themes"].is_array() {
            self.inside = row["name"].as_str().map(str::to_owned);
            self.find = String::new();
            self.at = 0;
        } else if !row.is_null()
            && !self
                .steps
                .values()
                .any(|step| matches!(step, Step::Ask(_) | Step::Save))
        {
            // It closes once it's done, as it would end what it runs.
            self.pick(row);
        }
    }

    /// What someone typed, where they're typing.
    fn write(&mut self, change: impl FnOnce(&mut String)) {
        if let Some(codes) = &mut self.codes {
            change(codes);
        } else {
            change(&mut self.find);
            self.at = 0;
            self.look_soon();
        }
    }

    fn key(&mut self, key: &KeyWithModifier) -> bool {
        if self.all.is_null() {
            if key.bare_key == BareKey::Esc {
                self.close();
            }
            return false;
        }
        let shown = self.shown();
        let last = shown.len().saturating_sub(1);
        let row = shown.get(self.at).copied().cloned().unwrap_or_default();
        // What was said is over with the next key.
        self.said = String::new();
        let is_ctrl = key.has_only_modifiers(&[KeyModifier::Ctrl]);
        let is_text = key.has_no_modifiers() || key.has_only_modifiers(&[KeyModifier::Shift]);
        match key.bare_key {
            BareKey::Esc => self.back(&row),
            BareKey::Enter => self.enter(row),
            BareKey::Backspace => self.write(|text| {
                text.pop();
            }),
            BareKey::Char(letter) if is_text => self.write(|text| text.push(letter)),
            _ if self.codes.is_some() => return false,
            BareKey::Tab if key.has_only_modifiers(&[KeyModifier::Shift]) => {
                self.go(self.tabs().len() - 1);
            }
            BareKey::Tab => self.go(1),
            BareKey::Down => self.at = (self.at + 1).min(last),
            BareKey::Up => self.at = self.at.saturating_sub(1),
            BareKey::PageDown => self.at = (self.at + 10).min(last),
            BareKey::PageUp => self.at = self.at.saturating_sub(10),
            BareKey::Char('l') if is_ctrl => {
                self.mode = (self.mode + 1) % MODES.len();
                self.stay(&row);
            }
            BareKey::Char('f') if is_ctrl && self.can_keep() => self.ask_star(row),
            BareKey::Char('o') if is_ctrl && self.can_keep() => self.codes = Some(String::new()),
            BareKey::Char('x') if is_ctrl && self.can_remove(&row) => self.remove(row),
            _ => return false,
        }
        // There can be fewer now.
        self.at = self.at.min(self.shown().len().saturating_sub(1));
        true
    }

    /// The tabs, with the one that's open filled. In a narrow pane they're closer, and then the
    /// first ones go.
    fn tab_line(&self, cols: usize, fill: &str, quiet: &str, base: &str) -> String {
        let mut tabs = self.tabs();
        let long = |tabs: &[&str], gap: usize| {
            tabs.iter().map(|tab| tab.len() + gap).sum::<usize>() + 2 - gap
        };
        let gap = if long(&tabs, 2) <= cols { 2 } else { 1 };
        while tabs[0] != self.tab && long(&tabs, gap) > cols {
            tabs.remove(0);
        }
        let mut line = String::new();
        for (at, tab) in tabs.iter().enumerate() {
            let is_open = *tab == self.tab;
            let is_after = at > 0 && tabs[at - 1] == self.tab;
            // The space on both sides of the open one is filled too.
            line += &match (is_open, is_after, gap) {
                (true, ..) if gap == 2 && at > 0 => format!(" {fill} {tab} {base}"),
                (true, ..) => format!("{fill} {tab} {base}"),
                (_, true, 1) => format!("{quiet}{tab}"),
                (_, true, _) | (_, _, 1) => format!("{quiet} {tab}"),
                _ if at > 0 => format!("{quiet}  {tab}"),
                _ => format!("{quiet} {tab}"),
            };
        }
        line
    }

    /// What the keys do here, on as many lines as it takes.
    fn help(&self, cols: usize, row: &Value) -> Vec<String> {
        let is_deep = self.codes.is_some() || !self.find.is_empty() || self.inside.is_some();
        let is_names = self.tab == "Collections" && self.inside.is_none();
        let (is_list, can_keep) = (self.codes.is_none(), self.can_keep());
        let mode = match MODES[self.mode] {
            "both" => "light and dark",
            mode => mode,
        };
        let keys = [
            ("Enter imports", !is_list),
            ("Enter opens", is_list && is_names),
            ("Enter puts on", is_list && !is_names),
            ("Tab next tab", is_list),
            ("Ctrl+F star", is_list && !is_names && can_keep),
            ("Ctrl+O import", is_list && can_keep),
            ("Ctrl+X remove", is_list && self.can_remove(row)),
            (&format!("Ctrl+L: {mode}"), is_list && !is_names),
            ("Esc goes back", is_deep),
            ("Esc closes", !is_deep),
        ];
        let mut lines = vec![String::new()];
        for (key, _) in keys.iter().filter(|(_, is_there)| *is_there) {
            let line = lines.last_mut().expect("there's always one");
            if line.is_empty() {
                line.push_str(key);
            } else if width(line) + width(key) + 5 <= cols {
                *line += &format!(" · {key}");
            } else {
                lines.push((*key).to_owned());
            }
        }
        lines
    }
}

impl ZellijPlugin for ThemeSpace {
    fn load(&mut self, _: BTreeMap<String, String>) {
        self.said = "Press y to let ThemeSpace change your theme.".to_owned();
        self.tab = "All";
        subscribe(&[
            EventType::Key,
            EventType::RunCommandResult,
            EventType::PermissionRequestResult,
            EventType::PastedText,
            EventType::Timer,
            EventType::Visible,
        ]);
        // The second is for the pane's name and for Zellij's keys, and the third for the names of Zellij's themes.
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
                self.hold_keys(true);
                self.said = "Looking for themes…".to_owned();
                let settings = read_config().config_file_path.unwrap_or_default();
                self.run(Step::Look, include_str!("look.sh"), &[&settings]);
            }
            Event::PermissionRequestResult(PermissionStatus::Denied) => close_self(),
            Event::RunCommandResult(code, out, wrong, context) => {
                let step = context.get("step").and_then(|step| self.steps.remove(step));
                if let Some(step) = step {
                    self.done(step, code, &out, &wrong);
                }
                if self.is_closing {
                    self.close();
                }
            }
            Event::Timer(_) => {
                self.timers = self.timers.saturating_sub(1);
                if self.timers == 0 {
                    self.look();
                }
            }
            Event::PastedText(text) => self.write(|typed| {
                // Several codes can be on a line each.
                typed.extend(text.chars().map(|c| if c.is_control() { ' ' } else { c }));
            }),
            Event::Key(key) => return self.key(&key),
            Event::Visible(is_visible) => {
                self.hold_keys(is_visible);
                return false;
            }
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
        let row = shown.get(self.at).copied().unwrap_or(&Value::Null);
        // It wears the one that's chosen, or the first that says its colors.
        let first = || {
            self.themes()
                .flat_map(|theme| [&theme["dark"], &theme["light"]])
                .find(|half| half.is_object())
        };
        let c = self.half(row).or_else(first).unwrap_or(&Value::Null);
        let base = paint(&c["background"], 48) + &paint(&c["foreground"], 38);
        let (quiet, accent) = (paint(&c["muted"], 38), paint(&c["accent"], 38));
        let ink = paint(&c["foreground"], 38);
        let say = |text: &str| format!("  {quiet}{}", cut(text, cols.saturating_sub(2)));
        let fill = paint(&c["accent"], 48) + &paint(&c["background"], 38);
        let mut lines = vec![self.tab_line(cols, &fill, &quiet, &base), String::new()];
        let (label, typed) = match (&self.codes, &self.inside) {
            (Some(codes), _) => ("Code or link: ".to_owned(), codes),
            (_, Some(name)) => (format!("{name} › "), &self.find),
            _ => ("› ".to_owned(), &self.find),
        };
        let (all, some) = (self.rows().len(), shown.len());
        let count = match &self.codes {
            Some(_) => String::new(),
            None if all == some => all.to_string(),
            None => format!("{some} of {all}"),
        };
        // The end of it is what someone is typing.
        let room = cols.saturating_sub(width(&label) + count.len() + 6);
        let mut typed = typed.as_str();
        while width(typed) > room {
            typed = typed
                .get(typed.chars().next().map_or(0, char::len_utf8)..)
                .unwrap_or_default();
        }
        let gap = " ".repeat(room - width(typed));
        lines.push(format!(
            "  {accent}{label}{ink}{typed}{accent}▏{gap}{quiet}{count}"
        ));
        let help = self.help(cols, row);
        let others = self.all["others"].as_array().into_iter().flatten();
        let others: Vec<_> = others.filter_map(Value::as_str).collect();
        let foot = help.len() + 1 + usize::from(!others.is_empty());
        let room = rows.saturating_sub(lines.len() + foot).max(1);
        let from = self.at.saturating_sub(room / 2);
        let from = from.min(shown.len().saturating_sub(room));
        for (i, theme) in shown.iter().enumerate().skip(from).take(room) {
            let swatches = match (self.half(theme), theme["themes"].is_array()) {
                (_, true) => String::new(),
                (Some(colors), _) => SWATCHES
                    .map(|name| paint(&colors[name], 38) + "██")
                    .concat(),
                _ => "  ".repeat(SWATCHES.len()),
            };
            let (ink_of_note, note) = match (&theme["themes"], &theme["note"]) {
                (Value::Array(ids), _) if ids.len() == 1 => (&quiet, "1 theme".to_owned()),
                (Value::Array(ids), _) => (&quiet, format!("{} themes", ids.len())),
                (_, Value::String(note)) => (&quiet, note.clone()),
                _ if self.is_starred(theme) => (&accent, "★".to_owned()),
                _ => (&quiet, String::new()),
            };
            let name = alone::plain(theme["name"].as_str().unwrap_or_default());
            let name = cut(&name, cols.saturating_sub(22 + width(&note)));
            let back = if i == self.at {
                paint(&c["hover"], 48)
            } else {
                String::new()
            };
            let mark = if theme["on"] == true { "●" } else { " " };
            lines.push(format!(
                "{back}  {swatches}  {accent}{mark} {ink}{name}  {ink_of_note}{note}"
            ));
        }
        if shown.is_empty() {
            lines.push(say(&self.nothing()));
        }
        lines.resize(rows.saturating_sub(foot).max(lines.len()), String::new());
        lines.push(say(&self.said));
        if !others.is_empty() {
            let others = format!("Also changes {}", others.join(", "));
            lines.push(say(&others));
        }
        lines.extend(help.iter().map(|line| say(line)));
        let lines: Vec<_> = lines
            .iter()
            .map(|line| format!("{base}{line}\u{1b}[K"))
            .collect();
        print!("{}\u{1b}[0m", lines.join("\n\r"));
    }
}
