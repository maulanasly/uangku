<script lang="ts">
	import { page } from '$app/state';
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import { chartGeometry } from '#lib/prices.js';
	import { formatQuantity } from '#lib/shopping.js';
	import type { PriceHistory } from '#lib/types.js';

	const WIDTH = 600;
	const HEIGHT = 200;

	const name = $derived(page.url.searchParams.get('name') ?? '');
	let history = $state<PriceHistory | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const money = (v: number) => formatExact(v, currency.symbol);
	const chart = $derived(
		history ? chartGeometry(history.points, history.average, WIDTH, HEIGHT) : null
	);
	const newestFirst = $derived(history ? [...history.points].reverse() : []);

	async function load(current: string) {
		loading = true;
		error = null;
		history = null;
		if (!current.trim()) {
			error = 'No item was chosen';
			loading = false;
			return;
		}
		try {
			history = await api.priceHistory(current);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		load(name);
	});
</script>

<svelte:head><title>{history?.name ?? name ?? 'Item'} · Item prices · Uangku</title></svelte:head>

<div class="page-header">
	<h1>{history?.name ?? (name || 'Item price')}</h1>
	<a href="/prices">All item prices</a>
</div>

{#if loading}
	<p class="muted">Loading the price history…</p>
{:else if error || !history}
	<p class="error" role="alert">
		Could not show this item: {error ?? 'it was not found'}. Pick one from
		<a href="/prices">all item prices</a>.
	</p>
{:else}
	<section class="card focus" aria-labelledby="latest-label">
		<p id="latest-label" class="muted">Latest price</p>
		<p class="figure money">{money(history.latest)}</p>
		<p class="muted money">
			Average {money(history.average)} · lowest {money(history.min)} · highest {money(history.max)}
			over {history.points.length}
			{history.points.length === 1 ? 'purchase' : 'purchases'}.
		</p>
	</section>

	<section class="card" aria-labelledby="where-title">
		<h2 id="where-title">Where does it cost least?</h2>
		{#if history.merchants.length < 2}
			<p class="muted">
				Bought only at {history.merchants[0]?.merchant ?? 'one place'} so far. Buy it somewhere
				else to compare.
			</p>
		{/if}
		<ul class="merchants">
			{#each history.merchants as m, index (m.merchant)}
				<li>
					<span class="main">
						<span class="strong">{m.merchant}</span>
						<span class="muted meta">
							{#if index === 0 && history.merchants.length > 1}Cheapest now ·{/if}
							{m.purchaseCount}
							{m.purchaseCount === 1 ? 'purchase' : 'purchases'}, average {money(
								m.averageUnitPrice
							)}, last {formatDate(m.lastDate)}
						</span>
					</span>
					<strong class="money">{money(m.latestUnitPrice)}</strong>
				</li>
			{/each}
		</ul>
	</section>

	{#if chart && history.points.length > 1}
		<section class="card" aria-labelledby="chart-title">
			<h2 id="chart-title">How has the price changed?</h2>
			<div class="chart">
				<div class="axis money" aria-hidden="true">
					<span>{money(chart.top)}</span>
					<span>{money(chart.bottom)}</span>
				</div>
				<div class="plot" aria-hidden="true">
					<!-- Lines stretch with the box; dots are HTML so they stay round at any width. -->
					<svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none">
						<line class="average" x1="0" x2={WIDTH} y1={chart.averageY} y2={chart.averageY} />
						<polyline class="line" points={chart.line} />
					</svg>
					{#each chart.dots as dot, i (i)}
						<span
							class="dot"
							style:left={`${(dot.x / WIDTH) * 100}%`}
							style:top={`${(dot.y / HEIGHT) * 100}%`}
							title={`${formatDate(dot.date)}, ${dot.merchant}: ${money(dot.price)}`}
						></span>
					{/each}
				</div>
			</div>
			<p class="legend muted">
				<span class="key line-key" aria-hidden="true"></span> Price paid per unit
				<span class="key average-key" aria-hidden="true"></span> Average
			</p>
			<!-- Tables ignore overflow: hidden, so the hiding wrapper is a div. -->
			<div class="visually-hidden">
				<table>
					<caption>Price per unit of {history.name} by purchase</caption>
					<thead><tr><th scope="col">Date</th><th scope="col">Shop</th><th scope="col">Price</th></tr></thead>
					<tbody>
						{#each history.points as p, i (p.transactionId + i)}
							<tr><td>{formatDate(p.date)}</td><td>{p.merchant}</td><td>{money(p.effectiveUnitPrice)}</td></tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	{/if}

	<section class="card" aria-labelledby="history-title">
		<h2 id="history-title">Every purchase</h2>
		<ul class="purchases">
			{#each newestFirst as p, i (p.transactionId + i)}
				<li>
					<a href={`/transactions/${encodeURIComponent(p.transactionId)}`}>
						<span class="main">
							<span class="strong">{formatDate(p.date)}</span>
							<span class="muted meta">{p.merchant || 'No merchant'}</span>
						</span>
						<span class="money price">
							<span class="strong">{money(p.effectiveUnitPrice)}</span>
							<span class="muted meta">
								{formatQuantity(p.quantity)} × · total {money(p.total)}
							</span>
						</span>
					</a>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	section {
		margin-bottom: 1rem;
	}

	.focus {
		display: grid;
		gap: 0.35rem;
		padding: 1.5rem;
	}

	.focus p {
		margin: 0;
	}

	.figure {
		font-size: 2.25rem;
		font-weight: 700;
		line-height: 1.1;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
	}

	.merchants li,
	.purchases a {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.6rem 0;
		border-top: 1px solid var(--border);
	}

	.merchants li:first-child,
	.purchases li:first-child a {
		border-top: 0;
	}

	.purchases a {
		color: inherit;
		text-decoration: none;
		min-height: 44px;
	}

	.purchases a:hover .strong {
		text-decoration: underline;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.price {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		text-align: right;
	}

	.strong {
		font-weight: 600;
	}

	.meta {
		font-size: 0.85rem;
	}

	strong {
		white-space: nowrap;
	}

	.chart {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.5rem;
		height: 200px;
	}

	.axis {
		display: flex;
		flex-direction: column;
		justify-content: space-between;
		font-size: 0.75rem;
		color: var(--muted);
	}

	.plot {
		position: relative;
		border-bottom: 1px solid var(--border);
	}

	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.line {
		fill: none;
		stroke: var(--action);
		stroke-width: 2;
		vector-effect: non-scaling-stroke;
	}

	.dot {
		position: absolute;
		width: 9px;
		height: 9px;
		margin: -4.5px 0 0 -4.5px;
		border-radius: 50%;
		background: var(--action);
	}

	.average {
		stroke: var(--muted);
		stroke-width: 1;
		stroke-dasharray: 4 4;
		vector-effect: non-scaling-stroke;
	}

	.legend {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		flex-wrap: wrap;
		font-size: 0.8rem;
		margin: 0.5rem 0 0;
	}

	.key {
		display: inline-block;
		width: 1.25rem;
		height: 0;
		margin-left: 0.5rem;
	}

	.line-key {
		border-top: 2px solid var(--action);
	}

	.average-key {
		border-top: 1px dashed var(--muted);
	}
</style>
