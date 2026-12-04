use uangku_api::receipt_parser::{ItemStatus, parse_lines, parse_llm_json};

fn parse(text: &str) -> uangku_api::receipt_parser::ReceiptData {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    parse_lines(&lines)
}

#[test]
fn parses_dates_in_common_indonesian_formats() {
    for text in [
        "TOKO A\n01/02/2026\nTotal 10.000",
        "TOKO A\n01-02-2026\nTotal 10.000",
        "TOKO A\n2026-02-01\nTotal 10.000",
    ] {
        let data = parse(text);
        assert!(
            data.date
                .as_deref()
                .is_some_and(|d| d.starts_with("2026-02-01")),
            "{text} -> {:?}",
            data.date
        );
    }
}

#[test]
fn parses_two_digit_years_and_rejects_money_shaped_dates() {
    let data = parse("WARUNG\n01-04-23 15:23\nTotaal: 4,50");
    assert_eq!(data.date.as_deref(), Some("2023-04-01T15:23:00"));

    let no_date = parse("TOKO\n24.000\nTotal 24.000");
    assert_eq!(no_date.date, None);
}

#[test]
fn extracts_amounts_from_total_labels() {
    for (label, expected) in [
        ("TOTAL 42.500", 42_500.0),
        ("TOTAL BAYAR 42.500", 42_500.0),
        ("JUMLAH 42.500", 42_500.0),
        ("TOTAL BELANJA 42.500", 42_500.0),
    ] {
        let data = parse(&format!("TOKO\n{label}"));
        assert_eq!(data.amount, Some(expected), "{label}");
    }
}

#[test]
fn prefers_the_candidate_matching_subtotal_minus_discount() {
    let data = parse(
        "TOKO\nItem A 1 50.000 50.000\nSUBTOTAL 50.000\nDISKON -5.000\nTOTAL 45.000\nTUNAI 50.000\nKEMBALI 5.000",
    );
    assert_eq!(data.subtotal, Some(50_000.0));
    assert_eq!(data.total_discount, Some(5_000.0));
    assert_eq!(data.amount, Some(45_000.0));
    assert_eq!(data.change_due, Some(5_000.0));
}

#[test]
fn handles_indonesian_and_american_thousands_separators() {
    let data = parse("TOKO\nItem A 1 15.500 15.500\nTOTAL 15.500");
    assert_eq!(data.amount, Some(15_500.0));

    let us = parse("STORE\nMILK 2 4.99 9.98\nSUBTOTAL 9.98\nTAX 0.80\nTOTAL 10.78");
    assert_eq!(us.amount, Some(10.78));
    assert_eq!(us.items[0].unit_price, Some(4.99));
}

#[test]
fn parses_multi_word_names_and_sku_prefixes() {
    let data = parse("TOKO\n8992761234567\nGULA PASIR 1KG 15.500\nTOTAL 15.500");
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].name, "GULA PASIR 1KG");
    assert!(
        data.items[0].item_code.is_none(),
        "a barcode row is skipped"
    );

    let sku = parse("TOKO\n123456 SABUN MANDI 4.500\nTOTAL 4.500");
    assert_eq!(sku.items[0].name, "SABUN MANDI");
    assert_eq!(sku.items[0].item_code.as_deref(), Some("123456"));
}

#[test]
fn parses_quantity_layouts() {
    let data = parse("TOKO\nTEH SOSRO 500ML 2 x 5.000 10.000\nTOTAL 10.000");
    assert_eq!(data.items[0].quantity, 2.0);
    assert_eq!(data.items[0].unit_price, Some(5_000.0));
    assert_eq!(data.items[0].total, 10_000.0);

    let at = parse("TOKO\nAPEL FUJI 0.5 @ 25.000/KG 12.500\nTOTAL 12.500");
    assert_eq!(at.items[0].weight, Some(0.5));
    assert_eq!(at.items[0].total, 12_500.0);
}

