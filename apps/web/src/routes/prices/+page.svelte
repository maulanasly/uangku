<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import { priceHref } from '#lib/prices.js';
	import type { PriceSummary, ProductSuggestion } from '#lib/types.js';

	let search = $state('');
	let items = $state<PriceSummary[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let requestId = 0;
	let suggestions = $state<ProductSuggestion[]>([]);
	let answering = $state(false);
	let answerError = $state<string | null>(null);

	async function load() {
		const id = ++requestId;
		loading = true;
		error = null;
		try {
			const result = await api.listPrices(search.trim());
			if (id === requestId) items = result;
		} catch (e) {
			if (id === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (id === requestId) loading = false;
		}
	}

	async function loadSuggestions() {
		try {
			suggestions = await api.productSuggestions();
		} catch {
			// Optional help: the price list below is complete without it.
			suggestions = [];
		}
	}

	async function answer(pair: ProductSuggestion, same: boolean) {
		answering = true;
		answerError = null;
		try {
			if (same) await api.mergeProduct(pair.name, pair.into);
			else await api.separateProducts(pair.name, pair.into);
			await Promise.all([loadSuggestions(), load()]);
		} catch (e) {
			answerError = e instanceof Error ? e.message : String(e);
		} finally {
			answering = false;
		}
	}

	$effect(() => {
		loadSuggestions();
	});

	$effect(() => {
		void search;
		const timer = setTimeout(load, 200);
		return () => clearTimeout(timer);
	});
</script>

<svelte:head><title>Item prices · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Item prices</h1>
	<a href="/analytics">Back to analytics</a>
</div>

<p class="muted intro">
	Every product on a saved transaction, most recently bought first. Abbreviated receipt names
	are matched to one product, and prices are also shown per 100 ml or 100 g so sizes compare.
</p>

{#if suggestions.length > 0}
	<section class="card" aria-labelledby="same-title">
		<h2 id="same-title">Same product?</h2>
		<p class="muted hint">
			Receipts may have printed these two ways. Your answer is remembered, and you can undo it on
			the item's page.
		</p>
		{#if answerError}
			<p class="error" role="alert">Could not save that answer: {answerError}. Try again.</p>
		{/if}
		<ul class="pairs">
			{#each suggestions as pair (pair.name + pair.into)}
				<li>
					<span class="pair">
						<a href={priceHref(pair.name)}>{pair.name}</a>
						<span class="muted">and</span>
						<a href={priceHref(pair.into)}>{pair.into}</a>
					</span>
					<span class="answers">
						<button
							disabled={answering}
							onclick={() => answer(pair, true)}
							aria-label={`${pair.name} is the same as ${pair.into}`}>Same product</button
						>
						<button
							disabled={answering}
							onclick={() => answer(pair, false)}
							aria-label={`${pair.name} is not the same as ${pair.into}`}>Not the same</button
						>
					</span>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<label class="search card">
	Search items
	<input type="search" placeholder="e.g. Le Minerale" bind:value={search} />
</label>

{#if error}
	<p class="error" role="alert">Could not load item prices: {error} <button onclick={load}>Try again</button></p>
{/if}

{#if loading && items.length === 0}
	<p class="muted">Loading item prices…</p>
{:else if items.length === 0 && !error}
	<p class="muted">
		{#if search.trim()}
			No items match "{search.trim()}". Check the spelling or search for part of the name.
		{:else}
			No items yet. Items come from transactions with line items: scan a receipt or add items when
			you enter a transaction.
		{/if}
	</p>
{:else}
	<ul class="list">
		{#each items as item (item.name)}
			<li>
				<a class="card row" href={priceHref(item.name)}>
					<span class="main">
						<span class="name">{item.name}</span>
						<span class="muted meta">
							Bought {item.purchaseCount}
							{item.purchaseCount === 1 ? 'time' : 'times'} · last at {item.lastMerchant ||
								'no merchant'}, {formatDate(item.lastDate)}
						</span>
					</span>
					<span class="price money">
						<strong>{formatExact(item.latestUnitPrice, currency.symbol)}</strong>
						{#if item.latestPerHundred !== null}
							<span class="muted per">
								{formatExact(item.latestPerHundred, currency.symbol)} / {item.perBasis}
							</span>
						{/if}
					</span>
				</a>
			</li>
		{/each}
	</ul>
{/if}

<style>
	section {
		margin-bottom: 1rem;
	}

	.hint {
		margin: 0 0 0.5rem;
		font-size: 0.875rem;
	}

	.pairs {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.pairs li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem 1rem;
		flex-wrap: wrap;
		padding: 0.6rem 0;
		border-top: 1px solid var(--border);
	}

	.pair {
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem 0.4rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.answers {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.intro {
		margin: -0.5rem 0 1rem;
	}

	.search {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
		margin-bottom: 1rem;
	}

	.list {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.5rem;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		text-decoration: none;
		color: inherit;
	}

	.row:hover {
		background: var(--surface-alt);
	}

	.row:hover .name {
		text-decoration: underline;
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.name {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.meta {
		font-size: 0.875rem;
	}

	.price {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		white-space: nowrap;
	}

	.per {
		font-size: 0.8rem;
	}
</style>
