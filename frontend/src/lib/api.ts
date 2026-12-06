import { resolve } from '$app/paths';
import { goto } from '$app/navigation';

// The console and its API share the app's base path (`/_`), set in vite.config.ts.
const API = `${resolve('/')}api`;

const TOKEN_KEY = 'gdrive-s3-session';

export function getToken(): string | null {
	try {
		return localStorage.getItem(TOKEN_KEY);
	} catch {
		return null;
	}
}

export function setToken(token: string | null) {
	try {
		if (token) localStorage.setItem(TOKEN_KEY, token);
		else localStorage.removeItem(TOKEN_KEY);
	} catch {
		// Storage can be blocked (private mode); the session then lasts only for this page load.
	}
}

export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
	const headers: Record<string, string> = {};
	const token = getToken();
	if (token) headers.authorization = `Bearer ${token}`;
	if (body !== undefined) headers['content-type'] = 'application/json';
	let res: Response;
	try {
		res = await fetch(`${API}${path}`, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body)
		});
	} catch {
		throw new ApiError(0, 'Cannot reach the server. Is the backend running?');
	}
	if (res.status === 401 && !path.startsWith('/auth/')) {
		setToken(null);
		await goto(resolve('/login'));
		throw new ApiError(401, 'Session expired, please sign in again.');
	}
	if (!res.ok) {
		let message = `${res.status} ${res.statusText}`;
		try {
			const data = await res.json();
			if (data?.error) message = data.error;
		} catch {
			// non-JSON error body
		}
		throw new ApiError(res.status, message);
	}
	if (res.status === 204 || res.headers.get('content-length') === '0') return undefined as T;
	const text = await res.text();
	return (text ? JSON.parse(text) : undefined) as T;
}

export const api = {
	get: <T>(path: string) => request<T>('GET', path),
	post: <T>(path: string, body?: unknown) => request<T>('POST', path, body ?? {}),
	put: <T>(path: string, body: unknown) => request<T>('PUT', path, body),
	patch: <T>(path: string, body: unknown) => request<T>('PATCH', path, body),
	del: <T = void>(path: string) => request<T>('DELETE', path)
};

export function uploadFile(
	bucket: string,
	key: string,
	file: File,
	onProgress: (fraction: number) => void
): { promise: Promise<void>; abort: () => void } {
	const xhr = new XMLHttpRequest();
	const promise = new Promise<void>((resolve, reject) => {
		xhr.open('POST', `${API}/buckets/${encodeURIComponent(bucket)}/objects?key=${encodeURIComponent(key)}`);
		const token = getToken();
		if (token) xhr.setRequestHeader('authorization', `Bearer ${token}`);
		xhr.setRequestHeader('content-type', file.type || 'application/octet-stream');
		xhr.upload.onprogress = (e) => e.lengthComputable && onProgress(e.loaded / e.total);
		xhr.onload = () => {
			if (xhr.status >= 200 && xhr.status < 300) return resolve();
			let message = `${xhr.status} ${xhr.statusText}`;
			try {
				message = JSON.parse(xhr.responseText).error ?? message;
			} catch {
				// keep status text
			}
			reject(new ApiError(xhr.status, message));
		};
		xhr.onerror = () => reject(new ApiError(0, 'Network error during upload'));
		xhr.onabort = () => reject(new ApiError(0, 'Upload cancelled'));
		xhr.send(file);
	});
	return { promise, abort: () => xhr.abort() };
}

export type User = {
	id: string;
	email: string;
	name: string;
	role: 'admin' | 'user';
	disabled: boolean;
	created_at: number;
};

export type AuthResponse = {
	token: string;
	expires_in: number;
	user: User;
};

export type Stats = {
	buckets: number;
	objects: number;
	stored_bytes: number;
	accounts: number;
	accounts_enabled: number;
	accounts_with_errors: number;
	capacity_bytes: number;
	used_bytes: number;
	unlimited: boolean;
};

export type Account = {
	id: string;
	kind: 'google' | 'local';
	email: string;
	quota_total: number | null;
	quota_used: number;
	enabled: boolean;
	last_error: string | null;
	quota_checked_at: number;
	created_at: number;
	stored_bytes: number;
	stored_chunks: number;
};

export type Bucket = { name: string; created_at: number; objects: number; size: number };

export type ObjectItem = {
	key: string;
	size: number;
	etag: string;
	content_type: string;
	last_modified: number;
	metadata: Record<string, string>;
};

export type Listing = { prefixes: string[]; objects: ObjectItem[]; truncated: boolean; next: string | null };

export type AccessKey = { access_key: string; name: string; created_at: number };

export type Settings = {
	oauth_configured: boolean;
	google_client_id: string | null;
	google_client_secret_set: boolean;
	managed_by_env: boolean;
	redirect_uri: string | null;
	s3_endpoint: string;
	region: string;
	local_store_enabled: boolean;
};

export type AdminStats = {
	users: number;
	active_users: number;
	buckets: number;
	objects: number;
	stored_bytes: number;
	accounts: number;
	capacity_bytes: number;
	used_bytes: number;
};

export type AdminUser = {
	id: string;
	email: string;
	name: string;
	role: 'admin' | 'user';
	disabled: boolean;
	created_at: number;
	buckets: number;
	accounts: number;
	access_keys: number;
	stored_bytes: number;
};
