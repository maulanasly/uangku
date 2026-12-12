//! Receipt text parser, ported from the Flutter app's `ReceiptParser`
//! (`lib/core/utils/receipt_parser.dart`). Both implementations must agree on the
//! fixtures in `tests/fixtures/receipts/text`; change them together.

use std::sync::LazyLock;

use fancy_regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Purchased,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptItem {
    pub name: String,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub weight: Option<f64>,
    pub total: f64,
    pub item_code: Option<String>,
    pub discount_amount: Option<f64>,
    pub status: Option<ItemStatus>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptData {
    pub merchant: Option<String>,
    pub date: Option<String>,
    pub amount: Option<f64>,
    pub items: Vec<ReceiptItem>,
    pub store_address: Option<String>,
    pub receipt_id: Option<String>,
    pub payment_method: Option<String>,
    pub subtotal: Option<f64>,
    pub total_discount: Option<f64>,
    pub change_due: Option<f64>,
    pub reconciliation_warning: Option<String>,
    pub raw_text: Option<String>,
}

const LABEL_NOISE: &[&str] = &[
    "subtotal",
    "sub total",
    "sub-total",
    "total",
    "grand total",
    "jumlah",
    "bayar",
    "tunai",
    "cash",
    "change",
    "kembali",
    "kembalian",
    "ppn",
    "pb1",
    "tax",
    "vat",
    "service",
    "pajak",
    "materai",
    "diskon",
    "potongan",
    "potong",
    "promo",
    "discount",
    "disc",
    "kasir",
    "cashier",
    "npwp",
    "tel:",
    "telp",
    "tel",
    "telepon",
    "phone",
    "fax",
    "no",
    "nomor",
    "no.",
    "no:",
    "invoice",
    "struk",
    "faktur",
    "transaksi",
    "kode",
    "member",
    "pukul",
    "jam",
    "tgl",
    "tanggal",
    "qris",
    "gopay",
    "go-pay",
    "gocash",
    "debit",
    "kredit",
    "kartu",
    "transfer",
    "visa",
    "mastercard",
    "ovo",
    "dana",
    "mested",
    "sisa",
    "ongkir",
    "biaya",
    "fee",
    "pembulatan",
    "rounding",
    "voucher",
    "rp",
];

const ID_KEYWORDS: &[&str] = &[
    "no",
    "nomor",
    "struk",
    "invoice",
    "faktur",
    "transaksi",
    "trx",
    "ord",
    "receipt",
    "bill",
    "slip",
    "trans",
    "staff",
    "family",
    "kasir",
    "cashier",
    "npwp",
    "cabang",
    "cab",
    "kode",
    "member",
    "pukul",
    "jam",
    "tgl",
    "tanggal",
    "tel",
    "telp",
    "telepon",
    "phone",
    "fax",
];

const HEADER_META_KEYWORDS: &[&str] = &[
    "struk",
    "invoice",
    "faktur",
    "transaksi",
    "trx",
    "ord",
    "receipt",
    "bill",
    "slip",
    "trans",
    "staff",
    "family",
    "kasir",
    "cashier",
    "npwp",
    "cabang",
    "cab",
    "kode",
    "member",
    "pukul",
    "jam",
    "tgl",
    "tanggal",
    "tel",
    "telp",
    "telepon",
    "phone",
    "fax",
];

const ADDRESS_KEYWORDS: &[&str] = &[
    "jl",
    "jalan",
    "st",
    "street",
    "rd",
    "road",
    "ave",
    "avenue",
    "blvd",
    "boulevard",
    "dr",
    "drive",
    "lane",
    "place",
    "court",
    "plaza",
    "rt",
    "rw",
    "kel",
    "kec",
    "kota",
    "kab",
    "prop",
    "dusun",
    "gang",
    "blok",
    "km",
];

const ITEM_HEADER_KEYWORDS: &[&str] = &[
    "qty",
    "harga",
    "jumlah",
    "satuan",
    "barang",
    "produk",
    "item",
    "nama",
    "description",
    "amount",
];

const SUBTOTAL_KEYWORDS: &[&str] = &["subtotal", "sub total", "sub-total", "jual"];
const TAX_KEYWORDS: &[&str] = &[
    "ppn",
    "pb1",
    "tax",
    "vat",
    "service",
    "pajak",
    "materai",
    "pembulatan",
    "rounding",
];
const DISCOUNT_KEYWORDS: &[&str] = &[
    "disc", "discount", "diskon", "potongan", "potong", "promo", "voucher",
];
const CHANGE_KEYWORDS: &[&str] = &["kembali", "kembalian", "change", "sisa", "tukar"];
const PAYMENT_KEYWORDS: &[&str] = &[
    "qris",
    "gopay",
    "go-pay",
    "gocash",
    "ovo",
    "dana",
    "debit",
    "kredit",
    "kartu",
    "tunai",
    "cash",
    "transfer",
    "visa",
    "mastercard",
    "mested",
    "flo",
];
const CANCEL_KEYWORDS: &[&str] = &["batal", "cancel", "cancelled", "void", "retur", "refund"];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("parser regex compiles")
}

static DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(\d{1,2})[-/.](\d{1,2})[-/.](\d{4})|(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})")
});
static DATE_2Y_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?<!\d)(\d{1,2})[-/.](\d{1,2})[-/.](\d{2})(?!\d)"));
static TIME_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?<!\d)(\d{1,2})[:.](\d{2})(?::(\d{2}))?(?!\d)"));
static TIME_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{1,2}[:.]\d{2}([:.]\d{2})?$"));
static BARCODE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{12,14}$"));
static SKU_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{6,}\s+"));
static SEPARATOR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[\s\-=_*·•.|~]+$"));
static CITY_ZIP_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[A-Za-z]{2,}(?: [A-Za-z]{2,})? \d{5}$"));
static US_CITY_STATE_ZIP_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[A-Za-z][A-Za-z .'\-]+, [A-Za-z]{2} \d{5}$"));
static MONEY_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"-?\d[\d.,]*(?![.,\dA-Za-z])"));
static RECEIPT_STRUK_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(struk|invoice|faktur|transaksi|trx|receipt|bill|slip|trans|bon)\b(?:\s*(?:no|nomor|no\.))?\s*[:=]?\s*([A-Za-z0-9][A-Za-z0-9\-/]*)",
    )
});
static RECEIPT_NO_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bno\s*[:.]?\s*(\d{4,})"));
static ITEM_CODE_LINE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^item\s*(?:no\.?\s*)?[#:]\s*([A-Za-z0-9][A-Za-z0-9\-/]*)"));
static HASH_REF_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\s)#(\d+)\b"));
static PERCENT_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"-?[\d.,]+%?"));
static QTY_ITEM_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^\s*(.+?)\s+(\d+(?:[.,]\d+)?)\s*[xX*]\s*([\d.,]+)\s+(-?[\d.,]+)\s*$")
});
static AT_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(.+?)\s+(\d+(?:[.,]\d+)?)\s*@\s*([\d.,]+)(?:/(KG|GR|G|ML|L))?\s*(?:=)?\s*(-?[\d.,]+)?$",
    )
});
static X_QTY_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(.+?)\s+[xX]\s+(\d+(?:[.,]\d+)?)\s+([\d.,]+)\s+(-?[\d.,]+)$"));
static KEYLESS_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\d+(?:[.,]\d+)?)\s*[xX*]\s*([\d.,]+)\s*(?:=\s*|\s+)(-?[\d.,]+)$"));
static QTY_AT_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:(\d+(?:[.,]\d+)?)\s*[xX]\s*)?@\s*([\d.,]+)\s+(-?[\d.,]+)$"));
static X_AT_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[xX]\s*(\d+(?:[.,]\d+)?)\s*@\s*([\d.,]+)$"));
static QTY_ONLY_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\d+(?:[.,]\d+)?)\s*[xX*]\s*(-?[\d.,]+)$"));
static X_ALONE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[xX]\s*(\d+(?:[.,]\d+)?)$"));
static KAB_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:kab|kec|kel|rt|rw)\.?\s"));
static LEGAL_ENTITY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:pt|cv|ud|nv)\.?[.\s]"));
static LEADING_ZERO_DECIMAL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^0\.\d+$"));
static THOUSANDS_DOT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\.\d{3}(?!\d)"));
static DISCOUNT_MIRROR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\bx\s*\d"));
/// A line ending in an amount marked off: `22.000-`.
static TRAILING_OFF_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s([\d.,]*\d)-\s*$"));
/// `rp <price> [x] <quantity> <amount off>-`, also with an OCR stray `(` before the `x`.
static MEMBER_PRICE_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\brp\.?\s*[\d.,]+\s*\(?\s*(?:x\s*)?\d+(?:[.,]\d+)?\s+[\d.,]+-\s*$"));
static LONG_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\d{8,}"));
static LETTERS_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z]{2,}"));
static LONG_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[A-Za-z0-9_-]{10,}$"));
static EXPLICIT_ZERO_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b0(?:[.,]0+)?\s*$"));

pub fn parse_lines(lines: &[String]) -> ReceiptData {
    let clean = clean_lines(lines);
    let header = scan_header(&clean);
    let totals = scan_totals(&clean);
    let items = extract_items(
        &clean,
        header.header_end,
        totals.total_index.unwrap_or(clean.len()),
    );

    let warning = reconciliation_warning(&items, totals.subtotal, totals.amount);

    ReceiptData {
        merchant: header.merchant,
        date: header.date,
        amount: totals.amount,
        items,
        store_address: header.store_address,
        receipt_id: header.receipt_id,
        payment_method: header.payment_method,
        subtotal: totals.subtotal,
        total_discount: totals.discount,
        change_due: totals.change,
        reconciliation_warning: warning,
        raw_text: None,
    }
}

/// Warns when the items do not add up to the subtotal or the total. Public so the
/// web-only clean-up (`receipt_enrich`) can recompute it after dropping lines.
pub fn reconciliation_warning(
    items: &[ReceiptItem],
    subtotal: Option<f64>,
    amount: Option<f64>,
) -> Option<String> {
    let item_sum: f64 = items
        .iter()
        .filter(|i| i.status != Some(ItemStatus::Cancelled) || i.total < 0.0)
        .map(|i| i.total)
        .sum();

    let mut warning = None;
    let matches_subtotal = subtotal.is_some_and(|s| approx(item_sum, s));
    let matches_amount = amount.is_some_and(|a| approx(item_sum, a));
    if !matches_subtotal && !matches_amount {
        if let Some(subtotal) = subtotal {
            warning = Some(format!(
                "Scanned items sum to {} but the subtotal shows {}. Review the items before saving.",
                fmt_money(item_sum),
                fmt_money(subtotal)
            ));
        } else if let Some(amount) = amount {
            warning = Some(format!(
                "Scanned items sum to {} but the total shows {}. Review the items before saving.",
                fmt_money(item_sum),
                fmt_money(amount)
            ));
        }
    }

    warning
}

fn clean_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !SEPARATOR_RE.is_match(l).unwrap_or(false))
        .map(str::to_string)
        .collect()
}

struct HeaderScan {
    merchant: Option<String>,
    store_address: Option<String>,
    date: Option<String>,
    receipt_id: Option<String>,
    payment_method: Option<String>,
    header_end: usize,
}

fn scan_header(clean: &[String]) -> HeaderScan {
    let mut merchant: Option<String> = None;
    let mut merchant_index: Option<usize> = None;
    let mut fallback: Option<(usize, String)> = None;

    for (i, line) in clean.iter().enumerate() {
        let lower = line.to_lowercase();
        if !is_merchant_like(line, &lower) {
            continue;
        }
        if is_merchant_addressish(line, &lower) {
            if fallback.is_none() {
                fallback = Some((i, line.clone()));
            }
            continue;
        }
        merchant = Some(line.clone());
        merchant_index = Some(i);
        if is_legal_entity(line) {
            for (j, next) in clean.iter().enumerate().skip(i + 1) {
                let next_lower = next.to_lowercase();
                if is_hard_header_metadata(next, &next_lower) {
                    continue;
                }
                // Stop at the address block: beyond it, "RUKO EASTON BINTARO" is a
                // building, not the shop's brand.
                if is_merchant_addressish(next, &next_lower) || is_addressish(next, &next_lower) {
                    break;
                }
                if is_merchant_like(next, &next_lower) && !is_legal_entity(next) {
                    merchant = Some(next.clone());
                    merchant_index = Some(j);
                    break;
                }
            }
        }
        break;
    }
    if merchant.is_none()
        && let Some((i, line)) = fallback
    {
        merchant = Some(line);
        merchant_index = Some(i);
    }

    let mut header_end = merchant_index.map_or(0, |i| i + 1);
    let mut i = header_end;
    while i < clean.len() {
        let line = &clean[i];
        let lower = line.to_lowercase();
        if is_item_header_row(line, &lower) {
            break;
        }
        if is_header_metadata(line, &lower) || is_addressish(line, &lower) {
            i += 1;
            continue;
        }
        if i > 0
            && is_short_name_no_digits(line)
            && is_addressish(&clean[i - 1], &clean[i - 1].to_lowercase())
        {
            i += 1;
            continue;
        }
        break;
    }
    header_end = i;

    let mut address_parts = Vec::new();
    for line in clean
        .iter()
        .take(header_end)
        .skip(merchant_index.map_or(0, |i| i + 1))
    {
        let lower = line.to_lowercase();
        if DATE_RE.is_match(line).unwrap_or(false) || TIME_ONLY_RE.is_match(line).unwrap_or(false) {
            continue;
        }
        if HEADER_META_KEYWORDS
            .iter()
            .any(|k| contains_word(&lower, k))
            || is_item_header_row(line, &lower)
            || BARCODE_RE.is_match(line).unwrap_or(false)
        {
            continue;
        }
        if line.len() >= 10
            && line
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        address_parts.push(line.clone());
    }

    HeaderScan {
        store_address: if address_parts.is_empty() {
            None
        } else {
            Some(address_parts.join(", "))
        },
        date: scan_date(clean),
        receipt_id: scan_receipt_id(clean),
        payment_method: scan_payment_method(clean),
        merchant,
        header_end,
    }
}

