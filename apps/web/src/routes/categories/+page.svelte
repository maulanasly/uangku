<script lang="ts">
	import { api } from '#lib/api.js';
	import type { Category, CategoryKind } from '#lib/types.js';

	/** Flutter's generic category icon; the web app does not render category icons. */
	const DEFAULT_ICON = 'category';

	let categories = $state<Category[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let name = $state('');
	let adding = $state(false);

	let kind = $state<CategoryKind>('expense');
	let editingId = $state<string | null>(null);
	let editName = $state('');
	let editKind = $state<CategoryKind>('expense');

	const sections = $derived(
		(
			[
				['expense', 'Spending', 'Budgets and the dashboard count these.'],
				['income', 'Income', 'Money coming in. Never counted as spending and has no budget.']
			] as const
		).map(([value, title, hint]) => ({
			value,
			title,
			hint,
			items: categories.filter((c) => c.kind === value)
		}))
	);

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	async function load() {
		loading = true;
		error = null;
		try {
			categories = await api.listCategories();
		} catch (e) {
			error = `Could not load categories: ${message(e)}`;
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		load();
	});

	async function add(event: SubmitEvent) {
		event.preventDefault();
		adding = true;
		error = null;
		try {
			await api.createCategory({ name, icon: DEFAULT_ICON, kind });
			name = '';
			kind = 'expense';
			await load();
		} catch (e) {
			error = `Could not add the category: ${message(e)}`;
		} finally {
			adding = false;
		}
	}

	async function saveEdit(event: SubmitEvent) {
		event.preventDefault();
		if (!editingId) return;
		error = null;
		try {
			await api.updateCategory(editingId, { name: editName, kind: editKind });
			editingId = null;
			await load();
		} catch (e) {
			error = `Could not save the category: ${message(e)}`;
		}
	}

	async function remove(category: Category) {
		if (!confirm(`Delete the category “${category.name}”? Its budgets are deleted too.`)) return;
		error = null;
		try {
			await api.deleteCategory(category.id);
			await load();
		} catch (e) {
			error = `Could not delete “${category.name}”: ${message(e)}`;
		}
	}
</script>

<svelte:head><title>Categories · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Categories</h1>
	<a href="/budgets">Set monthly budgets</a>
</div>

<form class="card add" onsubmit={add}>
	<label for="new-category">New category</label>
	<div class="controls">
		<input id="new-category" placeholder="e.g. Groceries" bind:value={name} required />
		<label class="visually-hidden" for="new-kind">Kind</label>
		<select id="new-kind" bind:value={kind}>
			<option value="expense">Spending</option>
			<option value="income">Income</option>
		</select>
		<button class="primary" disabled={adding}>{adding ? 'Adding…' : 'Add category'}</button>
	</div>
</form>

{#if error}
	<p class="error" role="alert">{error}</p>
{/if}

{#if loading}
	<p class="muted">Loading categories…</p>
{:else if categories.length === 0}
	<p class="muted">No categories yet. Add one above to start sorting transactions.</p>
{:else}
	{#each sections as section (section.value)}
		{#if section.items.length > 0}
			<section class="section" aria-labelledby={`kind-${section.value}`}>
				<h2 id={`kind-${section.value}`}>{section.title}</h2>
				<p class="muted hint">{section.hint}</p>
				<ul class="list">
					{#each section.items as c (c.id)}
						<li class="card row">
							{#if editingId === c.id}
								<form class="edit" onsubmit={saveEdit}>
									<label for={`rename-${c.id}`} class="visually-hidden">Name for {c.name}</label>
									<input id={`rename-${c.id}`} bind:value={editName} required />
									<label for={`kind-${c.id}`} class="visually-hidden">Kind for {c.name}</label>
									<select id={`kind-${c.id}`} bind:value={editKind}>
										<option value="expense">Spending</option>
										<option value="income">Income</option>
									</select>
									<button class="primary">Save</button>
									<button type="button" onclick={() => (editingId = null)}>Cancel</button>
								</form>
							{:else}
								<span class="name">{c.name}</span>
								<button
									onclick={() => {
										editingId = c.id;
										editName = c.name;
										editKind = c.kind;
									}}
									aria-label={`Edit ${c.name}`}
								>
									Edit
								</button>
								<button onclick={() => remove(c)} aria-label={`Delete ${c.name}`}>Delete</button>
							{/if}
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	{/each}
{/if}

<style>
	.add {
		display: grid;
		gap: 0.4rem;
		margin-bottom: 1rem;
	}

	.add label {
		font-weight: 600;
	}

	.controls,
	.edit {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		flex: 1;
	}

	.controls input,
	.edit input {
		flex: 1 1 12rem;
	}

	.section + .section {
		margin-top: 1.5rem;
	}

	.section h2 {
		margin-bottom: 0.15rem;
	}

	.hint {
		margin: 0 0 0.5rem;
		font-size: 0.875rem;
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
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.name {
		flex: 1;
		font-weight: 600;
	}
</style>
