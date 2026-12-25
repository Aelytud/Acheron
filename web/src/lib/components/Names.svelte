<script lang="ts">
  interface Props {
    names: string[];
    href: (name: string) => string;
  }
  let { names, href }: Props = $props();
</script>

{#each names as name, i (name)}<a href={href(name)}>{name}</a>{i < names.length - 1 ? ', ' : ''}{/each}

<style>
  a {
    color: inherit;
    text-decoration: none;
    border-radius: var(--radius-sm);
  }
  a:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
