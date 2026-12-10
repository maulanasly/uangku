<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError } from '#lib/api.js';
	import { spaces } from '#lib/spaces.svelte.js';
	import type { InvitePreview } from '#lib/types.js';

	const token = $derived(page.url.hash.slice(1));
	let invite = $state<InvitePreview | null>(null);
	let loading = $state(true);
	let joining = $state(false);
	let error = $state<string | null>(null);

	const explain = (e: unknown) =>
		e instanceof ApiError && e.status === 404
			? 'This invite has been used, cancelled, or is older than 7 days. Ask for a new link.'
			: `${e instanceof Error ? e.message : String(e)}. Try again.`;

	async function load(current: string) {
		loading = true;
		error = null;
		invite = null;
		if (!current) {
			error = 'This link is incomplete. Ask for it to be sent again.';
			loading = false;
			return;
		}
		try {
			invite = await api.previewInvite(current);
		} catch (e) {
			error = explain(e);
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		load(token);
	});

	async function join() {
		joining = true;
		error = null;
		try {
			const group = await api.acceptInvite(token);
			await spaces.load();
			spaces.select(group.id);
			await goto('/dashboard', { replace: true });
		} catch (e) {
			error = explain(e);
		} finally {
			joining = false;
		}
	}
</script>

<svelte:head><title>Join a group · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Join a group</h1>
</div>

{#if loading}
	<p class="muted">Checking the invite…</p>
{:else if invite}
	<section class="card">
		<h2>{invite.name}</h2>
		<p>
			{#if invite.alreadyMember}
				You are already in this group.
			{:else}
				{invite.invitedBy ?? 'Someone'} invited you. Members see and can edit everything in the
				group: transactions, shopping lists, and budgets. They cannot see your personal records.
			{/if}
		</p>
		<button class="primary" onclick={join} disabled={joining}>
			{joining ? 'Joining…' : invite.alreadyMember ? `Open ${invite.name}` : `Join ${invite.name}`}
		</button>
	</section>
{/if}

{#if error}
	<p class="error" role="alert">{error} <a href="/dashboard">Go to your dashboard</a></p>
{/if}
