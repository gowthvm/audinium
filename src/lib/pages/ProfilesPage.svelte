<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type AppConfig } from '../api';
  import { t } from '../i18n/en';

  let config = $state<AppConfig | null>(null);
  let name = $state('');
  let loading = $state(true);
  let confirmDelete = $state<string | null>(null);
  let error = $state('');

  async function refresh(): Promise<void> {
    const next = await invokeOptional<AppConfig>('get_config');
    if (next) config = next;
    loading = false;
  }

  async function act(command: string, args?: Record<string, unknown>): Promise<void> {
    try {
      await invoke(command, args);
      error = '';
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }

  async function create(): Promise<void> {
    if (!name.trim()) return;
    await act('create_profile', { name });
    name = '';
  }

  async function remove(profileName: string): Promise<void> {
    confirmDelete = null;
    await act('delete_profile', { name: profileName });
  }

  $effect(() => {
    void refresh();
  });
</script>

<PageHeader title={t('profiles.title')} subtitle={t('profiles.subtitle')} />
<div class="create">
  <label class="sr-only" for="profile-name">{t('profiles.name')}</label>
  <input id="profile-name" class="control" bind:value={name} placeholder={t('profiles.name')} />
  <button class="control primary" onclick={create} disabled={!name.trim()}>{t('profiles.create')}</button>
  {#if error}<span class="error" role="alert">{error}</span>{/if}
</div>
{#if loading}
  <p class="empty">{t('profiles.loading')}</p>
{:else if !config || Object.keys(config.profiles).length === 0}
  <div class="empty">{t('profiles.empty')}</div>
{:else}
  <ul class="rows">
    {#each Object.entries(config.profiles) as [profileName, profile] (profileName)}
      <li class="item">
        <div class="row">
          <span class="name">{profileName}</span>
          <span class="meta">{profile.routes.length === 1 ? t('profiles.routesOne') : t('profiles.routesMany', { count: profile.routes.length })}</span>
          <span>{#if config.active_profile === profileName}<span class="badge">{t('profiles.active')}</span>{/if}</span>
          <div class="actions">
            <button class="control" onclick={() => act('switch_profile', { name: profileName })} disabled={config.active_profile === profileName}>{t('profiles.switch')}</button>
            <button class="control danger" onclick={() => (confirmDelete = profileName)} disabled={confirmDelete === profileName}>{t('profiles.delete')}</button>
          </div>
        </div>
        {#if confirmDelete === profileName}
          <div class="confirm" role="alertdialog" aria-label={profileName}>
            <span>{t('profiles.confirmDelete', { name: profileName })}</span>
            <button class="control danger" onclick={() => remove(profileName)}>{t('profiles.delete')}</button>
            <button class="control" onclick={() => (confirmDelete = null)}>{t('profiles.cancel')}</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .create { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-5); flex-wrap: wrap; }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .rows { list-style: none; margin: var(--space-5) 0 0; padding: 0; }
  .item { border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-raised); padding: var(--space-3) var(--space-4); }
  .rows { display: grid; gap: var(--space-2); }
  .row { display: grid; grid-template-columns: minmax(0, 1fr) 90px 80px 190px; gap: var(--space-3); align-items: center; }
  .name { font-family: var(--font-display); font-size: var(--text-md); }
  .meta, .badge { color: var(--ink-secondary); font-size: var(--text-xs); }
  .badge { color: var(--ink-primary); }
  .actions { display: flex; gap: var(--space-2); }
  .confirm { display: flex; gap: var(--space-3); align-items: center; flex-wrap: wrap; margin-top: var(--space-3); padding: var(--space-2) var(--space-3); border: var(--rule-width) solid var(--danger); font-size: var(--text-sm); }
  .empty { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
  @media (max-width: 760px) {
    .row { grid-template-columns: minmax(0, 1fr) auto; }
    .actions { grid-column: 1 / -1; }
  }
</style>