fn scan_date(clean: &[String]) -> Option<String> {
    let mut fallback: Option<String> = None;
    for (i, line) in clean.iter().enumerate() {
        let Some((day, month, year, end)) = match_date(line) else {
            continue;
        };
        let mut time: Option<(u32, u32, u32)> = None;
        let tail = &line[end.min(line.len())..];
        if let Ok(Some(t)) = TIME_RE.captures(tail) {
            let h = cap(&t, 1).and_then(|v| v.parse().ok());
            let m = cap(&t, 2).and_then(|v| v.parse().ok());
            let s = cap(&t, 3).and_then(|v| v.parse().ok()).unwrap_or(0);
            if let (Some(h), Some(m)) = (h, m) {
                time = Some((h, m, s));
            }
        }
        if time.is_none() {
            for next in clean.iter().skip(i + 1).take(2) {
                if next.len() > 25 {
                    continue;
                }
                if let Ok(Some(t)) = TIME_RE.captures(next.as_str()) {
                    let h: Option<u32> = cap(&t, 1).and_then(|v| v.parse().ok());
                    let m: Option<u32> = cap(&t, 2).and_then(|v| v.parse().ok());
                    if let (Some(h), Some(m)) = (h, m)
                        && h <= 23
                        && m <= 59
                    {
                        time = Some((h, m, cap(&t, 3).and_then(|v| v.parse().ok()).unwrap_or(0)));
                        break;
                    }
                }
            }
        }
        let (h, mi, s) = time.unwrap_or((0, 0, 0));
        let stamp = format!("{year:04}-{month:02}-{day:02}T{h:02}:{mi:02}:{s:02}");
        if time.is_some() {
            return Some(stamp);
        }
        fallback = Some(stamp);
    }
    fallback
}

fn scan_receipt_id(clean: &[String]) -> Option<String> {
    for (i, line) in clean.iter().enumerate() {
        // `Bon` alone on a line: the code is the next line's first token.
        if is_receipt_id_label(line)
            && let Some(next) = clean.get(i + 1)
            && let Some(token) = next.split_whitespace().next()
        {
            let token = token.trim_matches(':');
            if token.len() >= 4
                && token.chars().any(|c| c.is_ascii_digit())
                && match_date(next).is_none()
            {
                return Some(token.to_string());
            }
        }
        if let Ok(Some(c)) = RECEIPT_STRUK_RE.captures(line.as_str()) {
            let code = cap(&c, 2).unwrap_or_default();
            if !code.is_empty() && !code.chars().all(|ch| ch.is_ascii_alphabetic()) {
                return Some(code);
            }
        }
        if let Ok(Some(c)) = RECEIPT_NO_RE.captures(line.as_str()) {
            return cap(&c, 1);
        }
    }
    for line in clean {
        if line.to_lowercase().contains("member") {
            continue;
        }
        if let Ok(Some(c)) = HASH_REF_RE.captures(line.as_str()) {
            return cap(&c, 1);
        }
    }
    None
}

fn is_receipt_id_label(line: &str) -> bool {
    let words: Vec<String> = line
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    !words.is_empty()
        && words.iter().all(|w| {
            matches!(
                w.as_str(),
                "struk" | "invoice" | "faktur" | "transaksi" | "bon" | "receipt" | "bill"
            )
        })
}

fn scan_payment_method(clean: &[String]) -> Option<String> {
    for line in clean {
        let lower = line.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| contains_word(&lower, w));
        let label = if has(&["qris"]) {
            "QRIS"
        } else if has(&["gopay", "go-pay", "gocash"]) {
            "GoPay"
        } else if has(&["ovo"]) {
            "OVO"
        } else if has(&["dana"]) {
            "DANA"
        } else if has(&["tunai", "cash"]) {
            "Cash"
        } else if has(&["debit"]) {
            "Debit"
        } else if has(&["kredit", "kartu", "visa", "mastercard"]) {
            "Card"
        } else if has(&["transfer"]) {
            "Transfer"
        } else {
            continue;
        };
        return Some(label.to_string());
    }
    None
}

