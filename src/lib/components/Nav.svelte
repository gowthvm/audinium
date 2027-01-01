<script lang="ts">
  import { NAV_ITEMS, type SectionId } from '../nav';

  let { section = $bindable() }: { section: SectionId } = $props();
</script>

<nav class="nav" aria-label="Main">
  <div class="brand" aria-hidden="true">Audinium</div>
  <ul class="items">
    {#each NAV_ITEMS as item (item.id)}
      <li>
        <button
          class="item {section === item.id ? 'active' : ''}"
          aria-current={section === item.id ? 'page' : undefined}
          onclick={() => (section = item.id)}
        >
          {item.label}
        </button>
      </li>
    {/each}
  </ul>
</nav>

<style>
  .nav {
    grid-column: 1;
    grid-row: 1;
    border-right: var(--rule-width) solid var(--rule);
    padding: var(--space-6) 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    background: var(--bg-base);
  }

  .brand {
    font-family: var(--font-display);
    font-size: var(--text-lg);
    padding: 0 var(--space-5);
    color: var(--ink-primary);
  }

  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .item {
    display: block;
    width: 100%;
    text-align: left;
    min-height: 36px;
    padding: var(--space-2) var(--space-5);
    font-size: var(--text-sm);
    color: var(--ink-secondary);
    border-left: 2px solid transparent;
    transition:
      color var(--motion-fast) ease,
      background-color var(--motion-fast) ease;
  }

  .item:hover {
    color: var(--ink-primary);
    background: var(--bg-raised);
  }

  .item:active {
    background: var(--rule);
  }

  .item.active {
    color: var(--ink-primary);
    border-left-color: var(--ink-primary);
  }
</style>
