import type { PricePoint } from './types.js';

/** Link to an item's price page. Names are matched case- and space-insensitively. */
export function priceHref(name: string): string {
	return `/prices/item?name=${encodeURIComponent(name)}`;
}

export interface ChartGeometry {
	/** SVG polyline `points`, one per purchase, in a `width` x `height` box. */
	line: string;
	dots: { x: number; y: number; price: number; date: string; merchant: string; promo: boolean }[];
	/** y of the average line. */
	averageY: number;
	/** Axis labels: top and bottom prices. */
	top: number;
	bottom: number;
}

/**
 * Places purchases on a time axis (by date, not by index, so gaps show) and a
 * price axis padded 10% so the line never touches the edges. A single price is
 * centred. Every value comes from the points; nothing is invented.
 */
export function chartGeometry(
	points: PricePoint[],
	average: number,
	width: number,
	height: number,
	pad = 8
): ChartGeometry | null {
	if (points.length === 0) return null;
	const prices = points.map((p) => p.effectiveUnitPrice);
	const low = Math.min(...prices);
	const high = Math.max(...prices);
	const spread = high - low || Math.max(high * 0.1, 1);
	const bottom = Math.max(0, low - spread * 0.1);
	const top = high + spread * 0.1;
	const times = points.map((p) => new Date(p.date).getTime());
	const first = Math.min(...times);
	const span = Math.max(...times) - first;
	const x = (t: number) => (span === 0 ? width / 2 : pad + ((t - first) / span) * (width - 2 * pad));
	const y = (v: number) => pad + (1 - (v - bottom) / (top - bottom)) * (height - 2 * pad);
	const dots = points.map((p, i) => ({
		x: round(x(times[i])),
		y: round(y(p.effectiveUnitPrice)),
		price: p.effectiveUnitPrice,
		date: p.date,
		merchant: p.shop,
		promo: p.promo
	}));
	return {
		line: dots.map((d) => `${d.x},${d.y}`).join(' '),
		dots,
		averageY: round(y(average)),
		top,
		bottom
	};
}

function round(value: number): number {
	return Math.round(value * 10) / 10;
}
