<script lang="ts">
	import { api } from '#lib/api.js';
	import type { Category } from '#lib/types.js';

	let categories = $state<Category[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let name = $state('');
	let icon = $state('category');
	let adding = $state(false);

	let editingId = $state<string | null>(null);
	let editName = $state('');
	let editIcon = $state('');

	const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

	async function load() {
		loading = true;
		error = null;
		try {
			categories = await api.listCategories();
		} catch (e) {
			error = message(e);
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
			await api.createCategory({ name, icon });
			name = '';
			icon = 'category';
			await load();
		} catch (e) {
			error = message(e);
		} finally {
			adding = false;
		}
	}

	function startEdit(category: Category) {
		editingId = category.id;
		editName = category.name;
		editIcon = category.icon;
	}

	async function saveEdit() {
		if (!editingId) return;
		error = null;
		try {
			await api.updateCategory(editingId, { name: editName, icon: editIcon });
			editingId = null;
			await load();
		} catch (e) {
			error = message(e);
		}
	}

	async function remove(category: Category) {
		if (!confirm(`Delete category “${category.name}”?`)) return;
		error = null;
		try {
			await api.deleteCategory(category.id);
			await load();
		} catch (e) {
			error = message(e);
		}
	}
</script>

<div class="page-header">
	<h1>Categories</h1>
</div>

<form class="card add" onsubmit={add}>
	<input placeholder="Category name" aria-label="Category name" bind:value={name} required />
	<input placeholder="Icon" aria-label="Icon name" bind:value={icon} required />
	<button class="primary" disabled={adding}>Add</button>
</form>

{#if error}
	<p class="error" role="alert">{error}</p>
{/if}

{#if loading}
	<p class="muted">Loading…</p>
{:else}
	<ul class="list">
		{#each categories as c (c.id)}
			<li class="card row">
				{#if editingId === c.id}
					<input aria-label="Name" bind:value={editName} />
					<input aria-label="Icon" bind:value={editIcon} />
					<button class="primary" onclick={saveEdit}>Save</button>
					<button onclick={() => (editingId = null)}>Cancel</button>
				{:else}
					<span class="name">{c.name}</span>
					<span class="muted">{c.icon}</span>
					<button onclick={() => startEdit(c)}>Edit</button>
					<button class="danger" onclick={() => remove(c)}>Delete</button>
				{/if}
			</li>
		{/each}
	</ul>
{/if}

<style>
	.add {
		display: flex;
		gap: 0.5rem;
		margin-bottom: 1rem;
		flex-wrap: wrap;
	}

	.add input {
		flex: 1;
	}

	.list {
		list-style: none;
		padding: 0;
		margin: 0.75rem 0 0;
		display: grid;
		gap: 0.5rem;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.name {
		flex: 1;
		font-weight: 600;
	}

	.row input {
		flex: 1;
	}
</style>
