<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Settings } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import CopyButton from '#lib/components/app/copy-button.svelte';
	import OAuthSetup from '#lib/components/app/oauth-setup.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import AlertTriangleIcon from '@lucide/svelte/icons/triangle-alert';
	import { toast } from 'svelte-sonner';

	let settings = $state<Settings | null>(null);
	let loading = $state(true);
	let error = $state('');
	let replacing = $state(false);

	let currentPassword = $state('');
	let newPassword = $state('');
	let confirmPassword = $state('');
	let pwError = $state('');
	let savingPw = $state(false);

	async function load() {
		loading = true;
		error = '';
		try {
			settings = await api.get<Settings>('/settings');
		} catch (e) {
			error = (e as Error).message;
		} finally {
			loading = false;
		}
	}
	load();

	const oauthConfigured = $derived(!!settings?.oauth_configured);
	const isAdmin = $derived(auth.user?.role === 'admin');
	const isRootAdmin = $derived(auth.user?.id === 'admin');

	async function changePassword(e: SubmitEvent) {
		e.preventDefault();
		pwError = '';
		if (!currentPassword || !newPassword) {
			pwError = 'Fill in your current and new password.';
			return;
		}
		if (newPassword.length < 8) {
			pwError = 'New password must be at least 8 characters.';
			return;
		}
		if (newPassword !== confirmPassword) {
			pwError = 'New passwords do not match.';
			return;
		}
		savingPw = true;
		try {
			const { token } = await api.patch<{ token: string }>('/auth/password', {
				current_password: currentPassword,
				new_password: newPassword
			});
			if (auth.user) auth.setSession(token, auth.user);
			currentPassword = '';
			newPassword = '';
			confirmPassword = '';
			toast.success('Password updated. Other devices have been signed out.');
		} catch (err) {
			pwError = (err as Error).message;
		} finally {
			savingPw = false;
		}
	}
</script>

<svelte:head><title>Settings · gdrive-s3</title></svelte:head>

<div class="space-y-1">
	<h1 class="text-xl font-semibold tracking-tight sm:text-2xl">Settings</h1>
	<p class="text-muted-foreground text-sm">Your account security, S3 server endpoint, and Drive integration status.</p>
</div>

