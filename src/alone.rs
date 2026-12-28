//! What ThemeSpace in Zellij does without the hub: it carries the themes, writes the one that's
//! picked as two of Zellij's own, and remembers what was there.
use serde_json::{Map, Value, json};

const THEMES: &str = include_str!("../data/themes.tsv");
const THEME: &str = include_str!("../data/theme.kdl");
const HALVES: [&str; 2] = ["light", "dark"];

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
        installed.retain(|name| !HALVES.map(ours).contains(name));
        installed.sort_by_key(|name| name.to_lowercase());
        installed.dedup();
        Self {
            settings: part(0).to_owned(),
            state: part(1).to_owned(),
            text,
            pick,
            installed,
        }
    }

    /// Every theme: what's worn, those someone put there, `all`'s, those Zellij came with, and
    /// the way back.
    pub fn list(&self, all: Option<Value>, known: &[String]) -> Value {
        let mut all = all.unwrap_or_else(|| {
            let half = |mode: &str| self.pick.as_ref().map_or(Value::Null, |pick| pick[mode].clone());
            json!({ "others": [], "light": half("light"), "dark": half("dark"), "themes": carried() })
        });
        let hubs = all["themes"].as_array().cloned().unwrap_or_default();
        // The hub writes its themes there too, one for each mode.
        let slug = |theme: &Value| {
            let name = theme["name"].as_str().unwrap_or_default().to_lowercase();
            let words = name
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty());
            words.collect::<Vec<_>>().join("-")
        };
        let slugs: Vec<_> = hubs.iter().map(slug).collect();
        let is_hubs = |name: &str| {
            let stem = HALVES
                .iter()
                .find_map(|mode| name.strip_suffix(&format!("-{mode}")));
            self.pick.is_none() && stem.is_some_and(|stem| slugs.iter().any(|slug| slug == stem))
        };
        let own = |name: &String, note: &str| json!({ "own": name, "name": name, "note": note });
        let mine = self.installed.iter().filter(|name| !is_hubs(name));
        let built_in = known
            .iter()
            .filter(|name| !self.installed.contains(name) && !HALVES.map(ours).contains(name));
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
        themes.sort_by_key(|theme| theme["on"] != true);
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
            for half in HALVES {
                // One that's only light or dark, or is for one mode, leaves the other as it is.
                let is_for = theme[half].is_object() && ["both", half].contains(&mode);
                let id = old(half).filter(|id| !is_for && id.is_string());
                let id = id.unwrap_or_else(|| theme["id"].clone());
                let id = id.as_str().unwrap_or_default();
                let kdl = written(id, half).ok_or("Zellij isn't in the hub any more.")?;
                files.extend([format!("{folder}/themes/{}.kdl", ours(half)), kdl]);
                pick.insert(half.to_owned(), id.into());
                if follows {
                    rest += &format!("theme_{half} \"{}\"\n", ours(half));
                }
            }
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

fn names() -> impl Iterator<Item = &'static str> {
    THEMES.lines().next().unwrap_or_default().split(' ')
}

/// The themes it carries, as the hub would say them.
fn carried() -> Vec<Value> {
    let colors = |text: &str| {
        let part = |(at, name): (usize, &str)| {
            Some((
                name.to_owned(),
                format!("#{}", text.get(at * 6..at * 6 + 6)?).into(),
            ))
        };
        let all: Map<_, _> = names().enumerate().filter_map(part).collect();
        if all.is_empty() {
            Value::Null
        } else {
            all.into()
        }
    };
    let theme = |line: &str| {
        let mut parts = line.split('\t');
        let mut part = || parts.next().unwrap_or_default();
        json!({ "id": part(), "name": part(), "light": colors(part()), "dark": colors(part()) })
    };
    THEMES.lines().skip(1).map(theme).collect()
}

/// A theme as Zellij reads it, for one mode, or in its only one.
fn written(id: &str, mode: &str) -> Option<String> {
    let line = THEMES
        .lines()
        .skip(1)
        .find(|line| line.split('\t').next() == Some(id))?;
    let parts: Vec<_> = line.split('\t').collect();
    let [light, dark] = [2, 3].map(|at| parts.get(at).copied().unwrap_or_default());
    let shown = if (mode == "light" && !light.is_empty()) || dark.is_empty() {
        "light"
    } else {
        "dark"
    };
    let colors = if shown == "light" { light } else { dark };
    let mut kdl = THEME
        .replace("{{name}}", parts.get(1)?)
        .replace("{{mode}}", shown)
        .replace("    themespace {", &format!("    {} {{", ours(mode)));
    for (at, name) in names().enumerate() {
        let part = |from: usize| {
            u8::from_str_radix(colors.get(at * 6 + from..at * 6 + from + 2)?, 16).ok()
        };
        let words = format!("{} {} {}", part(0)?, part(2)?, part(4)?);
        kdl = kdl.replace(&format!("{{{{{name}|words}}}}"), &words);
    }
    Some(kdl)
}
