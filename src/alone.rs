//! What ThemeSpace in Zellij does without the hub: it carries the themes, writes the one that's
//! picked as two of Zellij's own, and remembers what was there, and what someone starred or imported.
use serde_json::{Map, Value, json};

const THEMES: &str = include_str!("../data/themes.tsv");
const THEME: &str = include_str!("../data/theme.kdl");
const HALVES: [&str; 2] = ["light", "dark"];

/// Whether it's one of ours, or the hub's.
fn is_ours(name: &str) -> bool {
    ["themespace", "themespace-hub"]
        .iter()
        .any(|own| HALVES.iter().any(|half| name == format!("{own}-{half}")))
}

/// What `look.sh` found.
#[derive(Default)]
pub struct Found {
    pub settings: String,
    pub state: String,
    /// The settings, if there's such a file.
    text: Option<String>,
    /// What was picked here, if Zellij still wears it.
    pub pick: Option<Value>,
    /// The themes in the person's own files.
    installed: Vec<String>,
    library: Library,
}

/// The person's favorites, by ID, and the themes from online that they starred or imported.
#[derive(Default)]
struct Library {
    favorites: Vec<String>,
    themes: Vec<Value>,
}

fn ours(mode: &str) -> String {
    format!("themespace-{mode}")
}

/// Each line, how deep in braces it starts, and its first two words.
fn lines(text: &str) -> impl Iterator<Item = (&str, i32, [&str; 2])> {
    let mut depth = 0;
    text.split_inclusive('\n').map(move |line| {
        let code = line.split("//").next().unwrap_or_default();
        let at = depth;
        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
        let mut words = code.split_whitespace();
        let mut word = || words.next().unwrap_or_default();
        (line, at, [word(), word()])
    })
}

/// The settings without what says the theme, and those lines.
fn apart(text: &str) -> (String, String) {
    let (theirs, rest): (Vec<_>, Vec<_>) = lines(text).partition(|(_, depth, [word, _])| {
        *depth == 0 && matches!(*word, "theme" | "theme_dark" | "theme_light")
    });
    let joined = |all: Vec<(&str, _, _)>| all.iter().map(|(line, ..)| *line).collect();
    (joined(rest), joined(theirs))
}

/// The names of the themes in a file, which are in a `themes` block.
fn named(text: &str) -> Vec<String> {
    let mut is_in = false;
    let mut names = Vec::new();
    for (_, depth, [word, _]) in lines(text) {
        match depth {
            0 => is_in = word.trim_end_matches('{') == "themes",
            1 if is_in && !["", "}"].contains(&word) => {
                names.push(word.trim_end_matches('{').trim_matches('"').to_owned());
            }
            _ => {}
        }
    }
    names
}

impl Found {
    pub fn new(parts: &[&str]) -> Self {
        let part = |at: usize| parts.get(at).copied().unwrap_or_default();
        let text = part(2).strip_prefix('\n').map(str::to_owned);
        let (_, worn) = apart(text.as_deref().unwrap_or_default());
        let pick = serde_json::from_str(part(3)).ok().filter(|pick: &Value| {
            let name = pick["own"].as_str().map_or(ours("dark"), str::to_owned);
            worn.contains(&format!("\"{name}\""))
        });
        let mut installed = named(part(4));
        installed.extend(named(text.as_deref().unwrap_or_default()));
        installed.retain(|name| !is_ours(name));
        installed.sort_by_key(|name| name.to_lowercase());
        installed.dedup();
        Self {
            settings: part(0).to_owned(),
            state: part(1).to_owned(),
            text,
            pick,
            installed,
            library: Library::new(part(5)),
        }
    }

    /// The themes from online that are kept: starred, imported, or worn.
    fn kept(&self) -> impl Iterator<Item = &Value> {
        let worn = self
            .pick
            .iter()
            .filter_map(|pick| pick["themes"].as_array());
        self.library.themes.iter().chain(worn.flatten())
    }

