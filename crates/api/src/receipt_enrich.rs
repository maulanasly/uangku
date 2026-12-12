//! Web-only clean-up applied after the parser (ADR-0008).
//!
//! `receipt_parser` is a port of the Flutter parser and must stay in step with it.
//! These rules run after it, on the web only, until they are ported to Dart:
//!
//! 1. **Chains printed as a logo.** Indomaret and Alfamart print their name as an
//!    image, so the text has no merchant (or the parser picks a promo line). Other
//!    text on the slip names the chain: the operating company, a hotline, or the
//!    brand in a payment line. When one matches, the merchant becomes the chain.
//! 2. **Header and terminal lines read as items.** Card slips and some receipts have
//!    lines such as `TERM# DX 771710` or a street number that look like an item and
//!    a price. Lines named like identifiers, and "items" costing more than the whole
//!    receipt, are dropped, and the reconciliation warning is recomputed.
//! 3. **Quantities printed above their item.** Yogya prints `2.0 X 5500`, then the item
//!    and its total. The quantity is used when it multiplies out to that total.

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::receipt_parser::{ReceiptData, reconciliation_warning};

struct Chain {
    name: &'static str,
    /// Upper-case fragments that only this chain prints. Company names survive OCR
    /// better than logos; the Indomaret hotline is printed on every slip.
    clues: &'static [&'static str],
}

const CHAINS: &[Chain] = &[
    Chain {
        name: "Indomaret",
        clues: &["INDOMARET", "INDOMARCO", "PRISMATAMA", "1500 280"],
    },
    Chain {
        name: "Alfamidi",
        clues: &["ALFAMIDI", "MIDI UTAMA"],
    },
    Chain {
        name: "Alfamart",
        clues: &["ALFAMART", "SUMBER ALFARIA"],
    },
    Chain {
        name: "Lawson",
        clues: &["LAWSON", "LANCAR WIGUNA"],
    },
    Chain {
        name: "Superindo",
        clues: &["SUPERINDO", "LION SUPER INDO"],
    },
    Chain {
        name: "Hypermart",
        clues: &["HYPERMART"],
    },
    Chain {
        name: "IKEA",
        clues: &["IKEA", "RUMAH MEBEL NUSANTARA"],
    },
];

/// Names that start terminal, tax, and header lines, never purchased goods.
const IDENTIFIER_PREFIXES: &[&str] = &[
    "TERM", "MERC", "MID", "TID", "BATCH", "TRACE", "REF", "APPR", "AID", "TC", "TSI", "TVR",
    "NPWP", "TEL", "TELP", "PHONE", "FAX", "TAFEL", "TABLE", "KASIR", "CASHIER", "STRUK", "BON",
];

pub fn enrich(data: &mut ReceiptData, text: &str) {
    name_chain(data, text);
    drop_non_items(data);
    quantities_above(data, text);
}

/// `2.0 X 5500` alone on a line.
static QUANTITY_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+(?:[.,]\d+)?)\s*[xX]\s*([\d.,]+)$").expect("valid regex"));

fn quantities_above(data: &mut ReceiptData, text: &str) {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        let Ok(Some(found)) = QUANTITY_LINE.captures(line) else {
            continue;
        };
        let quantity: Option<f64> = found
            .get(1)
            .map_or("", |m| m.as_str())
            .replace(',', ".")
            .parse()
            .ok();
        let price: Option<f64> = found
            .get(2)
            .map_or("", |m| m.as_str())
            .replace(['.', ','], "")
            .parse()
            .ok();
        let (Some(quantity), Some(price)) = (quantity, price) else {
            continue;
        };
        // The item is next, or after its code.
        let below = &lines[i + 1..lines.len().min(i + 3)];
        let item = data.items.iter_mut().find(|item| {
            item.quantity == 1.0
                && item.unit_price.is_none()
                && quantity > 1.0
                && (quantity * price - item.total).abs() < 1.0
                && below.iter().any(|line| line.starts_with(&item.name))
        });
        if let Some(item) = item {
            item.quantity = quantity;
            item.unit_price = Some(price);
        }
    }
}

fn normalized(text: &str) -> String {
    text.to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The chain a slip belongs to, from text other than its logo.
pub fn chain_of(text: &str) -> Option<&'static str> {
    let text = normalized(text);
    CHAINS
        .iter()
        .find(|chain| chain.clues.iter().any(|clue| text.contains(clue)))
        .map(|chain| chain.name)
}

