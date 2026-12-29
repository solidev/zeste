//! The plural rules `zeste messages` gives a new `.po` file, per language:
//! gettext's usual headers. The translator may change them; the file's
//! header is what counts.

/// `one`: languages without plurals (`nplurals=1`).
const ONE: &str = "nplurals=1; plural=0;";
/// `n > 1`: French, Brazilian Portuguese (zero is singular).
const ABOVE_ONE: &str = "nplurals=2; plural=(n > 1);";
/// `n != 1`: English, German, Spanish, Italian, most others.
const NOT_ONE: &str = "nplurals=2; plural=(n != 1);";
/// Polish.
const POLISH: &str =
    "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);";
/// Russian, Ukrainian, Belarusian, Serbian, Croatian, Bosnian.
const SLAVIC: &str = "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);";
/// Czech, Slovak.
const CZECH: &str = "nplurals=3; plural=(n==1) ? 0 : (n>=2 && n<=4) ? 1 : 2;";
/// Arabic.
const ARABIC: &str = "nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5);";

/// The `Plural-Forms` of a language's code (`fr`, `pt_br`): gettext's
/// usual one, `nplurals=2; plural=(n != 1);` for a language this table
/// does not know.
pub fn default_plural_forms(code: &str) -> &'static str {
    match code {
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" => ONE,
        "fr" | "pt_br" => ABOVE_ONE,
        "pl" => POLISH,
        "ru" | "uk" | "be" | "sr" | "hr" | "bs" => SLAVIC,
        "cs" | "sk" => CZECH,
        "ar" => ARABIC,
        _ => NOT_ONE,
    }
}