    /// Makes a theme a favorite or not one any more, or puts it in Mine or takes it out, and gives
    /// what `save.sh` is to write for it.
    pub fn keep(&mut self, theme: &Value, is_starred: bool) -> [String; 2] {
        let id = theme["id"].as_str().unwrap_or_default();
        let Library { favorites, themes } = &mut self.library;
        favorites.retain(|starred| starred != id);
        if is_starred {
            favorites.insert(0, id.to_owned());
        }
        if theme["from"].is_object() {
            themes.retain(|one| one["id"] != id);
            // It's forgotten once it's neither.
            if is_starred || theme["mine"] == true {
                let mut one = theme["from"].clone();
                one["mine"] = (theme["mine"] == true).into();
                themes.insert(0, one);
            }
        }
        let all = json!({ "favorites": favorites, "themes": themes });
        let at = self.state.trim_end_matches(".json");
        [format!("{at}-library.json"), all.to_string()]
    }

    /// Every theme: those someone put there, `all`'s, those Zellij came with, and the way back.
    pub fn list(&self, all: Option<Value>, known: &[String]) -> Value {
        let mut all = all.unwrap_or_else(|| {
            let half = |mode: &str| {
                self.pick
                    .as_ref()
                    .map_or(Value::Null, |pick| pick[mode].clone())
            };
            let (mut themes, collections) = carried();
            for one in self.kept() {
                let taken = Table::new(one["names"].as_str().unwrap_or_default());
                let taken = taken.and_then(|table| table.theme(one["line"].as_str()?));
                if let Some(mut theme) = taken
                    && !themes.iter().any(|known| known["id"] == theme["id"])
                {
                    theme["mine"] = one["mine"].clone();
                    themes.insert(0, theme);
                }
            }
            json!({
                "others": [],
                "light": half("light"),
                "dark": half("dark"),
                "favorites": self.library.favorites,
                "collections": collections,
                "themes": themes,
            })
        });
        let hubs = all["themes"].as_array().cloned().unwrap_or_default();
        let own = |name: &String, note: &str| json!({ "own": name, "name": name, "note": note, "mine": note == "installed" });
        let mine = self.installed.iter();
        let built_in = known
            .iter()
            .filter(|name| !self.installed.contains(name) && !is_ours(name));
        let mut themes: Vec<_> = mine.map(|name| own(name, "installed")).collect();
        themes.extend(hubs);
        themes.extend(built_in.map(|name| own(name, "built in")));
        let picked = self.pick.as_ref().map_or(&Value::Null, |pick| &pick["own"]);
        for theme in &mut themes {
            let is_on = match theme.get("own") {
                Some(name) => name == picked,
                None => picked.is_null() && HALVES.iter().any(|mode| all[mode] == theme["id"]),
            };
            theme["on"] = is_on.into();
        }
        if self.pick.is_some() {
            themes.push(json!({ "forget": true, "name": "My own settings" }));
        }
        all["themes"] = themes.into();
        all
    }

