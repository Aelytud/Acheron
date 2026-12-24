<script lang="ts" module>
  export interface Choice {
    key: string;
    label: string;
    hint?: string;
  }
</script>

<script lang="ts">
  import { Icon } from '@aelytud/kronos-ui';

  interface Props {
    title: string;
    items: Choice[];
    value: string;
    onpick: (key: string) => void;
  }
  let { title, items, value, onpick }: Props = $props();
</script>

<div class="list" role="group" aria-label={title}>
  <h3>{title}</h3>
  {#each items as item (item.key)}
    <button type="button" aria-pressed={item.key === value} onclick={() => onpick(item.key)}>
      <span class="check">{#if item.key === value}<Icon name="check" size={16} />{/if}</span>
      <span class="label">{item.label}</span>
      {#if item.hint}<span class="hint">{item.hint}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  h3 {
    margin: 0;
    padding: var(--space-2) var(--space-2) var(--space-1);
    font-size: 13px;
    line-height: 18px;
    font-weight: 500;
    color: var(--ink-muted);
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 36px;
    padding: var(--space-1) var(--space-3) var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--r-inner);
    background: transparent;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button:hover {
    background: var(--hover);
  }
  .check {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .hint {
    flex: none;
    font-size: 13px;
    color: var(--ink-muted);
  }
</style>
