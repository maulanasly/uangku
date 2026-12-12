import { describe, expect, it } from 'vitest';
import { chartGeometry, describeChange, priceHref } from './prices';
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

	it('draws one line per shop, without promotions', () => {
		const at = (day: string, price: number, shop: string, promo = false) => ({
			...point(`2026-11-${day}T05:00:00Z`, price),
			shop,
			promo
		});
		const g = chartGeometry(
			[
				at('01', 3700, 'Alfamart'),
				at('02', 3300, 'Indomaret'),
				at('05', 2000, 'Indomaret', true),
				at('09', 3500, 'Indomaret')
			],
			3500,
			300,
			100
		)!;
		expect(g.lines.map((l) => l.shop)).toEqual(['Indomaret', 'Alfamart']);
		expect(g.lines[0].points.split(' ')).toHaveLength(2);
		expect(g.dots).toHaveLength(4);
	});

	it('describes price changes', () => {
		expect(describeChange(0.084)).toBe('+8%');
		expect(describeChange(-0.031)).toBe('−3%');
		expect(describeChange(0.001)).toBe('Steady');
	});

	it('links item names safely', () => {
		expect(priceHref('Le Minerale 600ml')).toBe('/prices/item?name=Le%20Minerale%20600ml');
		expect(priceHref('A&B / 1L')).toBe('/prices/item?name=A%26B%20%2F%201L');
	});
});
