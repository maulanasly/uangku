<script lang="ts">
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

	let saving = $state(false);
	let error = $state<string | null>(null);
	let saved = $state<string | null>(null);

	async function save(patch: { currency?: string; theme?: ThemePreference }, what: string) {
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
		<legend>Currency symbol</legend>
		<p class="muted hint">Changes how amounts are shown. Stored amounts stay the same.</p>
		<div class="options">
			{#each supportedSymbols as symbol (symbol)}
				<label class="option">
					<input
						type="radio"
						name="currency"
						value={symbol}
						checked={currency.symbol === symbol}
						onchange={() => save({ currency: symbol }, 'Currency')}
					/>
					{symbol}
				</label>
			{/each}
		</div>
		<p class="muted money">
			Example: {formatExact(1234567.5, currency.symbol)} in lists and forms,
			{formatMoney(1234567.5, currency.symbol)} in summaries.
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

<p class="muted more">
	Category names are edited in <a href="/categories">Categories</a>; monthly limits in
	<a href="/budgets">Budgets</a>.
</p>

<style>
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

	.more {
		margin-top: 1.25rem;
	}
</style>
