<script lang="ts">
  import { NAV_ITEMS, type SectionId } from '../nav';

  let { section = $bindable() }: { section: SectionId } = $props();
</script>

<nav class="nav" aria-label="Main">
  <div class="brand">
    <svg class="brand-mark" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M3.5 12h5m0 0L13 7.5M8.5 12l4.5 4.5M13 7.5h7.5M13 16.5h7.5" />
      <circle cx="8.5" cy="12" r="2" />
      <circle class="brand-node" cx="20.5" cy="7.5" r="1.5" />
    </svg>
    <span class="brand-name">Audinium</span>
  </div>
  <ul class="items">
    {#each NAV_ITEMS as item (item.id)}
      <li>
        <button
          class="item {section === item.id ? 'active' : ''}"
          aria-current={section === item.id ? 'page' : undefined}
          onclick={() => (section = item.id)}
        >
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
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    color: var(--ink-primary);
  }

  .brand-mark { width: 22px; height: 22px; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
  .brand-mark circle { fill: var(--bg-raised); }
  .brand-mark .brand-node { fill: var(--accent-live); stroke: none; }
  .brand-name { font-family: var(--font-display); font-size: 1.25rem; font-weight: 600; letter-spacing: -0.045em; }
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

  @media (max-width: 720px) {
    .nav { grid-column: 1; grid-row: 1; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto auto; gap: var(--space-2); padding: var(--space-2) var(--space-3); border-right: 0; border-bottom: var(--rule-width) solid var(--rule); overflow: hidden; }
    .brand { padding: 0; }
    .items { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: var(--space-1); min-width: 0; }
    .items li { grid-column: span 2; }
    .items li:nth-last-child(2) { grid-column: 2 / span 2; }
    .items li:last-child { grid-column: 4 / span 2; }
    .item { justify-content: center; min-width: 0; min-height: 40px; gap: 0; padding: var(--space-1); border-left: 0; border-bottom: 2px solid transparent; border-radius: var(--radius-sm); font-size: 0.72rem; white-space: nowrap; }
    .item.active { border-bottom-color: var(--accent-live); }
  }
</style>
