import { api, ApiError } from './api.js';
import type { User } from './types.js';

/**
 * Session state for the SPA. The session itself is an HttpOnly cookie owned by the
 * Rust API; this store only mirrors `/api/auth/me` for rendering.
 */
class AuthState {
	user = $state<User | null>(null);
	loading = $state(true);
	error = $state<string | null>(null);

	private checked = false;

	async ensure() {
		if (this.checked) return this.user;
		this.checked = true;
		try {
			this.user = await api.me();
		} catch (e) {
			this.user = null;
			// 401 simply means "not signed in"; anything else is a real problem.
			if (e instanceof ApiError && e.status !== 401) this.error = e.message;
		} finally {
			this.loading = false;
		}
		return this.user;
	}

	async login(email: string, password: string) {
		this.error = null;
		this.user = await api.login(email, password);
		this.checked = true;
		return this.user;
	}

	async register(email: string, password: string, currency?: string, invite?: string) {
		this.error = null;
		this.user = await api.register(email, password, currency, invite);
		this.checked = true;
		return this.user;
	}

	async finishSignUp(token: string, password: string, currency: string) {
		this.user = await api.finishSignUp(token, password, currency);
		this.checked = true;
		return this.user;
	}

	async confirmEmail(token: string) {
		this.user = await api.confirmEmail(token);
		return this.user;
	}

	async resetPassword(token: string, password: string) {
		this.user = await api.resetPassword(token, password);
		this.checked = true;
		return this.user;
	}

	async updatePreferences(patch: Partial<Pick<User, 'currency' | 'theme' | 'displayName'>>) {
		this.user = await api.updatePreferences(patch);
		return this.user;
	}

	async logout() {
		try {
			await api.logout();
		} finally {
			this.user = null;
			this.checked = true;
		}
	}
}

export const auth = new AuthState();
