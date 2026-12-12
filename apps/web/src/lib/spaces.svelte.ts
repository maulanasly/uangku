import { api } from './api.js';
import { setSpaceId, spaceId } from './space-id.js';
import type { Space } from './types.js';

/** The personal space and the groups this account belongs to. */
class SpacesState {
	list = $state<Space[]>([]);
	currentId = $state<string | null>(spaceId());
	loaded = $state(false);

	/** The group being worked in, or null in the personal space. */
	readonly group = $derived(this.list.find((s) => !s.personal && s.id === this.currentId) ?? null);
	readonly groups = $derived(this.list.filter((s) => !s.personal));

	async load() {
		try {
			this.list = await api.listSpaces();
			// Removed from the group, or it was deleted: fall back to personal.
			if (this.currentId && !this.groups.some((s) => s.id === this.currentId)) this.select(null);
		} finally {
			this.loaded = true;
		}
	}

	select(id: string | null) {
		setSpaceId(id);
		this.currentId = id;
	}

	clear() {
		this.list = [];
		this.loaded = false;
		this.select(null);
	}
}

export const spaces = new SpacesState();
