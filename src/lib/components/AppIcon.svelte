<script lang="ts">
  import { onMount } from 'svelte';
  import { hasTauri, invoke, type AppIdentity } from '../api';
  import { humanize } from '../format';

  let { identity, pid, size = 'regular' }: {
    identity: AppIdentity;
    pid?: number;
    size?: 'regular' | 'small';
  } = $props();

  let icon = $state('');
  let initial = $derived(humanize(identity.executable).slice(0, 1).toUpperCase());

  onMount(() => {
    if (!hasTauri() || pid === undefined) return;
    let active = true;
    void invoke<string | null>('get_app_icon', { pid })
      .then((dataUrl) => {
        if (active && dataUrl) icon = dataUrl;
      })
      .catch((error: unknown) => {
        if (active) console.error(`Could not load icon for ${identity.executable}`, error);
      });
    return () => {
      active = false;
    };
  });
</script>

<span class="icon-box {size}" aria-hidden="true">
  {#if icon}
    <img src={icon} alt="" draggable="false" />
  {:else}
    <span class="fallback">{initial}</span>
  {/if}
</span>

<style>
  .icon-box { display: grid; width: 34px; height: 34px; flex: 0 0 auto; place-items: center; overflow: hidden; border: var(--rule-width) solid var(--rule); border-radius: var(--radius-md); background: var(--bg-surface); }
  .icon-box.small { width: 28px; height: 28px; }
  img { display: block; width: 100%; height: 100%; object-fit: contain; }
  .fallback { color: var(--ink-secondary); font-family: var(--font-mono); font-size: var(--text-sm); }
  .small .fallback { font-size: var(--text-xs); }
</style>
