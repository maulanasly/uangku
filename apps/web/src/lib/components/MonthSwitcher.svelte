<script lang="ts">
	import { isCurrentMonth, monthLabel, shiftMonth } from '#lib/dates.js';

	let { month = $bindable() }: { month: Date } = $props();

	const thisMonth = () => {
		const now = new Date();
		return new Date(now.getFullYear(), now.getMonth(), 1);
	};
</script>

<div class="month">
	<button onclick={() => (month = shiftMonth(month, -1))} aria-label="Previous month">‹</button>
	<h2 aria-live="polite">{monthLabel(month)}</h2>
	<button onclick={() => (month = shiftMonth(month, 1))} aria-label="Next month">›</button>
	{#if !isCurrentMonth(month)}
		<button class="today" onclick={() => (month = thisMonth())}>Back to this month</button>
	{/if}
</div>

<style>
	.month {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-bottom: 1rem;
		flex-wrap: wrap;
	}

	h2 {
		margin: 0;
		min-width: 9.5rem;
		text-align: center;
	}

	button {
		font-size: 1.25rem;
		min-width: 44px;
		padding: 0 0.75rem;
	}

	.today {
		font-size: 0.9rem;
		margin-left: auto;
	}
</style>
