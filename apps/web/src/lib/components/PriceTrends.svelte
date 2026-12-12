<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { isoDay } from '#lib/dates.js';
	import { formatExact } from '#lib/money.js';
	import { describeChange, priceHref } from '#lib/prices.js';
	import type { PriceTrends } from '#lib/types.js';

	let months = $state<3 | 6>(3);
	let trends = $state<PriceTrends | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let requestId = 0;

	const money = (v: number) => formatExact(v, currency.symbol);
	const percent = (v: number) => `${Math.round(Math.abs(v) * 100)}%`;
	const lists = $derived(
		trends
			? [
					{ title: 'Went up', items: trends.up },
					{ title: 'Went down', items: trends.down },
					{ title: 'Check the receipt', items: trends.outliers }
				].filter((l) => l.items.length > 0)
			: []
	);

	async function load(window: 3 | 6) {
		const id = ++requestId;
		loading = true;
		error = null;
		try {
			const result = await api.priceTrends(window, isoDay(new Date()));
			if (id === requestId) trends = result;
		} catch (e) {
			if (id === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (id === requestId) loading = false;
		}
	}

	$effect(() => {
		load(months);
	});
</script>

<section class="card" aria-labelledby="trends-title" aria-busy={loading}>
	<div class="head">
		<h2 id="trends-title">Are my usual items getting dearer?</h2>
		<div class="windows" role="group" aria-label="Period to compare">
			{#each [3, 6] as const as window (window)}
				<button
					class:selected={months === window}
					aria-pressed={months === window}
					onclick={() => (months = window)}
				>
					{window} months
				</button>
			{/each}
		</div>
	</div>

	{#if error}
		<p class="error" role="alert">
			Could not load price trends: {error}. <button onclick={() => load(months)}>Try again</button>
		</p>
	{:else if trends === null}
		<p class="muted">Comparing prices…</p>
	{:else if trends.compared === 0 && trends.outliers.length === 0}
		<p class="muted">
			Nothing to compare yet. A price needs the same item bought at the same shop in the last
			{trends.months} months and in the {trends.months} months before. Scan more receipts to fill
			this in.
		</p>
	{:else}
		<p>
			{#if trends.basket === null}
				{trends.compared}
				{trends.compared === 1 ? 'item' : 'items'} can be compared so far. At least 3 are needed for
				an overall figure.
			{:else}
				{#if Math.abs(trends.basket.change) < 0.005}
					<strong class="figure">About the same.</strong>
				{:else}
					<strong class="figure">
						{percent(trends.basket.change)}
						{trends.basket.change > 0 ? 'dearer' : 'cheaper'}.
					</strong>
				{/if}
				What you bought in the last {trends.months} months, at the prices you paid in the
				{trends.months} months before.
				<span class="muted">
					Based on {trends.basket.products} items,
					{percent(trends.basket.coverage)} of your itemised spending.
				</span>
			{/if}
		</p>
		<div class="lists">
			{#each lists as list (list.title)}
				<div>
					<h3>{list.title}</h3>
					{#if list.title === 'Check the receipt'}
						<p class="muted hint">
							These changed more than threefold, which is usually a misread price. They are left out
							of the overall figure.
						</p>
					{/if}
					<ul>
						{#each list.items as item (item.name + item.shop)}
							<li>
								<span class="main">
									<a href={priceHref(item.name)}>{item.name}</a>
									<span class="muted meta money">
										{item.shop} · {money(item.before)} to {money(item.now)}
									</span>
								</span>
								<strong class="money">{describeChange(item.change)}</strong>
							</li>
						{/each}
					</ul>
				</div>
			{/each}
		</div>
		{#if lists.length === 0}
			<p class="muted">No price moved by 1% or more.</p>
		{/if}
	{/if}
</section>

<style>
	section {
		margin-top: 1rem;
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		margin-bottom: 0.5rem;
	}

	h2 {
		margin: 0;
	}

	.windows {
		display: flex;
		gap: 0.4rem;
	}

	.windows button {
		border-radius: var(--radius-chip);
	}

	.windows button.selected {
		background: var(--selected);
		border-color: var(--action);
		font-weight: 600;
	}

	.figure {
		font-size: 1.5rem;
	}

	.lists {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 1.25rem;
	}

	h3 {
		font-size: 0.95rem;
		margin: 0 0 0.25rem;
	}

	.hint {
		margin: 0;
		font-size: 0.85rem;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.5rem 0;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.meta {
		font-size: 0.85rem;
	}

	li strong {
		white-space: nowrap;
	}
</style>
