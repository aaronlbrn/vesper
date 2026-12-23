//! Texts shown by the engine, in the language of the interface.
//! They are written in French in the code, and this French is the key of their translations in `messages.json`:
//! `tr!("Manette connectée")`, `tr!("{title} est prêt", title = game.title)`.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Order of the translations in `messages.json`.
const OTHERS: [&str; 8] = ["en", "es", "de", "it", "pt", "ru", "ja", "zh"];

static MESSAGES: LazyLock<HashMap<String, Vec<String>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/messages.json")).unwrap_or_default());

/// A text in the language of the interface. `$name` alone stands for `$name = $name`.
#[macro_export]
macro_rules! tr {
    ($french:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {
        $crate::lang::fill(
            $crate::lang::text($french),
            &[$((stringify!($name), $crate::tr_value!($name $(, $value)?))),*],
        )
    };
}

#[macro_export]
#[doc(hidden)]
macro_rules! tr_value {
    ($name:ident) => {
        $name.to_string()
    };
    ($name:ident, $value:expr) => {
        $value.to_string()
    };
}

/// Marks a French text that `lang::text` translates later, for the constants.
#[macro_export]
macro_rules! fr {
    ($french:literal) => {
        $french
    };
}

/// The French itself when there is no translation.
pub fn text(french: &'static str) -> &'static str {
    text_in(crate::official::current_language(), french)
}

fn text_in(language: &str, french: &'static str) -> &'static str {
    let place = OTHERS.iter().position(|l| *l == language);
    place
        .and_then(|i| MESSAGES.get(french)?.get(i))
        .map_or(french, String::as_str)
}

/// Puts the values in place of their `{name}`. What a value contains is left as it is.
pub fn fill(text: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let known = after
            .split_once('}')
            .and_then(|(name, end)| Some((values.iter().find(|(n, _)| *n == name)?, end)));
        match known {
            Some(((_, value), end)) => {
                out.push_str(value);
                rest = end;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// One digit after the decimal mark of the language.
pub fn decimal(value: f32) -> String {
    let text = format!("{value:.1}");
    match crate::official::current_language() {
        "en" | "ja" | "zh" => text,
        _ => text.replace('.', ","),
    }
}

/// What only a developer understands goes to the journal; the user reads a plain sentence.
pub fn technical(detail: impl std::fmt::Display) -> String {
    logged(detail, tr!("Quelque chose n’a pas fonctionné. Réessayez, ou redémarrez Vesper."))
}

/// `told` is what the user reads; the journal also keeps the reason.
pub fn logged(detail: impl std::fmt::Display, told: String) -> String {
    crate::logs::error(format!("{told} [{detail}]"));
    told
}

/// The language of Windows, before the interface has given its own.
pub fn of_windows() -> &'static str {
    language_of(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}

/// The low ten bits name the language, the others its country.
fn language_of(windows_id: u16) -> &'static str {
    match windows_id & 0x3ff {
        0x0c => "fr",
        0x0a => "es",
        0x07 => "de",
        0x10 => "it",
        0x16 => "pt",
        0x19 => "ru",
        0x11 => "ja",
        0x04 => "zh",
        _ => "en",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_given_in_the_language_of_the_interface() {
        assert_eq!(text_in("fr", "Manette connectée"), "Manette connectée");
        assert_eq!(text_in("en", "Manette connectée"), "Controller connected");
        assert_eq!(text_in("zh", "Manette connectée"), "手柄已连接");
        assert_eq!(text_in("en", "jamais traduit"), "jamais traduit");
    }

    #[test]
    fn values_take_their_place_whatever_they_contain() {
        let title = "{name} & Co";
        assert_eq!(tr!("{title} : {name}", title, name = 3), "{name} & Co : 3");
        assert_eq!(fill("{inconnu} reste", &[]), "{inconnu} reste");
    }

    #[test]
    fn windows_gives_its_language() {
        assert_eq!(language_of(0x040c), "fr");
        assert_eq!(language_of(0x0c0c), "fr", "French of Canada");
        assert_eq!(language_of(0x0416), "pt");
        assert_eq!(language_of(0x0415), "en", "Polish is not translated");
    }
}
