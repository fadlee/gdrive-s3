<script lang="ts">
	import { resolve } from '$app/paths';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError, type AuthResponse } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { mode, toggleMode } from 'mode-watcher';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import EyeIcon from '@lucide/svelte/icons/eye';
	import EyeOffIcon from '@lucide/svelte/icons/eye-off';
	import SunIcon from '@lucide/svelte/icons/sun';
	import MoonIcon from '@lucide/svelte/icons/moon';

	let authMode = $state<'login' | 'register'>(page.url.searchParams.get('mode') === 'register' ? 'register' : 'login');
	let name = $state('');
	let email = $state('');
	let password = $state('');
	let confirmPassword = $state('');
	let showPassword = $state(false);
	let error = $state('');
	let busy = $state(false);

	function switchMode(next: 'login' | 'register') {
		authMode = next;
		error = '';
		password = '';
		confirmPassword = '';
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		const cleanEmail = email.trim().toLowerCase();
		if (!cleanEmail || !cleanEmail.includes('@')) {
			error = 'Enter a valid email address.';
			return;
		}
		if (!password) {
			error = 'Enter your password.';
			return;
		}
		if (authMode === 'register') {
			if (password.length < 8) {
				error = 'Password must be at least 8 characters.';
				return;
			}
			if (password !== confirmPassword) {
				error = 'Passwords do not match.';
				return;
			}
		}

		busy = true;
		error = '';
		try {
			const res =
				authMode === 'login'
					? await api.post<AuthResponse>('/auth/login', { email: cleanEmail, password })
					: await api.post<AuthResponse>('/auth/register', {
							email: cleanEmail,
							password,
							name: name.trim() || undefined
						});
			auth.setSession(res.token, res.user);
			await goto(resolve('/'));
		} catch (err) {
			if (err instanceof ApiError && err.status === 401) {
				error = 'Invalid email or password.';
			} else {
				error = (err as Error).message;
			}
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>{authMode === 'login' ? 'Sign in' : 'Create account'} · gdrive-s3</title>
</svelte:head>

<div class="relative flex min-h-dvh flex-col justify-center px-4 py-12">
	<div class="absolute top-3 right-3 sm:top-5 sm:right-5">
		<Button
			variant="ghost"
			size="icon"
			onclick={toggleMode}
			aria-label="Switch to {mode.current === 'dark' ? 'light' : 'dark'} theme"
		>
			{#if mode.current === 'dark'}
				<SunIcon class="size-4" aria-hidden="true" />
			{:else}
				<MoonIcon class="size-4" aria-hidden="true" />
			{/if}
		</Button>
	</div>

	<main class="mx-auto w-full max-w-sm">
		<div class="bg-card rounded-lg border p-6 sm:p-7">
			<div class="space-y-2">
				<div class="inline-flex items-center gap-2 font-mono text-sm font-medium tracking-tight">
					<span class="inline-flex items-center gap-0.5" aria-hidden="true">
						<span class="bg-brand h-3.5 w-2 rounded-[2px]"></span>
						<span class="bg-other-usage h-3.5 w-1.5 rounded-[2px]"></span>
						<span class="bg-muted border-foreground/25 h-3.5 w-1.5 rounded-[2px] border"></span>
					</span>
					<span>gdrive-s3</span>
				</div>
				<h1 class="text-xl font-semibold tracking-tight sm:text-2xl">
					{authMode === 'login' ? 'Sign in to your storage' : 'Create your storage account'}
				</h1>
				<p class="text-muted-foreground text-sm">
					{authMode === 'login'
						? 'Access your S3 buckets, keys, and connected Google Drive pool.'
						: 'Pool your own Google Drive accounts into private S3-compatible storage.'}
				</p>
			</div>

			<div class="bg-muted mt-5 grid grid-cols-2 rounded-md p-1" role="tablist" aria-label="Authentication mode">
				<button
					type="button"
					role="tab"
					aria-selected={authMode === 'login'}
					class={[
						'focus-visible:ring-ring min-h-9 rounded-sm px-3 text-sm font-medium transition-colors focus-visible:ring-2 focus-visible:outline-none',
						authMode === 'login' ? 'bg-card text-foreground shadow-xs' : 'text-muted-foreground hover:text-foreground'
					]}
					onclick={() => switchMode('login')}
				>
					Sign in
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={authMode === 'register'}
					class={[
						'focus-visible:ring-ring min-h-9 rounded-sm px-3 text-sm font-medium transition-colors focus-visible:ring-2 focus-visible:outline-none',
						authMode === 'register' ? 'bg-card text-foreground shadow-xs' : 'text-muted-foreground hover:text-foreground'
					]}
					onclick={() => switchMode('register')}
				>
					Create account
				</button>
			</div>

			<form class="mt-5 space-y-4" onsubmit={submit} novalidate>
				{#if authMode === 'register'}
					<div class="space-y-1.5">
						<Label for="name">Name (optional)</Label>
						<Input
							id="name"
							type="text"
							autocomplete="name"
							placeholder="Your name"
							bind:value={name}
							class="h-11"
						/>
					</div>
				{/if}

				<div class="space-y-1.5">
					<Label for="email">Email</Label>
					<Input
						id="email"
						type="email"
						autocomplete="email"
						placeholder="you@example.com"
						bind:value={email}
						aria-invalid={error ? true : undefined}
						class="h-11"
					/>
				</div>

				<div class="space-y-1.5">
					<Label for="password">Password</Label>
					<div class="relative">
						<Input
							id="password"
							type={showPassword ? 'text' : 'password'}
							autocomplete={authMode === 'login' ? 'current-password' : 'new-password'}
							placeholder={authMode === 'register' ? 'At least 8 characters' : ''}
							bind:value={password}
							aria-invalid={error ? true : undefined}
							aria-describedby={error ? 'login-error' : undefined}
							class="h-11 pr-11"
						/>
						<button
							type="button"
							class="text-muted-foreground hover:text-foreground focus-visible:ring-ring absolute top-1/2 right-1 inline-flex size-9 -translate-y-1/2 items-center justify-center rounded-md focus-visible:ring-2 focus-visible:outline-none"
							onclick={() => (showPassword = !showPassword)}
							aria-label={showPassword ? 'Hide password' : 'Show password'}
							aria-pressed={showPassword}
						>
							{#if showPassword}
								<EyeOffIcon class="size-4" aria-hidden="true" />
							{:else}
								<EyeIcon class="size-4" aria-hidden="true" />
							{/if}
						</button>
					</div>
				</div>

				{#if authMode === 'register'}
					<div class="space-y-1.5">
						<Label for="confirm-password">Confirm password</Label>
						<Input
							id="confirm-password"
							type={showPassword ? 'text' : 'password'}
							autocomplete="new-password"
							bind:value={confirmPassword}
							aria-invalid={error ? true : undefined}
							class="h-11"
						/>
					</div>
				{/if}

				{#if error}
					<p id="login-error" class="text-destructive text-sm" role="alert">{error}</p>
				{/if}

				<Button type="submit" variant="brand" class="h-11 w-full" disabled={busy}>
					{#if busy}
						{authMode === 'login' ? 'Signing in…' : 'Creating account…'}
					{:else}
						{authMode === 'login' ? 'Sign in' : 'Create account'}
					{/if}
				</Button>
			</form>
		</div>
		<p class="text-muted-foreground mt-4 text-center text-xs">
			<a href={resolve('/privacy')} class="hover:text-foreground underline underline-offset-4">Privacy Policy</a>
		</p>
	</main>
</div>
