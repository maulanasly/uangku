export type TransactionType = 'expense' | 'income';

export interface Category {
	id: string;
	name: string;
	icon: string;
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
