<script lang="ts">
  import { Reveal, Select } from '@aelytud/kronos-ui';
  import { languageName } from '$lib/format.js';

  interface Props {
    label: string;
    hint: string;
    /** What the first place offers besides languages. An empty value means an empty list. */
    automatic: { value: string; label: string };
    /** ISO 639-1 codes, most wanted first. */
    value: string[];
    onchange: (value: string[]) => void;
  }
  let { label, hint, automatic, value, onchange }: Props = $props();

  const PLACES = ['First choice', 'Second choice', 'Third choice'];
  const LANGUAGES = ['ar', 'bg', 'cs', 'da', 'de', 'el', 'en', 'es', 'fi', 'fr', 'he', 'hi', 'hr', 'hu', 'id', 'it', 'ja', 'ko', 'nl', 'no', 'pl', 'pt', 'ro', 'ru', 'sk', 'sr', 'sv', 'th', 'tr', 'uk', 'vi', 'zh']
    .map((code) => ({ value: code, label: languageName(code) }))
    .sort((a, b) => a.label.localeCompare(b.label));

  const options = (place: number) => [
    place === 0 ? automatic : { value: '', label: 'None' },
    ...LANGUAGES.filter((l) => l.value === value[place] || !value.includes(l.value))
  ];
  function pick(place: number, code: string): void {
    if (code) onchange(Object.assign([...value], { [place]: code }));
    else onchange(place === 0 ? [] : value.filter((_, i) => i !== place));
  }
</script>

<div class="field" role="group" aria-label={label}>
  <div class="text">
    <span class="label">{label}</span>
    <span class="hint">{hint}</span>
  </div>
  <div class="choice">
    {#each PLACES as place, i (place)}
      <Reveal when={i <= value.length}>
        <Select label={place} options={options(i)} value={value[i] ?? ''} onchange={(code) => pick(i, code)} />
      </Reveal>
    {/each}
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
  @media (max-width: 720px) {
    .field {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
