<script lang="ts">
	import { currency } from '#lib/currency.svelte.js';
	import { formatMoney, fromDateInput, toDateInput } from '#lib/format.js';
	import type { Snippet } from 'svelte';
	import type { Category, Transaction, TransactionInput } from '#lib/types.js';

	interface Props {
		categories: Category[];
		initial?: Transaction;
		submitting?: boolean;
		error?: string | null;
		/** Manual entry derives the amount from items; a scanned receipt keeps its own total. */
		deriveAmountFromItems?: boolean;
		onsubmit: (input: TransactionInput) => void;
		oncancel: () => void;
		/** Extra fields shown just above the save button, e.g. the scanner's training checkbox. */
		beforeActions?: Snippet;
	}

	let {
		categories,
		initial,
		submitting = false,
		error = null,
		deriveAmountFromItems = true,
		onsubmit,
		oncancel,
		beforeActions
	}: Props = $props();

	/** `<input type="number">` binds numbers (null when empty), never strings. */
	interface ItemDraft {
		key: number;
		name: string;
		quantity: number | null;
		unitPrice: number | null;
		total: number | null;
	}

	let nextKey = 0;
	const toDraft = (
		item?: Partial<{ name: string; quantity: number; unitPrice: number | null; total: number }>
	): ItemDraft => ({
		key: nextKey++,
		name: item?.name ?? '',
		quantity: item?.quantity ?? 1,
		unitPrice: item?.unitPrice ?? null,
		total: item?.total ?? null
	});

	// The parent keys this form per transaction, so reading `initial` once is intended.
	/* svelte-ignore state_referenced_locally */
	let date = $state(toDateInput(initial?.date ?? new Date().toISOString()));
	/* svelte-ignore state_referenced_locally */
	let category = $state(initial?.category ?? '');
	/* svelte-ignore state_referenced_locally */
	let merchant = $state(initial?.merchant ?? '');
	/* svelte-ignore state_referenced_locally */
	let note = $state(initial?.note ?? '');
	/* svelte-ignore state_referenced_locally */
	let manualAmount = $state<number | null>(initial?.amount ?? null);
	/* svelte-ignore state_referenced_locally */
	let items = $state<ItemDraft[]>((initial?.items ?? []).map(toDraft));
	let localError = $state<string | null>(null);

	const round = (value: number) => Math.round(value * 100) / 100;
	const itemsTotal = $derived(round(items.reduce((sum, i) => sum + (i.total ?? 0), 0)));
	// Like the Flutter app: with line items, the amount is their sum. A scanned
	// receipt is the exception: its printed total already includes discounts.
	const amount = $derived(
		deriveAmountFromItems && items.length > 0 ? itemsTotal : manualAmount
	);

	function updateTotal(item: ItemDraft) {
		if (item.unitPrice !== null && item.quantity !== null) {
			item.total = round(item.quantity * item.unitPrice);
		}
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		localError = null;

		if (!category) {
			localError = 'Choose a category.';
			return;
		}
		for (const [index, item] of items.entries()) {
			const which = item.name.trim() || `Item ${index + 1}`;
			if (!item.name.trim()) {
				localError = `Item ${index + 1} needs a name.`;
				return;
			}
			if (item.quantity === null || item.quantity <= 0) {
				localError = `${which} needs a quantity above zero.`;
				return;
			}
			if (item.total === null || item.total < 0) {
				localError = `${which} needs a total of zero or more.`;
				return;
			}
		}
		if (amount === null || !Number.isFinite(amount) || amount < 0) {
			localError = 'Enter an amount of zero or more, or add items.';
			return;
		}

		onsubmit({
			date: fromDateInput(date),
			amount,
			category,
			merchant: merchant.trim(),
			note: note.trim(),
			items: items.map((i) => ({
				name: i.name.trim(),
				quantity: i.quantity ?? 1,
				unitPrice: i.unitPrice,
				total: i.total ?? 0
			}))
		});
	}
</script>

<form class="card" onsubmit={submit}>
	<div class="grid">
		<label>
			Category
			<select bind:value={category} required>
				<option value="" disabled>Choose a category</option>
				{#each categories as c (c.id)}
					<option value={c.id}>{c.name}</option>
				{/each}
			</select>
		</label>
		<label>
			Date
			<input type="date" bind:value={date} required />
		</label>
		<label>
			Merchant
			<input bind:value={merchant} placeholder="e.g. Indomaret" />
		</label>
		{#if items.length === 0 || !deriveAmountFromItems}
			<label>
				Amount ({currency.symbol})
				<input
					type="number"
					inputmode="decimal"
					step="any"
					min="0"
					bind:value={manualAmount}
					required
				/>
			</label>
		{:else}
			<div class="derived">
				<span>Amount</span>
				<strong class="money">{formatMoney(itemsTotal, currency.symbol)}</strong>
				<span class="muted">Sum of {items.length} item{items.length === 1 ? '' : 's'}</span>
			</div>
		{/if}
	</div>

	<label>
		Note
		<textarea rows="2" bind:value={note}></textarea>
	</label>

	<fieldset>
		<legend>Items (optional)</legend>
		{#each items as item, index (item.key)}
			<div class="item">
				<label class="name">
					Item {index + 1}
					<input bind:value={item.name} placeholder="e.g. Milk 1L" />
				</label>
				<label>
					Qty
					<input
						type="number"
						step="any"
						min="0"
						bind:value={item.quantity}
						oninput={() => updateTotal(item)}
					/>
				</label>
				<label>
					Unit price
					<input
						type="number"
						step="any"
						min="0"
						bind:value={item.unitPrice}
						oninput={() => updateTotal(item)}
					/>
				</label>
				<label>
					Total
					<input type="number" step="any" min="0" bind:value={item.total} />
				</label>
				<button
					type="button"
					class="danger remove"
					aria-label={`Remove item ${index + 1}`}
					onclick={() => (items = items.filter((i) => i.key !== item.key))}
				>
					Remove
				</button>
			</div>
		{/each}
		<button type="button" class="add" onclick={() => (items = [...items, toDraft()])}>
			Add item
		</button>
	</fieldset>

	{#if localError || error}
		<p class="error" role="alert">{localError ?? error}</p>
	{/if}

	{@render beforeActions?.()}

	<div class="actions">
		<button type="button" onclick={oncancel} disabled={submitting}>Cancel</button>
		<button type="submit" class="primary" disabled={submitting}>
			{submitting ? 'Saving…' : 'Save transaction'}
		</button>
	</div>
</form>

<style>
	form {
		display: grid;
		gap: 1rem;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.75rem;
	}

	@media (max-width: 640px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}

	label,
	.derived {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
		align-content: start;
	}

	.derived strong {
		font-size: 1.25rem;
		color: var(--text);
		min-height: 44px;
		display: flex;
		align-items: center;
	}

	fieldset {
		border: 1px solid var(--border);
		border-radius: var(--radius-input);
		display: grid;
		gap: 0.75rem;
		margin: 0;
		min-width: 0;
	}

	legend {
		font-weight: 600;
		padding: 0 0.25rem;
	}

	.item {
		display: grid;
		grid-template-columns: 3fr 1fr 1.3fr 1.3fr auto;
		gap: 0.5rem;
		align-items: end;
	}

	@media (max-width: 640px) {
		.item {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			padding-bottom: 0.75rem;
			border-bottom: 1px solid var(--border);
		}

		.item .name,
		.item .remove {
			grid-column: 1 / -1;
		}
	}

	.add {
		justify-self: start;
	}

	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
</style>
