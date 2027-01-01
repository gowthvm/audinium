<script lang="ts">
  import { NAV_ITEMS, type SectionId } from '../nav';

  let { section = $bindable() }: { section: SectionId } = $props();
</script>

<nav class="nav" aria-label="Main">
  <div class="brand">
    <span class="brand-mark" aria-hidden="true"><i></i><i></i><i></i><i></i></span>
    <span class="brand-name">Audinium</span>
    <span class="brand-caption">PERSONAL AUDIO CONTROL</span>
  </div>
  <ul class="items">
    {#each NAV_ITEMS as item, index (item.id)}
      <li>
        <button
          class="item {section === item.id ? 'active' : ''}"
          aria-current={section === item.id ? 'page' : undefined}
          onclick={() => (section = item.id)}
        >
          <span class="item-index" aria-hidden="true">{String(index + 1).padStart(2, '0')}</span>
          <span>{item.label}</span>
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
    padding: var(--space-5) var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    background: var(--bg-raised);
  }

  .brand {
    display: grid;
    grid-template-columns: 18px 1fr;
    align-items: center;
    column-gap: var(--space-2);
    padding: 0 var(--space-3);
    color: var(--ink-primary);
  }

  .brand-mark { display: flex; align-items: center; gap: 2px; height: 20px; }
  .brand-mark i { width: 3px; height: 7px; border-radius: 2px; background: var(--accent-live); }
  .brand-mark i:nth-child(2) { height: 14px; }
  .brand-mark i:nth-child(3) { height: 19px; }
  .brand-mark i:nth-child(4) { height: 11px; }
  .brand-name { font-family: var(--font-brand); font-size: 2rem; line-height: 0.9; }
  .brand-caption { grid-column: 2; margin-top: 6px; color: var(--ink-secondary); font: 0.56rem/1.3 var(--font-mono); letter-spacing: 0.08em; }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    text-align: left;
    min-height: 42px;
    padding: var(--space-2) var(--space-3);
    font-size: var(--text-sm);
    color: var(--ink-secondary);
    border-left: 2px solid transparent;
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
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
    border-left-color: var(--accent-live);
    background: var(--accent-soft);
  }

  .item-index { color: var(--ink-secondary); font: 0.65rem var(--font-mono); }
  .item.active .item-index { color: var(--accent-live); }

  @media (max-width: 720px) {
    .nav { grid-column: 1; grid-row: 1; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto auto; gap: var(--space-2); padding: var(--space-2) var(--space-3); border-right: 0; border-bottom: var(--rule-width) solid var(--rule); overflow: hidden; }
    .brand { grid-template-columns: 14px auto; column-gap: 5px; padding: 0; }
    .brand-mark { transform: scale(0.8); transform-origin: left center; }
    .brand-name { font-size: 1.65rem; }
    .brand-caption { display: none; }
    .items { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--space-1); min-width: 0; }
    .item { justify-content: center; min-width: 0; min-height: 40px; gap: 0; padding: var(--space-1); border-left: 0; border-bottom: 2px solid transparent; border-radius: var(--radius-sm); font-size: 0.72rem; white-space: nowrap; }
    .item.active { border-bottom-color: var(--accent-live); }
    .item-index { display: none; }
  }
</style>
