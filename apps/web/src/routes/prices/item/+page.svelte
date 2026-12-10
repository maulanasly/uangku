<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import { chartGeometry, describeChange, priceHref } from '#lib/prices.js';
	import { formatQuantity } from '#lib/shopping.js';
	import type { PriceHistory, PriceSummary } from '#lib/types.js';

	const WIDTH = 600;
	const HEIGHT = 200;

	const name = $derived(page.url.searchParams.get('name') ?? '');
	let history = $state<PriceHistory | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let others = $state<PriceSummary[]>([]);
	let sameAs = $state('');
	let saving = $state(false);
	let matchError = $state<string | null>(null);

	const money = (v: number) => formatExact(v, currency.symbol);
	const chart = $derived(
		history ? chartGeometry(history.points, history.average, WIDTH, HEIGHT) : null
	);
	let chosenShop = $state<string | null>(null);
	// The shop whose line stands out; the one bought from most until another is chosen.
	const shop = $derived(
		chart?.lines.some((l) => l.shop === chosenShop) ? chosenShop : (chart?.lines[0]?.shop ?? null)
	);
	const recent = $derived(history?.threeMonths.find((c) => c.shop === shop) ?? null);
	const longer = $derived(history?.sixMonths.find((c) => c.shop === shop) ?? null);
	const newestFirst = $derived(history ? [...history.points].reverse() : []);
	const promoCount = $derived(history?.points.filter((p) => p.promo).length ?? 0);
	const regularCount = $derived((history?.points.length ?? 0) - promoCount);

	async function load(current: string) {
		loading = true;
		error = null;
		history = null;
		sameAs = '';
		chosenShop = null;
		matchError = null;
		if (!current.trim()) {
			error = 'No item was chosen';
			loading = false;
			return;
		}
		try {
			const [found, list] = await Promise.all([api.priceHistory(current), api.listPrices()]);
			history = found;
			others = list.filter((o) => o.name !== found.name);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			loading = false;
		}
	}

	async function change(action: () => Promise<string>) {
		saving = true;
		matchError = null;
		try {
			const target = await action();
			if (target === name) await load(target);
			else await goto(priceHref(target));
		} catch (e) {
			matchError = e instanceof Error ? e.message : String(e);
		} finally {
			saving = false;
		}
	}

	function mergeInto(event: SubmitEvent) {
		event.preventDefault();
		const from = history?.name;
		if (!from || !sameAs) return;
		change(async () => (await api.mergeProduct(from, sameAs)).name);
	}

	function undo(alias: string) {
		const kept = history?.name ?? name;
		change(async () => {
			await api.undoMerge(alias);
			return kept;
		});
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
			{#if history.latestPerHundred !== null}
				{money(history.latestPerHundred)} per {history.perBasis}.
			{/if}
			Average {money(history.average)} · lowest {money(history.min)} · highest {money(history.max)}
			over {regularCount}
			{regularCount === 1 ? 'regular purchase' : 'regular purchases'}{#if promoCount > 0},
				plus {promoCount} on promotion{/if}.
		</p>
		{#if history.printedAs.length > 0}
			<p class="muted printed">
				Printed on receipts as {history.printedAs.map((p) => `“${p}”`).join(', ')}.
			</p>
		{/if}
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
			{#if chart.lines.length > 1}
				<div class="shops" role="group" aria-label="Shop to highlight">
					{#each chart.lines as line (line.shop)}
						<button
							class:selected={line.shop === shop}
							aria-pressed={line.shop === shop}
							onclick={() => (chosenShop = line.shop)}>{line.shop}</button
						>
					{/each}
				</div>
			{/if}
			<p class="muted changes money">
				{#if recent || longer}
					{shop}:
					{#if recent}
						{describeChange(recent.change)} over the last 3 months against the 3 before ({money(
							recent.before
						)} to {money(recent.now)}){longer ? '; ' : '.'}
					{/if}
					{#if longer}
						{describeChange(longer.change)} over the last 6 against the 6 before.
					{/if}
				{:else}
					{shop}: not bought often enough to compare one quarter with the one before.
				{/if}
			</p>
			<div class="chart">
				<div class="axis money" aria-hidden="true">
					<span>{money(chart.top)}</span>
					<span>{money(chart.bottom)}</span>
				</div>
				<div class="plot" aria-hidden="true">
					<!-- Lines stretch with the box; dots are HTML so they stay round at any width. -->
					<svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none">
						<line class="average" x1="0" x2={WIDTH} y1={chart.averageY} y2={chart.averageY} />
						<!-- The highlighted shop is drawn last, on top. -->
						{#each chart.lines.filter((l) => l.shop !== shop) as line (line.shop)}
							<polyline class="line other" points={line.points} />
						{/each}
						{#each chart.lines.filter((l) => l.shop === shop) as line (line.shop)}
							<polyline class="line" points={line.points} />
						{/each}
					</svg>
					{#each chart.dots as dot, i (i)}
						<span
							class="dot"
							class:promo={dot.promo}
							class:other={dot.merchant !== shop}
							style:left={`${(dot.x / WIDTH) * 100}%`}
							style:top={`${(dot.y / HEIGHT) * 100}%`}
							title={`${formatDate(dot.date)}, ${dot.merchant}: ${money(dot.price)}${dot.promo ? ' (promotion)' : ''}`}
						></span>
					{/each}
				</div>
			</div>
			<p class="legend muted">
				<span class="key line-key" aria-hidden="true"></span>
				{chart.lines.length > 1 ? shop : 'Price paid per unit'}
				{#if chart.lines.length > 1}
					<span class="key other-key" aria-hidden="true"></span> Other shops
				{/if}
				<span class="key average-key" aria-hidden="true"></span> Average of regular prices
				{#if promoCount > 0}
					<span class="promo-key" aria-hidden="true"></span> Promotion
				{/if}
			</p>
			<!-- Tables ignore overflow: hidden, so the hiding wrapper is a div. -->
			<div class="visually-hidden">
				<table>
					<caption>Price per unit of {history.name} by purchase</caption>
					<thead><tr><th scope="col">Date</th><th scope="col">Shop</th><th scope="col">Price</th></tr></thead>
					<tbody>
						{#each history.points as p, i (p.transactionId + i)}
							<tr><td>{formatDate(p.date)}</td><td>{p.shop}</td><td>{money(p.effectiveUnitPrice)}{p.promo ? ' (promotion)' : ''}</td></tr>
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
							<span class="strong">
								{formatDate(p.date)}
								{#if p.promo}<span class="badge">Promotion</span>{/if}
							</span>
							<span class="muted meta">{p.shop} · printed “{p.printedAs}”</span>
						</span>
						<span class="money price">
							<span class="strong">{money(p.effectiveUnitPrice)}</span>
							<span class="muted meta">
								{formatQuantity(p.quantity)} × · total {money(p.total)}
								{#if p.perHundred !== null}{` · ${money(p.perHundred)} / ${history.perBasis}`}{/if}
							</span>
						</span>
					</a>
				</li>
			{/each}
		</ul>
	</section>

	{#if others.length > 0 || history.merged.length > 0}
		<section class="card" aria-labelledby="match-title">
			<h2 id="match-title">Printed under another name?</h2>
			{#if matchError}
				<p class="error" role="alert">Could not change this: {matchError}.</p>
			{/if}
			{#if history.merged.length > 0}
				<ul class="merged">
					{#each history.merged as alias (alias)}
						<li>
							<span class="main">Includes {alias}</span>
							<button
								disabled={saving}
								onclick={() => undo(alias)}
								aria-label={`Separate ${alias} again`}>Undo</button
							>
						</li>
					{/each}
				</ul>
			{/if}
			{#if others.length > 0}
				<form class="match" onsubmit={mergeInto}>
					<label>
						This is the same product as
						<select bind:value={sameAs} required>
							<option value="" disabled>Choose a product</option>
							{#each others as other (other.name)}
								<option value={other.name}>{other.name}</option>
							{/each}
						</select>
					</label>
					<button disabled={saving || !sameAs}>{saving ? 'Saving…' : 'Join their prices'}</button>
				</form>
				<p class="muted meta hint">
					Both price histories become one, under the name you choose. Saved transactions do not
					change, and you can undo it.
				</p>
			{/if}
		</section>
	{/if}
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
	.merged li,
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

	.match {
		display: flex;
		align-items: end;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.match label {
		display: grid;
		gap: 0.25rem;
		flex: 1 1 14rem;
		min-width: 0;
		font-size: 0.875rem;
		color: var(--muted);
	}

	.hint {
		margin: 0.5rem 0 0;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.price {
		max-width: 50%;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		text-align: right;
	}

	.strong {
		font-weight: 600;
	}

	.printed {
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}

	.badge {
		display: inline-block;
		margin-left: 0.35rem;
		padding: 0.05rem 0.45rem;
		border-radius: var(--radius-chip);
		background: var(--selected);
		color: var(--text);
		font-size: 0.75rem;
		font-weight: 400;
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

	.line.other {
		stroke: var(--muted);
		stroke-width: 1;
	}

	.dot.other {
		width: 7px;
		height: 7px;
		margin: -3.5px 0 0 -3.5px;
		background: var(--muted);
	}

	/* Promotions: hollow, so the regular price trend reads first. */
	.dot.promo,
	.promo-key {
		background: var(--surface);
		border: 2px solid var(--action);
	}

	.dot.promo.other {
		border-color: var(--muted);
	}

	.promo-key {
		display: inline-block;
		width: 9px;
		height: 9px;
		margin-left: 0.5rem;
		border-radius: 50%;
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

	.other-key {
		border-top: 1px solid var(--muted);
	}

	.shops {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.shops button {
		border-radius: var(--radius-chip);
	}

	.shops button.selected {
		background: var(--selected);
		border-color: var(--action);
		font-weight: 600;
	}

	.changes {
		margin: 0.5rem 0 0.75rem;
		font-size: 0.9rem;
	}

	.average-key {
		border-top: 1px dashed var(--muted);
	}
</style>
