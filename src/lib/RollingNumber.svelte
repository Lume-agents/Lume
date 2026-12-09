<script lang="ts">
  /** A counter whose digits roll to their new value (up when the number grows, down when it shrinks). */
  let { value, prefix = "" }: { value: number; prefix?: string } = $props();
  const digits = $derived(String(Math.max(0, Math.trunc(Number.isFinite(value) ? value : 0))).split("").map(Number));
</script>

<span class="rolling" role="text" aria-label={`${prefix}${value}`}>
  <span aria-hidden="true">{prefix}</span>
  <!-- Columns are keyed from the right, so the units digit keeps its column when a digit is added in front. -->
  {#each digits as digit, index (digits.length - index)}
    <span class="column" aria-hidden="true">
      <span class="strip" style:transform={`translateY(${digit * -1}em)`}>
        {#each [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as option}<span>{option}</span>{/each}
      </span>
    </span>
  {/each}
</span>

<style>
  .rolling { display: inline-flex; align-items: flex-start; height: 1em; line-height: 1; font-variant-numeric: tabular-nums; }
  .column { display: inline-block; height: 1em; overflow: hidden; }
  .strip { display: flex; flex-direction: column; transition: transform 380ms cubic-bezier(0.2, 0.8, 0.2, 1); will-change: transform; }
  .strip > span { display: block; height: 1em; line-height: 1; }
  @media (prefers-reduced-motion: reduce) { .strip { transition: none; } }
</style>
