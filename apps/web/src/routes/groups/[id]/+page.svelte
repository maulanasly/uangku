<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currencyChoices } from '#lib/currency.svelte.js';
	import { formatDate } from '#lib/format.js';
	import { spaces } from '#lib/spaces.svelte.js';
	import type { SpaceDetail, SpaceMember } from '#lib/types.js';

	const id = $derived(page.params.id ?? '');
	let group = $state<SpaceDetail | null>(null);
	let loading = $state(true);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let link = $state<string | null>(null);
	let copied = $state(false);
	let name = $state('');
	let currency = $state('');

	const owner = $derived(group?.role === 'owner');
	const changed = $derived(
		group !== null && (name.trim() !== group.name || currency !== group.currency)
	);

	function show(next: SpaceDetail) {
		group = next;
		name = next.name;
		currency = next.currency ?? 'Rp';
	}

	async function load(current: string) {
		loading = true;
		error = null;
		try {
			show(await api.getSpace(current));
		} catch (e) {
			group = null;
			error = e instanceof Error ? e.message : String(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		link = null;
		load(id);
	});

	async function act(action: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	function open() {
		spaces.select(id);
		goto('/dashboard');
	}

	const invite = () =>
		act(async () => {
			const made = await api.createInvite(id);
			// After the #, so the secret never reaches a server log.
			link = `${location.origin}/join#${made.token}`;
			copied = false;
			group = await api.getSpace(id);
		});

	async function copy() {
		if (!link) return;
		try {
			await navigator.clipboard.writeText(link);
			copied = true;
		} catch {
			error = 'This browser would not copy the link. Select it and copy it yourself.';
		}
	}

	const cancelInvite = (inviteId: string) =>
		act(async () => {
			await api.cancelInvite(id, inviteId);
			link = null;
			group = await api.getSpace(id);
		});

	function save(event: SubmitEvent) {
		event.preventDefault();
		act(async () => {
			show(await api.updateSpace(id, { name: name.trim(), currency }));
			await spaces.load();
		});
	}

	function removeMember(member: SpaceMember) {
		if (!confirm(`Remove ${member.name} from ${group?.name}? What they added stays.`)) return;
		act(async () => {
			await api.removeMember(id, member.userId);
			show(await api.getSpace(id));
			await spaces.load();
		});
	}

	function handOver(member: SpaceMember) {
		if (!confirm(`Make ${member.name} the owner of ${group?.name}? You become a member.`)) return;
		act(async () => {
			show(await api.handOver(id, member.userId));
			await spaces.load();
		});
	}

	function leave() {
		const me = auth.user?.id;
		if (!me || !confirm(`Leave ${group?.name}? You will need a new invite to come back.`)) return;
		act(async () => {
			await api.removeMember(id, me);
			await spaces.load();
			await goto('/groups');
		});
	}

	function remove() {
		if (
			!confirm(
				`Delete ${group?.name} for everyone? Its transactions, lists, and budgets are deleted too. This cannot be undone.`
			)
		)
			return;
		act(async () => {
			await api.deleteSpace(id);
			await spaces.load();
			await goto('/groups');
		});
	}
</script>

<svelte:head><title>{group?.name ?? 'Group'} · Groups · Uangku</title></svelte:head>

<div class="page-header">
	<h1>{group?.name ?? 'Group'}</h1>
	<a href="/groups">All groups</a>
</div>

{#if error}
	<p class="error" role="alert">{error}. {#if !group}<a href="/groups">See your groups</a>{/if}</p>
{/if}

{#if loading && !group}
	<p class="muted">Loading the group…</p>
{:else if group}
	{#if spaces.currentId !== id}
		<p><button class="primary" onclick={open}>Open {group.name}</button></p>
	{:else}
		<p class="muted">You are working in this group now.</p>
	{/if}

	<section class="card" aria-labelledby="members-title">
		<h2 id="members-title">Members</h2>
		<ul>
			{#each group.members as member (member.userId)}
				<li>
					<span class="main">
						<span class="strong">
							{member.name}{member.userId === auth.user?.id ? ' (you)' : ''}
						</span>
						<span class="muted meta">
							{member.role === 'owner' ? 'Owner' : 'Member'} · joined {formatDate(member.joinedAt)}
						</span>
					</span>
					{#if owner && member.userId !== auth.user?.id}
						<span class="buttons">
							<button disabled={busy} onclick={() => handOver(member)}>Make owner</button>
							<button
								disabled={busy}
								onclick={() => removeMember(member)}
								aria-label={`Remove ${member.name}`}>Remove</button
							>
						</span>
					{/if}
				</li>
			{/each}
		</ul>
	</section>

	{#if owner}
		<section class="card" aria-labelledby="invite-title">
			<h2 id="invite-title">Invite someone</h2>
			<p class="muted">
				Each link lets one person join and works for 7 days. Anyone holding it can use it, so send
				it only to them.
			</p>
			{#if link}
				<div class="link">
					<input readonly aria-label="Invite link" value={link} onfocus={(e) => e.currentTarget.select()} />
					<button onclick={copy}>{copied ? 'Copied' : 'Copy link'}</button>
				</div>
				<p class="muted meta">Copy it now: it is not shown again.</p>
			{/if}
			<button disabled={busy} onclick={invite}>
				{link ? 'Create another link' : 'Create invite link'}
			</button>
			{#if group.invites.length > 0}
				<h3>Not used yet</h3>
				<ul>
					{#each group.invites as open (open.id)}
						<li>
							<span class="main muted">
								Made {formatDate(open.createdAt)}, works until {formatDate(open.expiresAt)}
							</span>
							<button disabled={busy} onclick={() => cancelInvite(open.id)}>Cancel invite</button>
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section class="card" aria-labelledby="details-title">
			<h2 id="details-title">Details</h2>
			<form class="details" onsubmit={save}>
				<label>
					Name
					<input maxlength="60" required bind:value={name} />
				</label>
				<label>
					Currency
					<select bind:value={currency}>
						{#each currencyChoices as choice (choice.symbol)}
							<option value={choice.symbol}>{choice.symbol} · {choice.name}</option>
						{/each}
					</select>
				</label>
				<button disabled={busy || !changed || !name.trim()}>Save details</button>
			</form>
		</section>
	{/if}

	<p class="end">
		{#if owner}
			<button class="danger" disabled={busy} onclick={remove}>Delete group</button>
		{:else}
			<button disabled={busy} onclick={leave}>Leave group</button>
		{/if}
	</p>
{/if}

<style>
	section {
		margin-bottom: 1rem;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 0.75rem;
		padding: 0.6rem 0;
		border-top: 1px solid var(--border);
	}

	li:first-child {
		border-top: 0;
	}

	.main {
		flex: 1 1 10rem;
		display: grid;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.strong {
		font-weight: 600;
	}

	.meta {
		font-size: 0.85rem;
	}

	.buttons,
	.link {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.link input {
		flex: 1 1 12rem;
	}

	h3 {
		font-size: 0.95rem;
		margin: 1rem 0 0;
	}

	.details {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem;
	}

	.details label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
		min-width: 0;
		flex: 1 1 12rem;
	}

	.end {
		margin-top: 1.5rem;
	}
</style>