#[derive(Default)]
struct TotalsScan {
    subtotal: Option<f64>,
    discount: Option<f64>,
    change: Option<f64>,
    amount: Option<f64>,
    total_index: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum TotalKind {
    Subtotal,
    Discount,
    Tax,
    Change,
    GrandTotal,
}

fn scan_totals(clean: &[String]) -> TotalsScan {
    let mut subtotal = None;
    // Per-item discount rows sum up; an aggregate `Total Disc.` row supersedes them.
    let mut discount_sum = 0.0f64;
    let mut discount_total: Option<f64> = None;
    let mut tax = 0.0f64;
    let mut change = None;
    let mut first_total_label = None;
    let mut candidates: Vec<(usize, f64)> = Vec::new();
    let mut consumed = vec![false; clean.len()];

    fn take_value_after(clean: &[String], consumed: &mut [bool], from: usize) -> Option<f64> {
        for j in from + 1..(from + 7).min(clean.len()) {
            if consumed[j] {
                continue;
            }
            let line = &clean[j];
            if totals_skip_line(line) {
                continue;
            }
            let trimmed = line.trim();
            if matches!(trimmed, "0" | "0,00" | "0.00") {
                consumed[j] = true;
                return Some(0.0);
            }
            if let Some(v) = line_money(line) {
                consumed[j] = true;
                return Some(v.abs());
            }
        }
        None
    }

    for (i, line) in clean.iter().enumerate() {
        let lower = line.to_lowercase();
        let Some(kind) = total_label_kind(line, &lower) else {
            continue;
        };
        first_total_label.get_or_insert(i);
        let inline = line_money(line).map(f64::abs);
        match kind {
            TotalKind::Subtotal => {
                if let Some(v) = inline.filter(|v| *v > 0.0) {
                    subtotal = Some(v);
                } else if let Some(v) =
                    take_value_after(clean, &mut consumed, i).filter(|v| *v > 0.0)
                {
                    subtotal = Some(v);
                }
            }
            TotalKind::Discount => {
                let value = match discount_value(line) {
                    Some(v) if v > 0.0 => Some(v),
                    _ => take_value_after(clean, &mut consumed, i),
                };
                if let Some(v) = value {
                    if contains_word(&lower, "total") || contains_word(&lower, "jumlah") {
                        discount_total = Some(discount_total.map_or(v, |d| d.max(v)));
                    } else {
                        discount_sum += v;
                    }
                }
            }
            TotalKind::Tax => {
                if let Some(v) = inline.filter(|v| *v > 0.0) {
                    tax += v;
                } else if let Some(v) = take_value_after(clean, &mut consumed, i) {
                    tax += v;
                }
            }
            TotalKind::Change => {
                // `Kembalian 0` is a real zero. Money tokens ignore zero, so read
                // an explicit trailing zero before falling back to lookahead.
                let explicit_zero = EXPLICIT_ZERO_RE.is_match(line).unwrap_or(false);
                change = if explicit_zero {
                    Some(0.0)
                } else {
                    line_money(line).or_else(|| take_value_after(clean, &mut consumed, i))
                };
            }
            TotalKind::GrandTotal => {
                if let Some(v) = inline.filter(|v| *v > 0.0) {
                    candidates.push((i, v));
                } else if let Some(v) = take_value_after(clean, &mut consumed, i) {
                    candidates.push((i, v));
                }
            }
        }
    }

    let mut discount = discount_total.unwrap_or(discount_sum);
    // Curled paper can put the subtotal's figure beside the discount and the other way
    // round. Only the right pairing makes subtotal - discount the total.
    if let (Some(s), Some((_, total))) = (
        subtotal,
        candidates.iter().max_by(|a, b| a.1.total_cmp(&b.1)),
    ) && discount > s
        && approx(discount - s + tax, *total)
    {
        subtotal = Some(discount);
        discount = s;
    }
    let mut amount = None;
    let mut total_index = None;
    if !candidates.is_empty() {
        let expected = subtotal.map(|s| s - discount + tax);
        let mut best = *candidates
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("non-empty");
        if let Some(expected) = expected
            && let Some(matching) = candidates
                .iter()
                .filter(|c| approx(c.1, expected))
                .max_by(|a, b| a.1.total_cmp(&b.1))
        {
            best = *matching;
        }
        amount = Some(best.1);
        total_index = Some(first_total_label.unwrap_or(best.0));
    } else if let Some(s) = subtotal {
        amount = Some(s - discount + tax);
        total_index = Some(first_total_label.unwrap_or(0));
    }

    if let (Some(c), Some(a)) = (change, amount)
        && approx(c, a)
    {
        change = None;
    }

    TotalsScan {
        subtotal,
        discount: (discount != 0.0).then_some(discount),
        change,
        amount,
        total_index,
    }
}

fn total_label_kind(line: &str, lower: &str) -> Option<TotalKind> {
    if is_discount_mirror_line(line, lower) {
        return None;
    }
    if ITEM_HEADER_KEYWORDS
        .iter()
        .filter(|k| contains_word(lower, k))
        .count()
        >= 2
    {
        return None;
    }
    if DISCOUNT_KEYWORDS.iter().any(|k| contains_word(lower, k)) {
        let has_value = discount_value(line).is_some();
        if !has_value
            && !contains_word(lower, "total")
            && !contains_word(lower, "jumlah")
            && !line.ends_with(':')
        {
            return None;
        }
        return Some(TotalKind::Discount);
    }
    if TAX_KEYWORDS.iter().any(|k| contains_word(lower, k)) {
        let has_value = line_money(line).is_some();
        if !has_value
            && !contains_word(lower, "amt")
            && !contains_word(lower, "amount")
            && !line.ends_with(':')
        {
            return None;
        }
        return Some(TotalKind::Tax);
    }
    if SUBTOTAL_KEYWORDS.iter().any(|k| contains_word(lower, k))
        || (contains_word(lower, "net") && contains_word(lower, "amt"))
        // `Total Item 15,000` is the item subtotal; without this the discount on
        // the next line cannot be applied (Lawson prints exactly this).
        || (contains_word(lower, "total") && contains_word(lower, "item"))
    {
        return Some(TotalKind::Subtotal);
    }
    if CHANGE_KEYWORDS.iter().any(|k| contains_word(lower, k)) {
        return Some(TotalKind::Change);
    }
    if contains_word(lower, "total")
        || contains_word(lower, "totaal")
        || contains_word(lower, "jumlah")
        || contains_word(lower, "belanja")
    {
        return Some(TotalKind::GrandTotal);
    }
    None
}

fn totals_skip_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    if line.contains('*') && !money_tokens(line).is_empty() {
        return true;
    }
    if match_date(line).is_some() || TIME_ONLY_RE.is_match(line).unwrap_or(false) {
        return true;
    }
    if PAYMENT_KEYWORDS.iter().any(|k| contains_word(&lower, k))
        || contains_word(&lower, "lunas")
        || contains_word(&lower, "point")
        || contains_word(&lower, "purchased")
        || contains_word(&lower, "earned")
        || contains_word(&lower, "qty")
    {
        return true;
    }
    is_noise_line(line, &lower)
}

