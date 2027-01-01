<script lang="ts">
  let { title, subtitle = '' }: { title: string; subtitle?: string } = $props();
</script>

<header class="header">
  <h1>{title}</h1>
  {#if subtitle}<p class="subtitle">{subtitle}</p>{/if}
</header>

<style>
  .header { display: flex; flex-direction: column; gap: var(--space-2); }
  h1 { font-size: clamp(2rem, 4vw, 2.8rem); }
  .subtitle {
    font-size: var(--text-sm);
    color: var(--ink-secondary);
  }
</style>
