<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Bucket } from '#lib/api.js';
	import { bytes, date } from '#lib/format.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as AlertDialog from '#lib/components/ui/alert-dialog/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import SearchIcon from '@lucide/svelte/icons/search';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import AlertTriangleIcon from '@lucide/svelte/icons/triangle-alert';
	import { toast } from 'svelte-sonner';

	let buckets = $state<Bucket[]>([]);
	let loading = $state(true);
	let error = $state('');
	let query = $state('');
	let sortBy = $state<'name' | 'size' | 'objects' | 'created'>('name');
	let createOpen = $state(false);
	let newName = $state('');
	let createError = $state('');
	let creating = $state(false);
	let toDelete = $state<Bucket | null>(null);
	let deleting = $state(false);

	async function load() {
		loading = true;
		error = '';
		try {
			buckets = await api.get<Bucket[]>('/buckets');
		} catch (e) {
			error = (e as Error).message;
		} finally {
			loading = false;
		}
	}
	load();

	const totalObjects = $derived(buckets.reduce((sum, b) => sum + b.objects, 0));
	const totalBytes = $derived(buckets.reduce((sum, b) => sum + b.size, 0));

	const filtered = $derived.by(() => {
		const q = query.trim().toLowerCase();
		const list = q ? buckets.filter((b) => b.name.toLowerCase().includes(q)) : [...buckets];
		return list.sort((a, b) => {
			if (sortBy === 'size') return b.size - a.size || a.name.localeCompare(b.name);
			if (sortBy === 'objects') return b.objects - a.objects || a.name.localeCompare(b.name);
			if (sortBy === 'created') return b.created_at - a.created_at;
			return a.name.localeCompare(b.name);
		});
	});

	async function create(e: SubmitEvent) {
		e.preventDefault();
		const name = newName.trim();
		if (!/^[a-z0-9][a-z0-9.-]{1,61}[a-z0-9]$/.test(name)) {
			createError =
				'Use 3 to 63 characters: lowercase letters, numbers, dots and hyphens, starting and ending with a letter or number.';
			return;
		}
		creating = true;
		createError = '';
		try {
			await api.post('/buckets', { name });
			toast.success(`Bucket ${name} created`);
			createOpen = false;
			newName = '';
			await load();
		} catch (err) {
			createError = (err as Error).message;
		} finally {
			creating = false;
		}
	}

	async function remove() {
		if (!toDelete) return;
		const name = toDelete.name;
		deleting = true;
		try {
			await api.del(`/buckets/${encodeURIComponent(name)}`);
			toast.success(`Bucket ${name} deleted`);
			await load();
		} catch (err) {
			toast.error((err as Error).message);
		} finally {
			deleting = false;
			toDelete = null;
		}
	}
</script>

<svelte:head><title>Buckets · gdrive-s3</title></svelte:head>

