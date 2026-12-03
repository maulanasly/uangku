const KEY = 'uangku.currency';
export const supportedSymbols = ['$', 'Rp', '€', '£', '¥'] as const;

function load(): string {
	if (typeof localStorage === 'undefined') return '$';
	const stored = localStorage.getItem(KEY);
	return stored && supportedSymbols.includes(stored as (typeof supportedSymbols)[number])
		? stored
		: '$';
}

/** Browser-local currency preference, matching `PreferencesService` keys on the Flutter side. */
class CurrencyPreference {
	symbol = $state(load());

	set(symbol: string) {
		if (!supportedSymbols.includes(symbol as (typeof supportedSymbols)[number])) return;
		this.symbol = symbol;
		if (typeof localStorage !== 'undefined') localStorage.setItem(KEY, symbol);
	}
}

export const currency = new CurrencyPreference();
