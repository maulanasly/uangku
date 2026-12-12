use uangku_api::receipt_parser::{ItemStatus, parse_lines};

fn parse(name: &str) -> uangku_api::receipt_parser::ReceiptData {
    let text = std::fs::read_to_string(format!("tests/fixtures/receipts/text/{name}"))
        .expect("fixture exists");
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    parse_lines(&lines)
}

fn item_names(data: &uangku_api::receipt_parser::ReceiptData) -> Vec<&str> {
    data.items.iter().map(|i| i.name.as_str()).collect()
}

#[test]
fn yogya_fixture_matches_the_flutter_parser() {
    let data = parse("yogya_receipt.txt");

    assert_eq!(data.merchant.as_deref(), Some("YOGYA DEPARTMENT STORE"));
    assert_eq!(
        data.store_address.as_deref(),
        Some("JL. RAJAWALI NO. 1, BANDUNG")
    );
    assert_eq!(data.date.as_deref(), Some("2026-08-09T14:32:05"));
    assert_eq!(data.receipt_id.as_deref(), Some("00012345"));
    assert_eq!(data.payment_method.as_deref(), Some("Cash"));
    assert_eq!(data.subtotal, Some(92_800.0));
    assert_eq!(data.total_discount, Some(3_800.0));
    assert_eq!(data.amount, Some(98_790.0));
    assert_eq!(data.change_due, Some(1_210.0));
    assert_eq!(data.reconciliation_warning, None);

    assert_eq!(
        item_names(&data),
        ["KOPI ABC 25GR", "SUSU ULTRA 1L", "APEL FUJI", "TELUR AYAM"]
    );
    let kopi = &data.items[0];
    assert_eq!(kopi.quantity, 2.0);
    assert_eq!(kopi.unit_price, Some(2_900.0));
    assert_eq!(kopi.total, 5_800.0);
    assert_eq!(kopi.status, Some(ItemStatus::Purchased));

    let apel = &data.items[2];
    assert_eq!(apel.quantity, 0.5);
    assert_eq!(apel.unit_price, Some(25_000.0));
    assert_eq!(apel.weight, Some(0.5));
    assert_eq!(apel.total, 12_500.0);
}

#[test]
fn griya_fixture_matches_the_flutter_parser() {
    let data = parse("griya_receipt.txt");

    assert_eq!(data.merchant.as_deref(), Some("GRIYA"));
    assert_eq!(
        data.store_address.as_deref(),
        Some("JL. CIATEUL NO. 23, BANDUNG")
    );
    assert_eq!(data.date.as_deref(), Some("2026-08-14T16:04:22"));
    assert_eq!(data.receipt_id.as_deref(), Some("887621"));
    assert_eq!(data.payment_method.as_deref(), Some("Cash"));
    assert_eq!(data.subtotal, Some(205_500.0));
    assert_eq!(data.total_discount, Some(3_500.0));
    assert_eq!(data.amount, Some(202_000.0));
    assert_eq!(data.change_due, Some(8_000.0));
    assert_eq!(data.reconciliation_warning, None);

    assert_eq!(
        item_names(&data),
        [
            "TELUR AYAM 1KG",
            "BERAS ROJOLELE PREMIUM",
            "MINYAK GORENG 2L",
            "GULA PASIR 1KG"
        ]
    );
    assert_eq!(data.items[0].quantity, 2.0);
    assert_eq!(data.items[0].unit_price, Some(28_000.0));
    assert_eq!(data.items[2].quantity, 3.0);
    assert_eq!(data.items[2].total, 64_500.0);
}

#[test]
fn minimarket_fixture_skips_barcodes_and_marks_cancellations() {
    let data = parse("minimarket_receipt.txt");

    assert_eq!(data.merchant.as_deref(), Some("INDOMARET"));
    assert_eq!(
        data.store_address.as_deref(),
        Some("JL. SUDIRMAN NO. 12, BANDUNG")
    );
    assert_eq!(data.date.as_deref(), Some("2026-08-10T08:12:44"));
    assert_eq!(data.receipt_id.as_deref(), Some("000000015"));
    assert_eq!(data.payment_method.as_deref(), Some("Cash"));
    assert_eq!(data.subtotal, Some(25_500.0));
    assert_eq!(data.total_discount, Some(1_275.0));
    assert_eq!(data.amount, Some(24_225.0));

    assert_eq!(
        item_names(&data),
        ["GULA PASIR 1KG", "TEH SOSRO 500ML", "ROTI TAWAR"]
    );
    assert_eq!(data.items[0].quantity, 1.0);
    assert_eq!(data.items[0].total, 15_500.0);
    assert_eq!(data.items[1].quantity, 2.0);
    assert_eq!(data.items[1].unit_price, Some(5_000.0));
    assert_eq!(data.items[1].total, 10_000.0);
    assert_eq!(data.items[2].total, -12_000.0);
    assert_eq!(data.items[2].status, Some(ItemStatus::Cancelled));
}

