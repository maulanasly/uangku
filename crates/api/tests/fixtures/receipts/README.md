# Receipt fixtures

## `text/`

Line-oriented transcripts used by the parser tests. The first ten are copies of
`test/fixtures/*.txt` from the Flutter app and must stay in sync with them.
`lawson_qris.txt` is a transcript of the photo below, added for the web port.

## `*.jpg`

Real photos, downloaded from Wikimedia Commons, used to check the local OCR engine
and the end-to-end pipeline. They are never served to users.

| File | Source | Author | License |
| --- | --- | --- | --- |
| `lawson_qris.jpg` | [Receipt from Lawson in South Tangerang, Indonesia with QRIS CPM (2025-09-02)](https://commons.wikimedia.org/wiki/File:Receipt_from_Lawson_in_South_Tangerang,_Indonesia_with_QRIS_CPM_(2025-09-02).jpg) | VulcanSphere | CC BY 4.0 |
| `bca_terminal.jpg` | [Receipt from BCA payment terminal in South Tangerang, Indonesia (2025-08-28)](https://commons.wikimedia.org/wiki/File:Receipt_from_BCA_payment_terminal_in_South_Tangerang,_Indonesia_(2025-08-28).jpg) | VulcanSphere | CC BY 4.0 |
| `warung_iengie.jpg` | [Warung Iengie receipt, Hillegersberg, Rotterdam (2023) 01](https://commons.wikimedia.org/wiki/File:Warung_Iengie_receipt,_Hillegersberg,_Rotterdam_(2023)_01.jpg) | Donald Trung Quoc Don | CC BY-SA 4.0 |

The BCA photo is a card-payment slip, not an itemized receipt: it exists to check that the
parser reports a reconciliation warning instead of inventing items. The Warung Iengie slip
is Dutch and used as a multilingual edge case.
