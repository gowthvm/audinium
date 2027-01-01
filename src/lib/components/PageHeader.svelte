<script lang="ts">
  let { title, subtitle = '' }: { title: string; subtitle?: string } = $props();
</script>

<header class="header">
  <div class="title-row">
    <span class="title-mark" aria-hidden="true"></span>
    <h1>{title}</h1>
  </div>
  {#if subtitle}<p class="subtitle">{subtitle}</p>{/if}
</header>

<style>
  .header {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .title-row { display: flex; align-items: center; gap: var(--space-3); }
  .title-mark { width: 4px; height: 1.7em; flex: 0 0 auto; border-radius: 3px; background: var(--accent-live); }
  h1 { font-size: clamp(2rem, 4vw, 2.8rem); }
  .subtitle {
    font-size: var(--text-sm);
    color: var(--ink-secondary);
  }
</style>
