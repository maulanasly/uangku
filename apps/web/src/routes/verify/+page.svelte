<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { takeDestination } from '#lib/after-verify.js';
	import { api, ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';

	const token = $derived(page.url.hash.slice(1));
	let checking = $state(false);
	let busy = $state(false);
	let expired = $state(false);
	let error = $state<string | null>(null);
	let sent = $state<string | null>(null);
	let correcting = $state(false);
	let address = $state('');

	const confirmed = $derived(auth.user?.needsVerification === false);

	$effect(() => {
		if (!confirmed) return;
		const next = page.url.searchParams.get('next');
		untrack(() => {
			const kept = takeDestination();
			goto(next || kept || '/dashboard', { replace: true });
		});
	});

	$effect(() => {
		const current = token;
		untrack(() => {
			if (current && !confirmed) confirm(current);
		});
	});

	// The link may be opened in another tab, or on a phone: notice when that worked.
	$effect(() => {
		const timer = setInterval(() => {
			if (!document.hidden && !busy && !checking && !correcting) auth.refresh().catch(() => {});
		}, 5000);
		return () => clearInterval(timer);
	});

	const reason = (e: unknown) =>
		e instanceof ApiError && e.status === 429
			? 'Too many emails asked for. Wait an hour, then try again.'
			: `${e instanceof Error ? e.message : String(e)}. Try again.`;

	async function confirm(current: string) {
		checking = true;
		expired = false;
		error = null;
		try {
			await auth.verifyEmail(current);
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) expired = true;
			else error = `Could not confirm your email: ${reason(e)}`;
		} finally {
			checking = false;
		}
	}

	async function send(action: () => Promise<unknown>) {
		busy = true;
		error = null;
		sent = null;
		try {
			await action();
			expired = false;
			correcting = false;
			sent = `Sent to ${auth.user?.email}.`;
		} catch (e) {
			error = `Could not send the email: ${reason(e)}`;
		} finally {
			busy = false;
		}
	}

	const resend = () => send(() => api.resendConfirmation());

	function correct(event: SubmitEvent) {
		event.preventDefault();
		send(() => auth.changeEmail(address));
	}

	async function signOut() {
		takeDestination();
		await auth.logout();
		await goto('/login', { replace: true });
	}
</script>

<svelte:head><title>Confirm your email · Uangku</title></svelte:head>

<div class="card account">
	<h1>Confirm your email</h1>
	{#if checking || confirmed}
		<p class="muted">Confirming your email…</p>
	{:else}
		{#if expired}
			<p class="error" role="alert">
				This link is older than 24 hours, or is for a different account than {auth.user?.email}.
				Send a new one below.
			</p>
		{:else}
			<p>
				We sent a link to <strong>{auth.user?.email}</strong>. Open it to start using Uangku. Check
				your spam folder if it does not arrive.
			</p>
		{/if}
		<p class="muted" role="status">{sent ?? ''}</p>
		{#if error}
			<p class="error" role="alert">{error}</p>
		{/if}
		{#if correcting}
			<form onsubmit={correct}>
				<label>
					Correct email
					<input type="email" autocomplete="email" bind:value={address} required />
				</label>
				<button class="primary" disabled={busy}>{busy ? 'Sending…' : 'Save and send link'}</button>
				<button type="button" onclick={() => (correcting = false)}>Cancel</button>
			</form>
		{:else}
			<div class="actions">
				<button class="primary" onclick={resend} disabled={busy}>
					{busy ? 'Sending…' : 'Send the link again'}
				</button>
				<button
					onclick={() => {
						address = auth.user?.email ?? '';
						correcting = true;
					}}>Change the address</button
				>
			</div>
		{/if}
	{/if}
	<p class="muted switch"><button onclick={signOut}>Sign out</button></p>
</div>

<style>
	strong {
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
</style>
