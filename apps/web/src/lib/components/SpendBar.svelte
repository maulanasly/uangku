<script lang="ts">
	import { formatMoney } from '#lib/format.js';

	interface Props {
		label: string;
		spent: number;
		limit: number;
		symbol: string;
		/** Share of the month elapsed (0..1) for the current month; null otherwise. */
		pace: number | null;
		size?: 'large' | 'normal';
	}

	let { label, spent, limit, symbol, pace, size = 'normal' }: Props = $props();

	const ratio = $derived(limit > 0 ? spent / limit : spent > 0 ? 1 : 0);
	const over = $derived(spent > limit);
	const remaining = $derived(limit - spent);
	const aheadOfPace = $derived(pace !== null && !over && ratio > pace);
	const paceText = $derived(
		pace === null ? '' : `; pace for today is ${formatMoney(limit * pace, symbol)}`
	);
</script>

<div class="bar {size}">
	<div class="line">
		<span class="label">{label}</span>
		<span class="money" class:over>
			{formatMoney(spent, symbol)}
			<span class="muted">of {formatMoney(limit, symbol)}</span>
		</span>
	</div>
	<div
		class="track"
		role="meter"
		aria-label={`${label} budget`}
		aria-valuemin={0}
		aria-valuemax={limit}
		aria-valuenow={Math.min(spent, limit)}
		aria-valuetext={`${formatMoney(spent, symbol)} of ${formatMoney(limit, symbol)}${paceText}`}
	>
		<div class="fill" class:over style:width={`${Math.min(ratio, 1) * 100}%`}></div>
		{#if pace !== null}
			<div class="pace" style:left={`${pace * 100}%`}></div>
		{/if}
	</div>
	<p class="meta muted money">
		{#if over}
			<span class="over">{formatMoney(-remaining, symbol)} over</span>
		{:else if size === 'large'}
			<!-- The card's headline already shows what is left. -->
			{#if pace !== null}{aheadOfPace ? 'Spending ahead of pace' : 'Spending within pace'}{/if}
		{:else}
			{formatMoney(remaining, symbol)} left{#if aheadOfPace}, spending ahead of pace{/if}
		{/if}
	</p>
</div>

<style>
	.bar {
		display: grid;
		gap: 0.35rem;
	}

	.line {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
	}

	.label {
		font-weight: 600;
	}

	.large .label {
		font-size: 1.05rem;
	}

	.track {
		position: relative;
		height: 10px;
		border-radius: 5px;
		background: var(--surface-alt);
	}

	.large .track {
		height: 14px;
		border-radius: 7px;
	}

	.fill {
		height: 100%;
		border-radius: inherit;
		background: var(--action);
	}

	.fill.over {
		background: var(--danger);
	}

	.pace {
		position: absolute;
		top: -4px;
		bottom: -4px;
		width: 3px;
		margin-left: -1.5px;
		border-radius: 2px;
		background: var(--pace);
	}

	.over {
		color: var(--danger);
	}

	.meta {
		margin: 0;
		font-size: 0.85rem;
	}
</style>
