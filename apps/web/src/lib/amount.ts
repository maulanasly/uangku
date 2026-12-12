/** Two money values closer than half a cent are the same amount. */
export function sameAmount(a: number, b: number): boolean {
	return Math.abs(a - b) < 0.005;
}

/**
 * Whether the amount should start out following the item sum: always for a new
 * transaction, and for a saved one only when its amount already equals its items.
 * A receipt total that differs (discount, tax, unlisted items) is kept as entered.
 */
export function followsItemsInitially(
	allowed: boolean,
	initialAmount: number | null | undefined,
	itemsTotal: number,
	itemCount: number
): boolean {
	if (!allowed) return false;
	if (initialAmount === null || initialAmount === undefined || itemCount === 0) return true;
	return sameAmount(initialAmount, itemsTotal);
}

export type AmountNote =
	| { kind: 'none' }
	| { kind: 'follows'; text: string }
	| { kind: 'matches'; text: string }
	| { kind: 'differs'; text: string };

/** Explains how the amount relates to the line items, so a mismatch is never silent. */
export function amountNote(
	amount: number | null,
	itemsTotal: number,
	itemCount: number,
	following: boolean,
	money: (value: number) => string
): AmountNote {
	if (itemCount === 0) return { kind: 'none' };
	const items = itemCount === 1 ? 'the item' : `the ${itemCount} items`;
	if (following) {
		return { kind: 'follows', text: `Adds up ${items}. Change it if the receipt total is different.` };
	}
	if (amount === null || !Number.isFinite(amount)) return { kind: 'none' };
	if (sameAmount(amount, itemsTotal)) return { kind: 'matches', text: `Matches ${items}.` };
	const gap = money(Math.abs(amount - itemsTotal));
	return amount < itemsTotal
		? { kind: 'differs', text: `${gap} less than ${items}, for example a discount.` }
		: {
				kind: 'differs',
				text: `${gap} more than ${items}, for example tax, a fee, or items not listed.`
			};
}