fn extract_items(clean: &[String], from: usize, to: usize) -> Vec<ReceiptItem> {
    let mut items: Vec<ReceiptItem> = Vec::new();
    let mut blocks: Vec<PendingItem> = Vec::new();
    let mut pending_code: Option<String> = None;
    let mut carry_qty: Option<f64> = None;
    let mut carry_unit: Option<f64> = None;
    let to = to.min(clean.len());

    for i in from..to {
        let mut raw = clean[i].clone();
        let is_starred = raw.starts_with('*');
        if is_starred {
            raw = raw.trim_start_matches('*').trim().to_string();
        }
        let lower = raw.to_lowercase();

        if is_discount_mirror_line(&raw, &lower) {
            if let Some(amount) = discount_value(&raw) {
                fold_discount(&mut items, amount);
            }
            continue;
        }

        let is_discount_annotation = DISCOUNT_KEYWORDS.iter().any(|k| contains_word(&lower, k))
            && lower.contains('%')
            && discount_value(&raw).is_none();
        if is_discount_annotation {
            continue;
        }

        if let Ok(Some(c)) = ITEM_CODE_LINE_RE.captures(raw.as_str()) {
            pending_code = cap(&c, 1);
            continue;
        }

        let resets = match_date(&raw).is_some()
            || TIME_ONLY_RE.is_match(&raw).unwrap_or(false)
            || is_item_header_row(&raw, &lower)
            || is_city_zip(&raw)
            || raw.starts_with(',')
            || lower.starts_with("http")
            || is_addressish(&raw, &lower)
            || BARCODE_RE.is_match(&raw).unwrap_or(false)
            || is_noise_line(&raw, &lower);
        if resets {
            blocks.clear();
            pending_code = None;
            carry_qty = None;
            carry_unit = None;
            continue;
        }
        if is_as_is_order(&raw) || is_qr_noise(&raw, &lower) || raw.eq_ignore_ascii_case("x") {
            continue;
        }

        let mut status = ItemStatus::Purchased;
        if is_starred || CANCEL_KEYWORDS.iter().any(|k| contains_word(&lower, k)) {
            status = ItemStatus::Cancelled;
        }

        let mut item_code = None;
        if let Ok(Some(sku)) = SKU_PREFIX_RE.find(&raw) {
            item_code = Some(sku.as_str().trim().to_string());
            raw = SKU_PREFIX_RE.replace(&raw, "").trim().to_string();
        }

        // After `ITEM # <code>` the line is an item, so its last number is the price
        // even unformatted: `KRESEK SEMI JMBPOLOS 500` (Yogya).
        let parsed = parse_item_line(&raw).or_else(|| {
            pending_code.as_ref()?;
            let (name, price) = raw.rsplit_once(' ')?;
            let total: f64 = price.parse().ok()?;
            (total > 0.0 && looks_like_item_name(name)).then(|| ParsedLine {
                name: name.trim().to_string(),
                quantity: 1.0,
                unit_price: None,
                total: Some(total),
                weight: None,
            })
        });
        let Some(parsed) = parsed else {
            if looks_like_item_name(&raw) {
                blocks.push(PendingItem {
                    code: pending_code.take(),
                    qty: carry_qty.take(),
                    unit: carry_unit.take(),
                    weight: None,
                    name: raw.clone(),
                    emitted: false,
                });
            } else {
                blocks.clear();
                pending_code = None;
                carry_qty = None;
                carry_unit = None;
            }
            continue;
        };

        if parsed.total.is_none() {
            if let Some(unit) = parsed.unit_price {
                let after_name = prev_line_was_name(clean, i, from);
                if after_name {
                    if let Some(last) = blocks.last_mut().filter(|b| !b.emitted && b.qty.is_none())
                    {
                        last.qty = Some(parsed.quantity);
                        last.unit = Some(unit);
                    } else {
                        carry_qty = Some(parsed.quantity);
                        carry_unit = Some(unit);
                    }
                } else {
                    carry_qty = Some(parsed.quantity);
                    carry_unit = Some(unit);
                }
            } else if parsed.quantity > 0.0 {
                let attached = blocks.iter_mut().find(|b| !b.emitted && b.qty.is_none());
                match attached {
                    Some(b) => b.qty = Some(parsed.quantity),
                    None => carry_qty = Some(parsed.quantity),
                }
            }
            continue;
        }

        let total = parsed.total.expect("checked above");
        if !parsed.name.is_empty() && looks_like_item_name(&parsed.name) {
            let mut name = parsed.name.clone();
            let mut total = total;
            if status == ItemStatus::Cancelled && is_cancel_only_name(&parsed.name) {
                if let Some(last) = items.last() {
                    name = last.name.clone();
                }
                total = -total.abs();
            }
            items.push(ReceiptItem {
                name,
                quantity: parsed.quantity,
                unit_price: parsed.unit_price,
                weight: parsed.weight,
                total,
                item_code: pending_code.take().or(item_code),
                discount_amount: None,
                status: Some(status),
            });
            carry_qty = None;
            carry_unit = None;
            continue;
        }

        if parsed.name.is_empty() {
            let v = total;
            if v < 0.0 {
                fold_discount(&mut items, v.abs());
                continue;
            }
            if v > 0.0 && v < 100.0 && v.fract() == 0.0 && parsed.unit_price.is_none() {
                let attached = blocks.iter_mut().find(|b| !b.emitted && b.qty.is_none());
                match attached {
                    Some(b) => b.qty = Some(v),
                    None => carry_qty = Some(v),
                }
                continue;
            }
            // Right under a name, the price is that item's, even the same as the last.
            if let Some(last) = items.last()
                && raw.contains(['.', ','])
                && approx(v, last.total)
                && !prev_line_was_name(clean, i, from)
            {
                continue;
            }
            emit_oldest(
                &mut items,
                &mut blocks,
                v,
                parsed.unit_price.map(|_| parsed.quantity),
                parsed.unit_price,
                parsed.weight,
                status,
            );
            continue;
        }

        blocks.clear();
        pending_code = None;
        carry_qty = None;
        carry_unit = None;
    }
    items
}

struct PendingItem {
    code: Option<String>,
    qty: Option<f64>,
    unit: Option<f64>,
    weight: Option<f64>,
    name: String,
    emitted: bool,
}

fn emit_oldest(
    items: &mut Vec<ReceiptItem>,
    blocks: &mut [PendingItem],
    total: f64,
    quantity: Option<f64>,
    unit_price: Option<f64>,
    weight: Option<f64>,
    status: ItemStatus,
) {
    let Some(block) = blocks.iter_mut().find(|b| !b.emitted) else {
        return;
    };
    block.emitted = true;
    let name = block.name.trim().to_string();
    if total.abs() == 0.0 || !looks_like_item_name(&name) {
        return;
    }
    items.push(ReceiptItem {
        name,
        quantity: quantity.or(block.qty).unwrap_or(1.0),
        unit_price: unit_price.or(block.unit),
        weight: weight.or(block.weight),
        total,
        item_code: block.code.clone(),
        discount_amount: None,
        status: Some(status),
    });
}

fn fold_discount(items: &mut [ReceiptItem], amount: f64) {
    if let Some(last) = items.last_mut() {
        last.discount_amount = Some(last.discount_amount.unwrap_or(0.0) + amount);
    }
}

fn prev_line_was_name(clean: &[String], i: usize, from: usize) -> bool {
    if i <= from {
        return false;
    }
    let prev = &clean[i - 1];
    let lower = prev.to_lowercase();
    money_tokens(prev).is_empty()
        && match_date(prev).is_none()
        && !TIME_ONLY_RE.is_match(prev).unwrap_or(false)
        && !is_noise_line(prev, &lower)
        && !is_addressish(prev, &lower)
        && looks_like_item_name(prev)
}

#[derive(Default)]
struct ParsedLine {
    name: String,
    quantity: f64,
    unit_price: Option<f64>,
    weight: Option<f64>,
    total: Option<f64>,
}

