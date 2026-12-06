<script lang="ts">
	import { resolve } from '$app/paths';
	import { mode, toggleMode } from 'mode-watcher';
	import { Button } from '#lib/components/ui/button/index.js';
	import SunIcon from '@lucide/svelte/icons/sun';
	import MoonIcon from '@lucide/svelte/icons/moon';
	import { page } from '$app/state';

	const contactEmail = import.meta.env.VITE_CONTACT_EMAIL as string | undefined;
</script>

<svelte:head>
	<title>Privacy Policy · gdrive-s3</title>
</svelte:head>

<div class="relative min-h-dvh px-4 py-10 sm:px-6 sm:py-14">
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

	<main class="mx-auto max-w-2xl space-y-6">
		<div class="flex items-center justify-between gap-4">
			<a
				href={resolve('/login')}
				class="focus-visible:ring-ring inline-flex items-center gap-2 rounded-md font-mono text-sm font-medium tracking-tight focus-visible:ring-2 focus-visible:outline-none"
			>
				<span class="inline-flex items-center gap-0.5" aria-hidden="true">
					<span class="bg-brand h-3.5 w-2 rounded-[2px]"></span>
					<span class="bg-other-usage h-3.5 w-1.5 rounded-[2px]"></span>
					<span class="bg-muted border-foreground/25 h-3.5 w-1.5 rounded-[2px] border"></span>
				</span>
				<span>gdrive-s3</span>
			</a>
			<Button href={resolve('/login')} variant="outline" size="sm">Back to Sign in</Button>
		</div>

		<article class="bg-card space-y-5 rounded-lg border p-6 text-sm leading-relaxed sm:p-7">
			<header class="space-y-1 border-b pb-4">
				<h1 class="text-xl font-semibold tracking-tight sm:text-2xl">Privacy Policy</h1>
				<p class="text-muted-foreground text-xs">Applies to gdrive-s3 (`{page.url.host}`)</p>
			</header>

			<section class="space-y-2">
				<h2 class="text-base font-semibold">What data is collected</h2>
				<p class="text-muted-foreground">
					When you register for an account, we store your email address, optional display name, and a cryptographic
					password hash (Argon2). When you connect a Google Drive account, we store the Google account email address,
					OAuth refresh token, and the Drive folder ID created for your object chunks.
				</p>
			</section>

			<section class="space-y-2">
				<h2 class="text-base font-semibold">Google Drive API scope</h2>
				<p class="text-muted-foreground">
					gdrive-s3 requests only <code class="font-mono text-xs">openid</code>,
					<code class="font-mono text-xs">email</code>, and the narrow
					<code class="font-mono text-xs">https://www.googleapis.com/auth/drive.file</code> scope. The service can only
					create, read, and delete the chunk files it creates inside the <code class="font-mono text-xs">gdrive-s3</code>
					folder and cannot access any other files in your Google Drive.
				</p>
			</section>

			<section class="space-y-2">
				<h2 class="text-base font-semibold">Data isolation &amp; retention</h2>
				<p class="text-muted-foreground">
					Each tenant's buckets, object metadata, S3 access keys, and connected Google Drive accounts are isolated per
					user account. Objects uploaded by you are stored exclusively inside your own connected Google Drive accounts.
					You may delete objects, revoke S3 keys, or disconnect empty Drive accounts at any time from the console.
				</p>
			</section>

			<section class="space-y-2">
				<h2 class="text-base font-semibold">Contact</h2>
				<p class="text-muted-foreground">
					For questions regarding your account or data removal, contact
					{#if contactEmail}
						<a href="mailto:{contactEmail}" class="text-brand font-medium hover:underline">{contactEmail}</a>.
					{:else}
						the administrator of this instance.
					{/if}
				</p>
			</section>
		</article>
	</main>
</div>

