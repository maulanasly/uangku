import { describe, expect, it } from 'vitest';
import { chartGeometry, priceHref } from './prices';
import type { PricePoint } from './types';

function point(date: string, price: number): PricePoint {
	return {
		transactionId: date,
		date,
		merchant: 'Indomaret',
		shop: 'Indomaret',
		printedAs: 'LE MINERALE 600ML',
		promo: false,
		perHundred: null,
		quantity: 1,
		unitPrice: price,
		weight: null,
		total: price,
		effectiveUnitPrice: price
	};
}

describe('price chart geometry', () => {
	it('spaces purchases by date and keeps prices inside the box', () => {
		const g = chartGeometry(
			[point('2026-11-01T05:00:00Z', 3300), point('2026-11-02T05:00:00Z', 3700), point('2026-11-11T05:00:00Z', 3500)],
			3500,
			300,
			100
		)!;
		const xs = g.dots.map((d) => d.x);
		expect(xs[0]).toBe(8);
		expect(xs[2]).toBe(292);
		// One day after the first of a ten-day span sits a tenth of the way across.
		expect(xs[1]).toBeCloseTo(8 + 28.4, 1);
		// Cheapest lowest, dearest highest, all inside the padding.
		expect(g.dots[0].y).toBeGreaterThan(g.dots[1].y);
		for (const d of g.dots) {
			expect(d.y).toBeGreaterThanOrEqual(8);
			expect(d.y).toBeLessThanOrEqual(92);
		}
		expect(g.averageY).toBeGreaterThan(g.dots[1].y);
		expect(g.averageY).toBeLessThan(g.dots[0].y);
	});

	it('centres a single purchase and handles no data', () => {
		const g = chartGeometry([point('2026-11-01T05:00:00Z', 3500)], 3500, 300, 100)!;
		expect(g.dots[0].x).toBe(150);
		expect(g.dots[0].y).toBe(50);
		expect(chartGeometry([], 0, 300, 100)).toBeNull();
	});

	it('links item names safely', () => {
		expect(priceHref('Le Minerale 600ml')).toBe('/prices/item?name=Le%20Minerale%20600ml');
		expect(priceHref('A&B / 1L')).toBe('/prices/item?name=A%26B%20%2F%201L');
	});
});