fn parse_item_line(raw: &str) -> Option<ParsedLine> {
    let tokens = money_tokens(raw);
    if tokens.is_empty() {
        return None;
    }

    let all_unformatted = tokens
        .iter()
        .all(|t| !raw[t.start..t.end].contains(['.', ',']));
    let all_small_count = all_unformatted
        && tokens
            .iter()
            .all(|t| t.value.abs() < 1000.0 && t.value.fract() == 0.0);
    if all_small_count
        && raw[..tokens[0].start]
            .chars()
            .any(|c| c.is_ascii_alphabetic())
    {
        return None;
    }

    let first = name_boundary_token(raw, &tokens).unwrap_or(tokens[0]);
    let name = raw[..first.start]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let values: Vec<f64> = tokens.iter().map(|t| t.value).collect();

    if let Some(p) = match_qty_at(raw) {
        return Some(p);
    }
    if let Some(p) = match_qty_item(raw) {
        return Some(p);
    }
    if let Some(p) = match_at(raw) {
        return Some(p);
    }
    if let Some(p) = match_x_qty(raw) {
        return Some(p);
    }
    if let Some(p) = match_keyless(raw) {
        return Some(p);
    }
    if let Some(p) = match_x_at(raw) {
        return Some(p);
    }
    if let Some(p) = match_qty_only(raw) {
        return Some(p);
    }
    if let Some(p) = match_x_alone(raw) {
        return Some(p);
    }

    if values.len() >= 3 {
        let n = values.len();
        let (q, u, t) = (values[n - 3], values[n - 2], values[n - 1]);
        if q > 0.0 && u > 0.0 && approx(q * u, t) {
            return Some(ParsedLine {
                name,
                quantity: q,
                unit_price: Some(u),
                total: Some(t),
                weight: None,
            });
        }
    }
    if values.len() == 2 {
        let (a, b) = (values[0], values[1]);
        if approx(a, b) {
            return Some(ParsedLine {
                name,
                quantity: 1.0,
                unit_price: Some(a),
                total: Some(b),
                weight: None,
            });
        }
        if name.is_empty() {
            return Some(ParsedLine {
                name,
                quantity: a,
                unit_price: None,
                total: Some(b),
                weight: None,
            });
        }
        return Some(ParsedLine {
            name,
            quantity: 1.0,
            unit_price: None,
            total: Some(b),
            weight: None,
        });
    }
    Some(ParsedLine {
        name,
        quantity: 1.0,
        unit_price: None,
        total: Some(values[values.len() - 1]),
        weight: None,
    })
}

fn match_qty_item(raw: &str) -> Option<ParsedLine> {
    let c = QTY_ITEM_RE.captures(raw).ok().flatten()?;
    let name = cap(&c, 1)?;
    if !looks_like_item_name(&name) {
        return None;
    }
    let qty = cap(&c, 2).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 3).and_then(|v| parse_amount(&v))?;
    let total = cap(&c, 4).and_then(|v| parse_amount(&v))?;
    approx(qty * unit, total).then_some(ParsedLine {
        name,
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: Some(total),
    })
}

/// `1x @14.000 14.000` or `@24.000 24.000` under the item's name (MRI).
fn match_qty_at(raw: &str) -> Option<ParsedLine> {
    let c = QTY_AT_RE.captures(raw).ok().flatten()?;
    let qty = cap(&c, 1).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 2).and_then(|v| parse_amount(&v))?;
    let total = cap(&c, 3).and_then(|v| parse_amount(&v))?;
    approx(qty * unit, total).then(|| ParsedLine {
        name: String::new(),
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: Some(total),
    })
}

fn match_at(raw: &str) -> Option<ParsedLine> {
    let c = AT_RE.captures(raw).ok().flatten()?;
    let name = cap(&c, 1)?;
    let qty = cap(&c, 2).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 3).and_then(|v| parse_amount(&v))?;
    if !looks_like_item_name(&name) {
        return None;
    }
    let explicit = cap(&c, 5).and_then(|v| parse_amount(&v));
    let computed = qty * unit;
    let total = match explicit {
        Some(v) if approx(v, computed) => v,
        _ => computed,
    };
    Some(ParsedLine {
        name,
        quantity: qty,
        unit_price: Some(unit),
        weight: cap(&c, 4).map(|_| qty),
        total: Some(total),
    })
}

fn match_x_qty(raw: &str) -> Option<ParsedLine> {
    let c = X_QTY_RE.captures(raw).ok().flatten()?;
    let name = cap(&c, 1)?;
    if !looks_like_item_name(&name) {
        return None;
    }
    let qty = cap(&c, 2).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 3).and_then(|v| parse_amount(&v))?;
    let total = cap(&c, 4).and_then(|v| parse_amount(&v))?;
    approx(qty * unit, total).then_some(ParsedLine {
        name,
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: Some(total),
    })
}

fn match_keyless(raw: &str) -> Option<ParsedLine> {
    let c = KEYLESS_RE.captures(raw).ok().flatten()?;
    let qty = cap(&c, 1).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 2).and_then(|v| parse_amount(&v))?;
    let total = cap(&c, 3).and_then(|v| parse_amount(&v))?;
    let computed = qty * unit;
    Some(ParsedLine {
        name: String::new(),
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: Some(if approx(total, computed) {
            total
        } else {
            computed
        }),
    })
}

fn match_x_at(raw: &str) -> Option<ParsedLine> {
    let c = X_AT_RE.captures(raw).ok().flatten()?;
    let qty = cap(&c, 1).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 2).and_then(|v| parse_amount(&v))?;
    Some(ParsedLine {
        name: String::new(),
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: Some(qty * unit),
    })
}

fn match_qty_only(raw: &str) -> Option<ParsedLine> {
    let c = QTY_ONLY_RE.captures(raw).ok().flatten()?;
    let qty = cap(&c, 1).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    let unit = cap(&c, 2).and_then(|v| parse_amount(&v))?;
    Some(ParsedLine {
        name: String::new(),
        quantity: qty,
        unit_price: Some(unit),
        weight: None,
        total: None,
    })
}

fn match_x_alone(raw: &str) -> Option<ParsedLine> {
    let c = X_ALONE_RE.captures(raw).ok().flatten()?;
    let qty = cap(&c, 1).and_then(|v| parse_amount(&v)).unwrap_or(1.0);
    Some(ParsedLine {
        name: String::new(),
        quantity: qty,
        ..Default::default()
    })
}

#[derive(Clone, Copy)]
struct MoneyToken {
    value: f64,
    start: usize,
    end: usize,
}

fn money_tokens(line: &str) -> Vec<MoneyToken> {
    let mut out = Vec::new();
    for m in MONEY_TOKEN_RE.find_iter(line).flatten() {
        let token = m.as_str();
        let mut end = m.end();
        if line[end..].starts_with('%') {
            continue;
        }
        let Some(mut value) = parse_amount(token) else {
            continue;
        };
        if line[end..].starts_with('-') {
            value = -value.abs();
            end += 1;
        }
        if !is_plausible_money(token, value) {
            continue;
        }
        out.push(MoneyToken {
            value,
            start: m.start(),
            end,
        });
    }
    out
}

