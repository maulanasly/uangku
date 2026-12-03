<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import {
		axisLabel,
		isoDay,
		percentChange,
		presetLabels,
		presetRange,
		type DateRange,
		type RangePreset
	} from '#lib/dates.js';
	import { formatMoney } from '#lib/format.js';
	import type { Spending } from '#lib/types.js';

	const now = new Date();
	const presets: RangePreset[] = ['30d', '90d', '6mo', 'thisYear', 'allTime'];

	let preset = $state<RangePreset>('30d');
	let customFrom = $state(isoDay(new Date(now.getFullYear(), now.getMonth() - 1, now.getDate())));
	let customTo = $state(isoDay(now));
	let range = $state<DateRange | null>(presetRange('30d', now));
	let data = $state<Spending | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
	const delta = $derived(data ? percentChange(data.total, data.previousTotal) : null);
	const maxPoint = $derived(Math.max(1, ...(data?.points ?? []).map((p) => p.amount)));
	const maxCategory = $derived(Math.max(1, ...(data?.categories ?? []).map((c) => c.amount)));
	/** Show at most ~8 axis labels regardless of bucket count. */
	const labelStep = $derived(Math.ceil((data?.points.length ?? 1) / 8));

	let requestId = 0;

	async function resolveRange(): Promise<DateRange | null> {
		if (preset !== 'custom') return presetRange(preset, now);
		if (!customFrom || !customTo) return null;
		if (customFrom > customTo) throw new Error('The start date must be on or before the end date.');
		return { from: customFrom, to: customTo };
	}

	async function load() {
		const current = ++requestId;
		loading = true;
		error = null;
		try {
			let target = await resolveRange();
			if (preset === 'allTime') {
				// Anchor "all time" on the oldest transaction so buckets stay meaningful.
				const [oldest] = await api.listTransactions({ sort: 'date', direction: 'asc', limit: 1 });
				target = { from: oldest ? isoDay(new Date(oldest.date)) : isoDay(now), to: isoDay(now) };
			}
			if (!target) {
				if (current === requestId) loading = false;
				return;
			}
			range = target;
			const result = await api.spending(target.from, target.to);
			if (current === requestId) data = result;
		} catch (e) {
			if (current === requestId) error = message(e);
		} finally {
			if (current === requestId) loading = false;
		}
	}

	function select(next: RangePreset) {
		preset = next;
	}

	$effect(() => {
		void preset;
		void customFrom;
		void customTo;
		load();
	});
</script>

<div class="page-header">
	<h1>Analytics</h1>
</div>

<div class="chips" role="group" aria-label="Date range">
	{#each presets as item (item)}
		<button class:selected={preset === item} aria-pressed={preset === item} onclick={() => select(item)}>
			{item === 'thisYear' ? 'This year' : item === 'allTime' ? 'All time' : item}
		</button>
	{/each}
	<button class:selected={preset === 'custom'} aria-pressed={preset === 'custom'} onclick={() => select('custom')}>
		Custom
	</button>
</div>

{#if preset === 'custom'}
	<div class="card custom">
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

<p class="muted label" aria-live="polite">
	{preset === 'custom' ? 'Custom range' : presetLabels[preset]}
	{#if range}· {range.from} → {range.to}{/if}
</p>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Retry</button></p>
{/if}

{#if loading && data === null}
	<p class="muted">Loading…</p>
{:else if data && data.total === 0 && data.categories.length === 0}
	<div class="card">
		<p>No spending in this period.</p>
		<a href="/transactions/new">Add a transaction</a>
	</div>
{:else if data}
	<div class="cards">
		<section class="card">
			<h2>Total spending</h2>
			<p class="kpi">{formatMoney(data.total, currency.symbol)}</p>
			<p class="muted">
				{#if delta === null}
					No spending in the previous period
				{:else}
					{delta >= 0 ? '↑' : '↓'} {Math.abs(delta).toFixed(0)}% vs previous period
				{/if}
			</p>
		</section>
		<section class="card">
			<h2>Previous period</h2>
			<p class="kpi">{formatMoney(data.previousTotal, currency.symbol)}</p>
			<p class="muted">{data.isDaily ? 'Compared day by day' : 'Compared month by month'}</p>
		</section>
	</div>

	<section class="card">
		<h2>{data.isDaily ? 'Daily spending trend' : 'Monthly spending trend'}</h2>
		<div class="trend" role="img" aria-label="Spending trend">
			{#each data.points as point, index (point.key)}
				<div class="column" title={`${point.key}: ${formatMoney(point.amount, currency.symbol)}`}>
					<div class="bar" style:height={`${Math.max((point.amount / maxPoint) * 100, point.amount > 0 ? 4 : 1)}%`}></div>
					<span class="tick">{index % labelStep === 0 ? axisLabel(point.key, data.isDaily) : ''}</span>
				</div>
			{/each}
		</div>
		<table class="sr-only">
			<caption>Spending by {data.isDaily ? 'day' : 'month'}</caption>
			<thead>
				<tr><th scope="col">Period</th><th scope="col">Amount</th></tr>
			</thead>
			<tbody>
				{#each data.points as point (point.key)}
					<tr><th scope="row">{point.key}</th><td>{point.amount}</td></tr>
				{/each}
			</tbody>
		</table>
	</section>

	<section class="card">
		<h2>Spending by category</h2>
		{#if data.categories.length === 0}
			<p class="muted">No categories with spending.</p>
		{:else}
			<ul class="breakdown">
				{#each data.categories as category (category.category)}
					<li>
						<div class="line">
							<span>{category.name}</span>
							<span>{formatMoney(category.amount, currency.symbol)}</span>
						</div>
						<div class="track">
							<div class="fill" style:width={`${(category.amount / maxCategory) * 100}%`}></div>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
{/if}

<style>
	.chips {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
		margin-bottom: 0.75rem;
	}

	.chips button {
		border-radius: 999px;
		padding: 0.35rem 0.8rem;
	}

	.chips button.selected {
		background: var(--primary);
		border-color: var(--primary);
		color: #fff;
		font-weight: 600;
	}

	.custom {
		display: flex;
		gap: 0.75rem;
		flex-wrap: wrap;
		margin-bottom: 0.75rem;
	}

	.custom label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	.label {
		font-size: 0.875rem;
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 1rem;
		margin-bottom: 1rem;
	}

	@media (max-width: 640px) {
		.cards {
			grid-template-columns: 1fr;
		}
	}

	section + section {
		margin-top: 1rem;
	}

	h2 {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
		font-weight: 600;
		color: var(--muted);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}

	.kpi {
		margin: 0;
		font-size: 1.8rem;
		font-weight: 700;
	}

	.trend {
		display: flex;
		align-items: flex-end;
		gap: 2px;
		height: 170px;
		padding-top: 0.5rem;
	}

	.column {
		flex: 1 1 0;
		min-width: 0;
		height: 100%;
		display: flex;
		flex-direction: column;
		justify-content: flex-end;
		align-items: center;
		gap: 0.25rem;
	}

	.bar {
		width: 100%;
		background: var(--primary);
		border-radius: 2px 2px 0 0;
		min-height: 1px;
	}

	.tick {
		font-size: 0.65rem;
		color: var(--muted);
		white-space: nowrap;
		height: 1em;
	}

	.breakdown {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.6rem;
	}

	.line {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		margin-bottom: 0.2rem;
	}

	.track {
		height: 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--muted) 20%, transparent);
		overflow: hidden;
	}

	.fill {
		height: 100%;
		background: var(--primary);
	}

	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}
</style>
