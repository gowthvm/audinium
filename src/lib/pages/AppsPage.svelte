<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
</script>

<PageHeader title="Apps" subtitle="Active audio apps and where their sound goes." />
<div class="empty">No audio apps yet. Open an app that plays sound and it will appear here.</div>

<style>
  .empty {
    margin-top: var(--space-6);
    padding: var(--space-5) 0;
    border-top: var(--rule-width) solid var(--rule);
    color: var(--ink-secondary);
    font-size: var(--text-sm);
  }
</style>
