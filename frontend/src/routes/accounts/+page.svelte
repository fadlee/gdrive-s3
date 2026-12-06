<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { api, type Account, type Settings } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { bytes, ago } from '#lib/format.js';
	import PoolBar from '#lib/components/app/pool-bar.svelte';
	import OAuthSetup from '#lib/components/app/oauth-setup.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as AlertDialog from '#lib/components/ui/alert-dialog/index.js';
	import RefreshCwIcon from '@lucide/svelte/icons/refresh-cw';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import AlertTriangleIcon from '@lucide/svelte/icons/triangle-alert';
	import { toast } from 'svelte-sonner';

	let accounts = $state<Account[]>([]);
	let settings = $state<Settings | null>(null);
	let loading = $state(true);
	let error = $state('');
	let connecting = $state(false);
	let refreshingAll = $state(false);
	let busy = $state<Record<string, boolean>>({});
	let toDelete = $state<Account | null>(null);
	let deleting = $state(false);
	let localOpen = $state(false);
	let localName = $state('');
	let localQuotaMb = $state(1024);
	let addingLocal = $state(false);

	async function load() {
		loading = true;
		error = '';
		try {
			[accounts, settings] = await Promise.all([api.get<Account[]>('/accounts'), api.get<Settings>('/settings')]);
		} catch (e) {
			error = (e as Error).message;
		} finally {
			loading = false;
		}
	}
	load();

	$effect(() => {
		const connected = page.url.searchParams.get('connected');
		const failed = page.url.searchParams.get('error');
		if (connected) toast.success(`${connected} is now part of the pool`);
		if (failed) toast.error(`Connecting the account failed: ${failed}`, { duration: 12000 });
		if (connected || failed) goto(resolve('/accounts'), { replaceState: true });
	});

	const oauthReady = $derived(!!settings?.oauth_configured);
	const enabledCount = $derived(accounts.filter((a) => a.enabled).length);

	async function connect() {
		connecting = true;
		try {
			const { url } = await api.post<{ url: string }>('/accounts/oauth');
			window.location.assign(url);
		} catch (e) {
			toast.error((e as Error).message);
			connecting = false;
		}
	}

	function replace(a: Account) {
		accounts = accounts.map((x) => (x.id === a.id ? a : x));
	}

	async function setEnabled(a: Account, enabled: boolean) {
		busy[a.id] = true;
		try {
			replace(await api.patch<Account>(`/accounts/${a.id}`, { enabled }));
			toast.success(enabled ? `${a.email} accepts new writes again` : `${a.email} paused for new writes`);
		} catch (e) {
			toast.error((e as Error).message);
		} finally {
			busy[a.id] = false;
		}
	}

	async function refresh(a: Account) {
		busy[a.id] = true;
		try {
			const updated = await api.post<Account>(`/accounts/${a.id}/refresh`);
			replace(updated);
			if (updated.last_error) toast.error(`Quota check failed for ${a.email}`);
			else toast.success(`Quota refreshed for ${a.email}`);
		} catch (e) {
			toast.error((e as Error).message);
		} finally {
			busy[a.id] = false;
		}
	}

	async function refreshAll() {
		if (accounts.length === 0) return;
		refreshingAll = true;
		let failed = 0;
		await Promise.all(
			accounts.map(async (a) => {
				busy[a.id] = true;
				try {
					const updated = await api.post<Account>(`/accounts/${a.id}/refresh`);
					replace(updated);
					if (updated.last_error) failed += 1;
				} catch {
					failed += 1;
				} finally {
					busy[a.id] = false;
				}
			})
		);
		refreshingAll = false;
		if (failed > 0) toast.error(`Refreshed pool with ${failed} ${failed === 1 ? 'error' : 'errors'}`);
		else toast.success('All account quotas refreshed');
	}

	async function remove() {
		if (!toDelete) return;
		const a = toDelete;
		deleting = true;
		try {
			await api.del(`/accounts/${a.id}`);
			accounts = accounts.filter((x) => x.id !== a.id);
			toast.success(`${a.email} removed from the pool`);
		} catch (e) {
			toast.error((e as Error).message);
		} finally {
			deleting = false;
			toDelete = null;
		}
	}

	async function addLocal(e: SubmitEvent) {
		e.preventDefault();
		addingLocal = true;
		try {
			const a = await api.post<Account>('/accounts/local', {
				name: localName.trim() || `local-${accounts.length + 1}`,
				quota_bytes: Math.round(localQuotaMb * 1024 * 1024)
			});
			accounts = [...accounts, a];
			localOpen = false;
			localName = '';
			toast.success(`Local account ${a.email} added`);
		} catch (err) {
			toast.error((err as Error).message);
		} finally {
			addingLocal = false;
		}
	}
