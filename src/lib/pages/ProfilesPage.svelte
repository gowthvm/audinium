<script lang="ts">
  import PageHeader from '../components/PageHeader.svelte';
</script>

<PageHeader title="Profiles" subtitle="Saved sets of routes and settings." />
<div class="empty">No profiles yet.</div>

<style>
  .empty {
    margin-top: var(--space-6);
    padding: var(--space-5) 0;
    border-top: var(--rule-width) solid var(--rule);
    color: var(--ink-secondary);
    font-size: var(--text-sm);
  }
</style>
