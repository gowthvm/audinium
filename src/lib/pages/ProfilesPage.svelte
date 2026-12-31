<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
  import { invoke, invokeOptional, type AppConfig } from '../api';
  import { t } from '../i18n/en';

  let config = $state<AppConfig | null>(null);
  let name = $state('');
  let error = $state('');

  async function refresh(): Promise<void> {
    config = await invokeOptional<AppConfig>('get_config');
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

  $effect(() => {
    void refresh();
  });
</script>

<PageHeader title={t('profiles.title')} subtitle={t('profiles.subtitle')} />
<div class="create">
  <label class="sr-only" for="profile-name">{t('profiles.name')}</label>
  <input id="profile-name" class="control" bind:value={name} placeholder={t('profiles.name')} />
  <button class="control" onclick={create}>{t('profiles.create')}</button>
  {#if error}<span class="error" role="alert">{error}</span>{/if}
</div>
{#if !config || Object.keys(config.profiles).length === 0}
  <div class="empty">{t('profiles.empty')}</div>
{:else}
  <ul class="rows">
    {#each Object.entries(config.profiles) as [profileName, profile] (profileName)}
      <li class="row">
        <span class="name">{profileName}</span>
        <span class="meta">{profile.routes.length}</span>
        {#if config.active_profile === profileName}<span class="badge">{t('profiles.active')}</span>{/if}
        <div class="actions">
          <button class="control" onclick={() => act('switch_profile', { name: profileName })}>{t('profiles.switch')}</button>
          <button class="control" onclick={() => act('delete_profile', { name: profileName })}>{t('profiles.delete')}</button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .create { display: flex; gap: var(--space-3); align-items: center; margin-top: var(--space-5); flex-wrap: wrap; }
  .control { border: var(--rule-width) solid var(--rule); background: var(--bg-base); color: var(--ink-primary); padding: var(--space-1) var(--space-3); font-size: var(--text-sm); border-radius: var(--radius-sm); }
  .control:focus-visible { outline: 2px solid var(--ink-primary); outline-offset: 2px; }
  .error { color: var(--danger); font-size: var(--text-sm); }
  .rows { list-style: none; margin: var(--space-5) 0 0; padding: 0; }
  .row { display: grid; grid-template-columns: 1fr 70px 80px 180px; gap: var(--space-3); align-items: center; padding: var(--space-3) 0; border-top: var(--rule-width) solid var(--rule); }
  .name { font-family: var(--font-display); font-size: var(--text-md); }
  .meta, .badge { color: var(--ink-secondary); font-size: var(--text-xs); }
  .actions { display: flex; gap: var(--space-2); }
  .empty { margin-top: var(--space-5); color: var(--ink-secondary); font-size: var(--text-sm); }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); }
</style>