#[test]
fn restaurant_fixture_parses_x_qty_layouts() {
    let data = parse("restaurant_receipt.txt");

    assert_eq!(data.merchant.as_deref(), Some("WARUNG PADANG SEDERHANA"));
    assert_eq!(
        data.store_address.as_deref(),
        Some("JL. DIPATIUKUR NO. 8, BANDUNG")
    );
    assert_eq!(data.date.as_deref(), Some("2026-08-15T19:45:00"));
    assert_eq!(data.payment_method.as_deref(), Some("QRIS"));
    assert_eq!(data.subtotal, Some(65_000.0));
    assert_eq!(data.amount, Some(75_400.0));
    assert_eq!(data.reconciliation_warning, None);

    assert_eq!(
        item_names(&data),
        ["NASI PUTIH", "RENDANG", "AYAM POP", "ES TEH MANIS"]
    );
    assert_eq!(data.items[0].quantity, 2.0);
    assert_eq!(data.items[0].unit_price, Some(5_000.0));
    assert_eq!(data.items[0].total, 10_000.0);
    assert_eq!(data.items[3].total, 8_000.0);
}

#[test]
fn us_retail_fixture_parses_cents_and_card_payments() {
    let data = parse("us_retail_receipt.txt");

    assert_eq!(data.merchant.as_deref(), Some("TARGET"));
    assert_eq!(
        data.store_address.as_deref(),
        Some("1000 AVE OF THE AMERICAS, NEW YORK, NY 10013")
    );
    assert_eq!(data.date.as_deref(), Some("2026-08-13T15:20:11"));
    assert_eq!(data.payment_method.as_deref(), Some("Card"));
    assert_eq!(data.subtotal, Some(25.97));
    assert_eq!(data.amount, Some(28.05));
    assert_eq!(data.change_due, None);
    assert_eq!(data.reconciliation_warning, None);

    assert_eq!(item_names(&data), ["MILK", "BAGELS", "SALAD"]);
    assert_eq!(data.items[0].quantity, 2.0);
    assert_eq!(data.items[0].unit_price, Some(4.99));
    assert_eq!(data.items[0].total, 9.98);
    assert_eq!(data.items[1].quantity, 4.0);
    assert_eq!(data.items[1].total, 10.0);
}

#[test]
fn lawson_photo_transcript_parses_discount_and_qris() {
    let data = parse("lawson_qris.txt");

    assert_eq!(data.amount, Some(13_000.0));
    assert_eq!(data.total_discount, Some(2_000.0));
    assert_eq!(data.change_due, Some(0.0));
    assert_eq!(data.payment_method.as_deref(), Some("QRIS"));
    assert_eq!(data.date.as_deref(), Some("2025-09-02T17:22:19"));
    assert_eq!(item_names(&data), ["LW S CARB TRFLE"]);
    assert_eq!(data.items[0].quantity, 1.0);
    assert_eq!(data.items[0].unit_price, Some(15_000.0));
    assert_eq!(data.items[0].total, 15_000.0);
}

/// Twenty items with member prices (`PROMO RP 82.900 X 1.0 22.000-`), read from a photo
/// whose curl put the subtotal's figure beside the discount.
#[test]
fn yogya_member_prices_are_discounts_and_every_item_is_kept() {
    let data = parse("yogya_junction_member_receipt.txt");
    assert_eq!(data.items.len(), 20, "{:?}", item_names(&data));
    let totals: Vec<f64> = data.items.iter().map(|i| i.total).collect();
    assert_eq!(totals.iter().sum::<f64>(), 441_537.0);
    assert_eq!(data.subtotal, Some(441_537.0));
    assert_eq!(data.total_discount, Some(44_418.0));
    assert_eq!(data.amount, Some(397_119.0));
    assert_eq!(data.reconciliation_warning, None);

    let off: Vec<(&str, f64)> = data
        .items
        .iter()
        .filter_map(|i| Some((i.name.as_str(), i.discount_amount?)))
        .collect();
    assert_eq!(
        off,
        [
            ("MERRIES GS M48", 22_000.0),
            ("BIOKUL TG LYCHEE 80", 6_800.0),
            ("SEMANGKA MERAH BELAH", 3_618.0),
            ("PHILIPS LED 12 W SP", 12_000.0),
        ]
    );
    // A size before the price stays in the name; a bare price after a code is a price.
    let names = item_names(&data);
    assert!(names.contains(&"SUNBAY EVAPMILK 380"));
    assert_eq!(data.items[9].name, "KRESEK SEMI JMBPOLOS");
    assert_eq!(data.items[9].total, 500.0);
}

#[test]
fn mri_quantities_under_each_name_belong_to_it() {
    let data = parse("mri_receipt.txt");
    let items: Vec<(&str, f64, f64)> = data
        .items
        .iter()
        .map(|i| (i.name.as_str(), i.quantity, i.total))
        .collect();
    assert_eq!(
        items,
        [
            ("Es Bunga Telang", 1.0, 14_000.0),
            ("Es Bunga Telang", 1.0, 14_000.0),
            ("Kunyit Latte", 1.0, 24_000.0),
        ]
    );
    assert_eq!(data.amount, Some(52_000.0));
    assert_eq!(data.reconciliation_warning, None);
}
