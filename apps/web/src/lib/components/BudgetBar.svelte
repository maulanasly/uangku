<script lang="ts">
	import { formatMoney } from '#lib/format.js';
	import type { Budget } from '#lib/types.js';

	interface Props {
		budget: Budget;
		spent: number;
		symbol: string;
	}

	let { budget, spent, symbol }: Props = $props();

	const ratio = $derived(budget.monthlyLimit > 0 ? spent / budget.monthlyLimit : 0);
	const over = $derived(spent > budget.monthlyLimit);
	const remaining = $derived(budget.monthlyLimit - spent);
</script>

<div class="budget">
	<div class="line">
		<strong>{budget.categoryName}</strong>
		<span class={over ? 'over' : 'muted'}>{formatMoney(spent, symbol)}</span>
	</div>
	<div
		class="track"
		role="progressbar"
		aria-label={`${budget.categoryName} budget`}
		aria-valuemin={0}
		aria-valuemax={budget.monthlyLimit}
		aria-valuenow={Math.min(spent, budget.monthlyLimit)}
		aria-valuetext={`${formatMoney(spent, symbol)} of ${formatMoney(budget.monthlyLimit, symbol)}`}
	>
		<div class={over ? 'fill over' : 'fill'} style:width={`${Math.min(ratio, 1) * 100}%`}></div>
	</div>
	<p class="meta muted">
		{formatMoney(budget.monthlyLimit, symbol)} limit ·
		{#if over}
			{formatMoney(-remaining, symbol)} over
		{:else}
			{formatMoney(remaining, symbol)} left
		{/if}
	</p>
</div>

<style>
	.budget {
		display: grid;
		gap: 0.35rem;
		padding: 0.6rem 0;
		border-bottom: 1px solid var(--border);
	}

	.budget:last-child {
		border-bottom: none;
	}

	.line {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
	}

	.track {
		height: 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--muted) 20%, transparent);
		overflow: hidden;
	}

	.fill {
		height: 100%;
		background: var(--primary);
	}

	.fill.over {
		background: var(--danger);
	}

	.over {
		color: var(--danger);
	}

	.meta {
		margin: 0;
		font-size: 0.8rem;
	}
</style>
