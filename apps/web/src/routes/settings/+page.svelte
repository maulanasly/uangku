<script lang="ts">
	import { currency, supportedSymbols } from '#lib/currency.svelte.js';
	import { formatMoney } from '#lib/format.js';
</script>

<div class="page-header">
	<h1>Settings</h1>
</div>

<section class="card">
	<h2>Currency</h2>
	<p class="muted">Used for display only; amounts are stored as plain numbers.</p>
	<div class="symbols" role="radiogroup" aria-label="Currency symbol">
		{#each supportedSymbols as symbol (symbol)}
			<button
				role="radio"
				aria-checked={currency.symbol === symbol}
				class:selected={currency.symbol === symbol}
				onclick={() => currency.set(symbol)}
			>
				{symbol}
			</button>
		{/each}
	</div>
	<p class="preview muted">Preview: {formatMoney(1234.5, currency.symbol)}</p>
</section>

<section class="card links">
	<h2>Manage</h2>
	<ul>
		<li><a href="/categories">Categories</a></li>
		<li><a href="/budgets">Budgets</a></li>
	</ul>
</section>

<style>
	section + section {
		margin-top: 1rem;
	}

	h2 {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--muted);
	}

	.symbols {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin: 0.75rem 0;
	}

	.symbols button {
		min-width: 3rem;
	}

	.symbols button.selected {
		background: var(--primary);
		border-color: var(--primary);
		color: #fff;
		font-weight: 600;
	}

	.preview {
		margin: 0;
	}

	.links ul {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.35rem;
	}
</style>