<div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
	<div class="space-y-1">
		<h1 class="text-xl font-semibold tracking-tight sm:text-2xl">Buckets</h1>
		<p class="text-muted-foreground text-sm">
			{#if !loading && !error && buckets.length > 0}
				<span class="tabular-nums">
					{buckets.length} {buckets.length === 1 ? 'bucket' : 'buckets'} · {totalObjects.toLocaleString()}
					{totalObjects === 1 ? 'object' : 'objects'} · {bytes(totalBytes)} total
				</span>
			{:else}
				Each bucket is a namespace for object keys. Data is distributed across the Drive pool.
			{/if}
		</p>
	</div>
	<Button variant="brand" onclick={() => (createOpen = true)} class="self-start sm:self-auto">
		<PlusIcon class="size-4" aria-hidden="true" />
		New bucket
	</Button>
</div>

{#if !loading && !error && buckets.length > 0}
	<div class="mt-5 flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
		<div class="relative w-full sm:max-w-xs">
			<SearchIcon
				class="text-muted-foreground pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2"
				aria-hidden="true"
			/>
			<Label for="bucket-filter" class="sr-only">Filter buckets</Label>
			<Input id="bucket-filter" bind:value={query} placeholder="Filter buckets..." class="pl-9" />
		</div>
		<div class="flex items-center gap-2 text-sm">
			<Label for="bucket-sort" class="text-muted-foreground shrink-0 text-xs">Sort by</Label>
			<select
				id="bucket-sort"
				bind:value={sortBy}
				class="bg-card border-input focus-visible:border-ring focus-visible:ring-ring/40 h-10 sm:h-9 rounded-md border px-2.5 text-sm outline-none focus-visible:ring-2"
			>
				<option value="name">Name (A-Z)</option>
				<option value="size">Largest size</option>
				<option value="objects">Most objects</option>
				<option value="created">Newest</option>
			</select>
		</div>
	</div>
{/if}

<div class="mt-5">
	{#if loading}
		<div class="space-y-2.5" aria-busy="true" aria-label="Loading buckets">
			<Skeleton class="h-14 w-full rounded-lg" />
			<Skeleton class="h-14 w-full rounded-lg" />
			<Skeleton class="h-14 w-full rounded-lg" />
		</div>
	{:else if error}
		<Alert.Root variant="destructive">
			<AlertTriangleIcon class="size-4" aria-hidden="true" />
			<Alert.Title>Could not load buckets</Alert.Title>
			<Alert.Description>
				<p>{error}</p>
				<Button variant="outline" size="sm" class="mt-3" onclick={load}>Retry</Button>
			</Alert.Description>
		</Alert.Root>
	{:else if buckets.length === 0}
		<div class="bg-card rounded-lg border border-dashed p-8 text-center sm:p-10">
			<p class="font-medium">No buckets yet</p>
			<p class="text-muted-foreground mt-1 text-sm">
				Create one here, or from any S3 client with <code class="font-mono text-xs">aws s3 mb s3://name</code>.
			</p>
			<Button variant="brand" class="mt-4" onclick={() => (createOpen = true)}>Create the first bucket</Button>
		</div>
	{:else if filtered.length === 0}
		<div class="bg-card rounded-lg border border-dashed p-8 text-center">
			<p class="font-medium">No buckets match "{query}"</p>
			<p class="text-muted-foreground mt-1 text-sm">Try a different filter term or clear the search.</p>
			<Button variant="outline" size="sm" class="mt-3" onclick={() => (query = '')}>Clear filter</Button>
		</div>
	{:else}
		<!-- Desktop and tablet table -->
		<div class="bg-card hidden overflow-x-auto rounded-lg border md:block">
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>Name</Table.Head>
						<Table.Head class="text-right">Objects</Table.Head>
						<Table.Head class="text-right">Size</Table.Head>
						<Table.Head>Created</Table.Head>
						<Table.Head class="text-right">Actions</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each filtered as b (b.name)}
						<Table.Row>
							<Table.Cell>
								<a
									href={resolve('/buckets/[name]', { name: b.name })}
									class="focus-visible:ring-ring rounded-xs font-mono font-medium underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:outline-none"
								>
									{b.name}
								</a>
							</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{b.objects.toLocaleString()}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{bytes(b.size)}</Table.Cell>
							<Table.Cell class="text-muted-foreground whitespace-nowrap">{date(b.created_at)}</Table.Cell>
							<Table.Cell class="text-right">
								<div class="inline-flex items-center justify-end gap-1">
									<Button href={resolve('/buckets/[name]', { name: b.name })} variant="ghost" size="sm">Open</Button>
									{#if b.objects > 0}
										<span class="text-muted-foreground px-2 text-xs">Non-empty</span>
									{:else}
										<Button variant="destructive-ghost" size="sm" onclick={() => (toDelete = b)}>Delete</Button>
									{/if}
								</div>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</div>

		<!-- Mobile card list -->
		<ul class="space-y-2.5 md:hidden">
			{#each filtered as b (b.name)}
				<li class="bg-card rounded-lg border p-4">
					<a
						href={resolve('/buckets/[name]', { name: b.name })}
						class="focus-visible:ring-ring flex min-h-11 items-center rounded-xs font-mono text-sm font-medium break-all underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:outline-none"
					>
						{b.name}
					</a>
					<dl class="mt-2.5 grid grid-cols-2 gap-2 border-t pt-2.5 text-xs">
						<div>
							<dt class="text-muted-foreground">Objects</dt>
							<dd class="mt-0.5 font-medium tabular-nums">{b.objects.toLocaleString()}</dd>
						</div>
						<div>
							<dt class="text-muted-foreground">Size</dt>
							<dd class="mt-0.5 font-medium tabular-nums">{bytes(b.size)}</dd>
						</div>
						<div class="col-span-2">
							<dt class="text-muted-foreground">Created</dt>
							<dd class="mt-0.5">{date(b.created_at)}</dd>
						</div>
					</dl>
					<div class="mt-3 flex items-center justify-between gap-2 border-t pt-3">
						<Button href={resolve('/buckets/[name]', { name: b.name })} variant="outline" size="sm" class="flex-1">Open bucket</Button>
						{#if b.objects > 0}
							<span class="text-muted-foreground px-2 text-xs">Empty to delete</span>
						{:else}
							<Button variant="destructive-ghost" size="sm" onclick={() => (toDelete = b)}>Delete</Button>
						{/if}
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<Dialog.Root
	bind:open={createOpen}
	onOpenChange={(o) => {
		if (!o) createError = '';
	}}
>
	<Dialog.Content>
		<form onsubmit={create} class="space-y-4" novalidate>
			<Dialog.Header>
				<Dialog.Title>New bucket</Dialog.Title>
				<Dialog.Description>Bucket names appear in URLs and follow S3 naming rules.</Dialog.Description>
			</Dialog.Header>
			<div class="space-y-2">
				<Label for="bucket-name">Bucket name</Label>
				<Input
					id="bucket-name"
					bind:value={newName}
					placeholder="my-backups"
					class="font-mono"
					aria-invalid={createError ? true : undefined}
					aria-describedby={createError ? 'bucket-create-error' : undefined}
				/>
				{#if createError}
					<p id="bucket-create-error" class="text-destructive text-sm" role="alert">{createError}</p>
				{/if}
			</div>
			<Dialog.Footer>
				<Button type="button" variant="outline" onclick={() => (createOpen = false)}>Cancel</Button>
				<Button type="submit" variant="brand" disabled={creating}>{creating ? 'Creating…' : 'Create bucket'}</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>

<AlertDialog.Root open={toDelete !== null} onOpenChange={(o) => !o && (toDelete = null)}>
	<AlertDialog.Content>
		<AlertDialog.Header>
			<AlertDialog.Title>Delete bucket {toDelete?.name}?</AlertDialog.Title>
			<AlertDialog.Description>
				The bucket is empty. Any unfinished multipart uploads in it will be discarded.
			</AlertDialog.Description>
		</AlertDialog.Header>
		<AlertDialog.Footer>
			<AlertDialog.Cancel disabled={deleting}>Keep bucket</AlertDialog.Cancel>
			<AlertDialog.Action variant="destructive" disabled={deleting} onclick={remove}>
				{deleting ? 'Deleting…' : 'Delete bucket'}
			</AlertDialog.Action>
		</AlertDialog.Footer>
	</AlertDialog.Content>
</AlertDialog.Root>