#[test]
fn folds_item_discount_mirror_rows_into_the_previous_item() {
    let data = parse("TOKO\nROTI TAWAR 12.000 12.000\nDISC 50% X 1.0 6.000-\nTOTAL 6.000");
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].discount_amount, Some(6_000.0));
    assert_eq!(data.items[0].total, 12_000.0);
}

#[test]
fn marks_starred_and_void_rows_as_cancelled() {
    let data = parse("TOKO\n*ROTI TAWAR 12.000 -12.000\nTOTAL 0");
    assert_eq!(data.items[0].status, Some(ItemStatus::Cancelled));
    assert_eq!(data.items[0].total, -12_000.0);
}

#[test]
fn emits_a_reconciliation_warning_when_items_do_not_match() {
    let data = parse("TOKO\nItem A 10.000\nItem B 5.000\nSUBTOTAL 20.000\nTOTAL 20.000");
    let warning = data.reconciliation_warning.expect("warning");
    assert!(warning.contains("15000"), "{warning}");
    assert!(warning.contains("20000"), "{warning}");

    let reconciled = parse("TOKO\nItem A 10.000\nSUBTOTAL 10.000\nTOTAL 10.000");
    assert_eq!(reconciled.reconciliation_warning, None);
}

#[test]
fn detects_payment_methods() {
    for (line, expected) in [
        ("QRIS CPM LAWSON", "QRIS"),
        ("GoPay", "GoPay"),
        ("OVO", "OVO"),
        ("DANA", "DANA"),
        ("TUNAI", "Cash"),
        ("DEBIT BCA", "Debit"),
        ("VISA", "Card"),
        ("TRANSFER", "Transfer"),
    ] {
        let data = parse(&format!("TOKO\n{line}\nTOTAL 10.000"));
        assert_eq!(data.payment_method.as_deref(), Some(expected), "{line}");
    }
}

#[test]
fn skips_payment_and_metadata_rows_from_items() {
    let data = parse(
        "TOKO\n08/08/2026 10:00\nKASIR: ANI\nNPWP: 123\nMILK 10.000\nTOTAL 10.000\nTUNAI 10.000\nLUNAS",
    );
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].name, "MILK");
}

#[test]
fn llm_json_parses_plain_and_fenced_payloads() {
    let json = r#"{
        "merchant": "Indomaret",
        "date": "2026-08-10T08:12:44",
        "amount": 24225,
        "items": [
            {"name": "GULA PASIR 1KG", "quantity": 1, "total": 15500},
            {"name": "TEH SOSRO", "quantity": 2, "unitPrice": 5000, "total": 10000}
        ]
    }"#;
    for payload in [
        json.to_string(),
        format!("```json\n{json}\n```"),
        format!("```\n{json}\n```"),
    ] {
        let data = parse_llm_json(&payload).expect("parsed");
        assert_eq!(data.merchant.as_deref(), Some("Indomaret"));
        assert_eq!(data.amount, Some(24_225.0));
        assert_eq!(data.items.len(), 2);
        assert_eq!(data.items[1].unit_price, Some(5_000.0));
    }
}

#[test]
fn llm_json_reads_snake_case_and_cancellation() {
    let json = r#"{
        "merchant_name": "Toko",
        "transaction_datetime": "2026-08-09T14:32:05",
        "final_total": "98.790",
        "items": [
            {"description": "ROTI", "quantity": 2, "net_line_total": 1000, "status": "cancelled"}
        ],
        "store_address": "JL. X",
        "receipt_id": "A1",
        "payment_method": "QRIS",
        "subtotal": 1000,
        "total_discount": 100,
        "change_due": 0
    }"#;
    let data = parse_llm_json(json).expect("parsed");
    assert_eq!(data.merchant.as_deref(), Some("Toko"));
    assert_eq!(data.amount, Some(98_790.0));
    assert_eq!(data.items[0].name, "ROTI");
    assert_eq!(data.items[0].status, Some(ItemStatus::Cancelled));
    assert_eq!(data.change_due, Some(0.0));
}

#[test]
fn llm_json_rejects_garbage() {
    assert!(parse_llm_json("not json").is_none());
    assert!(parse_llm_json("[1,2,3]").is_none());
}
