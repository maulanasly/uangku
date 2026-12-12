//! Row rebuilding from OCR boxes. The `ocr/*.json` fixtures are real RapidOCR
//! sidecar responses for the public photos in `tests/fixtures/receipts/`.

use serde_json::{Value, json};
use uangku_api::ocr::{receipt_from_local, text_from_boxes};

fn sidecar(name: &str) -> Value {
    let path = format!(
        "{}/tests/fixtures/receipts/ocr/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn parse(name: &str) -> uangku_api::receipt_parser::ReceiptData {
    let raw = sidecar(name);
    receipt_from_local(raw["text"].as_str().unwrap(), &raw)
}

/// A level box: `x` from `left` to `right`, `y` from `top` to `top + 30`, tilted by `slope`.
fn line(text: &str, left: f64, right: f64, top: f64, slope: f64) -> Value {
    let (tl, tr) = (top + slope * left, top + slope * right);
    json!({
        "text": text,
        "box": [[left, tl], [right, tr], [right, tr + 30.0], [left, tl + 30.0]],
        "score": 0.99,
    })
}

#[test]
fn columns_of_one_printed_row_are_joined_left_to_right() {
    // Engine order: each column of a row comes back as its own line.
    let lines = vec![
        line("POP MIE AYAM 75G", 0.0, 260.0, 100.0, 0.0),
        line("4,900", 580.0, 670.0, 98.0, 0.0),
        line("1", 380.0, 404.0, 104.0, 0.0),
        line("4900", 440.0, 512.0, 101.0, 0.0),
        line("LE MINERALE 600ML", 0.0, 280.0, 140.0, 0.0),
        line("2", 380.0, 404.0, 143.0, 0.0),
        line("3500", 440.0, 512.0, 141.0, 0.0),
        line("7,000", 580.0, 670.0, 139.0, 0.0),
    ];
    assert_eq!(
        text_from_boxes(&lines).unwrap(),
        "POP MIE AYAM 75G 1 4900 4,900\nLE MINERALE 600ML 2 3500 7,000"
    );
}

#[test]
fn a_tilted_photo_still_groups_by_printed_row() {
    // 0.06 slope: the right column sits 36 px lower than the left, more than a
    // line's height, yet still belongs to the same printed row.
    let lines = vec![
        line("GULA PASIR 1KG", 0.0, 300.0, 100.0, 0.06),
        line("15.500", 520.0, 600.0, 100.0, 0.06),
        line("TEH SOSRO 500ML", 0.0, 320.0, 140.0, 0.06),
        line("10.000", 520.0, 600.0, 140.0, 0.06),
    ];
    assert_eq!(
        text_from_boxes(&lines).unwrap(),
        "GULA PASIR 1KG 15.500\nTEH SOSRO 500ML 10.000"
    );
}

#[test]
fn responses_without_boxes_keep_the_engine_text() {
    let raw = json!({ "text": "INDOMARET\nTOTAL 24.225", "lines": [{ "text": "INDOMARET" }] });
    assert!(text_from_boxes(raw["lines"].as_array().unwrap()).is_none());
    let data = receipt_from_local("INDOMARET\nTOTAL 24.225", &raw);
    assert_eq!(data.amount, Some(24_225.0));

    let old_sidecar = json!({ "text": "INDOMARET\nTOTAL 24.225" });
    let data = receipt_from_local("INDOMARET\nTOTAL 24.225", &old_sidecar);
    assert_eq!(data.raw_text.as_deref(), Some("INDOMARET\nTOTAL 24.225"));
}

#[test]
fn lawson_photo_keeps_its_item_and_totals() {
    let data = parse("lawson_qris");
    // The operating company names the chain (receipt_enrich, ADR-0008).
    assert_eq!(data.merchant.as_deref(), Some("Lawson"));
    assert_eq!(data.amount, Some(13_000.0));
    assert_eq!(data.subtotal, Some(15_000.0));
    assert_eq!(data.total_discount, Some(2_000.0));
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].name, "LW S CARB TRFLE");
    assert_eq!(data.items[0].total, 15_000.0);
    assert!(data.reconciliation_warning.is_none());
}

