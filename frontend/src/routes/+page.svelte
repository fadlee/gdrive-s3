<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Account, type Settings, type Stats } from '#lib/api.js';
	import { auth } from '#lib/auth.svelte.js';
	import { bytes } from '#lib/format.js';
	import PoolBar from '#lib/components/app/pool-bar.svelte';
	import CopyButton from '#lib/components/app/copy-button.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import AlertTriangleIcon from '@lucide/svelte/icons/triangle-alert';
	import { cn } from '#lib/utils.js';

	let stats = $state<Stats | null>(null);
	let accounts = $state<Account[]>([]);
	let settings = $state<Settings | null>(null);
	let error = $state('');
	let loading = $state(true);
	let clientTab = $state<'aws' | 'rclone'>('aws');

	async function load() {
		loading = true;
		error = '';
		try {
			[stats, accounts, settings] = await Promise.all([
				api.get<Stats>('/stats'),
				api.get<Account[]>('/accounts'),
				api.get<Settings>('/settings')
			]);
		} catch (e) {
			error = (e as Error).message;
		} finally {
			loading = false;
		}
	}
	load();

	const free = $derived(stats ? Math.max(0, stats.capacity_bytes - stats.used_bytes) : 0);
	const usedPct = $derived(
		stats && !stats.unlimited && stats.capacity_bytes > 0
			? Math.min(100, Math.round((stats.used_bytes / stats.capacity_bytes) * 100))
			: null
	);
	const troubled = $derived(accounts.filter((a) => a.last_error || !a.enabled));

	const awsSnippet = $derived(
		settings
			? `aws configure set aws_access_key_id <ACCESS_KEY>\naws configure set aws_secret_access_key <SECRET_KEY>\naws --endpoint-url ${settings.s3_endpoint} s3 ls`
			: ''
	);

	const rcloneSnippet = $derived(
		settings
			? `[gdrive-s3]\ntype = s3\nprovider = Other\naccess_key_id = <ACCESS_KEY>\nsecret_access_key = <SECRET_KEY>\nregion = ${settings.region}\nendpoint = ${settings.s3_endpoint}\nforce_path_style = true`
			: ''
	);

	const activeSnippet = $derived(clientTab === 'aws' ? awsSnippet : rcloneSnippet);
</script>

<svelte:head><title>Overview · gdrive-s3</title></svelte:head>

