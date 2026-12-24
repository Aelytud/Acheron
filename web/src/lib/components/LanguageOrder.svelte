<script lang="ts">
  import { Button, Select } from '@aelytud/kronos-ui';
  import { languageName } from '$lib/format.js';

  interface Props {
    label: string;
    hint: string;
    /** ISO 639-1 codes, most wanted first. */
    value: string[];
    onchange: (value: string[]) => void;
  }
  let { label, hint, value, onchange }: Props = $props();

  const COMMON = ['ar', 'cs', 'da', 'de', 'en', 'es', 'fi', 'fr', 'hi', 'hu', 'it', 'ja', 'ko', 'nl', 'no', 'pl', 'pt', 'ro', 'ru', 'sv', 'th', 'tr', 'uk', 'vi', 'zh'];
  const free = $derived(
    COMMON.filter((c) => !value.includes(c))
      .map((c) => ({ value: c, label: languageName(c) }))
      .sort((a, b) => a.label.localeCompare(b.label))
  );
  let adding = $state('');

  function earlier(index: number): void {
    const next = [...value];
    [next[index - 1], next[index]] = [next[index]!, next[index - 1]!];
    onchange(next);
  }
</script>

<div class="field" role="group" aria-label={label}>
  <div class="text">
    <span class="label">{label}</span>
    <span class="hint">{hint}</span>
  </div>
  <div class="choice">
    {#if value.length > 0}
      <ol>
        {#each value as code, i (code)}
          <li>
            <span class="place">{i + 1}</span>
            <span class="name">{languageName(code)}</span>
            <Button variant="ghost" size="sm" icon="arrow-up" label="{languageName(code)}: more wanted" tooltip={false} disabled={i === 0} onclick={() => earlier(i)} />
            <Button variant="ghost" size="sm" icon="x" label="Remove {languageName(code)}" tooltip={false} onclick={() => onchange(value.filter((c) => c !== code))} />
          </li>
        {/each}
      </ol>
    {/if}
    <Select placeholder="Add a language" options={free} bind:value={adding} onchange={(code) => { onchange([...value, code]); adding = ''; }} />
  </div>
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: var(--space-3) var(--space-6);
    padding: var(--space-4) 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    font-weight: 500;
  }
  .hint {
    color: var(--ink-muted);
    max-width: 52ch;
  }
  .choice {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 36px;
  }
  .place {
    width: 20px;
    color: var(--ink-muted);
    font-variant-numeric: tabular-nums;
  }
  .name {
    flex: 1;
  }
  @media (max-width: 720px) {
    .field {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