/// How a purchase with no shop is listed.
pub const NO_MERCHANT: &str = "No merchant";

/// The shop to compare prices by: the chain when the merchant names one (also when
/// misspelled by a letter, `BARAT-JAKARTA UTARA Indimaret` -> Indomaret), otherwise
/// the merchant as saved. Read-time only: saved transactions are not rewritten.
pub fn shop_name(merchant: &str) -> String {
    let merchant = merchant.trim();
    if merchant.is_empty() {
        return NO_MERCHANT.to_string();
    }
    if let Some(chain) = chain_of(merchant) {
        return chain.to_string();
    }
    let upper = normalized(merchant);
    let words: Vec<&str> = upper
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 6)
        .collect();
    CHAINS
        .iter()
        .find(|chain| {
            let name = chain.name.to_uppercase();
            name.len() >= 6
                && words
                    .iter()
                    .any(|w| crate::item_names::edit_distance(w, &name) == 1)
        })
        .map_or_else(|| merchant.to_string(), |chain| chain.name.to_string())
}

/// A chain named with one letter misread, `Indimaret`. Names of six letters or more only,
/// so a short word cannot pass for one.
fn misread_chain(text: &str) -> Option<&'static str> {
    let upper = normalized(text);
    let words: Vec<&str> = upper
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 6)
        .collect();
    CHAINS
        .iter()
        .find(|chain| {
            let name = chain.name.to_uppercase();
            name.len() >= 6
                && words
                    .iter()
                    .any(|w| crate::item_names::edit_distance(w, &name) == 1)
        })
        .map(|chain| chain.name)
}

fn name_chain(data: &mut ReceiptData, text: &str) {
    let Some(chain) = chain_of(text).or_else(|| misread_chain(text)) else {
        return;
    };
    // Keep a merchant that already names the chain ("ALFAMART TLOGOMAS"); replace a
    // missing one, a legal entity ("PT. LANCAR WIGUNA SEJAHTERA"), or a promo line.
    let keeps = data
        .merchant
        .as_deref()
        .is_some_and(|m| m.to_uppercase().contains(&chain.to_uppercase()));
    if !keeps {
        data.merchant = Some(chain.to_string());
    }
}

fn is_identifier(name: &str) -> bool {
    let upper = name.trim().to_uppercase();
    let first: String = upper
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    IDENTIFIER_PREFIXES.contains(&first.as_str())
}

