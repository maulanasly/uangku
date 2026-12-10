<script lang="ts">
	import { goto } from '$app/navigation';
	import { api } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currencyChoices } from '#lib/currency.svelte.js';
	import { spaces } from '#lib/spaces.svelte.js';

	let name = $state('');
	let currency = $state(auth.user?.currency ?? 'Rp');
	let creating = $state(false);
	let error = $state<string | null>(null);

	async function create(event: SubmitEvent) {
		event.preventDefault();
		creating = true;
		error = null;
		try {
			const made = await api.createSpace(name.trim(), currency);
			await spaces.load();
			await goto(`/groups/${encodeURIComponent(made.id)}`);
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			creating = false;
		}
	}
</script>

<svelte:head><title>Groups · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Groups</h1>
</div>

<p class="muted intro">
	Share transactions, shopping lists, and budgets with family or on a trip. Your personal records
	stay private.
</p>

<form class="card create" onsubmit={create}>
	<label class="name">
		New group
		<input placeholder="e.g. Bali trip" maxlength="60" autocomplete="off" required bind:value={name} />
	</label>
	<label>
		Currency
		<select bind:value={currency}>
			{#each currencyChoices as choice (choice.symbol)}
				<option value={choice.symbol}>{choice.symbol} · {choice.name}</option>
			{/each}
		</select>
	</label>
	<button class="primary" disabled={creating || !name.trim()}>
		{creating ? 'Creating…' : 'Create group'}
	</button>
</form>

{#if error}
	<p class="error" role="alert">Could not create the group: {error}. Try again.</p>
{/if}

{#if spaces.groups.length === 0}
	<p class="muted">No groups yet. Create one above, or open an invite link someone sent you.</p>
{:else}
	<ul class="list">
		{#each spaces.groups as group (group.id)}
			<li>
				<a class="card row" href={`/groups/${encodeURIComponent(group.id)}`}>
					<span class="main">
						<span class="title">{group.name}</span>
						<span class="muted meta">
							{group.memberCount}
							{group.memberCount === 1 ? 'member' : 'members'}{group.role === 'owner'
								? ' · you own it'
								: ''}
						</span>
					</span>
				</a>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.intro {
		margin: -0.5rem 0 1rem;
	}

	.create {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem;
		margin-bottom: 1rem;
	}

	.create label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
		min-width: 0;
	}

	.create .name {
		flex: 1 1 14rem;
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}

	.row {
		display: flex;
		color: inherit;
		text-decoration: none;
	}

	.row:hover {
		background: var(--surface-alt);
	}

	.main {
		display: grid;
		min-width: 0;
	}

	.title {
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.meta {
		font-size: 0.875rem;
	}
</style>
