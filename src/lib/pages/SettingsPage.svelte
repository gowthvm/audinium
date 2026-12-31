<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
</script>

<PageHeader title="Settings" subtitle="Theme, hotkeys, startup, and data." />
<div class="empty">Settings are added as the features behind them are built.</div>

<style>
  .empty {
    margin-top: var(--space-6);
    padding: var(--space-5) 0;
    border-top: var(--rule-width) solid var(--rule);
    color: var(--ink-secondary);
    font-size: var(--text-sm);
  }
</style>