fn line_money(line: &str) -> Option<f64> {
    money_tokens(line).last().map(|t| t.value)
}

fn is_plausible_money(token: &str, value: f64) -> bool {
    let digits = token.chars().filter(char::is_ascii_digit).count();
    if digits > 9 && !token.contains(['.', ',']) {
        return false;
    }
    value.abs() > 0.0 && value.abs() < 1e9
}

fn parse_amount(token: &str) -> Option<f64> {
    let mut t: String = token
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .collect();
    if t.is_empty() {
        return None;
    }
    let negative = t.starts_with('-');
    if negative {
        t.remove(0);
    }
    if t.is_empty() {
        return None;
    }
    let has_comma = t.contains(',');
    let has_dot = t.contains('.');
    if has_comma && has_dot {
        if t.rfind(',').unwrap_or(0) > t.rfind('.').unwrap_or(0) {
            t = t.replace('.', "").replace(',', ".");
        } else {
            t = t.replace(',', "");
        }
    } else if has_comma {
        let after = t.rsplit(',').next().unwrap_or("");
        if after.len() >= 3 {
            t = t.replace(',', "");
        } else {
            t = t.replace('.', "").replace(',', ".");
        }
    } else if has_dot {
        if LEADING_ZERO_DECIMAL_RE.is_match(&t).unwrap_or(false) {
            // Leading-zero decimal such as 0.500.
        } else {
            let dots = t.matches('.').count();
            if dots > 1 || THOUSANDS_DOT_RE.is_match(&t).unwrap_or(false) {
                t = t.replace('.', "");
            }
        }
    }
    let parsed: f64 = t.parse().ok()?;
    Some(if negative { -parsed } else { parsed })
}

fn discount_value(line: &str) -> Option<f64> {
    // `RP 82.900 X 1.0 22.000-`: the amount marked off is the discount, not the largest.
    if let Ok(Some(c)) = TRAILING_OFF_RE.captures(line)
        && let Some(value) = c.get(1).and_then(|m| parse_amount(m.as_str()))
    {
        return Some(value.abs());
    }
    let mut best: Option<f64> = None;
    for m in PERCENT_ONLY_RE.find_iter(line).flatten() {
        let token = m.as_str();
        if token.ends_with('%') {
            continue;
        }
        if let Some(value) = parse_amount(token) {
            let abs = value.abs();
            if best.is_none_or(|b| abs > b) {
                best = Some(abs);
            }
        }
    }
    best
}

fn name_boundary_token(raw: &str, tokens: &[MoneyToken]) -> Option<MoneyToken> {
    for (k, t) in tokens.iter().enumerate() {
        let token = &raw[t.start..t.end];
        let formatted = token.contains(['.', ',']);
        let glued = t.start > 0
            && raw[..t.start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '.');
        let remaining = tokens.len() - k;
        if glued && !formatted {
            continue;
        }
        if !formatted && remaining > 3 {
            continue;
        }
        // Part of the name: `LED 12 W SP 83.900`, or a size just before the price,
        // `EVAPMILK 380 17.250`.
        let words_follow = tokens.get(k + 1).is_some_and(|next| {
            raw[t.end..next.start]
                .chars()
                .any(|c| c.is_ascii_alphabetic())
        });
        let size_before_price = !formatted
            && remaining == 2
            && t.value >= 10.0
            && raw[tokens[k + 1].start..tokens[k + 1].end].contains(['.', ',']);
        let after_name = k > 0 || raw[..t.start].chars().any(|c| c.is_ascii_alphabetic());
        if after_name && !formatted && (words_follow || size_before_price) {
            continue;
        }
        return Some(*t);
    }
    tokens.first().copied()
}

fn is_header_metadata(line: &str, lower: &str) -> bool {
    is_hard_header_metadata(line, lower)
        || ADDRESS_KEYWORDS.iter().any(|k| contains_word(lower, k))
        || is_city_zip(line)
}

fn is_hard_header_metadata(line: &str, lower: &str) -> bool {
    SEPARATOR_RE.is_match(line).unwrap_or(false)
        || match_date(line).is_some()
        || TIME_ONLY_RE.is_match(line).unwrap_or(false)
        || is_item_header_row(line, lower)
        || ID_KEYWORDS.iter().any(|k| contains_word(lower, k))
        || BARCODE_RE.is_match(line).unwrap_or(false)
        || LONG_TOKEN_RE.is_match(line).unwrap_or(false)
        || is_qr_noise(line, lower)
}

fn is_qr_noise(line: &str, lower: &str) -> bool {
    !line.is_ascii()
        || contains_word(lower, "bantu")
        || contains_word(lower, "lebih")
        || (contains_word(lower, "scan") && contains_word(lower, "qr"))
        || (line.len() <= 25
            && line
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_whitespace() || ".,:;".contains(c)))
}

fn is_as_is_order(raw: &str) -> bool {
    raw.to_lowercase().contains("order") && LONG_NUMBER_RE.is_match(raw).unwrap_or(false)
}

fn is_merchant_like(line: &str, lower: &str) -> bool {
    line.len() >= 3
        && !is_hard_header_metadata(line, lower)
        && !line.chars().any(|c| c.is_ascii_digit())
        && money_tokens(line).is_empty()
        && LETTERS_RE.is_match(line).unwrap_or(false)
}

fn is_merchant_addressish(line: &str, lower: &str) -> bool {
    if KAB_RE.is_match(lower).unwrap_or(false) {
        return true;
    }
    const STREETS: &[&str] = &[
        "jl",
        "jalan",
        "st",
        "street",
        "rd",
        "road",
        "ave",
        "avenue",
        "blvd",
        "boulevard",
        "dr",
        "drive",
        "lane",
        "place",
        "court",
        "plaza",
        "dusun",
        "gang",
        "blok",
        "km",
    ];
    STREETS.iter().any(|k| contains_word(lower, k)) || is_city_zip(line)
}

fn is_legal_entity(line: &str) -> bool {
    LEGAL_ENTITY_RE.is_match(line).unwrap_or(false)
}

fn is_addressish(line: &str, lower: &str) -> bool {
    ADDRESS_KEYWORDS.iter().any(|k| contains_word(lower, k))
        || is_city_zip(line)
        || contains_word(lower, "no")
}

fn is_short_name_no_digits(line: &str) -> bool {
    !line.chars().any(|c| c.is_ascii_digit())
        && line.split_whitespace().count() <= 2
        && line.len() <= 16
        && line.chars().any(|c| c.is_ascii_alphabetic())
}

