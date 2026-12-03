import { describe, expect, it, vi } from 'vitest';
import { ApiError, buildQuery, createApi } from './api';

function mockFetch(status: number, body?: unknown) {
	return vi.fn(
		async () =>
			new Response(body === undefined ? null : JSON.stringify(body), {
				status,
				headers: { 'content-type': 'application/json' }
			})
	);
}

describe('buildQuery', () => {
	it('omits empty values and encodes the rest', () => {
		expect(buildQuery({})).toBe('');
		expect(buildQuery({ search: '', category: undefined })).toBe('');
		expect(buildQuery({ search: 'a b', sort: 'amount', direction: 'asc', limit: 5 })).toBe(
			'?search=a+b&sort=amount&direction=asc&limit=5'
		);
	});
});

describe('createApi', () => {
	it('sends JSON bodies and parses responses', async () => {
		const fetchFn = mockFetch(201, { id: 'c1', name: 'Health', icon: 'favorite' });
		const api = createApi(fetchFn as unknown as typeof fetch);

		const created = await api.createCategory({ name: 'Health', icon: 'favorite' });

		expect(created.id).toBe('c1');
		const [url, init] = fetchFn.mock.calls[0] as unknown as [string, RequestInit];
		expect(url).toBe('/api/categories');
		expect(init.method).toBe('POST');
		expect(init.body).toBe(JSON.stringify({ name: 'Health', icon: 'favorite' }));
	});

	it('resolves undefined for 204 responses and encodes ids', async () => {
		const fetchFn = mockFetch(204);
		const api = createApi(fetchFn as unknown as typeof fetch);

		await expect(api.deleteTransaction('a/b')).resolves.toBeUndefined();
		expect((fetchFn.mock.calls[0] as unknown as [string])[0]).toBe('/api/transactions/a%2Fb');
	});

	it('maps API error envelopes to ApiError', async () => {
		const fetchFn = mockFetch(409, { error: { code: 'conflict', message: 'in use' } });
		const api = createApi(fetchFn as unknown as typeof fetch);

		const error = await api.deleteCategory('cat_food').catch((e) => e);

		expect(error).toBeInstanceOf(ApiError);
		expect(error).toMatchObject({ status: 409, code: 'conflict', message: 'in use' });
	});
});
