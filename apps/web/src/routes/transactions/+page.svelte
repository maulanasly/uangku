<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import type { Category, Transaction, TransactionQuery } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let transactions = $state<Transaction[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let search = $state('');
	let category = $state('');
	let sort = $state<'date' | 'amount'>('date');
	let direction = $state<'asc' | 'desc'>('desc');

	const categoryNames = $derived(new Map(categories.map((c) => [c.id, c.name])));
	const total = $derived(transactions.reduce((sum, t) => sum + t.amount, 0));

	let requestId = 0;

	async function load() {
		const current = ++requestId;
		loading = true;
		error = null;
		const query: TransactionQuery = { search, category, sort, direction };
		try {
			const result = await api.listTransactions(query);
			if (current === requestId) transactions = result;
		} catch (e) {
			if (current === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (current === requestId) loading = false;
		}
	}

	$effect(() => {
		api
			.listCategories()
			.then((result) => (categories = result))
			.catch((e) => (error = e instanceof Error ? e.message : String(e)));
	});

	$effect(() => {
		// Track every filter so the list reloads when any of them change.
		void [search, category, sort, direction];
		const timer = setTimeout(load, 200);
		return () => clearTimeout(timer);
	});

	async function remove(transaction: Transaction) {
		const label = transaction.merchant || 'this transaction';
		if (!confirm(`Delete ${label}? This also deletes its items.`)) return;
		try {
			await api.deleteTransaction(transaction.id);
			transactions = transactions.filter((t) => t.id !== transaction.id);
		} catch (e) {
			error = `could not delete it (${e instanceof Error ? e.message : String(e)})`;
		}
	}
</script>

<svelte:head><title>Transactions · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Transactions</h1>
	<div class="header-actions">
		<a class="button" href="/scanner">Scan receipt</a>
		<a class="button primary" href="/transactions/new">Add transaction</a>
	</div>
</div>

<div class="filters card">
	<label class="search">
		Search
		<input type="search" placeholder="Merchant or note" bind:value={search} />
	</label>
	<label>
		Category
		<select bind:value={category}>
			<option value="">All categories</option>
			{#each categories as c (c.id)}
				<option value={c.id}>{c.name}</option>
			{/each}
		</select>
	</label>
	<label>
		Sort by
		<select bind:value={sort}>
			<option value="date">Date</option>
			<option value="amount">Amount</option>
		</select>
	</label>
	<label>
		Order
		<select bind:value={direction}>
			<option value="desc">{sort === 'date' ? 'Newest first' : 'Largest first'}</option>
			<option value="asc">{sort === 'date' ? 'Oldest first' : 'Smallest first'}</option>
		</select>
	</label>
</div>

{#if error}
	<p class="error" role="alert">
		Could not load transactions: {error}
		<button onclick={load}>Try again</button>
	</p>
{/if}

{#if loading && transactions.length === 0}
	<p class="muted">Loading transactions…</p>
{:else if transactions.length === 0 && !error}
	<div class="card empty">
		{#if search || category}
			<p>No transactions match these filters.</p>
			<button
				onclick={() => {
					search = '';
					category = '';
				}}
			>
				Clear filters
			</button>
		{:else}
			<p>No transactions yet. Each one you add shows up here and on the dashboard.</p>
			<a class="button primary" href="/transactions/new">Add your first transaction</a>
		{/if}
	</div>
{:else}
	<p class="muted summary money" aria-live="polite">
		{transactions.length} shown, {formatExact(total, currency.symbol)} in total
	</p>
	<ul class="list">
		{#each transactions as t (t.id)}
			<li class="card row">
				<a class="main" href={`/transactions/${encodeURIComponent(t.id)}`}>
					<span class="merchant">{t.merchant || 'No merchant'}</span>
					<span class="muted meta">
						{formatDate(t.date)} · {categoryNames.get(t.category) ?? t.category}
						{#if t.items.length > 0}· {t.items.length} item{t.items.length === 1 ? '' : 's'}{/if}
					</span>
				</a>
				<strong class="amount money">{formatExact(t.amount, currency.symbol)}</strong>
				<button
					class="danger"
					onclick={() => remove(t)}
					aria-label={`Delete ${t.merchant || 'transaction'} from ${formatDate(t.date)}`}
				>
					Delete
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.header-actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.filters {
		display: grid;
		grid-template-columns: 2fr 1fr 1fr 1fr;
		gap: 0.5rem;
		margin-bottom: 1rem;
	}

	.filters label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	@media (max-width: 640px) {
		.filters {
			grid-template-columns: 1fr 1fr;
		}
		.filters .search {
			grid-column: 1 / -1;
		}
	}

	.main:hover .merchant {
		text-decoration: underline;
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
	}

	.main {
		flex: 1;
		display: flex;
		flex-direction: column;
		text-decoration: none;
		color: inherit;
		min-width: 0;
	}

	.merchant {
		font-weight: 600;
	}

	.meta {
		font-size: 0.875rem;
	}

	.amount {
		white-space: nowrap;
	}

	.summary {
		margin: 0 0 0.5rem;
	}

	.empty {
		display: grid;
		justify-items: center;
		gap: 0.5rem;
		text-align: center;
	}

	.empty p {
		margin: 0;
	}

	@media (max-width: 480px) {
		.row {
			flex-wrap: wrap;
		}
	}
</style>
