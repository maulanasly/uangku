import type { ReceiptItem, ShoppingItemInput, ShoppingListItem, Transaction } from './types.js';

/** Sum of line totals, the list's estimate of what the items cost. */
export function sumTotals(items: Pick<ShoppingListItem, 'total'>[]): number {
	return items.reduce((sum, item) => sum + item.total, 0);
}

/** `2 × Rp18K = Rp36K` for priced lines, `Estimate Rp27.5K` otherwise, or `No price yet`. */
export function describeLine(
	item: Pick<ShoppingListItem, 'quantity' | 'unitPrice' | 'total'>,
	money: (amount: number) => string
): string {
	if (item.unitPrice !== null) {
		return `${formatQuantity(item.quantity)} × ${money(item.unitPrice)} = ${money(item.total)}`;
	}
	if (item.total > 0) return `Estimate ${money(item.total)}`;
	return item.quantity === 1 ? 'No price yet' : `${formatQuantity(item.quantity)} × no price yet`;
}

export function formatQuantity(quantity: number): string {
	return Number.isInteger(quantity) ? String(quantity) : String(Number(quantity.toFixed(3)));
}

/** Turns lines read from a photo into list items, skipping cancelled ones. */
export function itemsFromScan(items: ReceiptItem[]): ShoppingItemInput[] {
	return items
		.filter((item) => item.status !== 'cancelled' && item.name.trim() !== '')
		.map((item) => ({
			name: item.name.trim(),
			quantity: item.quantity > 0 ? item.quantity : 1,
			unitPrice: item.unitPrice,
			total: item.total
		}));
}

/**
 * Prefills the transaction form from the ticked items, like the Flutter
 * "Create expense" button: amount is their sum, dated today, in Food if it exists.
 */
export function expenseDraft(
	checked: ShoppingListItem[],
	categoryIds: string[],
	now = new Date()
): Transaction {
	const category = categoryIds.includes('cat_food') ? 'cat_food' : (categoryIds[0] ?? '');
	return {
		id: 'draft',
		date: now.toISOString(),
		amount: sumTotals(checked),
		category,
		merchant: '',
		note: '',
		receiptImagePath: null,
		type: 'expense',
		items: checked.map((item, index) => ({
			id: `draft-${index}`,
			transactionId: 'draft',
			name: item.name,
			quantity: item.quantity,
			unitPrice: item.unitPrice,
			weight: null,
			total: item.total,
			position: index
		}))
	};
}