#[test]
fn card_slip_total_comes_from_the_total_row() {
    // Engine order put "TOTAL" and "Rp.79,800" on different lines, and the total
    // was read from an unrelated number.
    let data = parse("bca_terminal");
    assert_eq!(data.amount, Some(79_800.0));
    // The terminal number is not an item; the slip lists none, which is reported.
    assert!(data.items.is_empty(), "{:?}", data.items);
    assert!(data.reconciliation_warning.is_some());
}

#[test]
fn dutch_slip_pairs_the_dish_with_its_price() {
    let data = parse("warung_iengie");
    assert_eq!(data.amount, Some(4.5));
    // The street address and table number are gone; the dish alone matches the total.
    let names: Vec<&str> = data.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Br. Zoutvlees"]);
    assert!(data.reconciliation_warning.is_none());
}

#[test]
fn a_multiplication_sign_reads_like_the_letter() {
    let parse = |sign: &str| {
        let text = format!(
            "YOGYA JUNCTION\n2.0 {sign} 5500\nITEM # 02431796\nMO FD KELIT 40GR\n11.000\nSUBTOTAL 11.000\nTOTAL 11.000"
        );
        receipt_from_local(&text, &json!({ "text": text }))
    };
    let (letter, symbol) = (parse("X"), parse("×"));
    assert_eq!(symbol.items.len(), letter.items.len());
    assert_eq!(symbol.items[0].quantity, letter.items[0].quantity);
    assert_eq!(symbol.items[0].quantity, 2.0);
}

#[test]
fn a_row_takes_one_price_per_column() {
    // Each price sits 14 px lower than its item, and the next row is only 26 px down.
    let lines = vec![
        line("COKLAT DONAT", 0.0, 300.0, 100.0, 0.0),
        line("12.000", 520.0, 600.0, 114.0, 0.0),
        line("ROTI TAWAR", 0.0, 260.0, 126.0, 0.0),
        line("X", 400.0, 420.0, 134.0, 0.0),
        line("2.400-", 520.0, 605.0, 141.0, 0.0),
    ];
    assert_eq!(
        text_from_boxes(&lines).unwrap(),
        "COKLAT DONAT 12.000\nROTI TAWAR X 2.400-"
    );
}

#[test]
fn rows_that_do_not_add_up_are_read_at_another_tilt() {
    // Curled: every price sits closer to the line below it than to its own.
    let rows = [
        ("GULA PASIR", "15.000"),
        ("TEH SOSRO", "10.000"),
        ("SUSU KENTAL", "12.000"),
        ("SUBTOTAL", "37.000"),
    ];
    let mut lines = vec![line("TOKO MAKMUR", 100.0, 400.0, 20.0, 0.0)];
    for (i, (name, price)) in rows.iter().enumerate() {
        let top = 100.0 + 30.0 * i as f64;
        lines.push(line(name, 0.0, 250.0, top, 0.0));
        lines.push(line(price, 520.0, 600.0, top + 18.0, 0.0));
    }
    lines.push(line("TOTAL 37.000", 0.0, 400.0, 300.0, 0.0));
    let raw = json!({ "text": "", "lines": lines });
    let data = receipt_from_local("", &raw);
    let items: Vec<_> = data
        .items
        .iter()
        .map(|i| (i.name.as_str(), i.total))
        .collect();
    assert_eq!(
        items,
        [
            ("GULA PASIR", 15_000.0),
            ("TEH SOSRO", 10_000.0),
            ("SUSU KENTAL", 12_000.0)
        ],
        "{}",
        data.raw_text.unwrap()
    );
    assert!(data.reconciliation_warning.is_none());
}

#[test]
fn a_colon_touching_the_word_beside_it_stays_in_its_row() {
    let lines = vec![
        line("KEMBALI", 372.0, 512.0, 800.0, 0.0),
        line(":", 493.0, 528.0, 806.0, 0.0),
        line("25,100", 589.0, 704.0, 798.0, 0.0),
    ];
    assert_eq!(text_from_boxes(&lines).unwrap(), "KEMBALI : 25,100");
}
