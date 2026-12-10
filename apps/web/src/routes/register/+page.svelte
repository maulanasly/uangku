<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currencyChoices } from '#lib/currency.svelte.js';

	const MIN_PASSWORD = 10;

	let email = $state('');
	let password = $state('');
	let confirm = $state('');
	let currency = $state('Rp');
	let submitting = $state(false);
	let error = $state<string | null>(null);

	// An invite link sends people here with `next=/join#<token>`.
	const invite = $derived(
		/^\/join#([0-9a-f]+)$/.exec(page.url.searchParams.get('next') ?? '')?.[1]
	);
	let open = $state(true);

	$effect(() => {
		// If this fails the form still works; the server has the last word.
		api.authConfig().then((c) => (open = c.openRegistration)).catch(() => {});
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		if (password.length < MIN_PASSWORD) {
			error = `Use at least ${MIN_PASSWORD} characters.`;
			return;
		}
		if (password !== confirm) {
			error = 'The passwords do not match.';
			return;
		}
		submitting = true;
		try {
			await auth.register(email, password, currency, invite);
			await goto(page.url.searchParams.get('next') || '/dashboard', { replace: true });
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			submitting = false;
		}
	}
</script>

<svelte:head><title>Create account · Uangku</title></svelte:head>

<div class="card">
	<h1>Create account</h1>
	{#if !open && !invite}
		<p>
			Sign-ups are by invitation. Ask someone who uses this Uangku to send you a group invite link,
			then open it here.
		</p>
	{:else}
		<form onsubmit={submit}>
			<label>
				Email
				<input type="email" autocomplete="email" bind:value={email} required />
			</label>
			<div class="field">
				<label for="password">Password</label>
				<input
					id="password"
					type="password"
					autocomplete="new-password"
					minlength={MIN_PASSWORD}
					aria-describedby="password-hint"
					bind:value={password}
					required
				/>
				<span id="password-hint" class="hint muted">At least {MIN_PASSWORD} characters.</span>
			</div>
			<label>
				Confirm password
				<input type="password" autocomplete="new-password" bind:value={confirm} required />
			</label>
			<div class="field">
				<label for="currency">Currency</label>
				<select id="currency" bind:value={currency} aria-describedby="currency-hint">
					{#each currencyChoices as choice (choice.symbol)}
						<option value={choice.symbol}>{choice.symbol} · {choice.name}</option>
					{/each}
				</select>
				<span id="currency-hint" class="hint muted">You can change it later in Settings.</span>
			</div>
			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}
			<button class="primary" type="submit" disabled={submitting}>
				{submitting ? 'Creating…' : 'Create account'}
			</button>
		</form>
	{/if}
	<p class="muted switch">Already have an account? <a href={`/login${page.url.search}`}>Sign in</a></p>
</div>

<style>
	h1 {
		margin: 0 0 1rem;
	}

	form {
		display: grid;
		gap: 0.75rem;
	}

	label,
	.field {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	.hint {
		font-size: 0.8rem;
	}

	.switch {
		margin: 1rem 0 0;
		font-size: 0.875rem;
	}
</style>