{#if loading}
	<div class="mt-6 grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)]" aria-busy="true" aria-label="Loading settings">
		<Skeleton class="h-64 w-full rounded-lg" />
		<Skeleton class="h-64 w-full rounded-lg" />
	</div>
{:else if error}
	<Alert.Root variant="destructive" class="mt-6">
		<AlertTriangleIcon class="size-4" aria-hidden="true" />
		<Alert.Title>Could not load settings</Alert.Title>
		<Alert.Description>
			<p>{error}</p>
			<Button variant="outline" size="sm" class="mt-3" onclick={load}>Retry</Button>
		</Alert.Description>
	</Alert.Root>
{:else if settings}
	{#if auth.user}
		<section class="bg-card mt-6 max-w-3xl rounded-lg border p-5" aria-labelledby="account-heading">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<h2 id="account-heading" class="text-base font-semibold">Your account</h2>
				<Badge variant="outline" class={isAdmin ? 'border-brand/40 text-brand' : undefined}>
					{auth.user.role === 'admin' ? 'Platform admin' : 'Standard user'}
				</Badge>
			</div>
			<dl class="mt-4 grid gap-3 text-sm sm:grid-cols-2">
				<div>
					<dt class="text-muted-foreground text-xs">Name</dt>
					<dd class="mt-1 font-medium">{auth.user.name}</dd>
				</div>
				<div>
					<dt class="text-muted-foreground text-xs">Email</dt>
					<dd class="mt-1 font-mono text-xs break-all">{auth.user.email}</dd>
				</div>
			</dl>

			{#if isRootAdmin}
				<Alert.Root class="mt-4">
					<Alert.Title>Managed by environment variables</Alert.Title>
					<Alert.Description>
						The root admin password is set via <code class="font-mono text-xs">ADMIN_PASSWORD</code> on the server.
					</Alert.Description>
				</Alert.Root>
			{:else}
				<form class="mt-5 space-y-3 border-t pt-4" onsubmit={changePassword} novalidate>
					<h3 class="text-sm font-medium">Change password</h3>
					<div class="grid gap-3 sm:grid-cols-3">
						<div class="space-y-1.5">
							<Label for="current-password">Current password</Label>
							<Input
								id="current-password"
								type="password"
								autocomplete="current-password"
								bind:value={currentPassword}
							/>
						</div>
						<div class="space-y-1.5">
							<Label for="new-password">New password</Label>
							<Input
								id="new-password"
								type="password"
								autocomplete="new-password"
								placeholder="At least 8 chars"
								bind:value={newPassword}
							/>
						</div>
						<div class="space-y-1.5">
							<Label for="confirm-new-password">Confirm password</Label>
							<Input
								id="confirm-new-password"
								type="password"
								autocomplete="new-password"
								bind:value={confirmPassword}
							/>
						</div>
					</div>
					{#if pwError}
						<p class="text-destructive text-sm" role="alert">{pwError}</p>
					{/if}
					<Button type="submit" variant="outline" size="sm" disabled={savingPw}>
						{savingPw ? 'Updating…' : 'Update password'}
					</Button>
				</form>
			{/if}
		</section>
	{/if}

	{#if isAdmin}
		<section class="bg-card mt-6 max-w-3xl rounded-lg border p-5" aria-labelledby="oauth-heading">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<h2 id="oauth-heading" class="text-base font-semibold">Platform Google OAuth client</h2>
				{#if oauthConfigured}
					<Badge variant="outline" class="border-brand/40 text-brand">Configured</Badge>
				{:else}
					<Badge variant="secondary">Not configured</Badge>
				{/if}
			</div>
			<p class="text-muted-foreground mt-1.5 text-sm">
				Shared OAuth app used by all users to connect their own Google Drive accounts. Only the
				<code class="font-mono text-xs">drive.file</code> scope is requested, so this server can only access files it
				creates.
			</p>

			{#if settings.managed_by_env}
				<Alert.Root class="mt-4">
					<Alert.Title>Managed by environment variables</Alert.Title>
					<Alert.Description>
						<code class="font-mono text-xs">GOOGLE_CLIENT_ID</code> and
						<code class="font-mono text-xs">GOOGLE_CLIENT_SECRET</code> are set on the server, so they cannot be edited
						from the console.
					</Alert.Description>
				</Alert.Root>
			{:else if oauthConfigured && !replacing}
				<dl class="mt-4 space-y-3 text-sm">
					<div>
						<dt class="text-muted-foreground text-xs">Client ID</dt>
						<dd class="mt-1 font-mono text-xs break-all">{settings.google_client_id}</dd>
					</div>
					<div>
						<dt class="text-muted-foreground text-xs">Authorized redirect URI</dt>
						<dd class="mt-1 flex items-center gap-2">
							<code class="bg-muted min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-xs break-all select-all">
								{settings.redirect_uri ?? ''}
							</code>
							<CopyButton value={settings.redirect_uri ?? ''} label="Redirect URI" iconOnly />
						</dd>
					</div>
				</dl>
				<div class="mt-5 flex flex-wrap gap-2.5">
					<Button href={resolve('/accounts')} variant="brand" size="sm">Connect Drive accounts</Button>
					<Button variant="outline" size="sm" onclick={() => (replacing = true)}>Replace client</Button>
				</div>
			{:else}
				<div class="mt-5">
					<OAuthSetup
						{settings}
						onsaved={(s) => {
							settings = s;
							replacing = false;
						}}
					/>
				</div>
				{#if replacing}
					<Button variant="ghost" size="sm" class="mt-3" onclick={() => (replacing = false)}>Cancel</Button>
				{/if}
			{/if}
		</section>
	{/if}

	<section class="bg-card mt-6 max-w-3xl rounded-lg border p-5" aria-labelledby="s3-heading">
		<h2 id="s3-heading" class="text-base font-semibold">S3 server runtime</h2>
		<dl class="mt-4 divide-y text-sm">
			<div class="grid grid-cols-1 gap-1.5 py-3 first:pt-0 sm:grid-cols-[11rem_minmax(0,1fr)] sm:items-center">
				<dt class="text-muted-foreground">Endpoint</dt>
				<dd class="flex items-center gap-2">
					<code class="bg-muted min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-xs break-all select-all sm:flex-none">
						{settings.s3_endpoint}
					</code>
					<CopyButton value={settings.s3_endpoint} label="Endpoint" iconOnly />
				</dd>
			</div>
			<div class="grid grid-cols-1 gap-1.5 py-3 sm:grid-cols-[11rem_minmax(0,1fr)] sm:items-center">
				<dt class="text-muted-foreground">Region</dt>
				<dd class="flex items-center gap-2">
					<code class="bg-muted rounded-md border px-2.5 py-1.5 font-mono text-xs select-all">{settings.region}</code>
					<CopyButton value={settings.region} label="Region" iconOnly />
				</dd>
			</div>
			<div class="grid grid-cols-1 gap-1.5 py-3 sm:grid-cols-[11rem_minmax(0,1fr)] sm:items-center">
				<dt class="text-muted-foreground">Google Drive OAuth</dt>
				<dd>
					{#if oauthConfigured}
						<Badge variant="outline" class="border-brand/40 text-brand">Ready</Badge>
					{:else}
						<Badge variant="secondary">Not configured</Badge>
					{/if}
				</dd>
			</div>
			<div class="grid grid-cols-1 gap-1.5 py-3 last:pb-0 sm:grid-cols-[11rem_minmax(0,1fr)] sm:items-center">
				<dt class="text-muted-foreground">Local test store</dt>
				<dd>
					{#if settings.local_store_enabled}
						<Badge variant="outline">Enabled (LOCAL_STORE_DIR)</Badge>
					{:else}
						<span class="text-muted-foreground">Disabled</span>
					{/if}
				</dd>
			</div>
		</dl>
	</section>
{/if}
