<script lang="ts">
	import { fromDateInput, toDateInput } from '#lib/format.js';
	import type { Category, Transaction, TransactionInput } from '#lib/types.js';

	interface Props {
		categories: Category[];
		initial?: Transaction;
		submitting?: boolean;
		error?: string | null;
		onsubmit: (input: TransactionInput) => void;
		oncancel: () => void;
	}

	let { categories, initial, submitting = false, error = null, onsubmit, oncancel }: Props =
		$props();

	interface ItemDraft {
		key: number;
		name: string;
		quantity: string;
		unitPrice: string;
		total: string;
	}

	let nextKey = 0;
	const toDraft = (
		item?: Partial<{ name: string; quantity: number; unitPrice: number | null; total: number }>
	): ItemDraft => ({
		key: nextKey++,
		name: item?.name ?? '',
		quantity: String(item?.quantity ?? 1),
		unitPrice: item?.unitPrice != null ? String(item.unitPrice) : '',
		total: item?.total != null ? String(item.total) : ''
	});

	// The form is keyed per transaction by the parent page, so reading `initial` once is intended.
	/* svelte-ignore state_referenced_locally */
	let date = $state(toDateInput(initial?.date ?? new Date().toISOString()));
	/* svelte-ignore state_referenced_locally */
	let category = $state(initial?.category ?? '');
	/* svelte-ignore state_referenced_locally */
	let merchant = $state(initial?.merchant ?? '');
	/* svelte-ignore state_referenced_locally */
	let note = $state(initial?.note ?? '');
	/* svelte-ignore state_referenced_locally */
	let amount = $state(initial ? String(initial.amount) : '');
	/* svelte-ignore state_referenced_locally */
	let items = $state<ItemDraft[]>((initial?.items ?? []).map(toDraft));
	let localError = $state<string | null>(null);

	const itemsTotal = $derived(items.reduce((sum, i) => sum + (Number(i.total) || 0), 0));

	function updateTotal(item: ItemDraft) {
		const quantity = Number(item.quantity);
		const price = Number(item.unitPrice);
		if (item.unitPrice !== '' && Number.isFinite(quantity) && Number.isFinite(price)) {
			item.total = String(Math.round(quantity * price * 100) / 100);
		}
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		localError = null;

		const parsedAmount = Number(amount);
		if (amount.trim() === '' || !Number.isFinite(parsedAmount) || parsedAmount < 0) {
			localError = 'Amount must be a non-negative number.';
			return;
		}
		if (!category) {
			localError = 'Choose a category.';
			return;
		}
		for (const item of items) {
			if (!item.name.trim()) {
				localError = 'Every item needs a name.';
				return;
			}
			const total = Number(item.total);
			const quantity = Number(item.quantity);
			if (item.total.trim() === '' || !Number.isFinite(total) || total < 0) {
				localError = `Item “${item.name}” needs a valid total.`;
				return;
			}
			if (!Number.isFinite(quantity) || quantity <= 0) {
				localError = `Item “${item.name}” needs a quantity above zero.`;
				return;
			}
		}

		onsubmit({
			date: fromDateInput(date),
			amount: parsedAmount,
			category,
			merchant: merchant.trim(),
			note: note.trim(),
			items: items.map((i) => ({
				name: i.name.trim(),
				quantity: Number(i.quantity),
				unitPrice: i.unitPrice.trim() === '' ? null : Number(i.unitPrice),
				total: Number(i.total)
			}))
		});
	}
</script>

<form class="card" onsubmit={submit}>
	<div class="grid">
		<label>
			Merchant
			<input bind:value={merchant} placeholder="Where did you spend?" />
		</label>
		<label>
			Date
			<input type="date" bind:value={date} required />
		</label>
		<label>
			Category
			<select bind:value={category} required>
				<option value="" disabled>Select a category</option>
				{#each categories as c (c.id)}
					<option value={c.id}>{c.name}</option>
				{/each}
			</select>
		</label>
		<label>
			Amount
			<input type="number" inputmode="decimal" step="any" min="0" bind:value={amount} required />
		</label>
	</div>

	<label class="note">
		Note
		<textarea rows="2" bind:value={note}></textarea>
	</label>

	<fieldset>
		<legend>Items</legend>
		{#each items as item, index (item.key)}
			<div class="item">
				<input placeholder="Name" aria-label={`Item ${index + 1} name`} bind:value={item.name} />
				<input
					type="number"
					step="any"
					min="0"
					placeholder="Qty"
					aria-label={`Item ${index + 1} quantity`}
					bind:value={item.quantity}
					oninput={() => updateTotal(item)}
				/>
				<input
					type="number"
					step="any"
					min="0"
					placeholder="Unit price"
					aria-label={`Item ${index + 1} unit price`}
					bind:value={item.unitPrice}
					oninput={() => updateTotal(item)}
				/>
				<input
					type="number"
					step="any"
					min="0"
					placeholder="Total"
					aria-label={`Item ${index + 1} total`}
					bind:value={item.total}
				/>
				<button
					type="button"
					class="danger"
					aria-label={`Remove item ${index + 1}`}
					onclick={() => (items = items.filter((i) => i.key !== item.key))}
				>
					✕
				</button>
			</div>
		{/each}
		<div class="item-actions">
			<button type="button" onclick={() => (items = [...items, toDraft()])}>Add item</button>
			{#if items.length > 0}
				<button type="button" onclick={() => (amount = String(Math.round(itemsTotal * 100) / 100))}>
					Use items total ({itemsTotal})
				</button>
			{/if}
		</div>
	</fieldset>

	{#if localError || error}
		<p class="error" role="alert">{localError ?? error}</p>
	{/if}

	<div class="actions">
		<button type="button" onclick={oncancel} disabled={submitting}>Cancel</button>
		<button type="submit" class="primary" disabled={submitting}>
			{submitting ? 'Saving…' : 'Save'}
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
		grid-template-columns: repeat(2, 1fr);
		gap: 0.75rem;
	}

	@media (max-width: 640px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}

	label {
		display: grid;
		gap: 0.25rem;
		font-size: 0.875rem;
		color: var(--muted);
	}

	label :global(input),
	label :global(select),
	label :global(textarea) {
		color: var(--text);
	}

	fieldset {
		border: 1px solid var(--border);
		border-radius: 8px;
		display: grid;
		gap: 0.5rem;
	}

	.item {
		display: grid;
		grid-template-columns: 3fr 1fr 1.2fr 1.2fr auto;
		gap: 0.4rem;
	}

	@media (max-width: 640px) {
		.item {
			grid-template-columns: 1fr 1fr;
		}
		.item input:first-child {
			grid-column: 1 / -1;
		}
	}

	.item-actions,
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.actions {
		justify-content: flex-end;
	}
</style>
