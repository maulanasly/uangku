<script lang="ts">
	import { api, ApiError } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { currency, supportedSymbols } from '#lib/currency.svelte.js';
	import { formatMoney } from '#lib/format.js';
	import { formatExact } from '#lib/money.js';
	import type { ThemePreference } from '#lib/types.js';

	const themes: { value: ThemePreference; label: string }[] = [
		{ value: 'system', label: 'Match this device' },
		{ value: 'light', label: 'Light' },
		{ value: 'dark', label: 'Dark' }
	];

	let displayName = $state(auth.user?.displayName ?? '');
	let saving = $state(false);
	let error = $state<string | null>(null);
	let saved = $state<string | null>(null);

	async function save(patch: { currency?: string; theme?: ThemePreference; displayName?: string }, what: string) {
		saving = true;
		error = null;
		saved = null;
		try {
			await auth.updatePreferences(patch);
			saved = `${what} saved.`;
		} catch (e) {
			error = `Could not save ${what.toLowerCase()}: ${e instanceof Error ? e.message : String(e)}`;
		} finally {
			saving = false;
		}
	}

	let sendsEmail = $state(false);
	let newEmail = $state('');
	let password = $state('');
	let sending = $state(false);
	let emailError = $state<string | null>(null);
	let sentTo = $state<string | null>(null);

	$effect(() => {
		// Without an answer the form stays hidden; nothing else here needs it.
		api.authConfig().then((c) => (sendsEmail = c.sendsEmail)).catch(() => {});
	});

	async function changeEmail(event: SubmitEvent) {
		event.preventDefault();
		sending = true;
		emailError = null;
		sentTo = null;
		try {
			await api.changeEmail(newEmail, password);
			sentTo = newEmail.trim();
			newEmail = '';
			password = '';
		} catch (e) {
			const reason = e instanceof Error ? e.message : String(e);
			emailError =
				e instanceof ApiError && e.status === 429
					? 'Too many attempts. Wait an hour, then try again.'
					: `Could not send the link: ${reason}. Try again.`;
		} finally {
			sending = false;
		}
	}
</script>

<svelte:head><title>Settings · Uangku</title></svelte:head>

<div class="page-header">
	<h1>Settings</h1>
</div>

<p class="muted intro">Saved to your account, so they apply on every browser you sign in from.</p>

{#if error}
	<p class="error" role="alert">{error}</p>
{/if}
<p class="status muted" aria-live="polite">{saved ?? ''}</p>

<div class="grid">
	<fieldset class="card" disabled={saving}>
		<legend>Personal currency</legend>
		<p class="muted hint">Changes how amounts are shown. Stored amounts stay the same.</p>
		<div class="options">
			{#each supportedSymbols as symbol (symbol)}
				<label class="option">
					<input
						type="radio"
						name="currency"
						value={symbol}
						checked={currency.personal === symbol}
						onchange={() => save({ currency: symbol }, 'Currency')}
					/>
					{symbol}
				</label>
			{/each}
		</div>
		<p class="muted money">
			Example: {formatExact(1234567.5, currency.personal)} in lists and forms,
			{formatMoney(1234567.5, currency.personal)} in summaries.
		</p>
	</fieldset>

	<fieldset class="card" disabled={saving}>
		<legend>Theme</legend>
		<div class="options">
			{#each themes as theme (theme.value)}
				<label class="option">
					<input
						type="radio"
						name="theme"
						value={theme.value}
						checked={(auth.user?.theme ?? 'system') === theme.value}
						onchange={() => save({ theme: theme.value }, 'Theme')}
					/>
					{theme.label}
				</label>
			{/each}
		</div>
	</fieldset>
</div>

<section class="card plan" aria-labelledby="groups-title">
	<h2 id="groups-title">Groups</h2>
	<ul>
		<li>
			<a href="/groups">Groups</a>
			<span class="muted">Share transactions and lists with family or on a trip.</span>
		</li>
		<li>
			<form
				class="your-name"
				onsubmit={(e) => {
					e.preventDefault();
					save({ displayName: displayName.trim() }, 'Name');
				}}
			>
				<label>
					Your name in groups
					<input
						maxlength="40"
						autocomplete="name"
						placeholder={auth.user?.email.split('@')[0]}
						bind:value={displayName}
					/>
				</label>
				<button disabled={saving || displayName.trim() === auth.user?.displayName}>Save name</button>
			</form>
		</li>
	</ul>
</section>

{#if sendsEmail}
	<section class="card plan" aria-labelledby="email-title">
		<h2 id="email-title">Email</h2>
		<p class="address">You sign in with <strong>{auth.user?.email}</strong>.</p>
		{#if sentTo}
			<p role="status" class="address">
				We sent a message to <strong>{sentTo}</strong>. Open the link in it to switch. Until then,
				keep signing in with your current email.
			</p>
		{/if}
		<form class="your-name" onsubmit={changeEmail}>
			<label>
				New email
				<input type="email" autocomplete="email" required bind:value={newEmail} />
			</label>
			<label>
				Current password
				<input type="password" autocomplete="current-password" required bind:value={password} />
			</label>
			<button disabled={sending}>{sending ? 'Sending…' : 'Change email'}</button>
		</form>
		{#if emailError}
			<p class="error" role="alert">{emailError}</p>
		{/if}
	</section>
{/if}

<section class="card plan" aria-labelledby="plan-title">
	<h2 id="plan-title">Budgets, categories, and prices</h2>
	<ul>
		<li>
			<a href="/budgets">Budgets</a>
			<span class="muted">Monthly limit per category, shown on the dashboard.</span>
		</li>
		<li>
			<a href="/categories">Categories</a>
			<span class="muted">Add, rename, or delete the categories transactions use.</span>
		</li>
		<li>
			<a href="/prices">Item prices</a>
			<span class="muted">What each item has cost over time, and where it costs least.</span>
		</li>
	</ul>
</section>

<style>
	.address {
		margin: 0 0 0.75rem;
		overflow-wrap: anywhere;
	}

	.your-name {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.5rem;
	}

	.your-name label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
		flex: 0 1 18rem;
		min-width: 0;
	}

	.plan {
		margin-top: 1rem;
	}

	.plan ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
	}

	.plan li {
		display: grid;
		gap: 0.1rem;
		padding: 0.6rem 0;
		border-top: 1px solid var(--border);
	}

	.plan li:first-child {
		border-top: 0;
		padding-top: 0;
	}

	.plan a {
		font-weight: 600;
		min-height: 0;
	}

	.intro {
		margin: 0 0 0.5rem;
	}

	.status {
		min-height: 1.45em;
		margin: 0 0 0.5rem;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1rem;
	}

	@media (max-width: 640px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}

	fieldset {
		margin: 0;
		min-width: 0;
	}

	legend {
		font-weight: 600;
		padding: 0 0.25rem;
	}

	.hint {
		margin: 0 0 0.5rem;
		font-size: 0.875rem;
	}

	.options {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-bottom: 0.5rem;
	}

	.option {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 44px;
		padding: 0 0.85rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-chip);
		cursor: pointer;
	}

	.option:hover {
		background: var(--surface-alt);
	}

	.option:has(input:checked) {
		background: var(--selected);
		border-color: var(--action);
		font-weight: 600;
	}

	.option input {
		min-height: auto;
		margin: 0;
		accent-color: var(--action);
		cursor: pointer;
	}

</style>
