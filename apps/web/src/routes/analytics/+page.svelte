<script lang="ts">
	import { api } from '#lib/api.js';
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
	import type { Spending } from '#lib/types.js';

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
			const result = await api.spending(target.from, target.to);
			if (id === requestId) data = result;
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
			<table class="visually-hidden">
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
	{/if}
{/if}

<style>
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
