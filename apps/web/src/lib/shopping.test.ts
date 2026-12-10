import { describe, expect, it } from 'vitest';
import {
	describeLine,
	expenseDraft,
	formatQuantity,
	itemsFromScan,
	purchasedLines,
	sumTotals
} from './shopping';
import type { ShoppingListItem } from './types';

const money = (n: number) => `Rp${n}`;

function item(overrides: Partial<ShoppingListItem>): ShoppingListItem {
	return {
		id: 'i1',
		name: 'Milk',
		quantity: 1,
		unitPrice: null,
		total: 0,
		checked: false,
		position: 0,
		...overrides
	};
}

describe('shopping helpers', () => {
	it('describes priced, estimated, and unpriced lines', () => {
		expect(describeLine(item({ quantity: 2, unitPrice: 18000, total: 36000 }), money)).toBe(
			'2 × Rp18000 = Rp36000'
		);
		expect(describeLine(item({ total: 27500 }), money)).toBe('Estimate Rp27500');
		expect(describeLine(item({}), money)).toBe('No price yet');
		expect(describeLine(item({ quantity: 3 }), money)).toBe('3 × no price yet');
	});

	it('formats fractional quantities without float noise', () => {
		expect(formatQuantity(2)).toBe('2');
		expect(formatQuantity(0.1 + 0.2)).toBe('0.3');
	});

	it('sums totals', () => {
		expect(sumTotals([item({ total: 1000 }), item({ total: 2500 })])).toBe(3500);
		expect(sumTotals([])).toBe(0);
	});

	it('keeps purchased scanned lines and drops cancelled or blank ones', () => {
		const scanned = itemsFromScan([
			{ name: ' Tea ', quantity: 2, unitPrice: 5000, weight: null, total: 10000 },
			{ name: 'Void', quantity: 1, unitPrice: null, weight: null, total: 3000, status: 'cancelled' },
			{ name: '  ', quantity: 1, unitPrice: null, weight: null, total: 0 },
			{ name: 'Rice', quantity: 0, unitPrice: null, weight: null, total: 65000 }
		]);
		expect(scanned).toEqual([
			{ name: 'Tea', quantity: 2, unitPrice: 5000, total: 10000 },
			{ name: 'Rice', quantity: 1, unitPrice: null, total: 65000 }
		]);
	});

	it('drops a cancelled line together with the purchase it reverses', () => {
		const line = (name: string, quantity: number, total: number, cancelled = false) => ({
			name,
			quantity,
			unitPrice: null,
			weight: null,
			total,
			status: cancelled ? ('cancelled' as const) : ('purchased' as const)
		});
		// The owner's 2018 Indomaret receipt.
		const oil = purchasedLines([
			line('TEA', 1, 3950),
			line('SOVIA M/GORENG 2L', 1, 26950),
			line('SOVIA M/GORENG 2L', 1, -26950, true)
		]);
		expect(oil.map((i) => i.name)).toEqual(['TEA']);
		// One of two cancelled leaves one; a stray reversal removes nothing else.
		const part = purchasedLines([line('RICE', 2, 20000), line('RICE', 1, -10000, true), line('SALT', 1, -500)]);
		expect(part.map((i) => [i.name, i.quantity, i.total])).toEqual([['RICE', 1, 10000]]);
	});

	it('prefills an expense from the ticked items', () => {
		const now = new Date('2026-12-09T03:00:00Z');
		const draft = expenseDraft(
			[
				item({ id: 'a', name: 'Milk', quantity: 2, unitPrice: 18000, total: 36000, checked: true }),
				item({ id: 'b', name: 'Eggs', total: 27500, checked: true })
			],
			['cat_transport', 'cat_food'],
			now
		);
		expect(draft.amount).toBe(63500);
		expect(draft.category).toBe('cat_food');
		expect(draft.date).toBe(now.toISOString());
		expect(draft.items.map((i) => [i.name, i.quantity, i.total])).toEqual([
			['Milk', 2, 36000],
			['Eggs', 1, 27500]
		]);
		expect(expenseDraft([], ['cat_transport']).category).toBe('cat_transport');
	});
});
