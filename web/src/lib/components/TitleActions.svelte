<script lang="ts">
  import { Button, Icon } from '@aelytud/kronos-ui';
  import Glyph from './Glyph.svelte';

  interface Props {
    /** `null` where the choice does not exist: own videos have no list, series are marked per episode. */
    inList: boolean | null;
    watched: boolean | null;
    opinion: boolean | null | undefined;
    busy: { list: boolean; watched: boolean; opinion: boolean };
    onlist: () => void;
    onwatched: () => void;
    onopinion: (liked: boolean) => void;
    /** Only for people who may edit this title. */
    onedit?: () => void;
  }
  let { inList, watched, opinion, busy, onlist, onwatched, onopinion, onedit }: Props = $props();
</script>

<!-- Quiet actions: pictures with a tooltip for the pointer, pictures with a word under the thumb. -->
<div class="quick" role="group" aria-label="This title">
  {#if inList !== null}
    <Button variant="ghost" class="quick-act" aria-pressed={inList} tooltip={inList ? 'Take off my list' : 'Add to my list'} disabled={busy.list} onclick={onlist}>
      <Icon name={inList ? 'check' : 'plus'} size={20} /><span>My list</span>
    </Button>
  {/if}
  {#if opinion !== undefined}
    <Button variant="ghost" class="quick-act" aria-pressed={opinion === true} tooltip="Like: more of this on your start page" disabled={busy.opinion} onclick={() => onopinion(true)}>
      <Glyph name="thumb-up" solid={opinion === true} /><span>Like</span>
    </Button>
    <Button variant="ghost" class="quick-act" aria-pressed={opinion === false} tooltip="Not for me: less of this on your start page" disabled={busy.opinion} onclick={() => onopinion(false)}>
      <Glyph name="thumb-down" solid={opinion === false} /><span>Not for me</span>
    </Button>
  {/if}
  {#if watched !== null}
    <Button variant="ghost" class="quick-act" aria-pressed={watched} tooltip={watched ? 'Mark as not watched' : 'Mark as watched'} disabled={busy.watched} onclick={onwatched}>
      <Icon name={watched ? 'check-circle' : 'eye'} size={20} /><span>Watched</span>
    </Button>
  {/if}
  {#if onedit}
    <Button variant="ghost" class="quick-act" tooltip="Edit details and pictures" onclick={onedit}><Icon name="pencil" size={20} /><span>Edit</span></Button>
  {/if}
</div>

<style>
  /* The first picture, not its invisible button, stands on the line of the text when the row wraps. */
  .quick {
    display: flex;
    gap: var(--space-1);
    margin-left: -10px;
  }
  .quick :global(.quick-act) {
    width: 40px;
    height: 40px;
    padding: 0;
  }
  .quick :global(.quick-act[aria-pressed='true']) {
    background: var(--hover);
  }
  /* The word stays for screen readers. */
  .quick span {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  @media (max-width: 720px) {
    .quick {
      display: grid;
      grid-auto-flow: column;
      grid-auto-columns: minmax(0, 1fr);
      gap: 0;
      width: 100%;
      margin-left: 0;
    }
    .quick > :global(*) {
      display: flex;
      min-width: 0;
    }
    .quick :global(.quick-act) {
      flex: 1;
      flex-direction: column;
      gap: var(--space-1);
      width: 100%;
      height: 56px;
    }
    .quick span {
      position: static;
      width: auto;
      height: auto;
      clip-path: none;
      font-size: 12px;
      line-height: 16px;
      font-weight: 400;
      color: var(--ink-muted);
    }
  }
</style>
