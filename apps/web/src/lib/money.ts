/**
 * Number conventions per currency symbol. The UI copy is English, but amounts follow
 * the currency's own grouping and decimals, so Rupiah reads `Rp1.500.000` (no cents)
 * and dollars read `$1,500.00`.
 */
export interface CurrencyFormat {
	locale: string;
	decimals: number;
	group: string;
	decimal: string;
}

const FORMATS: Record<string, CurrencyFormat> = {
	$: { locale: 'en-US', decimals: 2, group: ',', decimal: '.' },
	Rp: { locale: 'id-ID', decimals: 0, group: '.', decimal: ',' },
	'€': { locale: 'en-IE', decimals: 2, group: ',', decimal: '.' },
	'£': { locale: 'en-GB', decimals: 2, group: ',', decimal: '.' },
	'¥': { locale: 'ja-JP', decimals: 0, group: ',', decimal: '.' }
};

export function currencyFormat(symbol: string): CurrencyFormat {
	return FORMATS[symbol] ?? FORMATS.$;
}

function escape(char: string): string {
	return char.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function group(digits: string, separator: string): string {
	return digits.replace(/\B(?=(\d{3})+(?!\d))/g, separator);
}

/** The exact amount, for ledgers and forms: `Rp412.500`, `$30.50`, `-Rp2.000`. */
export function formatExact(amount: number, symbol = '$'): string {
	const { decimals, group: sep, decimal } = currencyFormat(symbol);
	const sign = amount < 0 ? '-' : '';
	const [whole, fraction] = Math.abs(amount).toFixed(decimals).split('.');
	return `${sign}${symbol}${group(whole, sep)}${fraction ? decimal + fraction : ''}`;
}

/** Text an amount input shows for a stored value, without the symbol. */
export function toInputText(value: number | null, symbol: string): string {
	if (value === null || !Number.isFinite(value)) return '';
	const { decimals, group: sep, decimal } = currencyFormat(symbol);
	const fixed = decimals === 0 ? Math.round(value).toString() : String(Number(value.toFixed(decimals)));
	const [whole, fraction] = fixed.split('.');
	return group(whole, sep) + (fraction ? decimal + fraction : '');
}

/**
 * Reformats what the user typed into an amount field: groups thousands as they type
 * and returns the number it means. Zero-decimal currencies keep digits only; others
 * keep the currency's decimal mark once, with at most two decimal digits. Group
 * separators are always dropped and re-inserted, so deleting a digit next to one
 * never turns it into a decimal mark.
 */
export function reformatInput(text: string, symbol: string): { text: string; value: number | null } {
	const { decimals, group: sep, decimal } = currencyFormat(symbol);
	if (decimals === 0) {
		const digits = text.replace(/\D/g, '').replace(/^0+(?=\d)/, '');
		return { text: group(digits, sep), value: digits ? Number(digits) : null };
	}
	const cleaned = text.split(sep).join('').replace(new RegExp(`[^\\d${escape(decimal)}]`, 'g'), '');
	const at = cleaned.indexOf(decimal);
	const whole = (at === -1 ? cleaned : cleaned.slice(0, at)).replace(/^0+(?=\d)/, '');
	const fraction = at === -1 ? null : cleaned.slice(at + 1).replace(/\D/g, '').slice(0, 2);
	if (!whole && fraction === null) return { text: '', value: null };
	const shownWhole = group(whole || '0', sep);
	const shown = fraction === null ? shownWhole : `${shownWhole}${decimal}${fraction}`;
	const value = Number(`${whole || '0'}.${fraction ?? ''}`.replace(/\.$/, ''));
	return { text: shown, value };
}

/**
 * Where the caret belongs after reformatting: after the same number of digits (and
 * decimal mark) as before, so inserted or removed group separators do not move it.
 */
export function caretAfterReformat(
	before: string,
	caret: number,
	after: string,
	symbol: string
): number {
	const { decimals, decimal } = currencyFormat(symbol);
	const counts = (char: string) => /\d/.test(char) || (decimals > 0 && char === decimal);
	const significant = [...before.slice(0, caret)].filter(counts).length;
	let seen = 0;
	for (let i = 0; i < after.length; i++) {
		if (seen === significant) return i;
		if (counts(after[i])) seen++;
	}
	return after.length;
}