    /// What `save.sh` is to write for a theme of the list, for `mode`.
    pub fn wear(&self, theme: &Value, mode: &str, follows: bool) -> Result<Vec<String>, String> {
        let text = self.text.as_deref().unwrap_or_default();
        let (mut rest, worn) = apart(text);
        let ended = |mut text: String| {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text
        };
        let old = |key: &str| self.pick.as_ref().map(|pick| pick[key].clone());
        // If they changed something since, that stays.
        let is_same = old("made").is_none_or(|made| made == *text);
        if theme["forget"] == true {
            let was = old("was").filter(|_| is_same).unwrap_or_default();
            let was = was.as_str().map_or_else(
                || {
                    ended(rest)
                        + old("theirs")
                            .unwrap_or_default()
                            .as_str()
                            .unwrap_or_default()
                },
                str::to_owned,
            );
            return Ok(vec![
                self.state.clone(),
                String::new(),
                self.settings.clone(),
                was,
            ]);
        }
        rest = ended(rest);
        let mut files = Vec::new();
        let mut pick = Map::new();
        if let Some(name) = theme["own"].as_str() {
            rest += &format!("theme \"{name}\"\n");
            pick.insert("own".to_owned(), name.into());
        } else {
            let (folder, _) = self.settings.rsplit_once('/').unwrap_or_default();
            let mut online = Vec::new();
            for half in HALVES {
                // One that's only light or dark, or is for one mode, leaves the other as it is.
                let is_for = theme[half].is_object() && ["both", half].contains(&mode);
                let id = old(half).filter(|id| !is_for && id.is_string());
                let id = id.unwrap_or_else(|| theme["id"].clone());
                let id = id.as_str().unwrap_or_default();
                // One that's only from the hub has no colors here.
                let mut from = self.kept().chain([&theme["from"]]);
                let from = from.find(|one| one["id"] == id);
                let kdl = written(id, from, half).ok_or(super::GONE)?;
                if let Some(from) = from {
                    let mut from = from.clone();
                    // Only the library says that.
                    from["mine"] = false.into();
                    online.push(from);
                }
                files.extend([format!("{folder}/themes/{}.kdl", ours(half)), kdl]);
                pick.insert(half.to_owned(), id.into());
                if follows {
                    rest += &format!("theme_{half} \"{}\"\n", ours(half));
                }
            }
            pick.insert("themes".to_owned(), online.into());
            if !follows {
                rest += &format!("theme \"{}\"\n", ours("dark"));
            }
        }
        let was = match &self.text {
            // Kept as it was, if nothing else changed since.
            Some(text) => old("was").unwrap_or_else(|| text.clone().into()),
            None => "".into(),
        };
        pick.insert("was".to_owned(), if is_same { was } else { Value::Null });
        pick.insert(
            "theirs".to_owned(),
            old("theirs").unwrap_or_else(|| worn.into()),
        );
        pick.insert("made".to_owned(), rest.clone().into());
        files.extend([self.state.clone(), Value::from(pick).to_string()]);
        files.extend([self.settings.clone(), rest]);
        Ok(files)
    }
}

impl Library {
    fn new(text: &str) -> Self {
        let all: Value = serde_json::from_str(text).unwrap_or_default();
        let list = |name: &str| all[name].as_array().cloned().unwrap_or_default();
        let favorites = list("favorites").into_iter();
        Self {
            favorites: favorites
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect(),
            themes: list("themes"),
        }
    }
}

/// The colors' names in a table of themes, in the order of each theme's colors.
struct Table<'a>(Vec<&'a str>);

impl<'a> Table<'a> {
    /// Nothing if it lacks a color the themes here have. One from online can have more, or
    /// have them in another order.
    fn new(first: &'a str) -> Option<Self> {
        let names = |line: &'a str| line.split('\t').next().unwrap_or_default().split(' ');
        let table = Self(names(first).collect());
        let mut needed = names(THEMES.lines().next().unwrap_or_default());
        needed.all(|name| table.0.contains(&name)).then_some(table)
    }

    fn colors(&self, half: &str) -> Value {
        if half.is_empty() {
            return Value::Null;
        }
        let part = |(at, name): (usize, &&str)| {
            let color = half.get(at * 6..at * 6 + 6)?;
            Some(((*name).to_owned(), format!("#{color}").into()))
        };
        let all: Map<_, _> = self.0.iter().enumerate().filter_map(part).collect();
        all.into()
    }

    /// A theme from online, if the line is plainly one, as anyone can publish one.
    fn theme(&self, line: &str) -> Option<Value> {
        let mut parts = line.split('\t');
        let [id, name, light, dark] = std::array::from_fn(|_| parts.next());
        let (id, light, dark) = (id.filter(|id| is_id(id))?, light?, dark?);
        let is_half = |half: &str| {
            half.is_empty()
                || half.len() == 6 * self.0.len() && half.bytes().all(|b| b.is_ascii_hexdigit())
        };
        if !is_half(light) || !is_half(dark) || light.len() + dark.len() == 0 {
            return None;
        }
        let (id, name) = (id.to_lowercase(), plain(name?));
        let line = [&*id, &name, light, dark].join("\t");
        Some(json!({
            "id": id,
            "name": name,
            "light": self.colors(light),
            "dark": self.colors(dark),
            // How it's kept, as the plugin doesn't carry it.
            "from": { "id": id, "names": self.0.join(" "), "line": line },
        }))
    }
}

