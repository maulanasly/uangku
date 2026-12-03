export type TransactionType = 'expense' | 'income';

export type ThemePreference = 'system' | 'light' | 'dark';

export interface User {
	id: string;
	email: string;
	currency: string;
	theme: ThemePreference;
}

export interface Category {
	id: string;
	name: string;
	icon: string;
}

export interface Budget {
	id: string;
	categoryId: string;
	categoryName: string;
	monthlyLimit: number;
}

export interface TransactionItem {
	id: string;
	transactionId: string;
	name: string;
	quantity: number;
	unitPrice: number | null;
	weight: number | null;
	total: number;
	position: number;
}

export interface Transaction {
	id: string;
	date: string;
	amount: number;
	category: string;
	merchant: string;
	note: string;
	receiptImagePath: string | null;
	type: TransactionType;
	items: TransactionItem[];
}

export interface ItemInput {
	name: string;
	quantity?: number;
	unitPrice?: number | null;
	weight?: number | null;
	total: number;
}

export interface TransactionInput {
	date: string;
	amount: number;
	category: string;
	merchant: string;
	note: string;
	type?: TransactionType;
	items: ItemInput[];
}

export interface TransactionQuery {
	search?: string;
	category?: string;
	sort?: 'date' | 'amount';
	direction?: 'asc' | 'desc';
	limit?: number;
	offset?: number;
}

export interface SpendingPoint {
	key: string;
	amount: number;
}

export interface CategorySpending {
	category: string;
	name: string;
	amount: number;
}

export interface Spending {
	from: string;
	to: string;
	total: number;
	previousTotal: number;
	isDaily: boolean;
	points: SpendingPoint[];
	categories: CategorySpending[];
}