fn is_item_header_row(line: &str, lower: &str) -> bool {
    if !money_tokens(line).is_empty() {
        return false;
    }
    let words = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .count();
    words <= 6 && ITEM_HEADER_KEYWORDS.iter().any(|k| contains_word(lower, k))
}

fn is_noise_line(_line: &str, lower: &str) -> bool {
    LABEL_NOISE.iter().any(|k| contains_word(lower, k))
        || PAYMENT_KEYWORDS.iter().any(|k| contains_word(lower, k))
}

/// A discount on the item above: `DISC 20% X 1.0 2.400-`, or a member price that is
/// lower than the item's, `PROMO RP 82.900 X 1.0 22.000-` (Yogya).
fn is_discount_mirror_line(_line: &str, lower: &str) -> bool {
    let percent = lower.contains('%')
        && DISCOUNT_MIRROR_RE.is_match(lower).unwrap_or(false)
        && DISCOUNT_KEYWORDS.iter().any(|k| contains_word(lower, k));
    percent || MEMBER_PRICE_RE.is_match(lower).unwrap_or(false)
}

fn is_cancel_only_name(name: &str) -> bool {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return true;
    }
    words.iter().all(|word| {
        let lower = word.to_lowercase();
        CANCEL_KEYWORDS.contains(&lower.as_str())
    })
}

fn match_date(line: &str) -> Option<(u32, u32, u32, usize)> {
    let (caps, two_digit) = match DATE_RE.captures(line) {
        Ok(Some(c)) => (c, false),
        _ => match DATE_2Y_RE.captures(line) {
            Ok(Some(c)) => (c, true),
            _ => return None,
        },
    };
    let (day, month, year) = if cap(&caps, 1).is_some() {
        (
            cap(&caps, 1)?.parse().ok()?,
            cap(&caps, 2)?.parse().ok()?,
            cap(&caps, 3)?.parse().ok()?,
        )
    } else {
        (
            cap(&caps, 6)?.parse().ok()?,
            cap(&caps, 5)?.parse().ok()?,
            cap(&caps, 4)?.parse().ok()?,
        )
    };
    let mut year: i32 = year;
    if two_digit {
        if !(10..=99).contains(&year) {
            return None;
        }
        year += 2000;
    }
    if !(2000..=2100).contains(&year) {
        return None;
    }
    let (mut day, mut month) = (day, month);
    if month > 12 && day <= 12 {
        std::mem::swap(&mut day, &mut month);
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
    Some((day, month, year as u32, end))
}

fn looks_like_item_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.len() < 2 {
        return false;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace() || ".,-:/".contains(c))
    {
        return false;
    }
    let lower = trimmed.to_lowercase();
    !LABEL_NOISE.iter().any(|kw| contains_word(&lower, kw))
}

/// Whole-word, case-insensitive containment, matching the Flutter helper.
fn contains_word(text: &str, word: &str) -> bool {
    let text = text.to_lowercase();
    if word.contains(' ') || word.contains('-') {
        return text.contains(word);
    }
    let wanted = word.trim_matches(|c: char| !c.is_alphanumeric());
    text.split(|c: char| !c.is_alphanumeric())
        .any(|token| token == wanted)
}

fn is_city_zip(line: &str) -> bool {
    line.len() <= 30
        && (CITY_ZIP_RE.is_match(line).unwrap_or(false)
            || US_CITY_STATE_ZIP_RE.is_match(line).unwrap_or(false))
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() <= f64::max(2.0, (a.abs() + b.abs()) * 0.01)
}

fn fmt_money(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

fn cap(caps: &fancy_regex::Captures<'_, str>, index: usize) -> Option<String> {
    caps.get(index).map(|m| m.as_str().trim().to_string())
}

/// Parses the JSON shape returned by the LLM prompt (keys in snake_case or
/// camelCase, like the Flutter `parseGeminiJson`).
pub fn parse_llm_json(json: &str) -> Option<ReceiptData> {
    let mut clean = json.trim();
    if let Some(rest) = clean.strip_prefix("```json") {
        clean = rest;
    } else if let Some(rest) = clean.strip_prefix("```") {
        clean = rest;
    }
    if let Some(rest) = clean.strip_suffix("```") {
        clean = rest;
    }
    let value: serde_json::Value = serde_json::from_str(clean.trim()).ok()?;
    let obj = value.as_object()?;

    let text_of = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| obj.get(*k))
            .and_then(|v| v.as_str())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let number_of = |keys: &[&str]| -> Option<f64> {
        keys.iter()
            .find_map(|k| obj.get(*k))
            .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(parse_amount)))
    };

    let items = obj
        .get("items")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let row = row.as_object()?;
                    let get = |keys: &[&str]| -> Option<String> {
                        keys.iter()
                            .find_map(|k| row.get(*k))
                            .and_then(|v| v.as_str())
                            .map(|v| v.trim().to_string())
                            .filter(|v| !v.is_empty())
                    };
                    let num = |keys: &[&str]| -> Option<f64> {
                        keys.iter()
                            .find_map(|k| row.get(*k))
                            .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(parse_amount)))
                    };
                    let name = get(&["name", "description"])?;
                    let quantity = num(&["quantity"]).unwrap_or(1.0);
                    let unit_price = num(&["unitPrice", "unit_price"]);
                    let net = num(&["net_line_total", "netLineTotal"]);
                    let total = net
                        .or(num(&["total"]))
                        .or(unit_price.map(|u| u * quantity))?;
                    let status = get(&["status"]).map(|s| {
                        if ["cancelled", "cancel", "void", "batal", "refund"]
                            .contains(&s.to_lowercase().as_str())
                        {
                            ItemStatus::Cancelled
                        } else {
                            ItemStatus::Purchased
                        }
                    });
                    Some(ReceiptItem {
                        name,
                        quantity,
                        unit_price,
                        weight: num(&["weight"]),
                        total,
                        item_code: get(&["item_code", "itemCode"]),
                        discount_amount: num(&["discount_amount", "discountAmount"]),
                        status,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Some(ReceiptData {
        merchant: text_of(&["merchant", "merchant_name"]),
        date: text_of(&[
            "transaction_datetime",
            "transactionDateTime",
            "datetime",
            "date",
        ]),
        amount: number_of(&["amount", "final_total"]),
        items,
        store_address: text_of(&["store_address", "storeAddress"]),
        receipt_id: text_of(&["receipt_id", "receiptId", "transaction_code"]),
        payment_method: text_of(&["payment_method", "paymentMethod"]),
        subtotal: number_of(&["subtotal"]),
        total_discount: number_of(&["total_discount", "totalDiscount"]),
        change_due: number_of(&["change_due", "changeDue"]),
        reconciliation_warning: text_of(&["reconciliation_warning", "reconciliationWarning"]),
        raw_text: text_of(&["raw_text", "rawText"]),
    })
}
