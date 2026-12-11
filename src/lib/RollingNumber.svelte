<script lang="ts">
  /** A counter whose digits roll to their new value (up when the number grows, down when it shrinks). */
  let { value, prefix = "" }: { value: number; prefix?: string } = $props();
  const digits = $derived(String(Math.max(0, Math.trunc(Number.isFinite(value) ? value : 0))).split("").map(Number));
</script>

<span class="rolling" aria-label={`${prefix}${value}`}>
  {#if prefix}<span class="prefix" aria-hidden="true">{prefix}</span>{/if}
  <!-- Columns are keyed from the right, so the units digit keeps its column when a digit is added in front. -->
  {#each digits as digit, index (digits.length - index)}
    <span class="column" aria-hidden="true">
      <span
        class="strip"
        style:transform={`translateY(${digit * -10}%)`}
        style:transition-delay={`${index * 45}ms`}
      >
        {#each [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as option (option)}
          <span class="digit">{option}</span>
        {/each}
      </span>
    </span>
  {/each}
</span>

<style>
  .rolling {
    --roll-cell: 1.45em;
    display: inline-flex;
    align-items: center;
    height: var(--roll-cell);
    line-height: 1;
    vertical-align: middle;
    font-variant-numeric: tabular-nums;
  }

  .prefix {
    display: inline-flex;
    align-items: center;
    height: var(--roll-cell);
    line-height: 1;
  }

  .column {
    display: inline-block;
    height: var(--roll-cell);
    overflow: hidden;
    contain: layout paint;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 14%, #000 86%, transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0%, #000 14%, #000 86%, transparent 100%);
  }

  .strip {
    display: flex;
    flex-direction: column;
    transition: transform 760ms cubic-bezier(0.22, 1, 0.36, 1);
    will-change: transform;
  }

  .digit {
    display: flex;
    align-items: center;
    justify-content: center;
    height: var(--roll-cell);
    flex: 0 0 var(--roll-cell);
    line-height: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .strip {
      transition: none;
    }
  }
</style>