fn drop_non_items(data: &mut ReceiptData) {
    // Nothing on a receipt costs more than the receipt before its discounts.
    let ceiling = [
        data.subtotal,
        data.amount.map(|a| a + data.total_discount.unwrap_or(0.0)),
    ]
    .into_iter()
    .flatten()
    .fold(None, |max: Option<f64>, v| {
        Some(max.map_or(v, |m| m.max(v)))
    });

    let before = data.items.len();
    data.items.retain(|item| {
        let too_expensive = ceiling.is_some_and(|c| item.total > c + 0.5);
        !is_identifier(&item.name) && !too_expensive
    });
    if data.items.len() != before {
        data.reconciliation_warning =
            reconciliation_warning(&data.items, data.subtotal, data.amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::receipt_parser::ReceiptItem;

    fn item(name: &str, total: f64) -> ReceiptItem {
        ReceiptItem {
            name: name.into(),
            quantity: 1.0,
            unit_price: None,
            weight: None,
            total,
            item_code: None,
            discount_amount: None,
            status: None,
        }
    }

    #[test]
    fn a_quantity_above_its_item_counts_when_it_multiplies_out() {
        let text = "2.0 X 12000\nITEM # 03022559\nCHOCO MUFFIN 24.000\n\
                    3 X 1.000\nTEH 5.000\nROTI 8.000\n2.0 X 4000\nSUBTOTAL 37.000";
        let mut data = ReceiptData {
            items: vec![
                item("CHOCO MUFFIN", 24_000.0),
                item("TEH", 5_000.0),
                item("ROTI", 8_000.0),
            ],
            ..ReceiptData::default()
        };
        quantities_above(&mut data, text);
        let read: Vec<_> = data
            .items
            .iter()
            .map(|i| (i.quantity, i.unit_price))
            .collect();
        // 3 x 1.000 is not 5.000, and the last one is below ROTI, not above it.
        assert_eq!(read, [(2.0, Some(12_000.0)), (1.0, None), (1.0, None)]);
    }

    #[test]
    fn a_chain_misread_by_one_letter_still_names_the_merchant() {
        let mut data = ReceiptData {
            merchant: Some("MATAMA".into()),
            ..ReceiptData::default()
        };
        name_chain(&mut data, "MATAMA\nBARAT-JAKARTA UTARA Indimaret");
        assert_eq!(data.merchant.as_deref(), Some("Indomaret"));
        let mut data = ReceiptData::default();
        name_chain(&mut data, "TOKO\nIKEO");
        assert_eq!(data.merchant, None, "short names need an exact match");
    }

    #[test]
    fn finds_chains_from_company_names_and_hotlines() {
        assert_eq!(
            chain_of("LAYANAN KONSUMEN SMS 0811 1500 280"),
            Some("Indomaret")
        );
        assert_eq!(chain_of("OMARCU PRISMATAMA\nJL ANCOL"), Some("Indomaret"));
        assert_eq!(chain_of("PT. LANCAR WIGUNA SEJAHTERA"), Some("Lawson"));
        assert_eq!(chain_of("Alfamart Jogja"), Some("Alfamart"));
        assert_eq!(chain_of("PT. RUMAH MEBEL NUSANTARA"), Some("IKEA"));
        assert_eq!(chain_of("GEDUNG ALFA TOWER LANTAI 30"), None);
        assert_eq!(chain_of("YOGYA DEPARTMENT STORE"), None);
    }

    #[test]
    fn shops_compare_by_chain_even_when_misspelled() {
        assert_eq!(shop_name("BARAT-JAKARTA UTARA Indimaret"), "Indomaret");
        assert_eq!(shop_name("ALFAMART TLOGOMAS"), "Alfamart");
        assert_eq!(shop_name("  Warung Bu Tini "), "Warung Bu Tini");
        assert_eq!(shop_name(""), "No merchant");
        assert_eq!(shop_name("Lawsen"), "Lawson");
        // Words under six letters are not stretched to a chain name.
        assert_eq!(shop_name("Lawsn"), "Lawsn");
    }

    #[test]
    fn names_the_chain_but_keeps_a_merchant_that_already_does() {
        let mut data = ReceiptData {
            merchant: Some("VC NUTRIJEL KONNYAKU/FORISA NU :".into()),
            ..ReceiptData::default()
        };
        enrich(&mut data, "LAYANAN KONSUMEN SMS 0811 1500 280");
        assert_eq!(data.merchant.as_deref(), Some("Indomaret"));

        let mut data = ReceiptData {
            merchant: Some("ALFAMART TLOGOMAS".into()),
            ..ReceiptData::default()
        };
        enrich(&mut data, "ALFAMART TLOGOMAS");
        assert_eq!(data.merchant.as_deref(), Some("ALFAMART TLOGOMAS"));
    }

    #[test]
    fn drops_identifier_lines_and_items_dearer_than_the_receipt() {
        let mut data = ReceiptData {
            amount: Some(4.5),
            items: vec![
                item("Picassopassage 8", 2907.0),
                item("TAFEL NR", 910.0),
                item("Br. Zoutvlees", 4.5),
            ],
            reconciliation_warning: Some("stale".into()),
            ..ReceiptData::default()
        };
        enrich(&mut data, "");
        let names: Vec<&str> = data.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Br. Zoutvlees"]);
        assert!(data.reconciliation_warning.is_none(), "the rest adds up");
    }

    #[test]
    fn a_discounted_item_may_cost_more_than_the_amount_paid() {
        let mut data = ReceiptData {
            amount: Some(13_000.0),
            total_discount: Some(2_000.0),
            items: vec![item("LW S CARB TRFLE", 15_000.0)],
            ..ReceiptData::default()
        };
        enrich(&mut data, "");
        assert_eq!(data.items.len(), 1);
    }

    #[test]
    fn product_names_that_start_like_identifiers_are_kept() {
        // "TEH" and "TELUR" are tea and eggs, not "TEL".
        assert!(!is_identifier("TEH SOSRO 500ML"));
        assert!(!is_identifier("TELUR AYAM 1KG"));
        assert!(is_identifier("TERM# DX"));
        assert!(is_identifier("APPR.CODE"));
        assert!(is_identifier("NPWP: 01.337"));
    }
}