pub fn is_id(id: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    (1..=64).contains(&id.len()) && !id.starts_with('-') && id.chars().all(is_plain)
}

/// A name that's safe to show, and to put in a comment of Zellij's: one line, and not a long one.
pub fn plain(name: &str) -> String {
    let is_break = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    name.chars()
        .take(60)
        .map(|c| if is_break(c) { ' ' } else { c })
        .collect()
}

/// The themes in an answer from ThemeSpace, or nothing if it isn't one.
pub fn online(text: &str) -> Option<Vec<Value>> {
    let mut lines = text.lines();
    let table = Table::new(lines.next()?)?;
    Some(lines.filter_map(|line| table.theme(line)).collect())
}

/// The codes in what someone typed: codes, or links that end in one. Nothing if there's something
/// else in it.
pub fn codes(text: &str) -> Option<Vec<String>> {
    let words = text.split(|c: char| c.is_whitespace() || c == ',');
    let words = words.filter(|word| !word.is_empty());
    let codes: Vec<_> = words
        .map(|word| {
            let path = word.split(['?', '#']).next().unwrap_or_default();
            let last = path.trim_end_matches('/').rsplit('/').next();
            last.unwrap_or_default().replace('-', "").to_uppercase()
        })
        .collect();
    let is_code = |code: &String| {
        (5..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    (!codes.is_empty() && codes.iter().all(is_code)).then_some(codes)
}

/// The themes it carries and the collections they're in, as the hub would say them.
fn carried() -> (Vec<Value>, Vec<Value>) {
    let first = THEMES.lines().next().unwrap_or_default();
    let names = first.split('\t').nth(1).unwrap_or_default().split('|');
    let mut collections: Vec<(&str, Vec<&str>)> = names.map(|name| (name, Vec::new())).collect();
    let Some(table) = Table::new(first) else {
        return Default::default();
    };
    let mut themes = Vec::new();
    for line in THEMES.lines().skip(1) {
        let parts: Vec<_> = line.split('\t').collect();
        let [id, name, light, dark, _, inside] = parts[..] else {
            continue;
        };
        for name in inside.split('|') {
            if let Some((_, ids)) = collections.iter_mut().find(|(one, _)| *one == name) {
                ids.push(id);
            }
        }
        themes.push(json!({
            "id": id,
            "name": name,
            "light": table.colors(light),
            "dark": table.colors(dark),
            "official": true,
        }));
    }
    let collections = collections.into_iter();
    let collections = collections.map(|(name, ids)| json!({ "name": name, "themes": ids }));
    (themes, collections.collect())
}

/// A theme as Zellij reads it, for one mode, or in its only one. `from` is how one from online
/// is kept.
fn written(id: &str, from: Option<&Value>, mode: &str) -> Option<String> {
    let carried = THEMES.lines().skip(1);
    let carried = carried.filter(|line| line.split('\t').next() == Some(id));
    let theme = match carried.last() {
        Some(line) => Table::new(THEMES.lines().next()?)?.theme(line)?,
        None => Table::new(from?["names"].as_str()?)?.theme(from?["line"].as_str()?)?,
    };
    let shown = if (mode == "light" && theme["light"].is_object()) || theme["dark"].is_null() {
        "light"
    } else {
        "dark"
    };
    let mut kdl = THEME
        .replace("{{mode}}", shown)
        .replace("    themespace {", &format!("    {} {{", ours(mode)));
    for (name, color) in theme[shown].as_object()? {
        let color = color.as_str()?;
        let part = |from: usize| u8::from_str_radix(color.get(from..from + 2)?, 16).ok();
        let words = format!("{} {} {}", part(1)?, part(3)?, part(5)?);
        kdl = kdl.replace(&format!("{{{{{name}|words}}}}"), &words);
    }
    // The last, as anyone can write anything in it.
    Some(kdl.replace("{{name}}", theme["name"].as_str()?))
}
