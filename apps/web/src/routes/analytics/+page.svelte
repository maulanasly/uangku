<script lang="ts">
	import { api } from '#lib/api.js';
	import PriceTrends from '#lib/components/PriceTrends.svelte';
	import { currency } from '#lib/currency.svelte.js';
	import {
		axisLabel,
		isoDay,
		percentChange,
		presetRange,
		type DateRange,
		type RangePreset
	} from '#lib/dates.js';
	import { formatMoney } from '#lib/format.js';
	import { priceHref } from '#lib/prices.js';
	import type { CategoryTopItems, Spending } from '#lib/types.js';

	const now = new Date();
	const presets: { value: RangePreset; label: string }[] = [
		{ value: '30d', label: '30 days' },
		{ value: '90d', label: '90 days' },
		{ value: '6mo', label: '6 months' },
		{ value: 'thisYear', label: 'This year' },
		{ value: 'allTime', label: 'All time' },
		{ value: 'custom', label: 'Custom' }
	];

	let preset = $state<RangePreset>('30d');
	let customFrom = $state(isoDay(new Date(now.getFullYear(), now.getMonth() - 1, now.getDate())));
	let customTo = $state(isoDay(now));
	let range = $state<DateRange | null>(presetRange('30d', now));
	let data = $state<Spending | null>(null);
	let topItems = $state<CategoryTopItems[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
	const delta = $derived(data ? percentChange(data.total, data.previousTotal) : null);
	const maxPoint = $derived(Math.max(0, ...(data?.points ?? []).map((p) => p.amount)));
	/** At most ~8 axis labels regardless of bucket count. */
	const labelStep = $derived(Math.ceil((data?.points.length ?? 1) / 8));

	const readable = (day: string) => {
		const [y, m, d] = day.split('-').map(Number);
		return new Date(y, m - 1, d).toLocaleDateString(undefined, {
			day: 'numeric',
			month: 'short',
			year: 'numeric'
		});
	};

	let requestId = 0;

	function resolveRange(): DateRange | null {
		if (preset !== 'custom') return presetRange(preset, now);
		if (!customFrom || !customTo) return null;
		if (customFrom > customTo) throw new Error('the start date is after the end date');
		return { from: customFrom, to: customTo };
	}

	async function load() {
		const id = ++requestId;
		loading = true;
		error = null;
		try {
			let target = resolveRange();
			if (preset === 'allTime') {
				// Anchor "all time" on the oldest transaction so buckets stay meaningful.
				const [oldest] = await api.listTransactions({ sort: 'date', direction: 'asc', limit: 1 });
				target = { from: oldest ? isoDay(new Date(oldest.date)) : isoDay(now), to: isoDay(now) };
			}
			if (!target) return;
			range = target;
			const [result, items] = await Promise.all([
				api.spending(target.from, target.to),
				api.topItems(target.from, target.to)
			]);
			if (id === requestId) {
				data = result;
				topItems = items;
			}
		} catch (e) {
			if (id === requestId) error = message(e);
		} finally {
			if (id === requestId) loading = false;
		}
	}

	$effect(() => {
		void preset;
		void customFrom;
		void customTo;
		load();
	});
</script>

<svelte:head><title>Analytics · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Analytics</h1>
	<a href="/prices">Item prices</a>
</div>

<div class="chips" role="group" aria-label="Date range">
	{#each presets as item (item.value)}
		<button
			class:selected={preset === item.value}
			aria-pressed={preset === item.value}
			onclick={() => (preset = item.value)}
		>
			{item.label}
		</button>
	{/each}
</div>

{#if preset === 'custom'}
	<div class="custom">
		<label>
			From
			<input type="date" bind:value={customFrom} />
		</label>
		<label>
			To
			<input type="date" bind:value={customTo} />
		</label>
	</div>
{/if}

{#if error}
	<p class="error" role="alert">
		Could not load spending: {error}.
		<button onclick={load}>Try again</button>
	</p>
{/if}

{#if loading && data === null}
	<p class="muted">Loading spending for this range…</p>
{:else if data && range}
	<p class="summary" aria-live="polite">
		<strong class="money">{formatMoney(data.total, currency.symbol)}</strong>
		spent from {readable(range.from)} to {readable(range.to)}.
		{#if delta !== null}
			<span class="muted money">
				{Math.abs(delta).toFixed(0)}% {delta >= 0 ? 'more' : 'less'} than the same length of time
				before ({formatMoney(data.previousTotal, currency.symbol)}).
			</span>
		{/if}
	</p>

	{#if data.total === 0}
		<div class="card">
			<p>No spending recorded in this range.</p>
			<p class="muted">
				Pick a longer range above, or <a href="/transactions/new">add a transaction</a>.
			</p>
		</div>
	{:else}
		<section class="card chart-card" aria-labelledby="chart-title">
			<h2 id="chart-title">
				How much did I spend each {data.isDaily ? 'day' : 'month'}?
			</h2>
			<div class="chart">
				<div class="axis money" aria-hidden="true">
					<span>{formatMoney(maxPoint, currency.symbol)}</span>
					<span>{formatMoney(0, currency.symbol)}</span>
				</div>
				<div class="plot" aria-hidden="true">
					{#each data.points as point, index (point.key)}
						<div class="column" title={`${point.key}: ${formatMoney(point.amount, currency.symbol)}`}>
							{#if point.amount > 0}
								<div class="bar" style:height={`${(point.amount / maxPoint) * 100}%`}></div>
							{/if}
							<span class="tick">
								{index % labelStep === 0 ? axisLabel(point.key, data.isDaily) : ''}
							</span>
						</div>
					{/each}
				</div>
			</div>
			<!-- Tables ignore overflow: hidden, so the hiding wrapper is a div. -->
			<div class="visually-hidden">
				<table>
					<caption>Spending by {data.isDaily ? 'day' : 'month'}</caption>
					<thead>
						<tr><th scope="col">Period</th><th scope="col">Amount</th></tr>
					</thead>
					<tbody>
						{#each data.points as point (point.key)}
							<tr>
								<th scope="row">{point.key}</th>
								<td>{formatMoney(point.amount, currency.symbol)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		<section class="card" aria-labelledby="by-category">
			<h2 id="by-category">Where it went</h2>
			<ul class="breakdown">
				{#each data.categories as category (category.category)}
					<li>
						<div class="line">
							<span>{category.name}</span>
							<span class="money">
								{formatMoney(category.amount, currency.symbol)}
								<span class="muted">{Math.round((category.amount / data.total) * 100)}%</span>
							</span>
						</div>
						<div class="track">
							<div class="fill" style:width={`${(category.amount / data.total) * 100}%`}></div>
						</div>
					</li>
				{/each}
			</ul>
		</section>

		<section class="card top-card" aria-labelledby="top-items">
			<h2 id="top-items">What do I buy most?</h2>
			{#if topItems.length === 0}
				<p class="muted">
					No item details in this range. Scanned receipts and transactions with items fill this in.
				</p>
			{:else}
				<p class="muted hint">Top items by money spent in each category, from itemised transactions.</p>
				<div class="top-items">
					{#each topItems as group (group.category)}
						<div class="group">
							<h3 class="money">
								<span>{group.name}</span>
								<span class="muted">{formatMoney(group.itemsTotal, currency.symbol)}</span>
							</h3>
							<ol>
								{#each group.items as item (item.name)}
									<li>
										<a href={priceHref(item.name)}>{item.name}</a>
										<span class="muted money">
											{item.purchaseCount}× · {formatMoney(item.total, currency.symbol)}
										</span>
									</li>
								{/each}
							</ol>
						</div>
					{/each}
				</div>
			{/if}
		</section>
	{/if}
{/if}

<PriceTrends />

<style>
	.hint {
		margin: 0 0 0.75rem;
		font-size: 0.875rem;
	}

	.top-items {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 1.25rem;
	}

	.group h3 {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
		font-size: 0.95rem;
		margin: 0 0 0.35rem;
	}

	.group h3 .muted {
		font-weight: 400;
	}

	.top-card {
		margin-top: 1rem;
	}

	/* Rank order is the list order; flex rows drop the markers, so no indent either. */
	.group ol {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 0.3rem;
	}

	.group li {
		display: flex;
		justify-content: space-between;
		gap: 0.75rem;
	}

	.group li a {
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.group li .muted {
		white-space: nowrap;
		font-size: 0.875rem;
	}

	.chips {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}

	.chips button {
		border-radius: var(--radius-chip);
	}

	.chips button.selected {
		background: var(--selected);
		border-color: var(--action);
		font-weight: 600;
	}

	.custom {
		display: flex;
		gap: 0.75rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}

	.custom label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	.summary {
		margin: 0 0 1rem;
		font-size: 1.05rem;
	}

	.summary strong {
		font-size: 1.6rem;
		margin-right: 0.25rem;
	}

	.chart-card {
		margin-bottom: 1rem;
	}

	.chart {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.5rem;
	}

	.axis {
		display: flex;
		flex-direction: column;
		justify-content: space-between;
		height: 200px;
		font-size: 0.75rem;
		color: var(--muted);
		text-align: right;
	}

	.plot {
		display: flex;
		align-items: flex-end;
		gap: 2px;
		height: 220px;
		padding-bottom: 20px;
		border-bottom: 1px solid var(--border);
		background: linear-gradient(var(--border), var(--border)) top / 100% 1px no-repeat;
	}

	.column {
		position: relative;
		flex: 1 1 0;
		min-width: 0;
		height: 200px;
		display: flex;
		align-items: flex-end;
	}

	.bar {
		width: 100%;
		background: var(--action);
		border-radius: 3px 3px 0 0;
	}

	.tick {
		position: absolute;
		top: 204px;
		left: 0;
		font-size: 0.7rem;
		color: var(--muted);
		white-space: nowrap;
	}

	.breakdown {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}

	.line {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.25rem;
	}

	.track {
		height: 8px;
		border-radius: 4px;
		background: var(--surface-alt);
	}

	.fill {
		height: 100%;
		border-radius: inherit;
		background: var(--action);
	}
</style>
