//! Item identity from a receipt line name (ADR-0009, web only).
//!
//! Tills print the same product many ways: truncated to about 20 characters,
//! abbreviated per chain, with the brand misspelled and the size glued on or left
//! without a unit (`KNZLER SNGLES KJU 65`, `POP MIE AYAM 75G`, `NESTLE PURE LIFE 600`).
//! `identify` turns a printed name into a grouping key, a readable name, and a
//! parsed size, so prices can be compared over time and per 100 ml or 100 g.
//!
//! The dictionaries are shared by every account (they describe Indonesian receipts,
//! not anyone's shopping). Only expansions that are unambiguous are listed; anything
//! unknown is kept as printed, so a wrong guess never merges two products.

use std::sync::LazyLock;

use fancy_regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Ml,
    G,
}

impl Unit {
    fn short(self) -> &'static str {
        match self {
            Unit::Ml => "ml",
            Unit::G => "g",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Size {
    /// Amount per piece, in ml or g (litres and kilograms are converted).
    pub amount: f64,
    pub unit: Option<Unit>,
    /// Pieces per pack: 2 for `2X137`; 1 otherwise.
    pub pack: u32,
}

impl Size {
    /// Total contents in ml or g, when the unit is known.
    pub fn total(&self) -> Option<(f64, Unit)> {
        self.unit.map(|u| (self.amount * self.pack as f64, u))
    }

    fn key(&self) -> String {
        let unit = self.unit.map_or("", Unit::short);
        if self.pack > 1 {
            format!("{}x{}{unit}", self.pack, trim_number(self.amount))
        } else {
            format!("{}{unit}", trim_number(self.amount))
        }
    }

    /// `600 ml`, `2 L`, `2 × 137 g`, `25` (unit unknown).
    pub fn label(&self) -> String {
        let one = match self.unit {
            Some(Unit::Ml) if self.amount >= 1000.0 => {
                format!("{} L", decimal(self.amount / 1000.0))
            }
            Some(Unit::G) if self.amount >= 1000.0 => {
                format!("{} kg", decimal(self.amount / 1000.0))
            }
            Some(unit) => format!("{} {}", decimal(self.amount), unit.short()),
            None => decimal(self.amount),
        };
        if self.pack > 1 {
            format!("{} × {one}", self.pack)
        } else {
            one
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemIdentity {
    /// Groups purchases of one product: brand and words, then size.
    pub key: String,
    /// `Kanzler Singles Keju 65 g`.
    pub display: String,
    pub brand: Option<&'static str>,
    pub size: Option<Size>,
    /// A promotion or discount line (`DISC50%`): kept, but not a regular price.
    pub promo: bool,
}

impl ItemIdentity {
    /// Price per 100 ml or 100 g for a price paid per pack, with its basis label.
    pub fn per_hundred(&self, unit_price: f64) -> Option<(f64, &'static str)> {
        let (total, unit) = self.size.as_ref()?.total()?;
        if total <= 0.0 {
            return None;
        }
        let basis = match unit {
            Unit::Ml => "100 ml",
            Unit::G => "100 g",
        };
        Some((unit_price / total * 100.0, basis))
    }
}

struct Brand {
    display: &'static str,
    /// Upper-case token sequences as printed, after abbreviation expansion.
    spellings: &'static [&'static str],
    /// The unit a bare size number means for this brand (`NESTLE PURE LIFE 600`).
    unit: Option<Unit>,
}

const BRANDS: &[Brand] = &[
    Brand {
        display: "Le Minerale",
        spellings: &["LE MINERALE", "LEMINERALE", "LE MINERAL"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Nestle Pure Life",
        spellings: &["NESTLE PURE LIFE"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Aqua",
        spellings: &["AQUA"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Ultra",
        spellings: &["ULTRA"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Frestea",
        spellings: &["FRESTEA"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Teh Botol Sosro",
        spellings: &["TEH BOTOL SOSRO"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Sovia",
        spellings: &["SOVIA"],
        unit: Some(Unit::Ml),
    },
    Brand {
        display: "Pop Mie",
        spellings: &["POP MIE", "POPMIE"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Indomie",
        spellings: &["INDOMIE"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Indofood",
        spellings: &["INDOFOOD"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Kanzler",
        spellings: &["KANZLER"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Nutrijel",
        spellings: &["NUTRIJEL"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Oreo",
        spellings: &["OREO"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Lexus",
        spellings: &["LEXUS"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Luwak",
        spellings: &["LUWAK"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Sari Roti",
        spellings: &["SARI ROTI"],
        unit: Some(Unit::G),
    },
    Brand {
        display: "Kopiko",
        spellings: &["KOPIKO"],
        unit: None,
    },
    Brand {
        display: "ABC",
        spellings: &["ABC"],
        unit: None,
    },
    Brand {
        display: "Tong Tji",
        spellings: &["TONG TJI"],
        unit: None,
    },
];

/// Abbreviations printed for whole words, mapped to the word.
const WORDS: &[(&str, &str)] = &[
    ("AYM", "AYAM"),
    ("KCNG", "KACANG"),
    ("COKL", "COKLAT"),
    ("CKLT", "COKLAT"),
    ("KJU", "KEJU"),
    ("ORGL", "ORIGINAL"),
    ("ORI", "ORIGINAL"),
    ("STRW", "STRAWBERRY"),
    ("BISC", "BISKUIT"),
    ("SNGLES", "SINGLES"),
    ("SANDW", "SANDWICH"),
    ("WNDRLND", "WONDERLAND"),
    ("JASM", "JASMINE"),
    ("PWD", "POWDER"),
    ("WHT", "WHITE"),
    ("CHO", "CHOCOLATE"),
    ("VAN", "VANILLA"),
    ("BTL", "BOTOL"),
];

/// Abbreviations that span punctuation, replaced before splitting.
const PHRASES: &[(&str, &str)] = &[("M/GORENG", "MINYAK GORENG"), ("I/F", "INDOFOOD")];

/// Words that mark a promotion line rather than a product name.
const PROMO_MARKS: &[&str] = &["DISC", "DISKON", "PROMO", "HEMAT", "GRATIS", "BONUS"];

static PACK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?<![\d.,])(\d{1,3})\s*[X×]\s*(\d+(?:[.,]\d+)?)\s*(ML|LTR|LT|L|GRM|GR|G|KG|CC)?(?![A-Z0-9])")
        .expect("valid pack regex")
});
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?<![\d.,])(\d+(?:[.,]\d+)?)\s*(ML|LTR|LT|L|GRM|GR|G|KG|CC)(?![A-Z0-9])")
        .expect("valid size regex")
});
/// Three dimensions (`60X40X6`) describe furniture, not a pack.
static DIMENSIONS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+\s*[X×]\s*\d+\s*[X×]\s*\d+").expect("valid dimensions regex"));

fn to_amount(number: &str, unit: Option<&str>) -> (f64, Option<Unit>) {
    let value: f64 = number.replace(',', ".").parse().unwrap_or(0.0);
    match unit {
        Some("ML") | Some("CC") => (value, Some(Unit::Ml)),
        Some("L") | Some("LT") | Some("LTR") => (value * 1000.0, Some(Unit::Ml)),
        Some("G") | Some("GR") | Some("GRM") => (value, Some(Unit::G)),
        Some("KG") => (value * 1000.0, Some(Unit::G)),
        _ => (value, None),
    }
}

/// Edit distance, for brand and chain names misspelled by a character.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            row.push((prev[j] + cost).min(prev[j + 1] + 1).min(row[j] + 1));
        }
        prev = row;
    }
    prev[b.len()]
}

/// Finds the brand at the start of `tokens`: exact spellings first, then a single
/// word one edit away from a brand of six letters or more (`KNZLER`, `KANZLR` ->
/// Kanzler; `FRSTEA` -> Frestea). Short brands need an exact match: one edit is a
/// large share of `ULTRA`.
fn find_brand(tokens: &[String]) -> Option<(&'static Brand, usize)> {
    for brand in BRANDS {
        for spelling in brand.spellings {
            let words: Vec<&str> = spelling.split(' ').collect();
            if tokens.len() >= words.len() && tokens.iter().zip(&words).all(|(t, w)| t == w) {
                return Some((brand, words.len()));
            }
        }
    }
    let first = tokens.first()?;
    if first.len() < 5 {
        return None;
    }
    BRANDS
        .iter()
        .filter(|b| !b.spellings[0].contains(' ') && b.spellings[0].len() >= 6)
        .find(|b| edit_distance(first, b.spellings[0]) == 1)
        .map(|b| (b, 1))
}

fn title(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn trim_number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

/// `1.5` -> `1,5`: sizes read in the Indonesian style, like the amounts beside them.
fn decimal(value: f64) -> String {
    trim_number(value).replace('.', ",")
}

pub fn identify(raw: &str) -> ItemIdentity {
    let mut text = raw.trim().to_uppercase();

    let promo = PROMO_MARKS.iter().any(|m| text.contains(m)) || text.contains('%');
    for (from, to) in PHRASES {
        text = text.replace(from, &format!(" {to} "));
    }

    // Size, before punctuation is stripped, so `1,5L` and `2X137` survive.
    let mut size = None;
    if !DIMENSIONS.is_match(&text).unwrap_or(false) {
        // Copy the groups out: the captures borrow `text`, which is edited below.
        let groups =
            |re: &Regex, text: &str| -> Option<(std::ops::Range<usize>, Vec<Option<String>>)> {
                let caps = re.captures(text).ok().flatten()?;
                let span = caps.get(0)?.range();
                Some((
                    span,
                    (1..caps.len())
                        .map(|i| caps.get(i).map(|m| m.as_str().to_string()))
                        .collect(),
                ))
            };
        if let Some((span, g)) = groups(&PACK, &text) {
            let pack: u32 = g[0].as_deref().unwrap_or("1").parse().unwrap_or(1);
            let (amount, unit) = to_amount(g[1].as_deref().unwrap_or("0"), g[2].as_deref());
            if pack > 1 && amount > 0.0 {
                size = Some(Size { amount, unit, pack });
                text.replace_range(span, " ");
            }
        }
        if size.is_none()
            && let Some((span, g)) = groups(&AMOUNT, &text)
        {
            let (amount, unit) = to_amount(g[0].as_deref().unwrap_or("0"), g[1].as_deref());
            if amount > 0.0 {
                size = Some(Size {
                    amount,
                    unit,
                    pack: 1,
                });
                text.replace_range(span, " ");
            }
        }
    }

    let mut tokens: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .filter(|t| !PROMO_MARKS.iter().any(|m| t.starts_with(m)))
        .map(str::to_string)
        .collect();

    // A trailing number with no unit (`... 600`, `AYM75`) is the size when it is
    // large enough to be one; small numbers are left as part of the name.
    if size.is_none()
        && let Some(last) = tokens.pop()
    {
        let split = last.find(|c: char| c.is_ascii_digit());
        let (word, number) = match split {
            Some(at) if last[at..].chars().all(|c| c.is_ascii_digit()) => {
                (last[..at].to_string(), last[at..].to_string())
            }
            _ => (last.clone(), String::new()),
        };
        match number.parse::<f64>() {
            Ok(value) if value >= 10.0 => {
                if !word.is_empty() {
                    tokens.push(word);
                }
                size = Some(Size {
                    amount: value,
                    unit: None,
                    pack: 1,
                });
            }
            _ => tokens.push(last),
        }
    }

    for token in &mut tokens {
        if let Some((_, word)) = WORDS.iter().find(|(abbr, _)| abbr == token) {
            *token = (*word).to_string();
        }
    }

    let brand = find_brand(&tokens);
    if let (Some((brand, _)), Some(size)) = (brand, size.as_mut())
        && size.unit.is_none()
    {
        size.unit = brand.unit;
    }
    let rest: Vec<String> = tokens
        .iter()
        .skip(brand.map_or(0, |(_, n)| n))
        .cloned()
        .collect();

    let mut words: Vec<String> = Vec::new();
    if let Some((brand, _)) = brand {
        words.push(brand.display.to_string());
    }
    words.extend(rest.iter().map(|w| title(w)));
    let name = if words.is_empty() {
        raw.trim().to_string()
    } else {
        words.join(" ")
    };

    let mut key = name.to_lowercase();
    let mut display = name;
    if let Some(size) = &size {
        key = format!("{key}|{}", size.key());
        display = format!("{display} {}", size.label());
    }

    ItemIdentity {
        key,
        display,
        brand: brand.map(|(b, _)| b.display),
        size,
        promo,
    }
}

/// Whether two known sizes cannot be the same product. Unknown sizes never conflict;
/// an unknown unit compares by number.
pub fn sizes_conflict(a: Option<&Size>, b: Option<&Size>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let amounts_differ =
        (a.amount * f64::from(a.pack) - b.amount * f64::from(b.pack)).abs() > 0.001;
    let units_differ = matches!((a.unit, b.unit), (Some(x), Some(y)) if x != y);
    amounts_differ || units_differ
}

/// `dwr` for `dower`, `kju` for `keju`: same first letter, the rest in order.
fn abbreviates(short: &str, long: &str) -> bool {
    if short.len() < 2 || short.len() >= long.len() || !short.chars().all(char::is_alphabetic) {
        return false;
    }
    if short.chars().next() != long.chars().next() {
        return false;
    }
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|l| l == c))
}

fn words_match(a: &str, b: &str) -> bool {
    a == b
        || abbreviates(a, b)
        || abbreviates(b, a)
        || (a.len().min(b.len()) >= 5
            && a.chars().chain(b.chars()).all(char::is_alphabetic)
            && edit_distance(a, b) == 1)
}

/// Whether two products look like one printed two ways. Only ever a suggestion: every
/// word of the shorter name must match, starting with the first, with at most one word
/// left over, so `Singles Keju` and `Singles Hot` are never offered as one.
pub fn might_be_same(a: &ItemIdentity, b: &ItemIdentity) -> bool {
    if a.key == b.key || sizes_conflict(a.size.as_ref(), b.size.as_ref()) {
        return false;
    }
    let words = |i: &ItemIdentity| -> Vec<String> {
        let name = i.key.split('|').next().unwrap_or_default();
        name.split_whitespace().map(str::to_string).collect()
    };
    let (mut short, mut long) = (words(a), words(b));
    if short.len() > long.len() {
        std::mem::swap(&mut short, &mut long);
    }
    if short.len() < 2 || long.len() - short.len() > 1 || !words_match(&short[0], &long[0]) {
        return false;
    }
    short.iter().all(|word| {
        // Each word can be used once.
        match long.iter().position(|other| words_match(word, other)) {
            Some(at) => {
                long.remove(at);
                true
            }
            None => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(raw: &str) -> String {
        identify(raw).display
    }

    #[test]
    fn reads_the_names_on_real_indonesian_receipts() {
        assert_eq!(display("KNZLER SNGLES KJU 65"), "Kanzler Singles Keju 65 g");
        assert_eq!(
            display("KANZLR BAKSO ORI 48G"),
            "Kanzler Bakso Original 48 g"
        );
        assert_eq!(display("NESTLE PURE LIFE 600"), "Nestle Pure Life 600 ml");
        assert_eq!(display("LE MINERALE 600ML"), "Le Minerale 600 ml");
        assert_eq!(display("POP MIE AYAM 75G"), "Pop Mie Ayam 75 g");
        assert_eq!(display("POP MIE PD.DWR AYM75"), "Pop Mie Pd Dwr Ayam 75 g");
        assert_eq!(display("ULTRA KCNG HIJAU 250"), "Ultra Kacang Hijau 250 ml");
        assert_eq!(display("FRSTEA TEH MADU 350"), "Frestea Teh Madu 350 ml");
        assert_eq!(display("SOVIA M/GORENG 2L"), "Sovia Minyak Goreng 2 L");
        assert_eq!(
            display("I/F BISC.WNDRLND 300"),
            "Indofood Biskuit Wonderland 300 g"
        );
        assert_eq!(
            display("OREO CHO & VAN 2X137"),
            "Oreo Chocolate Vanilla 2 × 137 g"
        );
        assert_eq!(
            display("LUWAK WHT ORGL 20X20"),
            "Luwak White Original 20 × 20 g"
        );
        assert_eq!(
            display("LEXUS SANDW COKL 190"),
            "Lexus Sandwich Coklat 190 g"
        );
        assert_eq!(
            display("NUTRIJEL PWD.STRW.15"),
            "Nutrijel Powder Strawberry 15 g"
        );
        assert_eq!(display("KOPIKO 78C 240ML"), "Kopiko 78c 240 ml");
        assert_eq!(display("ABC ORANGE 525ML"), "ABC Orange 525 ml");
    }

    #[test]
    fn spellings_of_one_product_share_a_key() {
        let key = identify("LE MINERALE 600ML").key;
        assert_eq!(identify("Le Minerale 600 ml").key, key);
        assert_eq!(identify("LE MINERALE 0,6L").key, key);
        assert_eq!(identify("le  minerale 600ml").key, key);
        // Different variants and sizes stay apart.
        assert_ne!(identify("LE MINERALE 1500ML").key, key);
        assert_ne!(
            identify("POP MIE AYAM 75G").key,
            identify("POP MIE PD.DWR AYM75").key
        );
        assert_ne!(
            identify("KNZLER SNGLES KJU 65").key,
            identify("KNZLER SNGLES HOT 65").key
        );
    }

    #[test]
    fn identifying_a_display_name_gives_the_same_product() {
        for raw in [
            "KNZLER SNGLES KJU 65",
            "OREO CHO & VAN 2X137",
            "SOVIA M/GORENG 2L",
            "LE MINERALE 0,6L",
        ] {
            let first = identify(raw);
            assert_eq!(identify(&first.display).key, first.key, "{raw}");
        }
    }

    #[test]
    fn prices_per_hundred_from_the_pack_size() {
        let water = identify("LE MINERALE 600ML");
        assert_eq!(water.per_hundred(3_600.0), Some((600.0, "100 ml")));
        let oil = identify("SOVIA M/GORENG 2L");
        assert_eq!(oil.per_hundred(26_950.0), Some((1_347.5, "100 ml")));
        let biscuits = identify("OREO CHO & VAN 2X137");
        assert_eq!(
            biscuits.per_hundred(19_800.0).map(|(p, _)| p.round()),
            Some(7_226.0)
        );
        // Unknown units give no comparison rather than a wrong one.
        assert!(
            identify("TONG TJI JASM T/A.25")
                .per_hundred(9_300.0)
                .is_none()
        );
    }

    #[test]
    fn promotions_and_furniture_are_not_misread() {
        let promo = identify("P CRDN UWL, DISC50%");
        assert!(promo.promo);
        assert_eq!(promo.display, "P Crdn Uwl");
        let frame = identify("PLATSA frame 60x40x6 pc");
        assert!(frame.size.is_none(), "dimensions are not a pack size");
        assert!(!frame.promo);
        let lamp = identify("LATTHET susp r1");
        assert_eq!(lamp.display, "Latthet Susp R1");
        assert!(lamp.size.is_none());
    }

    #[test]
    fn misspelled_brands_need_to_be_one_edit_away_and_long() {
        assert_eq!(identify("KNZLER X").brand, Some("Kanzler"));
        assert_eq!(
            identify("ULTRO SUSU").brand,
            None,
            "short names need an exact match"
        );
        assert_eq!(identify("KANZLERRR SOSIS").brand, None);
        assert_eq!(edit_distance("INDIMARET", "INDOMARET"), 1);
    }

    #[test]
    fn suggests_only_names_that_agree_word_for_word() {
        let same = |a: &str, b: &str| might_be_same(&identify(a), &identify(b));
        assert!(same(
            "POP MIE PD DWR AYAM 75G",
            "POP MIE PEDAS DOWER AYAM 75G"
        ));
        assert!(same("MO BKR CHOCO MUFFIN", "MO BAKERY CHOCO MUFFIN"));
        assert!(
            same("TEH PUCUK HARUM", "TEH PUCUK HARUM 350ML"),
            "one size unknown"
        );
        // Different variants, sizes, or products are never offered.
        assert!(!same("KNZLER SNGLES KJU 65", "KNZLER SNGLES HOT 65"));
        assert!(!same("LE MINERALE 600ML", "LE MINERALE 1500ML"));
        assert!(!same("POP MIE AYAM 75G", "POP MIE PD.DWR AYM75"));
        assert!(!same("MO BKR CHOCO MUFFIN", "MO BKR CHOCOLATE DNT"));
        // Already one product: nothing to ask.
        assert!(!same("LE MINERALE 600ML", "Le Minerale 0,6L"));
    }
}
