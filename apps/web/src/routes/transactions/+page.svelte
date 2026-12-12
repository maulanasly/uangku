<script lang="ts">
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { spaces } from '#lib/spaces.svelte.js';
	import { groupByMonth, utcOffset } from '#lib/dates.js';
	import { formatDate } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import type { Category, Transaction, TransactionQuery, TransactionSummary } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let transactions = $state<Transaction[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let search = $state('');
	let category = $state('');
	const orders = {
		newest: { label: 'Newest first', sort: 'date', direction: 'desc' },
		oldest: { label: 'Oldest first', sort: 'date', direction: 'asc' },
		largest: { label: 'Largest first', sort: 'amount', direction: 'desc' },
		smallest: { label: 'Smallest first', sort: 'amount', direction: 'asc' }
	} as const;
	let order = $state<keyof typeof orders>('newest');
	const sort = $derived(orders[order].sort);
	const direction = $derived(orders[order].direction);

	const categoryNames = $derived(new Map(categories.map((c) => [c.id, c.name])));
	const PAGE = 100;
	let totals = $state<TransactionSummary | null>(null);
	let loadingMore = $state(false);
	// Totals cover every match, including rows not loaded yet. Income is on its own.
	const total = $derived(totals?.spent ?? 0);
	const received = $derived(totals?.received ?? 0);
	const count = $derived(totals?.count ?? transactions.length);
	const monthTotals = $derived(new Map((totals?.months ?? []).map((m) => [m.month, m])));
	// By date, rows group into months with a subtotal each; by amount, one flat list.
	const groups = $derived(
		sort === 'date'
			? groupByMonth(transactions).map((g) => ({
					...g,
					total: monthTotals.get(g.key)?.spent ?? g.total,
					received: monthTotals.get(g.key)?.received ?? g.received
				}))
			: [{ key: 'all', label: '', total, received, items: transactions }]
	);
	const filtering = $derived(search !== '' || category !== '');
	const empty = $derived(!loading && !error && transactions.length === 0 && !filtering);

	let requestId = 0;

	async function load() {
		const current = ++requestId;
		loading = true;
		error = null;
		const query: TransactionQuery = { search, category, sort, direction, limit: PAGE };
		try {
			const [result, all] = await Promise.all([
				api.listTransactions(query),
				api.transactionSummary({ search, category }, utcOffset())
			]);
			if (current === requestId) {
				transactions = result;
				totals = all;
			}
		} catch (e) {
			if (current === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			if (current === requestId) loading = false;
		}
	}

	async function loadMore() {
		const current = requestId;
		loadingMore = true;
		error = null;
		try {
			const more = await api.listTransactions({
				search,
				category,
				sort,
				direction,
				limit: PAGE,
				offset: transactions.length
			});
			if (current !== requestId) return;
			// A row added meanwhile shifts the pages, so one could arrive twice.
			const seen = new Set(transactions.map((t) => t.id));
			transactions = [...transactions, ...more.filter((t) => !seen.has(t.id))];
		} catch (e) {
			if (current === requestId) error = e instanceof Error ? e.message : String(e);
		} finally {
			loadingMore = false;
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
</script>

<svelte:head><title>Transactions · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Transactions</h1>
	<div class="header-actions">
		<a class="button" href="/scanner">Scan receipt</a>
		<a class="button primary" href="/transactions/new">Add transaction</a>
	</div>
</div>

{#if !empty}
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
			Sort
			<select bind:value={order}>
				{#each Object.entries(orders) as [value, option] (value)}
					<option {value}>{option.label}</option>
				{/each}
			</select>
		</label>
	</div>
{/if}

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
			<p>
				No transactions yet. Use <strong>Add transaction</strong> to enter one, or
				<strong>Scan receipt</strong> to fill one in from a photo. Each one shows up here and on
				the dashboard.
			</p>
		{/if}
	</div>
{:else}
	<p class="muted summary money" aria-live="polite">
		{transactions.length < count
			? `${transactions.length} of ${count} shown`
			: `${count} shown`}{sort === 'amount' || (totals?.months.length ?? 1) === 1
			? `, ${formatExact(total, currency.symbol)} spent${received > 0 ? `, ${formatExact(received, currency.symbol)} received` : ''}`
			: ` across ${totals?.months.length} months`}
	</p>
	{#each groups as group (group.key)}
		<section class="group" aria-label={group.label || 'Transactions'}>
			{#if group.label}
				<h2 class="month money">
					<span>{group.label}</span>
					<span class="muted">
						{formatExact(group.total, currency.symbol)} spent{#if group.received > 0}, {formatExact(
								group.received,
								currency.symbol
							)} received{/if}
					</span>
				</h2>
			{/if}
			<ul class="list">
				{#each group.items as t (t.id)}
					<li>
						<a class="card row" href={`/transactions/${encodeURIComponent(t.id)}`}>
							<span class="main">
								<span class="merchant">{t.merchant || 'No merchant'}</span>
								<span class="muted meta">
									{formatDate(t.date)} · {categoryNames.get(t.category) ?? t.category}
									{#if t.type === 'income'}· Income{/if}
									{#if spaces.group && t.addedBy}· added by {t.addedBy}{/if}
									{#if t.items.length > 0}· {t.items.length} item{t.items.length === 1 ? '' : 's'}{/if}
								</span>
							</span>
							<strong class="amount money">
								{t.type === 'income' ? '+' : ''}{formatExact(t.amount, currency.symbol)}
							</strong>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
	{#if transactions.length < count}
		<button class="more" onclick={loadMore} disabled={loadingMore}>
			{loadingMore ? 'Loading…' : `Show ${Math.min(PAGE, count - transactions.length)} more`}
		</button>
	{/if}
{/if}

<style>
	.more {
		margin-top: 1rem;
	}

	.header-actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.filters {
		display: grid;
		grid-template-columns: 2fr 1fr 1fr;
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

	.row {
		text-decoration: none;
		color: inherit;
	}

	.row:hover {
		background: var(--surface-alt);
	}

	.row:hover .merchant {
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

	.group + .group {
		margin-top: 1.25rem;
	}

	.month {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		margin: 0 0 0.5rem;
		font-size: 0.95rem;
	}

	.month .muted {
		font-weight: 400;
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

</style>