{#if loading}
	<div class="space-y-6" aria-busy="true" aria-label="Loading overview">
		<div class="bg-card space-y-4 rounded-lg border p-5 sm:p-6">
			<Skeleton class="h-4 w-28" />
			<Skeleton class="h-10 w-56" />
			<Skeleton class="h-6 w-full" />
			<div class="grid gap-3 pt-2 sm:grid-cols-3">
				<Skeleton class="h-16 w-full" />
				<Skeleton class="h-16 w-full" />
				<Skeleton class="h-16 w-full" />
			</div>
		</div>
		<div class="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.35fr)]">
			<Skeleton class="h-48 w-full rounded-lg" />
			<Skeleton class="h-48 w-full rounded-lg" />
		</div>
	</div>
{:else if error}
	<Alert.Root variant="destructive">
		<AlertTriangleIcon class="size-4" aria-hidden="true" />
		<Alert.Title>Could not load the overview</Alert.Title>
		<Alert.Description>
			<p>{error}</p>
			<Button variant="outline" size="sm" class="mt-3" onclick={load}>Retry</Button>
		</Alert.Description>
	</Alert.Root>
{:else if stats}
	<section class="bg-card rounded-lg border p-5 sm:p-6" aria-labelledby="pool-heading">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<h1 id="pool-heading" class="text-muted-foreground text-sm font-medium">Storage pool</h1>
			{#if usedPct !== null}
				<span class="text-muted-foreground text-xs tabular-nums">
					{usedPct}% of {bytes(stats.capacity_bytes)} used
				</span>
			{/if}
		</div>

		{#if stats.accounts === 0}
			<div class="mt-3 max-w-xl space-y-4">
				<div class="space-y-1.5">
					<p class="text-[clamp(1.375rem,3.5vw,1.75rem)] leading-tight font-semibold tracking-tight">
						No Drive account connected yet
					</p>
					<p class="text-muted-foreground text-sm">
						{#if settings?.oauth_configured}
							Uploads fail until at least one Google Drive account is in your pool. Connect one or more Google accounts to
							start storing data.
						{:else if auth.user?.role === 'admin'}
							Uploads fail until at least one Google Drive account is in your pool. Configure the platform Google OAuth
							client in Settings, then connect one or more accounts.
						{:else}
							Uploads fail until at least one Google Drive account is in your pool. Google Drive integration is waiting
							for the platform administrator to configure OAuth.
						{/if}
					</p>
				</div>
				<div class="flex flex-wrap gap-2.5">
					<Button href={resolve('/accounts')} variant="brand">Connect a Drive account</Button>
					{#if auth.user?.role === 'admin' && !settings?.oauth_configured}
						<Button href={resolve('/settings')} variant="outline">Configure OAuth settings</Button>
					{/if}
				</div>
			</div>
		{:else}
			<div class="mt-2 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
				<p class="text-[clamp(1.75rem,4vw,2.25rem)] leading-tight font-semibold tracking-tight tabular-nums">
					{stats.unlimited ? 'Unlimited' : bytes(free)}
					<span class="text-muted-foreground text-base font-normal">free</span>
				</p>
				<p class="text-muted-foreground text-sm tabular-nums">
					{bytes(stats.used_bytes)} used of {stats.unlimited ? 'unlimited' : bytes(stats.capacity_bytes)}
				</p>
			</div>

			<PoolBar {accounts} class="mt-4" />

			<div class="mt-5 grid gap-3 border-t pt-4 sm:grid-cols-3">
				<a
					href={resolve('/buckets')}
					class="hover:bg-muted/60 focus-visible:ring-ring block rounded-md border p-3 transition-colors focus-visible:ring-2 focus-visible:outline-none"
				>
					<p class="text-muted-foreground text-xs">Stored by gdrive-s3</p>
					<p class="mt-1 text-lg font-semibold tabular-nums">{bytes(stats.stored_bytes)}</p>
					<p class="text-muted-foreground mt-0.5 text-xs tabular-nums">
						{stats.objects.toLocaleString()} {stats.objects === 1 ? 'object' : 'objects'}
					</p>
				</a>
				<a
					href={resolve('/buckets')}
					class="hover:bg-muted/60 focus-visible:ring-ring block rounded-md border p-3 transition-colors focus-visible:ring-2 focus-visible:outline-none"
				>
					<p class="text-muted-foreground text-xs">Buckets</p>
					<p class="mt-1 text-lg font-semibold tabular-nums">{stats.buckets.toLocaleString()}</p>
					<p class="text-muted-foreground mt-0.5 text-xs">Browse namespaces</p>
				</a>
				<a
					href={resolve('/accounts')}
					class="hover:bg-muted/60 focus-visible:ring-ring block rounded-md border p-3 transition-colors focus-visible:ring-2 focus-visible:outline-none"
				>
					<p class="text-muted-foreground text-xs">Drive accounts</p>
					<p class="mt-1 text-lg font-semibold tabular-nums">
						{stats.accounts_enabled} <span class="text-muted-foreground text-sm font-normal">of {stats.accounts} active</span>
					</p>
					<p class="text-muted-foreground mt-0.5 text-xs">
						{stats.accounts_with_errors > 0
							? `${stats.accounts_with_errors} with errors`
							: 'All accounts healthy'}
					</p>
				</a>
			</div>
		{/if}
	</section>

	{#if troubled.length > 0}
		<section class="mt-6" aria-labelledby="attention-heading">
			<div class="flex items-center justify-between gap-2">
				<h2 id="attention-heading" class="text-base font-semibold">Needs attention</h2>
				<span class="text-muted-foreground text-xs tabular-nums">{troubled.length} {troubled.length === 1 ? 'account' : 'accounts'}</span>
			</div>
			<ul class="bg-card mt-2.5 divide-y rounded-lg border">
				{#each troubled as a (a.id)}
					<li class="flex flex-col gap-3 p-4 text-sm sm:flex-row sm:items-center sm:justify-between">
						<div class="min-w-0 space-y-1">
							<div class="flex flex-wrap items-center gap-2">
								<p class="truncate font-medium">{a.email}</p>
								{#if a.last_error}<Badge variant="destructive">error</Badge>{/if}
								{#if !a.enabled}<Badge variant="secondary">disabled</Badge>{/if}
							</div>
							<p class="text-muted-foreground text-xs break-words">
								{a.last_error ? a.last_error : 'Disabled: no new data is written to this account.'}
							</p>
						</div>
						<Button href={resolve('/accounts')} variant="outline" size="sm" class="self-start sm:self-center">Review account</Button>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if settings}
		<section class="mt-8 grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.35fr)]" aria-labelledby="connect-heading">
			<div class="bg-card flex flex-col justify-between rounded-lg border p-5">
				<div>
					<h2 id="connect-heading" class="text-base font-semibold">Connect an S3 client</h2>
					<p class="text-muted-foreground mt-1 text-sm">
						Use any S3-compatible CLI or SDK with Signature V4 and path-style URLs.
					</p>

					<dl class="mt-4 space-y-3 text-sm">
						<div class="space-y-1">
							<dt class="text-muted-foreground text-xs">Endpoint</dt>
							<dd class="flex items-center gap-2">
								<code class="bg-muted min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-xs break-all">
									{settings.s3_endpoint}
								</code>
								<CopyButton value={settings.s3_endpoint} label="Endpoint" iconOnly />
							</dd>
						</div>
						<div class="grid gap-3 sm:grid-cols-2">
							<div class="space-y-1">
								<dt class="text-muted-foreground text-xs">Region</dt>
								<dd class="flex items-center gap-2">
									<code class="bg-muted min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-xs">
										{settings.region}
									</code>
									<CopyButton value={settings.region} label="Region" iconOnly />
								</dd>
							</div>
							<div class="space-y-1">
								<dt class="text-muted-foreground text-xs">Addressing</dt>
								<dd class="bg-muted rounded-md border px-2.5 py-1.5 text-xs">
									Path-style (<code class="font-mono">force_path_style</code>)
								</dd>
							</div>
						</div>
					</dl>
				</div>

				<div class="mt-5 flex flex-wrap gap-2 border-t pt-4">
					<Button href={resolve('/keys')} variant="outline" size="sm">Manage access keys</Button>
					<Button href={resolve('/buckets')} variant="ghost" size="sm">Open buckets</Button>
				</div>
			</div>

			<div class="bg-card flex min-w-0 flex-col rounded-lg border">
				<div class="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-2.5">
					<div class="inline-flex rounded-md border bg-muted/60 p-0.5" role="tablist" aria-label="S3 client examples">
						<button
							type="button"
							role="tab"
							aria-selected={clientTab === 'aws'}
							class={cn(
								'min-h-11 sm:min-h-7 rounded-sm px-3.5 sm:px-3 py-1.5 text-xs font-medium transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
								clientTab === 'aws' ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground'
							)}
							onclick={() => (clientTab = 'aws')}
						>
							AWS CLI
						</button>
						<button
							type="button"
							role="tab"
							aria-selected={clientTab === 'rclone'}
							class={cn(
								'min-h-11 sm:min-h-7 rounded-sm px-3.5 sm:px-3 py-1.5 text-xs font-medium transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
								clientTab === 'rclone' ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground'
							)}
							onclick={() => (clientTab = 'rclone')}
						>
							rclone
						</button>
					</div>
					<CopyButton
						value={activeSnippet}
						label={clientTab === 'aws' ? 'AWS CLI commands' : 'rclone config'}
						variant="ghost"
						size="xs"
					/>
				</div>
				<pre class="bg-muted/35 flex-1 overflow-x-auto p-4 font-mono text-xs leading-relaxed">{activeSnippet}</pre>
			</div>
		</section>
	{/if}
{/if}
