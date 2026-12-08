<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '#lib/api.js';
	import { currency } from '#lib/currency.svelte.js';
	import { formatDate, formatMoney } from '#lib/format.js';
	import type { ShoppingListSummary } from '#lib/types.js';

	let lists = $state<ShoppingListSummary[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let name = $state('');
	let creating = $state(false);

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	async function load() {
		loading = true;
		error = null;
		try {
			lists = await api.listShoppingLists();
		} catch (e) {
			error = message(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		load();
	});

	async function create(event: SubmitEvent) {
		event.preventDefault();
		const trimmed = name.trim();
		if (!trimmed) {
			error = 'Give the list a name, for example "Weekend groceries".';
			return;
		}
		creating = true;
		error = null;
		try {
			const list = await api.createShoppingList(trimmed);
			await goto(`/lists/${encodeURIComponent(list.id)}`);
		} catch (e) {
			error = message(e);
		} finally {
			creating = false;
		}
	}

	async function remove(list: ShoppingListSummary) {
		const count = list.itemCount === 1 ? '1 item' : `${list.itemCount} items`;
		if (!confirm(`Delete "${list.name}" and its ${count}? This cannot be undone.`)) return;
		error = null;
		try {
			await api.deleteShoppingList(list.id);
			lists = lists.filter((l) => l.id !== list.id);
		} catch (e) {
			error = message(e);
		}
	}
</script>

<svelte:head><title>Shopping lists · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Shopping lists</h1>
</div>

<form class="card create" onsubmit={create}>
	<label for="new-list">New list</label>
	<div class="control">
		<input
			id="new-list"
			placeholder="Weekend groceries"
			maxlength="200"
			autocomplete="off"
			bind:value={name}
		/>
		<button class="primary" type="submit" disabled={creating}>
			{creating ? 'Creating…' : 'Create list'}
		</button>
	</div>
</form>

{#if error}
	<p class="error" role="alert">{error} <button onclick={load}>Try again</button></p>
{/if}

{#if loading}
	<p class="muted">Loading your lists…</p>
{:else if lists.length === 0 && !error}
	<p class="muted empty">
		No shopping lists yet. Create one above to plan a trip, then tick items off as you shop.
	</p>
{:else}
	<ul class="list">
		{#each lists as list (list.id)}
			<li class="card row" class:done={list.completed}>
				<a class="main" href={`/lists/${encodeURIComponent(list.id)}`}>
					<span class="name">{list.name}</span>
					<span class="muted meta money">
						{#if list.completed}
							Completed · {formatDate(list.date)}
						{:else}
							{formatDate(list.date)} · {list.checkedCount} of {list.itemCount} checked ·
							{formatMoney(list.estimatedTotal, currency.symbol)}
						{/if}
					</span>
				</a>
				<button class="danger" onclick={() => remove(list)} aria-label={`Delete ${list.name}`}>
					Delete
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.create {
		display: grid;
		gap: 0.4rem;
		margin-bottom: 1rem;
	}

	.create label {
		font-weight: 600;
	}

	.control {
		display: flex;
		gap: 0.5rem;
	}

	.control input {
		flex: 1;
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

	.main:hover .name {
		text-decoration: underline;
	}

	.name {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.done .name {
		text-decoration: line-through;
		color: var(--muted);
	}

	.meta {
		font-size: 0.875rem;
	}

	.empty {
		margin: 0;
	}

	@media (max-width: 480px) {
		.control {
			flex-direction: column;
		}
	}
</style>