</script>

<svelte:head><title>Drive accounts · gdrive-s3</title></svelte:head>

<div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
	<div class="max-w-2xl space-y-1">
		<h1 class="text-xl font-semibold tracking-tight sm:text-2xl">Drive accounts</h1>
		<p class="text-muted-foreground text-sm">
			New data goes to the enabled account with the most free space. Objects larger than one account's free space are
			split across several.
		</p>
	</div>
	<div class="flex flex-wrap gap-2">
		{#if accounts.length > 0}
			<Button variant="outline" onclick={refreshAll} disabled={refreshingAll}>
				<RefreshCwIcon class={['size-4', refreshingAll && 'animate-spin']} aria-hidden="true" />
				{refreshingAll ? 'Refreshing…' : 'Refresh all'}
			</Button>
		{/if}
		{#if settings?.local_store_enabled}
			<Button variant="outline" onclick={() => (localOpen = true)}>Add local test account</Button>
		{/if}
		<Button variant="brand" onclick={connect} disabled={!oauthReady || connecting}>
			<PlusIcon class="size-4" aria-hidden="true" />
			{connecting ? 'Opening Google…' : 'Connect Google account'}
		</Button>
	</div>
</div>

{#if settings && !oauthReady}
	{#if auth.user?.role === 'admin'}
		<section class="bg-card mt-5 rounded-lg border p-5" aria-labelledby="oauth-setup-heading">
			<h2 id="oauth-setup-heading" class="text-base font-semibold">Set up Google sign-in once</h2>
			<p class="text-muted-foreground mt-1 mb-5 text-sm">
				Configure the platform Google OAuth client so you and your users can connect Google Drive accounts with a single
				click.
			</p>
			<OAuthSetup {settings} onsaved={(s) => (settings = s)} />
		</section>
	{:else}
		<Alert.Root class="mt-5">
			<AlertTriangleIcon class="size-4" aria-hidden="true" />
			<Alert.Title>Google Drive connection is not enabled yet</Alert.Title>
			<Alert.Description>
				The platform administrator has not configured the Google OAuth client yet. Once configured, you can connect your
				own Google Drive accounts here.
			</Alert.Description>
		</Alert.Root>
	{/if}
{/if}

<div class="mt-6">
	{#if loading}
		<div class="space-y-3" aria-busy="true" aria-label="Loading accounts">
			<Skeleton class="h-24 w-full rounded-lg" />
			<Skeleton class="h-28 w-full rounded-lg" />
			<Skeleton class="h-28 w-full rounded-lg" />
		</div>
	{:else if error}
		<Alert.Root variant="destructive">
			<AlertTriangleIcon class="size-4" aria-hidden="true" />
			<Alert.Title>Could not load accounts</Alert.Title>
			<Alert.Description>
				<p>{error}</p>
				<Button variant="outline" size="sm" class="mt-3" onclick={load}>Retry</Button>
			</Alert.Description>
		</Alert.Root>
	{:else if accounts.length === 0}
		<div class="bg-card rounded-lg border border-dashed p-8 text-center sm:p-10">
			<p class="font-medium">The pool is empty</p>
			<p class="text-muted-foreground mt-1 text-sm">
				Each connected Google account contributes its free Drive quota. A standard free Google account provides 15 GB.
			</p>
		</div>
	{:else}
		<section class="bg-card rounded-lg border p-4 sm:p-5" aria-label="Combined storage pool">
			<div class="mb-3 flex flex-wrap items-center justify-between gap-2 text-xs">
				<span class="font-medium text-foreground">Combined pool</span>
				<span class="text-muted-foreground tabular-nums">
					{enabledCount} of {accounts.length} {accounts.length === 1 ? 'account' : 'accounts'} accepting writes
				</span>
			</div>
			<PoolBar {accounts} />
		</section>

		<ul class="mt-5 space-y-3">
			{#each accounts as a (a.id)}
				{@const hasData = a.stored_chunks > 0 || a.stored_bytes > 0}
				{@const freeBytes = a.quota_total == null ? null : Math.max(0, a.quota_total - a.quota_used)}
				<li class="bg-card rounded-lg border p-4 sm:p-5">
					<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)_auto] lg:items-center">
						<div class="min-w-0 space-y-1">
							<div class="flex flex-wrap items-center gap-2">
								<p class="truncate font-medium">{a.email}</p>
								{#if a.kind === 'local'}<Badge variant="outline">local test</Badge>{/if}
								{#if !a.enabled}<Badge variant="secondary">disabled</Badge>{/if}
								{#if a.last_error}<Badge variant="destructive">error</Badge>{/if}
							</div>
							<p class="text-muted-foreground text-xs">Quota checked {ago(a.quota_checked_at)}</p>
							{#if a.last_error}
								<p class="bg-destructive/10 text-destructive mt-2 rounded-md px-2.5 py-1.5 text-xs break-words">
									{a.last_error}
								</p>
							{/if}
						</div>

						<div class="min-w-0 space-y-1.5">
							<PoolBar accounts={[a]} showLabels={false} compact interactive={false} />
							<div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-0.5 text-xs tabular-nums">
								<span class="text-foreground font-medium">
									{bytes(a.stored_bytes)} <span class="text-muted-foreground font-normal">({a.stored_chunks} {a.stored_chunks === 1 ? 'chunk' : 'chunks'})</span>
								</span>
								<span class="text-muted-foreground">
									{freeBytes == null ? 'Unlimited' : `${bytes(freeBytes)} free`} of
									{a.quota_total == null ? 'unlimited' : bytes(a.quota_total)}
								</span>
							</div>
						</div>

						<div class="flex flex-wrap items-center justify-between gap-3 border-t pt-3 sm:col-span-2 lg:col-span-1 lg:justify-end lg:border-t-0 lg:pt-0">
							<div class="flex min-h-11 items-center gap-2.5 lg:min-h-0">
								<Switch
									id="switch-{a.id}"
									checked={a.enabled}
									disabled={busy[a.id]}
									onCheckedChange={(v) => setEnabled(a, v)}
								/>
								<Label for="switch-{a.id}" class="text-sm font-normal">Accept writes</Label>
							</div>
							<div class="flex items-center gap-2">
								<Button variant="outline" size="sm" disabled={busy[a.id]} onclick={() => refresh(a)}>
									{busy[a.id] ? 'Working…' : 'Refresh'}
								</Button>
								{#if hasData}
									<span class="text-muted-foreground text-xs">Holds data</span>
								{:else}
									<Button variant="destructive-ghost" size="sm" onclick={() => (toDelete = a)}>Remove</Button>
								{/if}
							</div>
						</div>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<AlertDialog.Root open={toDelete !== null} onOpenChange={(o) => !o && (toDelete = null)}>
	<AlertDialog.Content>
		<AlertDialog.Header>
			<AlertDialog.Title>Remove {toDelete?.email}?</AlertDialog.Title>
			<AlertDialog.Description>
				No object data is stored on this account. Its empty <code class="font-mono text-xs">gdrive-s3</code> folder
				remains in Drive and its refresh token is removed from this server.
			</AlertDialog.Description>
		</AlertDialog.Header>
		<AlertDialog.Footer>
			<AlertDialog.Cancel disabled={deleting}>Keep account</AlertDialog.Cancel>
			<AlertDialog.Action variant="destructive" disabled={deleting} onclick={remove}>
				{deleting ? 'Removing…' : 'Remove account'}
			</AlertDialog.Action>
		</AlertDialog.Footer>
	</AlertDialog.Content>
</AlertDialog.Root>

<Dialog.Root bind:open={localOpen}>
	<Dialog.Content>
		<form onsubmit={addLocal} class="space-y-4">
			<Dialog.Header>
				<Dialog.Title>Local test account</Dialog.Title>
				<Dialog.Description>
					Stores chunks on local disk under <code class="font-mono text-xs">LOCAL_STORE_DIR</code>. Intended for testing the
					pool without Google Drive.
				</Dialog.Description>
			</Dialog.Header>
			<div class="space-y-2">
				<Label for="local-name">Name</Label>
				<Input id="local-name" bind:value={localName} placeholder="local-1" />
			</div>
			<div class="space-y-2">
				<Label for="local-quota">Quota (MB)</Label>
				<Input id="local-quota" type="number" min="1" bind:value={localQuotaMb} />
			</div>
			<Dialog.Footer>
				<Button type="button" variant="outline" onclick={() => (localOpen = false)}>Cancel</Button>
				<Button type="submit" variant="brand" disabled={addingLocal}>
					{addingLocal ? 'Adding…' : 'Add account'}
				</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
