const SUFFIXES = ['', 'K', 'M', 'B', 'T'];

/**
 * Compact money display matching the Flutter app (`lib/core/utils/money_format.dart`,
 * `NumberFormat.compactCurrency(locale: 'en_US')`): three significant figures with
 * English K/M/B/T suffixes from 1,000 up; values below 1,000 render in full.
 */
export function formatMoney(amount: number, symbol = '$'): string {
	const sign = amount < 0 ? '-' : '';
	let value = Math.abs(amount);
	let tier = 0;

	while (tier < SUFFIXES.length - 1 && Number(value.toPrecision(3)) >= 1000) {
		value /= 1000;
		tier += 1;
	}

	const rounded = Number(value.toPrecision(3));
	let text: string;
	if (tier === 0) {
		text = rounded < 100 ? rounded.toFixed(2) : String(rounded);
	} else {
		text = String(rounded);
	}
	return `${sign}${symbol}${text}${SUFFIXES[tier]}`;
}

/** Converts an RFC 3339 timestamp into the value format of `<input type="date">`. */
export function toDateInput(iso: string): string {
	const d = new Date(iso);
	const pad = (n: number) => String(n).padStart(2, '0');
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Converts a local `YYYY-MM-DD` value into an RFC 3339 timestamp at local noon. */
export function fromDateInput(value: string): string {
	const [y, m, d] = value.split('-').map(Number);
	return new Date(y, m - 1, d, 12, 0, 0).toISOString();
}

export function formatDate(iso: string): string {
	return new Date(iso).toLocaleDateString(undefined, {
		year: 'numeric',
		month: 'short',
		day: 'numeric'
	});
}
