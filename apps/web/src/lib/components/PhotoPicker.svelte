<script lang="ts">
	interface Props {
		/** Button text, e.g. "Take or choose a photo". */
		label: string;
		/** Name of the picked file, shown beside the button. */
		fileName?: string | null;
		disabled?: boolean;
		onchange: (event: Event) => void;
	}

	let { label, fileName = null, disabled = false, onchange }: Props = $props();
</script>

<!-- The native file input stays in the label (so clicks, keyboard, and assistive tech
     all work) but is visually hidden; the label is styled as the button. -->
<div class="picker">
	<label class="button" class:disabled>
		<input
			class="visually-hidden"
			type="file"
			accept="image/jpeg,image/png,image/webp"
			capture="environment"
			{disabled}
			{onchange}
		/>
		{label}
	</label>
	<span class="muted name" aria-live="polite">{fileName ?? 'No photo chosen yet'}</span>
</div>

<style>
	.picker {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
		min-width: 0;
	}

	label {
		cursor: pointer;
	}

	label:focus-within {
		outline: 2px solid var(--action);
		outline-offset: 2px;
	}

	.disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}

	.name {
		font-size: 0.875rem;
		overflow-wrap: anywhere;
		min-width: 0;
	}
</style>
